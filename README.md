# trayscripter

A native system-tray application that runs SwiftBar, xbar and BitBar plugins unchanged on Linux, macOS and Windows. One tray icon per plugin, a native dropdown menu, timers from the plugin filename, metadata and variables, and the usual action pipeline.

Native menus, native per-plugin tray icons, an app-level sentinel tray, a configuration window (a web page served over loopback and embedded in a webview), terminal launching, cron schedules, streamable plugins, an editable variables form, global hotkeys, rich formatting, rich dropdowns and embedded `webview=true` windows are implemented. As in SwiftBar, the first line of a plugin's output is its tray icon and is not repeated in the dropdown. On Linux the tray icon and its menu are a `StatusNotifierItem` owned directly, published through `ksni`, with the menu exported as a DBusMenu (so `key=` accelerators are not drawn there); a menu that uses rich formatting is drawn on a rich surface instead, on every platform. What `ARCHITECTURE.md` still lists is either planned but unscheduled, deferred, or not supported, and its feature table says which.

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

Tagged builds are produced by `.github/workflows/release.yml` for Linux x86_64, macOS aarch64 and Windows x86_64. Archives include `LICENSE`, `NOTICE` and `THIRD_PARTY.md`. macOS artifacts are `.app` bundles with `LSUIElement` set, so no Dock icon appears. The macOS Home Manager module writes `~/Library/Application Support/trayscripter/config.toml`; the Linux module writes the XDG config path.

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

Declared variables (`<swiftbar.var>`) still appear in the plugin's `Variables` submenu, which shows their effective values and opens `<plugin>.vars.json` in the default editor. The configuration window additionally has a `Variables` tab with one control per declared variable — text, number, checkbox or a list of the declared options — that validates the values and writes the file through the tray process; invalid values are reported instead of written, and undeclared keys in the file are preserved.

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

## Configuration

Config path: `--config`, else `$XDG_CONFIG_HOME/trayscripter/config.toml`, `~/Library/Application Support/trayscripter/config.toml` on macOS, or `%APPDATA%\trayscripter\config.toml` on Windows.

```toml
plugin_dirs = ["~/plugins"]
timeout_secs = 120
auto_chmod = true
log_level = "info"
tray_scale = 1.0
always_show_app_tray = false
shell = ""
windows_bash = ""
terminal = "x-terminal-emulator -e {script}"
menu_renderer = "auto"
menu_backdrop = "auto"
menu_surface = "auto"
webview_devtools = false
overrides = [
  { path = "**/disabled.*", enabled = false },
]
```

`always_show_app_tray` keeps an app-level tray icon visible even when plugin icons are present; otherwise it appears only when no plugin tray is visible (zero plugins, all hidden, or all disabled). That app tray exposes Refresh all, `Settings`, a `Plugins` submenu and Quit.

`menu_renderer` is `auto` (the default), `rich` or `native`. With `auto`, a menu that carries formatting the platform menus cannot draw (`color`, `sfcolor*`, `font`, `size`, `md`, `ansi`, `badge`, `tooltip`, a styled span) is drawn on a rich surface instead, and submenus open beside the row they belong to. `rich` draws every menu that way, and `native` always uses the platform menu, which drops that formatting. The plugin's `Info` tab states which renderer draws it and what decided that.

If a renderer cannot draw a menu it says so and the other one is tried, once: a rich menu that fails falls back to the native menu for that plugin, and a native menu that cannot be built falls back to the rich one. Both failing ends the attempts with a log line rather than alternating.

The menu is laid out around the desktop's own font size (GTK's `gtk-font-name`, which KDE and GNOME both set), so it is the same size for every user at any resolution and scale; `menu_scale` only adjusts it further. On Linux the surface it is drawn on comes from the session: the compositor's layer shell on a Wayland session (the menu process draws a transparent surface over the desktop), a fullscreen window where the compositor has no layer shell, and an ordinary positioned window on X11. `menu_surface` picks one of those: `auto` (the layer shell, then fullscreen, then X11), `layer-shell`, `fullscreen` or `x11`. It is a Linux setting and is not offered elsewhere — macOS and Windows draw the menu in a window of their own, where the choice means nothing — and a value left in the config file is ignored with a log line.

`menu_backdrop` decides what the rich surface puts behind the menu, and is offered on every platform. `auto` (the default) uses a transparent window on macOS, Windows and Wayland, where the desktop shows through live, and a screenshot on an X11 session, where a compositor is not guaranteed — that grab does not move while the menu is open. `screenshot` asks for a grab everywhere and `transparent` for the transparent window everywhere. Where the screen cannot be read directly — a Wayland session forbids it, and macOS needs Screen Recording to be granted — the grab goes through the desktop's own screenshot portal: the menu is quietly transparent until the first picture lands, the compositor asks once for permission and remembers it, and a refusal is logged once with the reason rather than painted as a flat grey sheet. `webview_devtools = true` opens the web engine's developer tools in every embedded webview, the menu included.

Other settings are gated the same way: the executable-bit row is shown on Linux and macOS only, and the `shell` and `Windows bash` rows replace each other by platform.

Every plugin menu ends in the same `trayscripter` submenu, so `Settings`, `Refresh all` and Quit are reachable from any tray icon. Its `Plugins` submenu opens a submenu per plugin with `Refresh` and `Disable {name}`, and lists `Enable {name}` for each disabled plugin.

Plugins can also tune how their menu is refreshed, with a metadata tag using any of the `xbar.`, `swiftbar.` or `trayscripter.` prefixes:

```bash
# <swiftbar.refreshOnOpen>true</swiftbar.refreshOnOpen>
# <trayscripter.refreshDelay>30</trayscripter.refreshDelay>
```

`refreshOnOpen` runs the plugin before the menu is presented, on every platform, so the dropdown shows fresh output and the full interval starts again. `refreshDelay` postpones a scheduled refresh that would land within that many seconds of the menu opening, so a refresh does not close the menu right after opening it; the wait never exceeds one interval. The dropdown's `Last updated` row shows the user's local time.

`terminal` is the command template used for menu items with `terminal=true` (the default for `bash` actions). It must contain `{script}`, which is replaced with the generated action script; `{cwd}` is optional. The defaults are `open -a Terminal {script}` on macOS, `$TERMINAL -e {script}` when `TERMINAL` is set, otherwise the first installed of `x-terminal-emulator`, `gnome-terminal`, `konsole`, `alacritty`, `kitty`, `wezterm`, `foot` or `xterm` in the syntax its program takes, on Linux and `wt -d {cwd} cmd /c {script}` (or `cmd /c start "" /k {script}`) on Windows. Any other terminal works, for example `alacritty -e {script}` or `open -a iTerm {script}`. If the terminal cannot be started, the action falls back to headless execution and logs why. `shell` overrides the login shell used on Unix. `windows_bash` must point at Bash (for example Git Bash) for plugins whose shebang names an interpreter that is not available on Windows; without it those plugins fail with `plugin has no runnable interpreter: set windows_bash`. No interpreter shims are added.

## Configuration window

Choose `Settings` in any tray menu. The window is the configuration page, served by the running tray app on `127.0.0.1` and embedded in a webview; nothing listens beyond loopback. The page is opened with a single-use ticket, and the token reaches that document only — never a URL, a cookie or a command line. A window that is already open is brought to the front instead of opening a second one.

- `Plugins` — the plugin list with running/error markers, a `Disabled` section, and a detail pane with `Status`, `Output & logs` (raw stdout and stderr, the parsed menu tree and plugin-scoped log lines), `Diagnostics` (parser warnings with line numbers), `Info` and — for plugins that declare variables — `Variables`. Actions: `Restart`, `Disable`/`Enable`, `Remove`, `Preview tray`, `Add plugin…`, `Reload plugins`, `Refresh all`.
- `Settings` — a form for every configuration field, including plugin directories (the first is the managed one), timeout, log level, tray scale, shell, `windows_bash`, the `terminal` template and the override list. `Save and reload` validates, writes the TOML file atomically and reloads the plugins.
- `Logs` — one chronological log view: the earlier runs read from the log file first, then this run's records appended below. A filter, `Reload earlier runs`, and buttons to open the file or its folder.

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
```

`--dump` prints the parsed header, menu and parser diagnostics as JSON. `--render-tray` renders the first header line as a PNG at twice the tray scale (2× at the default `tray_scale = 1.0`). `--render-menu` prints the HTML a rich menu would draw for that plugin, or writes it to `--out`, which is useful without a display. `--webview <url>` opens one embedded window for inspection, honouring `--webvieww`, `--webviewh` and `--zoom`. `--render-settings` prints the configuration page HTML, or writes it to `--out`; the tray app serves the same page to its own window.

## Development

Requires Rust 1.95 or newer; CI and the release workflow build on the `stable` toolchain.

```sh
cargo +1.99.1 fmt --check
cargo +1.99.1 clippy --all-targets -- -D warnings
cargo +1.99.1 test
cargo +1.99.1 run -- --plugin-dir testdata/plugins --log-level debug
```

`ARCHITECTURE.md` is the ground truth for the design, feature status and milestones. `AGENTS.md` is the working agreement. `docs/` contains deeper developer material. `PROBLEMS.md` contains only current-milestone problems and is empty once the milestone closes.

## License and attribution

MIT. Parser, parameter, metadata and menu-tree semantics are ported from SwiftBar and xbar; see `NOTICE`. Bundled Phosphor icon fonts are MIT licensed.
