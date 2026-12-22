# trayscripter

A tray app for Linux, macOS and Windows that turns a small script into one tray
item with a menu. Whatever you keep checking — a server that has to stay up, the
build that ran overnight, the queue that is filling up, the track that is
playing — becomes an icon in the panel, and clicking it opens what the script
prints.

![A styled trayscripter menu: coloured rows, a filled symbol, a badge, markdown, a keyboard shortcut and a truncated title](docs/images/menu-styled.png)

## What it does

- **One tray item per script.** The script's first line is the tray item; on
  macOS it keeps its text, and on Windows and Linux the item is one glyph with
  the text at the top of the menu.
- **Timers live in the file name.** `weather.5m.sh` refreshes every five
  minutes and `<swiftbar.schedule>` adds cron expressions when an interval is
  not enough. A name with no extension is a plugin only when the file is
  executable or starts with `#!`.
- **A menu built from what the script prints.** Separators, submenus,
  checkmarks, disabled rows, pictures and symbols, markdown and ANSI colour —
  drawn either by the platform's own menu or by a rich popup that draws all of
  it.
- **Rows that do things.** `bash`/`shell` commands, `href` links,
  `terminal=true` windows and embedded `webview=true` documents, so the menu is
  where you act, not only where you read.
- **Scripts run where you put them.** An *environment* says how a script is
  started: natively under your own shell, inside a container, or on another
  machine over SSH (and on Windows through MSYS2, Git for Windows, Cygwin or
  WSL2). Each carries its own command, body and `PATH`; a tray item picks one,
  and `bash=` actions run in it too ([recipes](docs/environments.md)).
- **Settings and packages.** A script can declare variables the configuration
  window edits, and a tray item can be a package directory with its `assets/`,
  `lib/` and helper files next to it.
- **A configuration window.** Every setting, every tray item, its output, its
  logs and its source, served by the running app on loopback and embedded in a
  webview.
- **SwiftBar, xbar and BitBar compatibility.** The output grammar, parameters,
  metadata tags, variables and action semantics those hosts define are
  understood, so a plugin written for them runs here as it is — in the last
  survey 759 of 794 upstream plugins needed no change. What a native menu cannot
  draw is in the [feature matrix](docs/feature-matrix.md); the measurements are
  in the [compatibility report](docs/plugin-compatibility.md).

## Install

### macOS

**Requires** macOS 12 or newer, on Apple silicon or Intel. One disk image
serves both architectures.

1. Download `trayscripter-macos-universal.dmg` from the releases page and open
   it.
2. Drag `Trayscripter` to `Applications`.
3. Open `Trayscripter`. It is not signed or notarised: the first time macOS
   refuses it, right-click it in Finder and choose **Open**, or open
   **System Settings → Privacy & Security** and press **Open Anyway**.
4. In the tray menu open `Settings`, set `run_at_startup`, and save.

With Homebrew:

```sh
brew tap matroc/trayscripter
brew install --cask trayscripter
```

Start the copy in `Applications`: macOS sends a `trayscripter://` link to the
running bundle, and a copy started from anywhere else is a different app.

### Windows

**Requires** Windows 10 or newer.

1. Download the ZIP for your machine from the releases page:
   `trayscripter-x86_64-pc-windows-msvc.zip` for Intel and AMD,
   `trayscripter-aarch64-pc-windows-msvc.zip` for ARM.
2. Extract it and run `trayscripter.exe`. If SmartScreen warns that the app is
   unrecognised, choose **More info → Run anyway**.
3. In the tray menu open `Settings`, set `run_at_startup`, and save.

With Scoop:

```powershell
scoop bucket add trayscripter https://github.com/Matroc/trayscripter
scoop install trayscripter
```

### Linux

With Flatpak (bundles GTK and WebKitGTK):

```sh
flatpak remote-add --user --from https://matroc.github.io/trayscripter/trayscripter.flatpakrepo
flatpak install --user trayscripter com.trayscripter.app
```

Or install the tarball. **Requires** GTK 3 and WebKitGTK 4.1 at run time
(`webkit2gtk-4.1` on Arch, `libwebkit2gtk-4.1-0` on Debian and Ubuntu).

1. Download the archive for your machine from the releases page:
   `trayscripter-x86_64-unknown-linux-gnu.tar.gz` for Intel and AMD,
   `trayscripter-aarch64-unknown-linux-gnu.tar.gz` for ARM.
2. Check it against the release's `SHA256SUMS`:
   `sha256sum -c --ignore-missing SHA256SUMS`.
3. Unpack it: `tar xf trayscripter-<target>.tar.gz`.
4. Run `./trayscripter`. The tray item appears in your panel.
5. In the tray menu open `Settings`, set `run_at_startup`, and save.

With Nix, the release installs without compiling anything:

```sh
nix profile install github:matroc/trayscripter
```

A home-manager configuration works the same way:

```nix
{
  inputs.trayscripter.url = "github:matroc/trayscripter";
  # then, in a home-manager configuration:
  imports = [ inputs.trayscripter.homeManagerModules.default ];
  programs.trayscripter.enable = true;
}
```

`nix profile install` above installs the **current release**, whatever revision
you name: `nix/release.nix` records that release's version and artifact, and only
`scripts/release-hashes.sh` writes it. Bumping the crate version during
development changes nothing about what a user installs.

To build the checkout instead — the development head, which needs the Rust
toolchain and the GTK/WebKit development packages — ask for it by name:

```sh
nix build github:matroc/trayscripter#source
```

`packages.<system>.binary` is the recorded release artifact, and it refuses with
a sentence naming `release-hashes.sh` while no release is recorded.

Building from source, the Nix flake, cross-checks and packaging are in
[docs/building.md](docs/building.md).

## Your first tray item

1. Put a script in the plugin folder — `~/.local/share/trayscripter/Plugins`
   on Linux, `~/Library/Application Support/trayscripter/Plugins` on macOS,
   `%LOCALAPPDATA%\trayscripter\Plugins` on Windows. A file becomes a tray item
   when its name is `.sh`, when its first line is a `#!` line,
   or when it has no extension and is executable; everything else in the folder
   is an asset a plugin may draw or read.
2. Give it an interval in its name, for example `hello.1m.sh`, and make it print
   one line for the tray item, `---`, then the menu rows:

   ```sh
   #!/bin/sh
   echo "Hello"
   echo "---"
   echo "Refresh | refresh=true"
   ```

3. Open its tray item. The dropdown shows `Refresh`; the row runs the action,
   and the script runs again a minute later.

Rows, parameters, metadata tags and everything else a plugin can write are in
[the plugin reference](docs/plugin-reference.md).

## Documentation

| Document | What it answers |
|---|---|
| [User guide](docs/user-guide.md) | Every setting, every control, the log file, the command line, and what to check when something looks wrong |
| [Plugin reference](docs/plugin-reference.md) | The output grammar, every parameter and metadata tag, packaged plugins, streaming, schedules, variables, actions and the URL verbs |
| [Feature matrix](docs/feature-matrix.md) | Whether a feature works in the rich menu, in a platform's native menu, or on a tray item |
| [Environments](docs/environments.md) | How to run a plugin in MSYS2, WSL2, a container or over SSH, with copy-pasteable recipes |
| [Building](docs/building.md) | Requirements, build and test commands, the macOS bundle, cross-checks and packaging |
| [Architecture](ARCHITECTURE.md) | How the program is put together, for a developer changing it |
| [Manual acceptance](docs/manual-acceptance.md) | The visual checkpoints, with demo plugins that exercise each surface |
| [Release](docs/release.md) | How a tag becomes the published artifacts and channels, how to verify one, and how to withdraw a bad release |
| [Nightly](docs/nightly.md) | What the rolling nightly build is, how to install it through Nix, and how to refresh it |
| [Compatibility report](docs/plugin-compatibility.md) | The dated survey of the upstream plugin corpus and its numbers |

## Getting help

- The log file names what failed: `~/Library/Logs/trayscripter/trayscripter.log`
  on macOS, `$XDG_STATE_HOME/trayscripter/trayscripter.log` on Linux, and
  `<data>\trayscripter\logs\trayscripter.log` on Windows.
- `trayscripter --dump <plugin>` prints a plugin's parsed output, its metadata
  and every parser diagnostic as JSON, without a tray.
- `trayscripter --log-level debug` logs more of what a run does.
- A `trayscripter://` link that does nothing is usually the browser or the
  desktop opener, not the app; the user guide's troubleshooting section names
  the commands that show which.

## Licence and attribution

MIT. Parser, parameter, metadata and menu-tree semantics are ported from
SwiftBar and xbar; see `NOTICE`. The bundled Phosphor icon fonts are MIT
licensed.
