# Development environment

## Base

| Item | Value |
|---|---|
| Distribution | Manjaro ARM |
| `PRETTY_NAME` | `Manjaro ARM` |
| Architecture | `aarch64` |
| Kernel | `6.16.10-200.fc42.aarch64` (Fedora-built kernel string on Manjaro ARM) |
| Rust | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` |
| Cargo | `cargo 1.99.1 (5f94df478 2026-08-27)` |
| GTK 3 | `3.24.41` |
| jq | `jq-1.7.1` |

## Installed packages and tools

| Package | Version | Install command | Purpose | OS package? |
|---|---|---|---|---|
| `gtk3` | `1:3.24.41-1` | pre-installed | GTK 3 headers/runtime required by `tao`; also provides `pkg-config` metadata for `gtk+-3.0` | yes (`pacman`) |
| `pkgconf` | `2.1.0-2` | pre-installed | `pkg-config` provider for native dependency discovery | yes (`pacman`) |
| `gcc` | `12.1.0-2.1` | pre-installed | C toolchain/linker for build scripts and native dependencies | yes (`pacman`) |
| `jq` | `1.7.1-1` | `pacman -S --noconfirm jq` | JSON assertions in verification commands | yes (`pacman`) |
| `rustup` | `1.26.0-5` | `pacman -S --noconfirm rustup` | Rust toolchain manager; distribution `rust` is 1.76, below the required 1.95 | yes (`pacman`) |
| Rust toolchain `1.99.1` | `1.99.1 (58cf8f9c3 2026-10-13)` | `rustup toolchain install 1.99.1 --profile minimal --component rustfmt,clippy` | Compiler, Cargo, rustfmt and clippy; the crate declares `rust-version = "1.95"` | no (`rustup`) |
| Rust std `x86_64-pc-windows-msvc` | `1.99.1` | `rustup target add x86_64-pc-windows-msvc` | `cargo check`/`cargo clippy` for the Windows `cfg` paths | no (`rustup`) |
| Rust std `aarch64-apple-darwin` | `1.99.1` | `rustup target add aarch64-apple-darwin` — **not installed in this VM** | `cargo check` for the macOS `cfg` paths; without it the check stops with `E0463 … target may not be installed`, and even with it no SDK or `xcrun` exists, so the `cc` the build would use rejects `-arch`/`-mmacosx-version-min` | no (`rustup`) |
| `libglvnd` | `1.7.0-1` | pre-installed | OpenGL/EGL loaders for the configuration window's GL rendering; the VM has no Vulkan driver, so rendering falls back to `llvmpipe` | yes (`pacman`) |
| `xkeyboard-config`, `libxkbcommon`, `wayland` | `1.6.0`, `1.22.0` | pre-installed | Keyboard/display client libraries required by `winit` and `glutin` | yes (`pacman`) |
| `oniguruma` | `6.9.9-1` | installed as a `jq` dependency | Regular-expression library used by `jq` | yes (`pacman`) |
| `sway` | `1:1.9-1` | `pacman -S --noconfirm sway` | Headless Wayland compositor for Linux tray verification | yes (`pacman`) |
| `waybar` | `0.9.24-3` | `pacman -S --noconfirm waybar` | StatusNotifier tray host for Linux verification | yes (`pacman`) |
| `grim` | `1.4.1-1` | `pacman -S --noconfirm grim` | Screenshot capture for headless tray verification | yes (`pacman`) |
| `xorg-server-xvfb` | `21.1.14-1` | `pacman -S --noconfirm xorg-server-xvfb` | X11 display for the global-hotkey verification; `global-hotkey` registers hotkeys through X11 on Linux | yes (`pacman`) |
| `xdotool` | `3.20211022.1-2` | `pacman -S --noconfirm xdotool` | Injects the `shortcut=` chord and window clicks/typing into the Xvfb display | yes (`pacman`) |
| `libxkbcommon-x11` | `1.6.0-1` | `pacman -S --noconfirm libxkbcommon-x11` | X11 keyboard support for `winit`; without it the configuration window panics with `Library libxkbcommon-x11.so could not be loaded` | yes (`pacman`) |
| `scrot` | `1.7-1` | `pacman -S --noconfirm scrot` | Screenshots of the configuration window and the webview popup under Xvfb | yes (`pacman`) |
| `webkit2gtk-4.1` | `2.42.5-1` | `pacman -S --noconfirm webkit2gtk-4.1` | WebKitGTK 4.1 headers and runtime required by `wry`'s `build_gtk`; also pulls `libsoup3`. A Linux build fails without it | yes (`pacman`) |

## Notes

- The default `rustup` toolchain in this VM is still `1.90.0`, which is older
  than the crate's `rust-version` (`1.95`). `rust-toolchain.toml` pins `1.99.1`
  (with `rustfmt` and `clippy`), so plain `cargo`/`rustc` use it; the
  `+1.99.1` form in older notes still works and means the same thing.
- Test runs go through `scripts/test.sh`, which reports the cgroup's pid budget
  before and after and defaults to one test thread. The container's `pids.max`
  is 2048; three runner tests start a background descendant on purpose, so each
  run leaves a handful of zombies, and a `pids.max` that fills up turns into
  `failed to spawn thread: Resource temporarily unavailable` in unrelated
  suites. Use `--threads N` to run wider, and restart the container (or give it
  a reaping init) when the budget is exhausted.
- The Windows `cfg` arm is compiled here without a linker, and clippy runs on
  it too, so a lint that only Windows code triggers is caught before CI:
  `cargo clippy --target aarch64-pc-windows-msvc --all-targets -- -D warnings`
  (the `rust-std` for that target is installed). macOS cannot be checked the
  same way — its C dependencies need the macOS SDK — so the macOS arm is
  linted by CI only.
- `libglvnd` provides `libGL.so.1` and `libEGL.so.1` but no `libGL.pc`, so `pkg-config --exists libGL` fails while linking succeeds.
- There is no Vulkan driver in this VM. The configuration window is a webview page served by the tray app (`wry`/WebKitGTK, the same stack the rich menu uses), so it needs no GPU adapter at all; `tao` still logs renderer noise, and the window opens and renders under `sway` with `WLR_RENDERER=pixman`.
- WebKitGTK 4.1 is required by the default `webview` feature, not only by planned work: `pkg-config --modversion webkit2gtk-4.1` must print `2.42.5` or a Linux build stops in `webkit2gtk-sys`'s build script. `cargo build --no-default-features` builds without it.
- The installed `sway` binary carries `cap_sys_nice`, which the container's bounding set lacks; Linux tray verification runs a capability-free copy from `/tmp`. The packaged executable itself is not modified.
- The environment exports `LC_ALL=C.UTF-8`, but after a container restart only
  `C`, `POSIX` and `en_US.utf8` may exist; every `/bin/sh` then prints
  `warning: setlocale: LC_ALL: cannot change locale (C.UTF-8)` on stderr, which
  a test asserting exact stderr sees. Run the suites with
  `LC_ALL=en_US.UTF-8 LANG=en_US.UTF-8 cargo +1.99.1 test`, or regenerate the
  `C.UTF-8` locale.
- Nix 2.35.4 is installed in this VM. Flake checks are still blocked by repository ownership/evaluation state and are reported as unverified until run from a normal checkout.

## Headless verification harness

The tray surface can be exercised without a monitor. `sway` runs headless, `waybar` provides the StatusNotifier host that owns the tray and its menus, and `grim` proves what the host actually shows. All of it must share one session bus, so run the whole block under `dbus-run-session`.

Harness configuration used below: `/tmp/trayscripter-sway/sway.conf` contains `output HEADLESS-1 resolution 1280x720` and `default_border none`; `/tmp/trayscripter-sway/waybar.json` is `{"layer": "top", "position": "top", "height": 32, "modules-left": ["tray"], "tray": {"icon-size": 18, "spacing": 6}}`.

```sh
mkdir -p /tmp/ver/{plugins,data,config,cache,runtime}
export XDG_RUNTIME_DIR=/tmp/ver/runtime
chmod 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 WAYLAND_DISPLAY=wayland-1
printf 'log_level = "debug"\n' > /tmp/ver/config/trayscripter.toml   # --config must exist
sway -c /tmp/trayscripter-sway/sway.conf > /tmp/ver/sway.log 2>&1 &
sleep 3
waybar -c /tmp/trayscripter-sway/waybar.json > /tmp/ver/waybar.log 2>&1 &
sleep 2
XDG_DATA_HOME=/tmp/ver/data XDG_CONFIG_HOME=/tmp/ver/config XDG_CACHE_HOME=/tmp/ver/cache \
  ./target/debug/trayscripter --config /tmp/ver/config/trayscripter.toml --plugin-dir /tmp/ver/plugins \
  > /tmp/ver/app.log 2>&1 &
sleep 3
grim /tmp/ver/tray.png
```

An explicit `--config` path must exist; a missing one is an error, not the default. `sway` fails to start Xwayland in this VM (`Cannot find Xwayland binary`), which is harmless for a headless run.

Plugin state is asserted through the loopback control protocol, the same one the configuration window uses; nothing needs a display for that:

```sh
ep=/tmp/ver/data/trayscripter/ui-endpoint.json
token=$(jq -r .token "$ep"); addr=$(jq -r .addr "$ep"); host=${addr%:*}; port=${addr##*:}
exec 3<>/dev/tcp/$host/$port
printf '{"token":"%s","request":{"type":"snapshot"}}\n' "$token" >&3
IFS= read -r -u 3 line; printf '%s\n' "$line" | jq .
exec 3<&-
```

Replace `{"type":"snapshot"}` with any other request, for example `{"type":"save_variables","plugin":"<id>","values":{"count":"42"}}` or `{"type":"restart","plugin":"<id>"}`. Plugin `id` is the absolute entry path.

Global hotkeys are grabbed directly on an X11 session, because `global-hotkey` registers through X11 on Linux. A Wayland session cannot grab keys at all — the compositor owns the keyboard — so it asks `org.freedesktop.portal.GlobalShortcuts` instead: the chords become a request the person binds in a dialog, and a compositor without the interface (sway, the other wlroots ones) gets a log line and the `--trigger` route. Drive the X11 path with Xvfb and `xdotool`:

```sh
Xvfb :99 -screen 0 1280x720x24 > /tmp/ver/xvfb.log 2>&1 &
DISPLAY=:99 dbus-run-session -- env XDG_DATA_HOME=/tmp/ver/data2 XDG_CONFIG_HOME=/tmp/ver/config2 \
  XDG_CACHE_HOME=/tmp/ver/cache2 ./target/debug/trayscripter --config /tmp/ver/config2/trayscripter.toml \
  --plugin-dir /tmp/ver/plugins > /tmp/ver/app-x11.log 2>&1 &
sleep 3
DISPLAY=:99 xdotool key ctrl+alt+t
```

A plugin with `shortcut=CTRL+ALT+T` and `bash=/bin/touch param1=/tmp/ver/fired terminal=false` then creates the file; `registered global shortcut ctrl+alt+t` appears in `app-x11.log`. Under Xvfb there is no StatusNotifier host, so tray icons may fail to appear; the action path does not depend on a tray, and a tray-only failure is a property of the harness, recorded in `ARCHITECTURE.md` §17, not a reason to weaken the check.

The configuration window is the served page, so it is driven over HTTP and captured with `scrot`. The page itself cannot be fetched from the endpoint file: its URL carries a single-use ticket that only the tray mints, so print the document with `--render-settings` instead, and drive the same requests the page sends over the control protocol:

```sh
Xvfb :99 -screen 0 1280x720x24 &
DISPLAY=:99 XDG_DATA_HOME=/tmp/ver/data ./target/debug/trayscripter \
  --config /tmp/ver/config/trayscripter.toml --plugin-dir /tmp/ver/plugins &
sleep 3
ep=/tmp/ver/data/trayscripter/ui-endpoint.json
addr=$(jq -r .addr "$ep"); token=$(jq -r .token "$ep")
./target/debug/trayscripter --render-settings | head -c 120        # the page's HTML
curl -s "http://$addr/settings" | head -c 120                      # 401: the page needs a ticket, not the token
curl -s -X POST -H "X-Trayscripter-Token: $token" -H "Content-Type: application/json" \
  -d '{"type":"snapshot"}' "http://$addr/rpc" | head -c 120          # the protocol
# To see the real window, open it through the tray (`--open-settings`) and
# screenshot it with `scrot`.
```

There is no window manager under a bare Xvfb, so the window opens at the origin without decorations and the clicks above are absolute screen coordinates taken from a screenshot. Give the window input focus with `xdotool windowfocus` before typing; without it key events never reach the text fields. Under Wayland, `swaymsg 'seat - cursor set <x> <y>'` reports success but delivers nothing when the seat has no pointer (`WLR_LIBINPUT_NO_DEVICES=1`), so the window is exercised under Xvfb instead.

A headless sway runs no `org.freedesktop.portal.Screenshot` and no
`org.freedesktop.portal.GlobalShortcuts`, so the paths that need them are
exercised against a stand-in D-Bus service: `cargo test --test portal` serves
both interfaces and checks the backdrop grab, the refusal being reported, and
an activation reaching the application. The live portal is checked by hand on a
desktop.

## URL scheme harness

A scheme command is a control request, so the running tray needs nothing but a display for the parts it draws. Build first (`cargo build`), start a tray against a scratch data root, and drive the scheme through the binary rather than through the bus, because that is the path a browser takes:

```sh
mkdir -p /tmp/m5/{plugins,data,config,cache}
printf '#!/bin/sh\necho Hi\n---\necho Body\n' > /tmp/m5/plugins/demo.1m.sh
chmod +x /tmp/m5/plugins/demo.1m.sh
DISPLAY=:99 XDG_DATA_HOME=/tmp/m5/data XDG_CONFIG_HOME=/tmp/m5/config XDG_CACHE_HOME=/tmp/m5/cache \
  ./target/debug/trayscripter --config /tmp/m5/config/trayscripter.toml --plugin-dir /tmp/m5/plugins \
  > /tmp/m5/app.log 2>&1 &
sleep 3
XDG_DATA_HOME=/tmp/m5/data ./target/debug/trayscripter --url 'trayscripter://refreshallplugins'; echo "exit $?"
XDG_DATA_HOME=/tmp/m5/data ./target/debug/trayscripter --url 'trayscripter://setephemeralplugin?name=demo2&content=echo%20Hi%20there&exitafter=3'
ls -l /tmp/m5/data/trayscripter/ephemeral/     # demo2.sh, mode 700, gone after 4 s
XDG_DATA_HOME=/tmp/m5/data ./target/debug/trayscripter --url 'trayscripter://bogus'; echo "exit $?"   # 1, unknown url command
```

The downloads are the deferred half: the command answers as soon as the tray accepts it, and the outcome is one line in the tray log. A loopback server keeps the check off the network:

```sh
python3 -m http.server 8099 --bind 127.0.0.1 --directory /tmp/m5/serve &
XDG_DATA_HOME=/tmp/m5/data ./target/debug/trayscripter --url 'trayscripter://addplugin?src=http://127.0.0.1:8099/hi.1m.sh'
grep 'added plugin' /tmp/m5/app.log
```

Registration is checked with a scratch `XDG_DATA_HOME`, so the machine's own handler list is untouched:

```sh
XDG_DATA_HOME=/tmp/m5/reg ./target/debug/trayscripter --register-scheme
cat /tmp/m5/reg/applications/trayscripter-url.desktop     # Exec=<exe> --url %u
```

A row whose `href` names the scheme needs none of that: it is planned as an in-process action (`cargo test --test actions`) and runs through the same `run_scheme_command` the control request reaches.

## Webview verification harness

The embedded window and the rich menu popup are checked on three sessions, because they behave differently: a Wayland session draws a rich menu in a menu process (its own window on the compositor) and can still open document windows, an X11 session draws the popup itself, and an X11 toolkit *inside* a Wayland session (`GDK_BACKEND=x11` with `WAYLAND_DISPLAY` set, which is what every XWayland client has) is the one that mixes both: the window needs the X11 damage workaround while no grab of the screen is possible. That third combination is set by exporting both variables over an Xvfb display and checking the tray log line `in-process menu page: …`: the backdrop must be `Transparent` and `damage` must be `true` for `auto` and `screenshot`.

Wayland (the block above already provides sway, waybar and a tray app). A document window is a normal `xdg_toplevel`, so `swaymsg` and `grim` see it:

```sh
./target/debug/trayscripter --webview 'data:text/html,<body style="background:%23c00"><h1>hi</h1></body>' &
sleep 3
swaymsg -t get_tree | grep -c 'trayscripter webview'   # expect 1
grim /tmp/ver/webview.png                              # inspect: a red page, not a blank bar
swaymsg '[title="trayscripter webview"] kill'          # the process exits 0
```

X11. The popup is drawn by the app, so no StatusNotifier host is involved; `Xvfb`, `xdotool` and `scrot` drive and prove it. `menu_renderer = "auto"` is the default:

```sh
mkdir -p /tmp/ver/{config3,data3,cache3}
printf 'log_level = "debug"\nmenu_renderer = "auto"\n' > /tmp/ver/config3/trayscripter.toml
Xvfb :99 -screen 0 1280x720x24 > /tmp/ver/xvfb.log 2>&1 &
DISPLAY=:99 XDG_DATA_HOME=/tmp/ver/data3 XDG_CONFIG_HOME=/tmp/ver/config3 \
  XDG_CACHE_HOME=/tmp/ver/cache3 ./target/debug/trayscripter --config /tmp/ver/config3/trayscripter.toml \
  --plugin-dir /tmp/ver/plugins > /tmp/ver/app-popup.log 2>&1 &
sleep 3
# `popup_menu` opens the popup on request; use the control protocol snippet above with
# {"type":"popup_menu","plugin":"<id>"} and expect {"type":"ok"}.
DISPLAY=:99 scrot -o /tmp/ver/popup.png
DISPLAY=:99 xdotool key Escape                       # the popup closes
```

Escape, a click on a row and focus loss all close the popup; the HTML renderer trades native arrow-key navigation for rich text. The header line is not a row, and `#menu` pads 4 px, so with `Anchor::Click((0, 0))` the first body row spans y 4–32 and the second y 32–60; a click at `(60, 46)` hits the second row.

A rich menu is one monitor-sized surface on every platform: a transparent
`wry` window on macOS and Windows, a GTK window of the tray's own process on an
X11 session, and a window of its own (layer shell, fullscreen or X11) on Wayland.
The X11 harness above therefore screenshots the *rendered* surface
(`/tmp/ver/popup.png`), while the document it is built from needs no display at
all and can be inspected anywhere:

```sh
./target/debug/trayscripter --render-menu /tmp/ver/plugins/c.1m.sh | grep -o 'data-panel="[^"]*"'
```

The document carries one `.panel` per submenu, each nested inside its row and
`hidden` until the page opens it, and the page script positions panels from the
row's own rect, so the app never computes menu geometry. Verify the generated
document, the nesting and the dismissal script that way; verify the rendered
surface on the X11 harness (or on macOS and Windows, where the window is
transparent natively).

```sh
mkdir -p /tmp/ver/plugins
printf '#!/bin/sh\nprintf "# H\n---\nOne\nGroup\n-- Child A | bash=/bin/touch param1=/tmp/ver/child terminal=false\n-- Deep\n---- Deepest\n"\n' > /tmp/ver/plugins/c.1m.sh
chmod +x /tmp/ver/plugins/c.1m.sh
```

### Windows: builds without a working crates.io connection

cargo and rustup share one transport (libcurl with Schannel on Windows), so a
network that resets TLS handshakes fails both. The failure mode is `os error
10054` / `SSL connect error (Recv failure: Connection was reset)` on some
attempts and success on others. Before changing anything, find the layer:

`curl` in PowerShell is an alias for `Invoke-WebRequest` and accepts none of
curl's options; every command below names `curl.exe` explicitly.

```powershell
# path MTU: a fragment error means the 1500-byte default is too large here
ping.exe -f -l 1472 crates.io
netsh interface ipv4 show subinterfaces

# transport: repeat and count failures; %{http_code} tells a handshake reset
# (000) from a response
1..10 | % { curl.exe -4 -s -o NUL -w "%{http_code}`n" https://index.crates.io/config.json }
curl.exe -V

# TLS generation and HTTP version, one at a time
curl.exe -s -o NUL -w "%{http_code}`n" --tls-max 1.2 https://index.crates.io/config.json
curl.exe -s -o NUL -w "%{http_code}`n" --tlsv1.3    https://index.crates.io/config.json
curl.exe -s -o NUL -w "%{http_code}`n" --http1.1    https://index.crates.io/config.json

# adapter offloads (Killer and some Realtek drivers reset long-lived TLS)
Get-NetAdapterAdvancedProperty | ? DisplayName -match 'Offload|RSC|LSO'
```

A client that works where `curl.exe` fails narrows the layer. `Invoke-WebRequest`
speaks Schannel at TLS 1.2; when it succeeds while `curl.exe` fails, the
`--tls-max 1.2` / `--tlsv1.3` pair says whether the handshake generation is the
difference — if only TLS 1.3 fails, turn it off for Schannel (administrator, then
reboot) and curl, rustup and cargo use 1.2 again:

```powershell
$key = "HKLM:\SYSTEM\CurrentControlSet\Control\SecurityProviders\SCHANNEL\Protocols\TLS 1.3\Client"
New-Item -Path $key -Force | Out-Null
New-ItemProperty -Path $key -Name Enabled -Value 0 -PropertyType DWord -Force | Out-Null
New-ItemProperty -Path $key -Name DisabledByDefault -Value 1 -PropertyType DWord -Force | Out-Null
```

- Handshakes fail while a small request over IPv4 succeeds → path MTU or a
  middlebox (TLS inspection, traffic shaper): lower the adapter MTU
  (`netsh interface ipv4 set subinterface "Wi-Fi" mtu=1400 store=persistent`),
  disable the vendor's network service, or try a different network.
- **Fresh handshakes fail but one process's repeats succeed.** A loop that runs
  `curl.exe` once per iteration pays a handshake every time; a client that keeps
  its connection does not. Confirm before drawing conclusions:
  ```powershell
  # one process, one handshake, ten requests
  curl.exe -s -o NUL -w "%{http_code}`n" https://index.crates.io/config.json `
      https://index.crates.io/config.json https://index.crates.io/config.json
  # a different Fastly site, ten fresh handshakes
  1..10 | % { curl.exe -s -o NUL -w "%{http_code}`n" https://www.fastly.com }
  ```
  Ten `200`s in the first and failures in the second point at the network path
  for that CDN; failures in both point at this machine.
- **One host fails from curl while another is perfect, and the reset lands
  before any server byte.** Then the edge serving that name resets particular
  ClientHellos, and the test is per edge address, not per client:
  ```powershell
  # which address of the four behaves
  "151.101.2.137","151.101.66.137","151.101.130.137","151.101.194.137" | % {
    $ip = $_
    1..10 | % { curl.exe --resolve "index.crates.io:443:$ip" -s -o NUL -w "$ip %{http_code}`n" https://index.crates.io/config.json }
  }
  # and whether ALPN is the trigger
  1..10 | % { curl.exe --no-alpn -s -o NUL -w "%{http_code}`n" https://index.crates.io/config.json }
  ```
  An address that answers ten times out of ten is the workaround: pin it in
  `C:\Windows\System32\drivers\etc\hosts`. cargo and rustup resolve the same
  names, so a pinned edge fixes both without touching either tool.
- **The browser opens the same URL every time while curl and rustup fail.** The
  URL is not what differs — the transport is. `Invoke-WebRequest` working tells
  you it is not "every non-browser client": it speaks Schannel at TLS 1.2 with
  HTTP/1.1, so the pair of `--tls-max 1.2` / `--tlsv1.3` runs above isolates
  whether a TLS generation is reset on the path. A reset during the handshake,
  with no HTTP response, is a middlebox, not a challenge from the server.
- Handshakes succeed and only cargo fails → turn off HTTP/2 and raise the
  retries in `%USERPROFILE%\.cargo\config.toml`:
  ```toml
  [http]
  multiplexing = false
  check-revoke = false
  timeout = 600
  low-speed-limit = 1

  [net]
  retry = 10
  ```
- **Every client fails on fresh handshakes to one CDN while another CDN is
  perfect** → the path to that CDN is broken, and no cargo or rustup setting
  reaches it: a loop of separate processes (one handshake each) fails from
  `curl.exe`, from `Invoke-WebRequest` and from the browser's first connection,
  while another host answers ten times out of ten. Stop measuring and build
  elsewhere: a CI job for the Windows target, or the vendor directory below.
- Nothing helps → build from a vendor directory: run `cargo vendor` where the
  network works, copy `vendor/` beside the checkout, and point cargo at it:
  ```toml
  [source.crates-io]
  replace-with = "vendored-sources"

  [source.vendored-sources]
  directory = "vendor"
  ```
  No download happens at build time. Building inside WSL2 is the other reliable
  route, since it uses the Linux network stack on the same machine.

### Windows: the shell that runs plugin scripts

Plugins are `#!/bin/sh` scripts. Windows has no such shell, so the environment
template names one: `command` is a `;`-separated list of argv templates, tried
in order, and the default tries Git for Windows' bash, then MSYS2's, then any
`bash` on `PATH`. Neither installer puts its `usr/bin` on `PATH`, and that is
deliberate — adding `C:\msys64\usr\bin` or `C:\Program Files\Git\usr\bin`
globally shadows Windows' own `find.exe`, `sort.exe` and friends and breaks
native builds. The environment's `path` names it for the scripts only.

`Settings → Environments` has the presets for this, which is the shortest
route:

| Preset | Fills |
|---|---|
| `MSYS2 — bash and Unix tools from C:/msys64` | `C:/msys64/usr/bin/bash.exe {launcher}` and `C:/msys64/usr/bin` |
| `Git for Windows — bash and Unix tools from Git` | the same pair for `C:\Program Files\Git` |
| `Cygwin — bash and Unix tools from C:/cygwin64` | the same pair for Cygwin |
| `WSL2 — scripts run in the default distro` | `wsl -- sh {launcher_posix}`, no `path` |

By hand, the same thing:

```toml
# The shell whose tools the plugins expect; the directory is not a PATH entry
# of the tray itself.
[[environments]]
name = "Default"
command = "C:/msys64/usr/bin/bash.exe {launcher}"
path = "C:/msys64/usr/bin"        # or C:/Program Files/Git/usr/bin
```

The environment's `path` is `;`-separated on Windows and is prepended to each
script process's `PATH`, so the Unix tools a script assumes are found without
those directories shadowing `find.exe`/`sort.exe` for everything else. The
interpreter a shebang names (`sh`, `python3`, `bash`) is resolved through those
directories first, then `PATH`.

`bash.exe` from MSYS2 is `C:\msys64\usr\bin\bash.exe` (winget's package installs
there too); `msys2_shell.cmd` in `C:\msys64` opens a terminal but is not a shell
for the tray. Check with `Test-Path C:\msys64\usr\bin\bash.exe`.

The environment body is a POSIX shell script, so it names the script in the form
its shell reads: MSYS2 and Cygwin bash take `C:/a/b.sh` and `C:\a\b.sh` alike,
and `{script_posix}` is there for a distro, which needs `/mnt/c/a/b.sh`. A
`.gitattributes` keeps `*.sh` at LF, because a CRLF shebang resolves to no
interpreter at all.

### Windows: no C toolchain beyond MSVC

`cargo build` on Windows needs Visual Studio's build tools and nothing else: the
`ureq` download client uses the system's Schannel through the `native-tls`
feature there, so `ring` — which needs clang to assemble its ARM64 code — is not
in a Windows build. If a Windows build asks for `clang` anyway, the checkout
predates that split; update `Cargo.toml` and `Cargo.lock` together.

### Windows ARM64: `LNK1140`, and why `/PDB:NONE` is not the workaround

A debug build that overflows the ARM64 linker's program database stops with
`LNK1140: limit exceeded for program database`. `/PDB:NONE` does not help on
this `link.exe`: it is read as a *file named `NONE`*, so the link fails with
`LNK1201: error writing to program database '…\NONE'` while creating it in the
current directory — the checkout, which on a network drive cannot be written at
all. The lever is the debug information, per target:

```toml
# .cargo/config.toml
[target.aarch64-pc-windows-msvc]
rustflags = ["-C", "debuginfo=1"]   # file and line, no full type information
```

`debuginfo=1` keeps file/line backtraces and drops the type records the limit
is about; `debuginfo=0` is the last resort.

### Windows: `os error 50` while building on a mapped drive

`failed to remove temporary directory: The request is not supported. (os error
50)` from rustc means the build directory is not on a native filesystem — a
virtual-machine shared folder, a mapped `Z:` from the host, SMB or a synced
folder. rustc archives each crate through a temporary directory it then
removes, and those filesystems do not implement the operation; linking there
fails as well.

Keep the sources wherever they are edited and move the output to the local disk:

```powershell
$env:CARGO_TARGET_DIR = "C:\trayscripter-target"
cargo build --release
```

Leave `TEMP`/`TMP` alone: the default is already on the system disk. Pointing
them at a directory that does not exist makes `link.exe` fail with
`LNK1104: cannot open file '…\tmp\lnk{…}.tmp'` — it writes its scratch file
there. If you do move them, create the directory first
(`New-Item -ItemType Directory -Force C:\trayscripter-target\tmp`).

`cargo vendor` writes into the tree, so a vendor directory for a Windows build
belongs on `C:` too; copying the checkout to `C:\src\trayscripter` and building
there is the simplest arrangement.

### macOS: the app must be known to LaunchServices

Notifications and the URL scheme are keyed to the app's bundle, and macOS only
knows a bundle that LaunchServices has registered. A binary executed from
`Contents/MacOS` directly, or a copy under a Nix store path that nothing has
registered, is invisible to both: the permission request goes unanswered (no
prompt, no entry in System Settings → Notifications) and a `trayscripter://`
link finds no running tray. The tray registers its own bundle at startup, and
`--register-scheme` registers it on demand; the state is visible with:

```sh
open result/Applications/Trayscripter.app   # a path; `open -a` wants an app name
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -dump | grep -c Trayscripter
```

A non-zero count means the bundle is registered. The bundle must also carry a
signature — `codesign -dv <path to Trayscripter.app>` prints `Signature=adhoc`
for this project's bundles, and `UNUserNotificationCenter` refuses an unsigned
one with `UNErrorDomain Code=1`. The tray's log then says `trayscripter:
notifications allowed` or records the authorization status, which is what
distinguishes a denied permission from a bundle the system does not accept.
