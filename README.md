# trayscripter

A native system-tray application that runs SwiftBar, xbar and BitBar plugins unchanged on Linux, macOS and Windows. One tray icon per plugin, a native dropdown menu, timers from the plugin filename, metadata and variables, and the usual action pipeline.

Native menus, native per-plugin tray icons, an app-level sentinel tray, a configuration window (a web page served over loopback and embedded in a webview), terminal launching, cron schedules, streamable plugins, an editable variables form, global hotkeys, rich formatting, rich dropdowns and embedded `webview=true` windows are implemented. As in SwiftBar, the first line of a plugin's output is its tray item: on macOS it is drawn as an icon plus its text, and on Windows and Linux as one glyph with the text at the top of the dropdown and in the tooltip (see [compact items](#configuration)). On Linux the tray icon and its menu are a `StatusNotifierItem` owned directly, published through `ksni`, with the menu exported as a DBusMenu (so `key=` accelerators are not drawn there); a menu that uses rich formatting is drawn on a rich surface instead, on every platform. What `ARCHITECTURE.md` still lists is either planned but unscheduled, deferred, or not supported, and its feature table says which.

## Install

### Nix flake

```nix
{
  inputs.trayscripter.url = "github:trayscripter/trayscripter";
}
```

With Home Manager:

```nix
{
  imports = [ inputs.trayscripter.homeManagerModules.default ];

  programs.trayscripter = {
    enable = true;
    pluginDirs = [ "${config.home.homeDirectory}/.local/share/trayscripter/Plugins" ];
    settings = {
      timeout_secs = 120;
      tray_scale = 1.0;
      menu_scale = 1.0;
      settings_scale = 1.0;
    };
  };
}
```

The module writes `~/.config/trayscripter/config.toml` and installs a systemd user service on Linux or a launchd agent on macOS.

### Release binaries

Tagged builds are produced by `.github/workflows/release.yml` for Linux x86_64, macOS aarch64 and Windows x86_64. Archives include `LICENSE`, `NOTICE` and `THIRD_PARTY.md`. macOS artifacts are `Trayscripter.app` bundles with `LSUIElement` set, so no Dock icon appears. The macOS Home Manager module writes `~/Library/Application Support/trayscripter/config.toml`; the Linux module writes the XDG config path.

### macOS: the app bundle

macOS needs an app bundle for two things a bare executable cannot do: it is what LaunchServices activates when a `trayscripter://` URL is opened, and it is where the URL type is declared. The binary inside it is an ordinary `cargo build` result.

With Nix:

```sh
nix build .#default
open result/Applications/Trayscripter.app       # or run its Contents/MacOS/trayscripter
```

Without Nix:

```sh
cargo build --release
scripts/bundle-macos.sh target/release/trayscripter dist
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f dist/Trayscripter.app
dist/Trayscripter.app/Contents/MacOS/trayscripter
```

The script writes `Trayscripter.app` with the URL type and `LSUIElement`; the release workflow and the Nix package use the same script, so the bundle is identical wherever it comes from. Start the tray from the bundle (as the last command does), not from `target/release/trayscripter`: macOS sends the URL to the running app, and a tray started from the bare binary is a different process, so a click would start a second instance. Starting it from the bundle registers the URL type while `url_access` is `all` (the default); `--register-scheme` forces that registration, and the home-manager module does it for you.

## Plugin folder

| OS | Default folder |
|---|---|
| Linux | `$XDG_DATA_HOME/trayscripter/Plugins` (`~/.local/share/trayscripter/Plugins`) |
| macOS | `~/Library/Application Support/trayscripter/Plugins` |
| Windows | `%LOCALAPPDATA%\trayscripter\Plugins` |

The default folder is created on first start. Point the app elsewhere with `plugin_dirs` in the config file, `--plugin-dir` on the command line, or the configuration window; missing configured directories are created at startup. A command-line directory applies to that run only and is never written back to the config file. The macOS SwiftBar folder can be selected the same way.

The first configured directory is the managed directory: plugins added from the window are copied into it under the name you picked, so the refresh interval in the file name survives (this also holds when the plugin is a symlink into a dotfiles repository). A plugin is disabled by renaming it to `<name>.disabled`, which removes it from the tray and lists it under `Disabled` in the window; enabling restores the name. Removing a plugin deletes the file or bundle after confirmation.

## Plugin capabilities

### Schedules

`<swiftbar.schedule>` holds one or more five-field cron expressions (minute, hour, day-of-month, month, day-of-week) separated by `|`:

```bash
# <swiftbar.schedule>*/15 9-17 * * MON-FRI | 0 0 1 * *</swiftbar.schedule>
```

`*`, `?` in the day fields, numbers, three-letter month and weekday names, comma lists, ranges and `/step` are accepted. Occurrences are computed in the local timezone, `0` and `7` are both Sunday, and the two day fields follow Vixie cron: a field that starts with `*` (including `*/2`) narrows the other, and two non-star fields select either. Invalid expressions are logged and ignored; the valid ones still run. A schedule takes precedence over the interval in the file name, which is only used when no expression yields a next occurrence.

### Streamable plugins

```bash
# <swiftbar.type>streamable</swiftbar.type>
```

starts one long-lived child. Every block of output that ends with a line whose trimmed text is `~~~` replaces the tray icon and menu, so the plugin can update itself without being restarted. No timeout applies, a frame — or a single unterminated line — larger than 1 MiB is truncated with a warning, and stderr is reported when the stream ends. A stream is never restarted automatically: `Refresh`/`Restart` kills and starts it again. A menu item with `stdin=<text>` writes the text plus a newline to the running child; on a one-shot plugin the action logs that the plugin is not streaming. `useTrailingStreamSeparator` is not distinguished — frames always end at `~~~`, and output left at exit is shown as the final frame.

### Variables

Declared variables (`<swiftbar.var>`) still appear in the plugin's `Variables` submenu, which shows their effective values; its `Edit variables…` row opens the configuration window on that plugin's `Variables` tab (creating `<plugin>.vars.json` first if it does not exist). The configuration window additionally has a `Variables` tab with one control per declared variable — text, number, checkbox or a list of the declared options — that validates the values and writes the file through the tray process; invalid values are reported instead of written, and undeclared keys in the file are preserved.

### Global hotkeys

`shortcut=` takes the same chord syntax as `key=` (`cmd`/`ctrl`/`alt`/`shift` plus a key, for example `shortcut=CTRL+ALT+T`) and is registered with the OS, performing exactly the same action as clicking the item. It is not shown as a menu accelerator. A chord that cannot be parsed or registered — for example one already taken by another application — is logged once and skipped. When two menus declare the same chord, the later plugin's item wins, and a chord on a hidden or disabled item is not registered at all.

On an X11 session the chord is grabbed directly. A Wayland session cannot grab keys at all — the compositor owns the keyboard and delivers keys only to the focused window, and XWayland is no help: an X11 grab there fires only while an X11 window has focus. So a Wayland session asks the desktop's **global shortcuts portal** instead (`org.freedesktop.portal.GlobalShortcuts`): the chords become a request, the compositor asks once which keys to give the application, and the binding is the person's — they can rebind or revoke it in their own settings, and the shortcut keeps working. GNOME 48+, KDE Plasma and Hyprland provide this; a compositor that does not (sway and the other wlroots ones) has no way to hand out keys, and the log says so.

Where no portal is available, a key binding belongs in the compositor's own configuration and can run the tray directly:

```bash
# sway: ~/.config/sway/config
bindsym $mod+Shift+t exec trayscripter --trigger 'hotkeys:Ping'
# Hyprland: ~/.config/hypr/hyprland.conf
bind = SUPER SHIFT, T, exec, trayscripter --trigger 'hotkeys:Ping'
```

`--trigger` takes `<plugin>:<row title>` (the title only has to be a substring, case-insensitively) or a raw action id, and runs that menu item's action in the running tray. The same works for any compositor, and for a key the portal's binding dialog would not accept.

### Rich formatting and embedded webviews

A menu row can style its text. `color=#ff0000` and `sfcolor=` colour the label and its symbol, `font=` and `size=` change the typeface, `md=true` renders `**bold**`, `*italic*` and backticked code, `ansi=true` renders ANSI colour escapes, `badge=` adds a pill and `tooltip=` is shown on hover; `sfcolor1`, `sfcolor2`, … colour the inline symbols in order. These parameters are rendered by the rich surface and ignored by the platform menus, which still show the plain text.

A line with `webview=true` opens its `href` in an embedded window instead of the browser. `webvieww` and `webviewh` set the window size (500×400 by default), `zoom` scales the page (`50%`, `1.25`) and a plugin with `<swiftbar.persistentWebView>true</swiftbar.persistentWebView>` keeps one window per plugin, raising it instead of reloading. `bash`, `stdin` and `refresh` on the same line still run, so a row can act and open a window. Pressing Escape, clicking a row and clicking outside the menu all close it; the menu also closes when it loses focus to another application.

### Driving the tray from a URL

A `trayscripter://` URL tells the running tray to do something. The verb sits where a host name usually is and the parameters are a query string:

```
trayscripter://refreshallplugins
trayscripter://refreshplugin?name=style&FOO=bar
trayscripter://enableplugin?name=style
trayscripter://disableplugin?name=style
trayscripter://toggleplugin?name=style
trayscripter://addplugin?src=https://example.com/hello.5m.sh
trayscripter://addplugin?name=inline.5m.sh&content=%23!%2Fbin%2Fsh%0Aecho%20hi
trayscripter://setephemeralplugin?name=life&content=echo%20alive&exitafter=15
trayscripter://notify?title=Hello&body=From%20a%20URL
```

`refreshplugin` also takes `?index=2`, which selects the *third* enabled plugin in discovery order (indexes start at zero), and exports every other parameter as an environment variable for that run. Names are compared case-insensitively and resolve to the first enabled plugin. `addplugin` installs a persistent plugin from an `http(s)` URL — the file name comes from the URL — or from inline `content` with a `name`. `setephemeralplugin` writes a script into a private directory that only this run discovers: it disappears with `exitafter` seconds, on quit, and on the next start. An empty `content` removes it. `notify` shows a desktop notification; `href` opens when the notification's default action is clicked on Linux and macOS, and `silent=true` asks for no sound.

A menu row can carry one of these in `href`; it runs inside the tray, so it needs no registration and no second process:

```
Ephemeral item | href=trayscripter://setephemeralplugin?name=row&content=echo%20Hi&exitafter=20
```

A menu row names code that is already installed, so it runs at once. Any other caller is not trusted: **an external URL never installs or changes anything silently.** `addplugin` and `setephemeralplugin` open a prompt — the configuration window, or a browser tab when no window can open — that shows the plugin's whole source, where it came from, and an editable file name (with a warning when that name is already taken). Code that came inside the link says so, and an `http` source outside loopback carries a warning that anyone between the reader and the server can replace it. Nothing is written until the prompt is answered; an unanswered prompt expires after ten minutes; and a session that can show neither the window nor a tab refuses the request outright. `refreshplugin` with environment variables asks once per plugin: `Always allow` records that plugin under `URL variables` in Settings, and later variables for it run without asking (revoking the entry there asks again).

For every other caller (a browser, a shortcut, a compositor binding), `trayscripter --url '<url>'` hands the URL to the running tray and exits; its exit status says whether the command was accepted, and the outcome is one line in the log.

Which callers may run a command is `url_access`:

| Level | Menu row's `href` | `trayscripter --url` | A link from another application |
|---|---|---|---|
| `all` (default) | yes | yes | yes |
| `cli` | yes | yes | no |
| `internal` | yes | no | no |
| `off` | no | no | no |

The OS handler is registered while the level is `all` and unregistered at every other level, so on Linux and Windows a link from another application is not delivered at all; macOS delivers one as an Apple Event instead, and there the level is what refuses it. A refused URL answers with one sentence naming the setting: `trayscripter --url` prints it and exits non-zero, and the channels with no terminal to print it — a menu row, an Apple Event — write it to the log. `off` refuses a menu row's `href` too, because a plugin must not bypass the setting.

Registration happens automatically at startup and on every configuration save. On Linux it writes `~/.local/share/applications/trayscripter-url.desktop`, associates the scheme with that entry in both `~/.config/mimeapps.list` and `~/.local/share/applications/mimeapps.list` — the specification reads the configuration file first, and an older launcher reads only the applications one — and adds the entry to `~/.local/share/applications/mimeinfo.cache`. All three matter: GIO — what Firefox and Chromium resolve a scheme through — finds a handler in the cache or in the association, so it works on a machine that has no `desktop-file-utils` (no `update-desktop-database`, no `gio` command, as a NixOS profile often does) as well as on one that does. The entry's `Exec` names the program **unquoted** unless the path contains a space: `xdg-open` — which Chromium, Brave and Firefox hand a custom scheme to — takes the first whitespace-separated word of `Exec` as the program and does not strip quotes, so a quoted path is a program it cannot find and the link falls back to a browser. `xdg-mime query default x-scheme-handler/trayscripter` names the handler. Unregistration drops the association and the cache entry and removes the entry. A file a package manager owns is never written through: the Nix home-manager module states the association with `xdg.mimeApps.defaultApplications`, and the app says so in its log when it finds such a symlink, naming the line to add by hand. On Windows the keys are `HKCU\Software\Classes\trayscripter`, naming the executable by its plain path rather than by a `\\?\` verbatim one, which a registry command line does not accept, and a URL arrives there with the shell's own normalisation (`trayscripter://verb/` — the trailing slash is accepted). `trayscripter --register-scheme` still forces registration explicitly, whatever the level. macOS registers the scheme through an app bundle — see [macOS: the app bundle](#macos-the-app-bundle); the Nix package installs `Trayscripter.app` and the home-manager module registers it.

One Linux caveat is the browser's, not this app's: Firefox resolves a scheme through the GIO library, while Chromium and Brave always hand it to `xdg-open`. `xdg-open` only consults desktop entries when `DISPLAY` or `WAYLAND_DISPLAY` is set, and on a distribution whose `xdg-utils` predates 1.2 its generic branch cannot resolve `x-scheme-handler/*` at all — the GNOME and KDE branches need `gio` or `kde-open`. A link that does nothing there is a missing `gio` or an old `xdg-utils`, and `xdg-open '<url>'` names it. And a `trayscripter://` URL has to be clicked as a link — `testdata/manual/url-links.html` — because a typed one is not a protocol invocation in every Chromium build: Windows asks and launches it, Linux searches for the text and sends nothing. A link click raises the browser's "open with xdg-open?" question on both.
The full behaviour of every feature, milestone by milestone, is in [`docs/manual-acceptance.md`](docs/manual-acceptance.md).

## Configuration

Config path: `--config`, else `$XDG_CONFIG_HOME/trayscripter/config.toml`, `~/Library/Application Support/trayscripter/config.toml` on macOS, or `%APPDATA%\trayscripter\config.toml` on Windows.

```toml
plugin_dirs = ["~/plugins"]
timeout_secs = 120
auto_chmod = true
log_level = "info"
tray_scale = 1.0
tray_compact = false
always_show_app_tray = false
run_at_startup = false
url_access = "all"
presentation_command = "x-terminal-emulator -e {launcher}"
presentation_script = "#!/bin/sh\nexec {run:raw}\n"
menu_renderer = "auto"
menu_backdrop = "auto"
menu_surface = "auto"
menu_shadow = "auto"
webview_devtools = false
overrides = [
  { path = "**/disabled.*", enabled = false },
]

# Every environment, the default first. `Default` cannot be deleted or renamed.
[[environments]]
name = "Default"
command = "{launcher}"
script = "#!/bin/sh\nexec {shebang} {script} {args}\n"
path = ""
action_uses_environment = true
action_command = ""
action_script = ""

# A second place a script can run: a container that sees the plugin directory
# at /w.
[[environments]]
name = "docker"
command = "docker run --rm -v {launcher_dir}:/l:ro -v {cwd}:/w -w /w alpine sh /l/{launcher_name}"
script = "#!/bin/sh\nexec sh ./{script_name} {args}\n"
path = ""

# Which plugin runs where, by the name part of its file name. A plugin with no
# entry runs in `Default`.
[plugin_environments]
overview = "docker"
```

`always_show_app_tray` keeps an app-level tray icon visible even when plugin icons are present; otherwise it appears only when no plugin tray is visible (zero plugins, all hidden, or all disabled). That app tray exposes Refresh all, `Settings`, a `Plugins` submenu and Quit.

`run_at_startup` makes the desktop session start the tray: an XDG autostart entry on Linux, a LaunchAgent on macOS, a `Run` value on Windows. An edit to the file applies at the next start, and saving the page applies it at once; leave it off when a service manager (the Nix home-manager module, a systemd unit) already starts the tray.

`url_access` is `all` (the default), `cli`, `internal` or `off`: which `trayscripter://` sources may run a command, as the table in [Driving the tray from a URL](#driving-the-tray-from-a-url) lists them. The OS URL handler is registered while the level is `all` and unregistered at every other level. A hand-edited value this build does not know is repaired to `off`, so a typo never widens access.

`tray_scale` is the resolution the tray icon bitmap is drawn at. Every platform's tray (macOS's menu bar, a Linux panel's StatusNotifier host, Windows's toolbar) fits that bitmap into a slot of its own size, so the setting sharpens the icon rather than enlarging it; a symbol-only line fills its slot like its neighbours. `menu_scale` is what changes the visible size of a rich menu.

A tray item is one small bitmap on Windows and Linux, with no room for a label: text rendered into it is illegible at 16–24 px. Those platforms therefore always draw an item as a single glyph — the line's leading `:symbol:`, else its `image=`/`templateimage=`, else the first character of its text, drawn large and trimmed to its ink — and the text itself moves to the two places that can show it: the **first row of the dropdown** (when the item does not already show all of the text, so a one-character line gets no row) and the **tooltip**, which carries the line unless the script sets `tooltip=` itself. macOS has a natively rendered title beside the icon, so it keeps the text unless `tray_compact = true` asks for the same single-glyph handling.

`menu_renderer` is `auto` (the default), `rich` or `native`. With `auto`, a menu that carries formatting the platform menus cannot draw (`color`, `sfcolor*`, `font`, `size`, `md`, `ansi`, `badge`, `tooltip`, a styled span) is drawn on a rich surface instead, and submenus open beside the row they belong to. `rich` draws every menu that way, and `native` always uses the platform menu, which drops that formatting. The plugin's `Info` tab states which renderer draws it and what decided that.

If a renderer cannot draw a menu it says so and the other one is tried, once: a rich menu that fails falls back to the native menu for that plugin, and a native menu that cannot be built falls back to the rich one. Both failing ends the attempts with a log line rather than alternating.

The menu is laid out around the desktop's own font size (GTK's `gtk-font-name`, which KDE and GNOME both set), so it is the same size for every user at any resolution and scale; `menu_scale` only adjusts it further. On Linux the surface it is drawn on comes from the session: the compositor's layer shell on a Wayland session (the menu process draws a transparent surface over the desktop), a fullscreen window where the compositor has no layer shell, and an ordinary positioned window on X11. `menu_surface` picks one of those: `auto` (the layer shell, then fullscreen, then X11), `layer-shell`, `fullscreen` or `x11`. It is a Linux setting and is not offered elsewhere — macOS and Windows draw the menu in a window of their own, where the choice means nothing — and a value left in the config file is ignored with a log line.

`menu_shadow` gives a rich menu's panels a shadow: `auto` (the default) has one everywhere except macOS, whose transparent windows draw a hairline at the edge of a faint shadow, `on` always has one, `off` never. `menu_backdrop` decides what the rich surface puts behind the menu, and is offered on every platform. `auto` (the default) uses a transparent window on macOS, Windows and Wayland, where the desktop shows through live, and a screenshot on an X11 session, where a compositor is not guaranteed — that grab does not move while the menu is open. `screenshot` asks for a grab everywhere and `transparent` for the transparent window everywhere. Where the screen cannot be read directly — a Wayland session forbids it, and macOS needs Screen Recording to be granted — the grab goes through the desktop's own screenshot portal: the menu is quietly transparent until the first picture lands, the compositor asks once for permission and remembers it, and a refusal is logged once with the reason rather than painted as a flat grey sheet. `webview_devtools = true` opens the web engine's developer tools in every embedded webview, the menu included.

Other settings are gated the same way: the executable-bit row is shown on Linux and macOS only.

Every plugin menu ends in the same `trayscripter` submenu, so `Settings`, `Refresh all` and Quit are reachable from any tray icon. Its `Plugins` submenu opens a submenu per plugin with `Refresh` and `Disable {name}`, and lists `Enable {name}` for each disabled plugin.

Plugins can also tune how their menu is refreshed, with a metadata tag using any of the `xbar.`, `swiftbar.` or `trayscripter.` prefixes:

```bash
# <swiftbar.refreshOnOpen>true</swiftbar.refreshOnOpen>
# <trayscripter.refreshDelay>30</trayscripter.refreshDelay>
```

`refreshOnOpen` runs the plugin before the menu is presented, on every platform, so the dropdown shows fresh output and the full interval starts again. `refreshDelay` postpones a scheduled refresh that would land within that many seconds of the menu opening, so a refresh does not close the menu right after opening it; the wait never exceeds one interval. The dropdown's `Last updated` row shows the user's local time.

### Where a script runs, and which window shows it

Every launch is two composed layers, and both are text in the configuration file: an *environment* decides where a script runs, the *presentation* decides which window shows a `terminal=true` action. Presentation wraps environment, which wraps the script.

Each `[[environments]]` entry names one place a script can run. `script` is the body that starts a plugin or a `bash=` action; by default `#!/bin/sh\nexec {shebang} {script} {args}\n`. `command` is the argv template it runs under: `;`-separated candidates, tried in order, the first that resolves wins, `{launcher}` names the written body. Empty means "run the body directly". Together they say where the script runs:

| Where | `command` |
|---|---|
| this machine | `{launcher}` |
| MSYS2 | `C:/msys64/usr/bin/bash.exe {launcher}` (with `path = "C:/msys64/usr/bin"`) |
| Git for Windows | `"C:/Program Files/Git/bin/bash.exe" {launcher}` |
| WSL2 | `wsl -- sh {launcher_posix}` |
| a container | `docker run --rm -v {launcher_dir}:/l:ro -v {cwd}:/w -w /w alpine sh /l/{launcher_name}` |
| a remote host | `ssh user@host sh {stdin}` (or `plink user@host sh {stdin}`) |

Which entry a plugin runs in is `plugin_environments` in the configuration file — `<name part>: "<environment>"` — or the `environment` dropdown on its `Status` tab, which applies at once. The name part is the file name without its intervals, extension or `.disabled` suffix, so `overview.1m.sh` is `overview`. A plugin with no entry, or one naming an environment that no longer exists, runs in `Default`; a rename of the plugin or of the environment carries the mapping with it, and removing a plugin drops it.

`path` lists directories prepended to a script's `PATH`, separated by `;` on Windows and `:` elsewhere. Those directories stay out of the tray's own `PATH` on purpose: an MSYS2 or Git-for-Windows `usr\bin` shadows Windows' `find.exe` and `sort.exe`.

`presentation_command` opens the window and must contain `{launcher}`; the defaults are `osascript {launcher}` on macOS, `$TERMINAL -e {launcher}` when `TERMINAL` is set, otherwise the first installed of `x-terminal-emulator`, `gnome-terminal`, `konsole`, `alacritty`, `kitty`, `wezterm`, `foot` or `xterm` in the syntax its program takes, and `wt -d {cwd} cmd /c {launcher}` (or `cmd /c start "" /k {launcher}`) on Windows. `presentation_script` is the body that window runs, and `{run}` is the whole environment command line, so any environment — WSL2, Docker, SSH — still opens a window on this desktop. A presentation body written for `osascript` is AppleScript, and on macOS the default one waits for Terminal.app's shell before sending the command: Termin…

`bash=` actions reuse the plugin's environment; `action_uses_environment = false` on that entry gives them their own `action_command`/`action_script` (a blank field inherits the environment's). Every action is written to its own script — the plugin's working directory, its environment, then the command — so the environment template stays text the user wrote.

The placeholders, rendered per layer:

| Placeholder | Value |
|---|---|
| `{script}`, `{script_dir}`, `{script_name}` | the plugin or action script and its parts |
| `{script_posix}`, `{script_dir_posix}` | the same as a WSL2 distro sees it (`C:\a\b` → `/mnt/c/a/b`) |
| `{cwd}`, `{cwd_posix}` | the working directory, also in distro form |
| `{launcher}`, `{launcher_posix}`, `{launcher_dir}`, `{launcher_name}` | the file the body is written to, and its parts |
| `{args}` | the item arguments |
| `{path}` | the environment's `path`, joined with `:` |
| `{shebang}`, `{shebang_abs}`, `{shebang_raw}` | the interpreter (`bash -l` for a plugin that asks to run in bash), its resolved path, and the script's own first line without `#!` |
| `{command}` | `{shebang} {script} {args}`, shell-quoted. Environment only |
| `{stdin}` | an argument that is removed: the body is written to the child's stdin instead of a file (how `ssh`/`plink` receive it). Environment only, and incompatible with a plugin that reads row input (`stdin=`) |
| `{script_body}` | the script's own text, up to 1 MiB, inserted as written: the way a host that cannot read this disk receives the script (`ssh user@host sh {stdin}` with a body of `{script_body}`). Environment only |
| `{run}` | the rendered environment command line. Presentation only |

Values are quoted for whoever reads the text: as one POSIX shell word by default, as an AppleScript string literal in an `osascript` body, as a `cmd.exe` argument on a Windows line (double quotes), and as one argv entry when the command is started without a shell. `{shebang}`, `{shebang_raw}` and `{script_body}` are inserted as written, because they are code. `:raw` inserts a value with no quoting layer, which is what `exec {run:raw}` and `{command:raw}` need. `:slash` writes a path's `\` as `/`, for tools that reject Windows separators such as Docker's volume arguments. A placeholder from the other layer, an unknown name or an unknown modifier is refused when the configuration is saved, so a typo cannot silently change how a script runs.

A body must name the script in a form the place that runs it can read, so a preset fills the body too: WSL2 uses `{script_posix}`, Docker runs `./{script_name}` inside the mounted plugin directory, and SSH/PuTTY send `{script_body}` itself. A remote host has no access to this disk, so a remote environment runs the script's text and cannot pass item arguments; one that needs them should mount the plugin directory instead.

Launchers are written to `trayscripter/run` under the cache directory (one per spawn, since `{args}` varies per activation), mode 0700, and anything older than ten minutes is deleted before the next write.

The configuration page offers presets named by what they do — `MSYS2`, `Git for Windows`, `Cygwin`, `WSL2`, `Docker`, `SSH`, `PuTTY` for an environment and `Terminal.app`, `kitty`, `Ghostty`, `WezTerm`, `Alacritty`, `GNOME Terminal`, `Konsole`, `foot`, `xterm`, `Windows Terminal` for the presentation. A preset fills its pair; editing any field afterwards shows `Custom`. Presets are a starting point, not a mode: nothing in the program reads them.

`terminal` defaults to `true`, so a `bash` row that should only run and log needs `terminal=false`. If the window cannot be opened, the action falls back to headless execution and logs why.

## Configuration window

Choose `Settings` in any tray menu. The window is the configuration page, served by the running tray app on `127.0.0.1` and embedded in a webview; nothing listens beyond loopback. The page is opened with a single-use ticket, and the token reaches that document only — never a URL, a cookie or a command line. A window that is already open is brought to the front instead of opening a second one.

- `Plugins` — the plugin list with running/error markers, a `Disabled` section, and a detail pane with `Status` (the plugin's environment, then a rename of the plugin's file — its name, interval and enabled state, which all live in the file name), `Output & logs` (the raw stdout with output lines numbered and any line a diagnostic names shaded red, the parser diagnostics right below it, the parsed menu tree and plugin-scoped log lines), `Source` (the plugin's own script), `Info` and — for plugins that declare variables — `Variables`. Actions: `Restart`, `Enable` (disabled plugins), `Remove`, `Preview tray`, `Add plugin…`, `Reload plugins`, `Refresh all`. The environment dropdown applies as soon as it is used.
- `Environments` — one entry per environment, the default first: `Add environment`, per-entry name, `Delete`, the environment preset row, the six templates with their presets, and the list of plugins that run there. `Save and reload` validates, writes the TOML file atomically and reloads the plugins. Renaming an entry moves every plugin mapped to it, and deleting one returns those plugins to the default.
- `Settings` — a form for every configuration field, including plugin directories (the first is the managed one), timeout, log level, tray scale, run at startup, URL access, the presentation pair with its presets, the override list, the plugins allowed to take variables from a link, and the scale sliders.
- `Logs` — one chronological log view: the earlier runs read from the log file first, then this run's records appended below. A filter, `Reload earlier runs`, and buttons to open the file or its folder; the viewport/scale report a troubleshooting session needs is shown here rather than above every tab.

## Log file

One append-only log file per user, written by the tray app and by the configuration window:

| OS | Path |
|---|---|
| Linux | `$XDG_STATE_HOME/trayscripter/trayscripter.log` |
| macOS | `~/Library/Logs/trayscripter/trayscripter.log` |
| Windows | `%LOCALAPPDATA%\trayscripter\logs\trayscripter.log` |

`log_level` (or `--log-level`) is the only level control. The file is never rotated or deleted by the app.

## Command line

```
trayscripter --help
trayscripter --dump path/to/plugin.1m.sh
trayscripter --render-tray path/to/plugin.1m.sh --out /tmp/tray.png
trayscripter --plugin-dir testdata/plugins --log-level debug
trayscripter --render-settings [--out settings.html]
trayscripter --url 'trayscripter://refreshallplugins'
trayscripter --register-scheme
```

`--dump` prints the parsed header, menu and parser diagnostics as JSON. `--render-tray` renders the first header line as a PNG at twice the tray scale (2× at the default `tray_scale = 1.0`). `--render-menu` prints the HTML a rich menu would draw for that plugin, or writes it to `--out`, which is useful without a display. `--webview <url>` opens one embedded window for inspection, honouring `--webvieww`, `--webviewh` and `--zoom`. `--render-settings` prints the configuration page HTML, or writes it to `--out`; the tray app serves the same page to its own window. `--url` runs one `trayscripter://` command in the running tray, and `--register-scheme` installs the URL handler for this user.

## Development

Requires Rust 1.95 or newer; CI and the release workflow build on the `stable` toolchain.

```sh
cargo +1.99.1 fmt --check
cargo +1.99.1 clippy --all-targets -- -D warnings
cargo +1.99.1 test
cargo +1.99.1 run -- --plugin-dir testdata/plugins --log-level debug
```

On macOS, `cargo build --release` alone produces a binary that macOS will not route a URL to: wrap it with `scripts/bundle-macos.sh` (see [macOS: the app bundle](#macos-the-app-bundle)) and run the copy inside the bundle.

`ARCHITECTURE.md` is the ground truth for the design, feature status and milestones. `AGENTS.md` is the working agreement. `docs/` contains deeper developer material. `PROBLEMS.md` contains only current-milestone problems and is empty once the milestone closes.

## License and attribution

MIT. Parser, parameter, metadata and menu-tree semantics are ported from SwiftBar and xbar; see `NOTICE`. Bundled Phosphor icon fonts are MIT licensed.
