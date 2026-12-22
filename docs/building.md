# Building trayscripter

For someone compiling trayscripter from source: the prerequisites per platform,
the build and run commands, the macOS app bundle, the test suites, the
cross-target checks and the two packaging routes. To install a published build
instead, read [the user guide](user-guide.md).

## Requirements

| Item | Requirement | Where it comes from |
|---|---|---|
| Rust | 1.99.1 | `rust-version = "1.99"` in `Cargo.toml`; CI, the release workflow and the Nix package build with 1.99.1 |
| Linux | GTK 3 development headers, `pkg-config`, WebKitGTK 4.1 | `tao`, `gtk` and `wry` build scripts; build inputs in `flake.nix` |
| macOS | Xcode command-line tools (`clang`, `codesign`) | `cc` build dependency, `ring`, `scripts/bundle-macos.sh` |
| Windows | MSVC build tools (Visual Studio's C++ workload) | `cc` build dependency; no clang needed |
| Any target but Windows | `clang` | `ring` assembles its ARM64 code with `clang`; the `rustls` download client pulls it in (`Cargo.toml`) |

The toolchain is pinned in every command below as `+1.99.1`, the version
[the development environment](development-environment.md) installs, CI builds
with (`.github/workflows/ci.yml`) and the release workflow builds with
(`.github/workflows/release.yml`). The Nix package takes its Rust from the
flake's nixpkgs, which is 1.99.1 at this pin. `rust-version` in `Cargo.toml` names
the same version, so a build with anything older is refused instead of failing
somewhere inside a dependency.

### Linux

GTK 3 headers and `pkg-config` are the baseline. The `webview` feature is on by
default and links WebKitGTK 4.1 through `wry`; `cargo build --no-default-features`
builds without it.

Arch and Manjaro (the distribution in `docs/development-environment.md`):

```sh
pacman -S --noconfirm gtk3 pkgconf gcc webkit2gtk-4.1 libxkbcommon wayland
```

Debian and Ubuntu (the set the release workflow installs):

```sh
sudo apt-get update
sudo apt-get install -y libgtk-3-dev libxkbcommon-dev libx11-dev libxrandr-dev libxi-dev libxcursor-dev libgl1-mesa-dev libegl1-mesa-dev libwayland-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev
```

The Nix package lists the complete set in `buildInputs` in `flake.nix`; a
Nix build needs none of the above installed system-wide. Its check phase runs
the test suite, whose notification tests start a private session bus, so
`dbus` is a build input of the package too. `pkg-config --modversion
webkit2gtk-4.1` must answer with an installed version, or the Linux build stops
in `webkit2gtk-sys`'s build script.

### macOS

```sh
xcode-select --install
```

The command-line tools supply `clang` for the `cc` and `ring` build scripts and
`codesign` for the bundle. `scripts/bundle-macos.sh` signs the bundle ad hoc
when `/usr/bin/codesign` exists and prints a warning when it does not.

### Windows

Install Visual Studio Build Tools with the "Desktop development with C++"
workload; `rustup` selects the host MSVC target. The Windows dependency block in
`Cargo.toml` uses `ureq` with `native-tls` (Schannel), so `ring` and `clang` are
not part of a Windows build.

## Build and run

The four checks a change has to pass, the same ones `.github/workflows/release.yml` runs in its `Format`, `Clippy`, `Test` and `Build` steps:

```sh
cargo +1.99.1 fmt --check
cargo +1.99.1 clippy --all-targets -- -D warnings
cargo +1.99.1 test
cargo +1.99.1 run -- --plugin-dir testdata/plugins --log-level debug
```

A release binary:

```sh
cargo +1.99.1 build --release
```

The binary lands at `target/release/trayscripter` (`trayscripter.exe` on
Windows). `--plugin-dir` adds a directory for one run; the persistent list is
`plugin_dirs` in the configuration file (see [the user guide](user-guide.md)).

## The macOS bundle

macOS activates a `trayscripter://` URL through a bundle's `Info.plist` and
sends the URL to the bundle's own executable, so a bare `cargo build` binary
cannot receive one. `scripts/bundle-macos.sh` wraps a built binary in
`Trayscripter.app`:

```sh
cargo build --release
scripts/bundle-macos.sh target/release/trayscripter dist
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f dist/Trayscripter.app
dist/Trayscripter.app/Contents/MacOS/trayscripter
```

With Nix the same script runs from the package, and the bundle is in the
output:

```sh
nix build .#source
open result/Applications/Trayscripter.app       # or run its Contents/MacOS/trayscripter
```

Run the copy inside the bundle, not `target/release/trayscripter`: macOS
delivers a URL to the running app that owns the scheme, and a tray started from
the bare binary is a different process, so a link starts a second instance.

The bundle registers its scheme while `url_access` is `all` (the default);
`--register-scheme` forces registration. LaunchServices' record of the bundle is
visible with:

```sh
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -dump | grep -c Trayscripter
```

A non-zero count means the bundle is registered. `codesign -dv <path to
Trayscripter.app>` prints `Signature=adhoc` for this project's bundles; macOS
refuses an unsigned bundle for notifications.

## Tests and lints

The three commands above are the gate: `fmt --check`, `clippy --all-targets`
with warnings denied, and `test`. Integration suites live in `tests/`, one file
per area:

| File | Covers |
|---|---|
| `actions.rs` | Which action a row plans, including the `trayscripter://` href run inside the tray. |
| `cli.rs` | The binary's command-line behaviour, end to end. |
| `config.rs` | Defaults, TOML round-trip and validation, environments and their variables, overrides. |
| `discovery.rs` | Which files and directories become plugins, including packaged directories. |
| `dump.rs` | `--dump` output for a fixture (Unix only). |
| `dump_windows.rs` | The failure a plugin hits on Windows when no POSIX shell runs it (Windows only). |
| `ephemeral.rs` | The `setephemeralplugin` store: the script on disk, its mode, its lifetime. |
| `exec.rs` | The placeholder engine: what a template renders to, quoting, where a launcher lands. |
| `icons.rs` | Symbol aliases and SF names, image decoding for menu rows. |
| `lifecycle.rs` | Enable/disable, renaming, and the rest of a plugin's life on disk. |
| `logging.rs` | The log path and the logger. |
| `menu.rs` | Menu construction, asserted on the pure model rather than native widgets. |
| `metadata.rs` | Parsing of the `<xbar.*>` and `<swiftbar.*>` tags, variables and the environment block. |
| `notify.rs` | Notifications against a fake service, including the default action (Linux with `webview`). |
| `package.rs` | The install pipeline without a UI: a zip or a directory in, a discoverable plugin out. |
| `params.rs` | Line-parameter parsing: quotes, escapes, numeric order. |
| `parse.rs` | Output grammar: separators, nesting, submenus. |
| `portal.rs` | The screenshot-portal round trip against a stand-in service (Linux with `webview`). |
| `runner.rs` | Running a plugin: environment, timeout, output capture, refresh reasons. |
| `scheduler.rs` | Intervals, cron schedules and when a plugin refreshes. |
| `scheme.rs` | `--register-scheme` on Linux: the desktop entry and where it is written. |
| `stream.rs` | Streamable plugins: `~~~`, partial frames, the final frame. |
| `terminal.rs` | Presentation → environment → script, in that order. |
| `tray_render.rs` | Rasterising the menu-bar line, including symbols and text. |
| `url.rs` | The `trayscripter://` grammar and the downloads the `src=` forms use, against a loopback listener. |
| `common/mod.rs` | Helpers the suites share: temporary directories and fixtures. |

`tests/notify.rs`, `tests/portal.rs` and `tests/dump.rs` are gated by `cfg`
attributes in the file, so they disappear on a platform where they cannot run
rather than fail. `tests/tray_render.rs` fails instead of passing when the
machine has no usable system font.

The suites spawn `/bin/sh` and assert its stderr, so a container whose locale
set lacks `C.UTF-8` prints a `setlocale` warning into those assertions; run them
with `LC_ALL=en_US.UTF-8 LANG=en_US.UTF-8 cargo +1.99.1 test`. The harness on the
VM and the reasons behind these conditions are in
[the development environment](development-environment.md).

## One command per platform, before a commit

CI runs three operating systems, and a lint or a compile error can exist on one
of them alone (a `cfg` arm the other platforms never build). Each platform is
therefore verified on its own, and a green run there means that platform's CI
job passes:

```sh
bash scripts/verify.sh linux     # Linux
bash scripts/verify.sh macos     # macOS, through the flake
```

```powershell
.\scripts\verify.cmd             # Windows, from PowerShell or cmd
```

Windows refuses a repository `.ps1` by default ("die Ausführung von Skripts
auf diesem System ist deaktiviert"); `verify.cmd` starts PowerShell with
`-ExecutionPolicy Bypass` **for that process only**, so no machine setting
changes. `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\verify.ps1`
does the same thing by hand.

Neither bash nor Node has to be on `PATH`: the script looks for them in `PATH`
first and then in the directories they install to —
`%SystemDrive%\msys64\usr\bin`, `%ProgramFiles%\Git\bin`,
`%ProgramFiles%\Git\usr\bin`, `%SystemDrive%\cygwin64\bin` for bash, and
`%ProgramFiles%\nodejs` for node — and puts them on `PATH` only for the page
test step. That keeps Git's and MSYS2's tools from shadowing Windows' own
`find.exe` and `sort.exe` in the rest of the run.

What they run, in order:

| Platform | Steps |
|---|---|
| Linux | `cargo audit`, `fmt --check`, `clippy --all-targets -D warnings`, page tests, `test`, `--no-default-features` check and test, `cargo build --release` |
| Windows | `cargo audit` when installed, `fmt --check`, `clippy --all-targets -D warnings`, `test`, `cargo build --release`, and the page tests when Node is installed |
| macOS | `cargo audit`, `fmt --check`, `clippy --all-targets -D warnings`, `nix build path:.#source`, and the page tests when Node is installed |

Node is required on Linux and optional elsewhere: the page tests are
platform-independent JavaScript, and CI runs them in its single `page` job on
Ubuntu. A platform without Node says so instead of failing.

`cargo audit` is required on Linux and macOS, because the CI `audit` job gates on
it: a vulnerability in `Cargo.lock` fails the run, an unmaintained or unsound
crate is reported only. Install it once with `cargo install cargo-audit --locked`.
It reads the advisory database over the network.

Windows runs `cargo audit` when the tool is installed and skips the step with a
note when it is not, because `cargo install cargo-audit` builds `aws-lc-sys`,
whose assembly step fails on Windows ARM64 (`lib.exe` errors while archiving the
ARM object files). The prebuilt x86_64 binary works on either architecture:

```powershell
$zip = "$env:TEMP\cargo-audit.zip"
Invoke-WebRequest "https://github.com/rustsec/cargo-audit/releases/download/cargo-audit%2Fv0.23.0/cargo-audit-x86_64-pc-windows-msvc-v0.23.0.zip" -OutFile $zip
Expand-Archive $zip -DestinationPath "$env:TEMP\cargo-audit" -Force
Copy-Item "$env:TEMP\cargo-audit\cargo-audit-x86_64-pc-windows-msvc-v0.23.0\cargo-audit.exe" "$env:USERPROFILE\.cargo\bin\"
```

The audit reads only `Cargo.lock`, so CI's Linux job checks the same thing every
push; the Windows step is a local convenience.

What each leaves behind: `target/release/trayscripter` on Linux,
`target\release\trayscripter.exe` on Windows, and
`result/Applications/Trayscripter.app` plus `result/bin/trayscripter` on macOS.
The macOS run's `nix build` compiles the release binary, runs the test suite in
the derivation and signs the bundle, so it is that platform's build-and-test
step. `path:.` rather than `.#source` makes the build include files that are
not committed yet; a flake build of `.#source` reads the git tree only.

The Linux suite also runs through `scripts/test.sh`, which reports the cgroup's
process budget and defaults to one test thread when it is close.

## Cross-checks

Compile-check the other platforms' `cfg` paths without a full cross build:

```sh
rustup target add x86_64-pc-windows-msvc
cargo +1.99.1 check --target x86_64-pc-windows-msvc

rustup target add aarch64-apple-darwin
cargo +1.99.1 check --target aarch64-apple-darwin
```

The Windows check needs the target's standard library and nothing else, because
`cargo check` does not link. The macOS check is limited: without the target it
stops with `E0463 … target may not be installed`, and even with it a Linux host
has no SDK or `xcrun`, so the `cc` the build would use rejects
`-arch`/`-mmacosx-version-min` for a target that links. A macOS build is checked
on macOS (the release workflow's `macos-15` runner builds both slices, and its
`macos-15-intel` runner runs the native x86 tests).

## Documentation images

`docs/images/` is generated, not drawn by hand: `scripts/doc-images.sh` renders
each menu fixture with `--render-menu` (a self-contained document, symbols
inlined as mask images) and `--render-tray`, then rasterises the document with
headless Chromium at twice the panel size, so the screenshots stay sharp on a
HiDPI screen.

```sh
cargo build --release
scripts/doc-images.sh
```

It reads `testdata/manual/{styled.5s.sh,overview.1m.sh,images.1m.sh}` and writes
`menu-styled.png`, `menu-overview.png`, `menu-images.png` and `tray-icon.png`.
Set `TRAYS=` to use a binary other than `target/release/trayscripter`; Chromium
must be on `PATH`. A fixture whose rows change size needs its window size
adjusted in the script — the panel is content-sized, so a smaller window clips
the widest row.

## Packaging

Three routes, one per distribution shape.

**Release archives.** `.github/workflows/release.yml` runs on a `v*` tag, and on
a dispatch as a draft. Its `build` job has one entry per released target — the
six listed in [release.md](release.md), each on a runner of that platform. Every
entry runs `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test --target <target>` and `cargo build --release --target <target>`,
packages `LICENSE`, `NOTICE` and `THIRD_PARTY.md` beside the binary — as
`Trayscripter.app` on macOS — into `trayscripter-<target>.tar.gz`, and then
smoke-tests the archive it wrote: unpack it, compare `--version` with the tag,
check the bundle's signature and plist on macOS, and assert the archive's file
list. The `release` job collects the six archives, writes `SHA256SUMS` and
publishes them. The full procedure, including how a Nix install picks up the
published binaries, is in [release.md](release.md).

**The Nix flake.** `flake.nix` exposes `packages.<system>.default`,
`packages.<system>.trayscripter`, `packages.<system>.source` and
`packages.<system>.binary` for `aarch64-linux`, `x86_64-linux`,
`aarch64-darwin` and `x86_64-darwin`. `default` is the **current release** —
the version and artifact `nix/release.nix` records, written only by
`scripts/release-hashes.sh` — so it does not depend on the crate version in the
tree. `source` builds the checkout itself, which is what a developer wants:

```sh
nix build .#source
./result/bin/trayscripter --version
```

With no release recorded, `default` builds from source and `binary` refuses with
a sentence naming `release-hashes.sh`.

A flake build reads the repository's **git tree**, so a file that is not
tracked (`git status` shows it as `??`) is absent from the store copy and a
`include_str!` of it fails with `No such file or directory`. Either add it
(`git add assets/settings/page/draft.mjs`) or build the working directory as a
plain path, which skips the git filter:

```sh
nix build path:.#source
```

On Linux the derivation supplies GTK 3, WebKitGTK 4.1, libsoup 3, `libxkbcommon`,
X11, GL and Wayland as `buildInputs`, and `wrapGAppsHook3` plus `pkg-config` as
native inputs. On macOS `postInstall` runs `scripts/bundle-macos.sh` into
`$out/Applications`, and `postFixup` signs the assembled bundle, because Nix's
fixup rewrites the binary after installation and invalidates an earlier
signature.

**The Home Manager module.** `modules/home-manager.nix` is exported as
`homeManagerModules.default` and the `homeModules.default` alias:

```nix
{
  imports = [ inputs.trayscripter.homeManagerModules.default ];
  programs.trayscripter.enable = true;
}
```

The module declares `programs.trayscripter.{enable,package,settings,pluginDirs}`,
writes `settings` (plus `pluginDirs`) as `config.toml` at the platform's path,
and starts the tray. On Linux it installs a systemd user service, the
`trayscripter-url.desktop` handler and the `x-scheme-handler/trayscripter`
association. On macOS it copies `Trayscripter.app` into `~/Applications`,
registers it with `lsregister`, and runs the bundle's own executable from a
launchd agent.
