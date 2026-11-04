# trayscripter architecture

> This document is the ground truth for how trayscripter is built. Implementation follows it. Changing its design, scope, milestone order or status (other than marking a verified feature `implemented`) requires the user's approval. If the code and this document diverge, work stops and the user is consulted.

## 1. Purpose and scope

trayscripter runs SwiftBar, xbar and BitBar plugins unchanged and presents their output as native system-tray icons and dropdown menus on Linux, macOS and Windows. It reproduces the reference implementations' plugin discovery, output grammar, metadata, variables and action semantics. It does not add compatibility shims around plugin scripts: the script's shebang, interpreter and environment are the plugin author's responsibility. The M1 deliverable is a native tray application with a native menu; rich rendering and the other features listed in section 13 are planned but unscheduled.

## 2. Milestones

| Milestone | Scope | State |
|---|---|---|
| M1 — native tray app | Discovery, parser, metadata, variables, runner, scheduler, tray, native menus, actions, packaging, process documents | accepted |
| Later milestones | Not defined or scheduled | — |

M1 states are `in progress`, `awaiting review`, `awaiting acceptance`, `accepted`. M1 moves to `awaiting review` at hand-off, to `awaiting acceptance` after the review phase passes, and to `accepted` after the user accepts. Features outside M1 are `planned (unscheduled)` and carry no milestone.

## 3. Feature status

Status vocabulary: `implemented`, `planned`, `deferred`, `not supported`.

| Feature | Status | Milestone | Verification |
|---|---|---|---|
| Output parsing: header/body split, `---`, `--` nesting, parameter tokeniser, quoting | implemented | M1 | `cargo test --test parse --test params` |
| Discovery: plugin dirs, `.swiftbarignore`, hidden files, `.off`/`.disabled`, bundles, symlink cycles | implemented | M1 | `cargo test --test discovery` |
| Interval parsing from file/bundle names (minimum across components) | implemented | M1 | `cargo test --test discovery` |
| Metadata tags `<xbar.*>`, `<swiftbar.*>` | implemented | M1 | `cargo test --test metadata` |
| `<xbar.var>`/`<swiftbar.var>` declarations, defaults, vars file, environment precedence | implemented | M1 | `cargo test --test metadata` |
| Runner: Unix login shell, Windows shebang/`windows_bash`, environment contract, timeout, output caps | implemented | M1 | `cargo test --test runner` |
| Scheduler: intervals, cycle tick, refresh reasons, disable/enable, theme polling | implemented | M1 | `cargo test --test scheduler` |
| Native menus: order, IDs, item mapping, checkmarks, icons, accelerators | implemented | M1 | `cargo test --test menu` |
| Actions: `href`, `bash`/`shell`, `paramN`, `refresh`, `terminal=false`, `webview=true` external fallback | implemented | M1 | `cargo test --test menu` |
| Tray: one icon per plugin, macOS native title, Linux/Windows pixmap title, tooltips, error state | implemented | M1 | `cargo test --test tray_render`; manual desktop run |
| App-level tray: sentinel when no plugin icon is visible, optional always-on, global Refresh/Quit and plugin Enable list | implemented | M1 | `cargo test --test menu`; manual desktop run |
| Phosphor symbol table, SF-name aliases, image/templateImage decoding | implemented | M1 | `cargo test --test icons` |
| Packaging: Nix flake, home-manager module, GitHub release workflow | implemented | M1 | file inspection; user-run Nix checks |
| `color`, `sfcolor*`, `font`, `size`, `md`, `tooltip`, `badge` | planned | unscheduled | parsed and preserved; not rendered by native menus |
| Rich dropdown / webview | planned | unscheduled | — |
| Embedded `webview=true` windows (`webvieww`, `webviewh`, `zoom`) | planned | unscheduled | M1 opens the external browser |
| Variables editing form | planned | unscheduled | M1 edits the JSON file with the OS default editor |
| Cron scheduling (`<swiftbar.schedule>`, `\|`) | planned | unscheduled | parsed and ignored |
| Configuration UI | planned | unscheduled | TOML only in M1 |
| Streamable plugins (`<swiftbar.type>streamable</swiftbar.type>`, `~~~`) | planned | unscheduled | recognised; run once as a standard plugin |
| Terminal launching (`terminal=true`) | planned | unscheduled | runs headless in M1 |
| Global hotkeys (`shortcut=`) | planned | unscheduled | parsed, not registered |
| URL scheme, ephemeral plugins, notifications API | planned | unscheduled | none in M1 |
| Native-menu badge and ANSI colours | deferred | — | badge not rendered; ANSI is stripped and the original text is not exposed through native menus |
| `fold`, `alternate`, `stdin`, `persistentWebView`, `sfconfig`, `sfvalue`, `dropTypes`, `alwaysVisible` | deferred | — | parsed or ignored |
| Sleep/wake timestamps, preferences UI, plugin repository, translations | deferred | — | none |
| Shortcuts plugins, binary-plugin xattrs | not supported | — | outside the compatibility target |

## 4. Process invariants

- `ARCHITECTURE.md` is the ground truth. The user is the only authority for changing it.
- Implementation follows the architecture exactly. A needed mechanism, structure, API, name or scope change stops work and is presented to the user before it is made.
- Divergence between code and architecture is a process breach, reported immediately.
- Milestones proceed in order and finish only after implementation, tests, a separate review pass, resolution of every finding, and the user's acceptance.
- Problems are never ignored or suppressed. They are reproduced, explained, fixed at the root, guarded where practical, and recorded in `PROBLEMS.md`. Fixed entries are removed after the implementer and a second reviewer (adversarial reviewer or user) acknowledge them; `PROBLEMS.md` is empty at milestone completion.
- The AI may write code, tests, documentation and reviews and run local builds/tests. It must not commit, push, publish, deploy or contact anyone; those actions go through the user.

## 5. System overview and data flow

```
discovery ──► Plugin { file, metadata, vars, interval }
                    │
             scheduler (thread per run)
                    │ stdout
              parse::parse_output ──► Output { header: [MenuLine], body: [Item] }
                    │
              tray presenter (icon/title/tooltip)
                    │
              menu::build ──► muda Menu ──► TrayIcon::set_menu
                    │
              action ids ──► menu::action
```

Discovery reads the configured plugin roots once at startup. For each enabled plugin the scheduler starts a run on a worker thread. The runner executes the plugin, captures stdout/stderr and returns a `RunResult`. The parser turns stdout into header lines and a body tree. The tray presenter renders the current header line, and the menu builder converts the header and body into a native `muda` menu. Actions are dispatched by menu-item id back to the owning plugin.

All plugin runs happen on worker threads; results reach the UI thread through a `tao` `EventLoopProxy`. The UI thread owns every `TrayIcon` and `Menu`.

Parsing, interval arithmetic, due-time computation, menu mapping and pixmap rendering are pure functions over plain data. The process spawner is behind the runner/action modules, and the OS URL opener is isolated in `platform`; automated tests need no display, network, privileges or multi-second sleeps.

## 6. Modules and responsibilities

| Path | Responsibility |
|---|---|
| `main.rs` | Logging initialisation, CLI dispatch, event-loop start. |
| `cli.rs` | Hand-parsed flags and one-shot subcommands. |
| `config.rs` | `Config`, defaults, platform paths, path expansion, overrides. |
| `model.rs` | `Params`, `MenuLine`, `Item`, `Output` and action helpers. |
| `parse.rs` | Output splitting, parameter tokeniser, body tree, text transforms. |
| `metadata.rs` | `<xbar.*>`/`<swiftbar.*>` metadata, variable declarations, vars files. |
| `plugin.rs` | Discovery, ids, intervals, bundles, ignore rules, state file. |
| `fsutil.rs` | Private directory/file creation helpers. |
| `runner.rs` | Process construction, environment, timeout, output capture. |
| `scheduler.rs` | Per-plugin state machine and due-time arithmetic. |
| `theme.rs` | Light/dark detection and theme text colours. |
| `icons.rs` | Phosphor map, alias table, glyph rasterisation, image decoding. |
| `tray/mod.rs` | `TrayIcon` lifecycle, cycling, tooltip, visibility. |
| `tray/render.rs` | Header line to RGBA tray icon. |
| `menu/mod.rs` | Native menu construction and id mapping. |
| `menu/action.rs` | Action pipeline. |
| `app.rs` | `UserEvent`, event-loop wiring, dispatch. |
| `platform/mod.rs` | `cfg` dispatch for OS-specific operations. |
| `platform/unix.rs` | `xdg-open`, OS version. |
| `platform/macos.rs` | URL opening, activation policy, OS version. |
| `platform/windows.rs` | URL opening, OS version, interpreter lookup. |
| `build.rs` | Build-time Phosphor CSS to name/codepoint table. |
| `testdata/plugins/` | Fixtures used by tests and manual verification. |
| `tests/` | Integration tests. |

## 7. Plugin discovery and identity

Plugin roots come from `plugin_dirs`, or `--plugin-dir` when supplied. Each root is walked depth-first with `read_dir`. Entries whose file name starts with `.` are skipped. Symlinks are followed, and a `HashSet` of canonical paths breaks cycles and deduplicates.

A `.swiftbarignore` file in a plugin root contains one `globset::Glob` per line; blank lines and lines starting with `#` are ignored. Patterns match the path relative to that plugin root using `/` separators; matching entries are skipped with their subtree.

A file is a plugin when it is not a directory, does not end in `.vars.json`, and does not end in `.off` or `.disabled`. On Unix, when `auto_chmod` is true and a regular file has no execute bit, its mode is set to `0o755`; failure is logged and the plugin still loads. Symlinks are followed for discovery but their targets are never chmodded. A directory ending in `.swiftbar` is a bundled plugin; its entry is the first non-hidden file named `plugin.*` in sorted order, and its working directory is the bundle. A bundle without an entry is logged as `bundle has no plugin.* entry` and skipped.

`Plugin::id` is the canonical absolute path of the entry file, or of the bundle for a bundle. `Plugin::name` is the first dot-separated component of the file or bundle name. The identity hash used for autosave names and data directories is FNV-1a 64 of `id`, formatted as 8 lowercase hexadecimal characters.

An interval is parsed from every dot-separated component after the first of the file or bundle name. Components matching `^(\d+)(ms|s|m|h|d)$` are parsed to a duration, and the minimum is kept. No matching component means no scheduled run: the plugin runs once at startup and afterwards only on manual refresh. Plugins are sorted by `(name.to_lowercase(), id)`.

## 8. Plugin output grammar

The output is normalised by replacing `\r\n` with `\n`, splitting on `\n`, and stripping one trailing `\r` from each line.

The first line whose trimmed text is exactly `---` splits header from body and is dropped. If there is no such line, every line is header and the body is empty.

Every header line is parsed into a `MenuLine`. Empty header lines are dropped unless they carry parameters.

The body uses a stack equivalent to SwiftBar's `MenuItemNode::buildMenuTree` and xbar's `ancestorItems`. `parse_line` counts leading `--` pairs (`----` is level 2). After stripping them, a line whose trimmed text is `---` is a separator at that level. While the stack top has a level greater than or equal to the new level it is popped; the node is appended to the new top and pushed. Nodes whose `dropdown` parameter is `false` are dropped together with their subtree.

`parse_line` splits the line at the first `|`. Everything before is the title, untrimmed. Everything after is tokenised.

The tokeniser skips spaces and tabs, reads a key up to `=` (allowing spaces before the sign), lowercases and trims it, and stops parsing entirely when no `=` remains. After `=` it skips spaces. A value starting with `"` or `'` is read to the matching unescaped quote, preserving backslash and the following character verbatim; otherwise the value runs to the next space or tab. Every key is stored, including unknown keys.

`Params` provides `get`, `bool` (case-insensitive `true`/`false`, invalid falls back to the default), `int`, `f32`, `args()` (`paramN` sorted numerically for `N >= 1`), and `colors()` (split on `,`; one value applies to both themes).

Parameter defaults: `dropdown=true`, `trim=true`, `emojize=true`, `symbolize=true`, `ansi=false`, `terminal=true`, `refresh=false`, `alternate=false`, `checked=false`, `disabled=false`.

The title text pipeline runs in this order:

1. `ansi=true`: SGR escapes are parsed; the plain text form strips them.
2. `md=true`: `**`, `*` and `` ` `` delimiters are removed, inner text kept.
3. `symbolize=true`: every `:name:` that `icons::resolve` knows is replaced. Unresolved tokens stay literal. The first resolved token becomes the leading item icon; later resolved tokens are recorded with their character offsets for the Linux/Windows pixmap and removed from native-menu text. Filled variants keep their fill flag.
4. `emojize=true`: `:shortcode:` tokens known to `emojis::get_by_shortcode` are replaced.
5. `trim=true`: the text is trimmed.
6. `length=N`: the text is truncated to N `char`s plus `U+2026`; the untruncated text becomes the tooltip when no `tooltip` parameter is present.

A body item with no action and no children is rendered disabled. Callers use `model::has_action`.

## 9. Plugin execution

The script is `plugin.entry`, with item arguments appended for item actions.

- Unix, `run_in_bash=true` (default): the shell is `config.shell` when non-empty, else `$SHELL`, else `/bin/sh`. Arguments are `["-l", "-c", cmd]` when the shell basename is `bash`, `zsh` or `fish`, otherwise `["-c", cmd]`. `cmd` is the shell-quoted script followed by the shell-quoted arguments.
- Unix, `run_in_bash=false`: the script is executed directly with its arguments.
- Windows: the first line is read. If it starts with `#!` and names an absolute existing interpreter or one found on `PATH` (honouring `PATHEXT`), that interpreter runs with the script and arguments. Otherwise `windows_bash` is used. When it is empty the run fails with `plugin has no runnable interpreter: set windows_bash`.

The working directory is the bundle directory or the entry's parent. `stdin` is null.

Environment variables set for every run, overwriting inherited values:

| Variable | Value |
|---|---|
| `SWIFTBAR` | `1` |
| `SWIFTBAR_VERSION` | tray version |
| `SWIFTBAR_BUILD` | tray build identifier |
| `SWIFTBAR_PLUGINS_PATH` | plugin root |
| `SWIFTBAR_PLUGIN_PATH` | entry path |
| `SWIFTBAR_PLUGIN_CACHE_PATH` | per-plugin cache directory |
| `SWIFTBAR_PLUGIN_DATA_PATH` | per-plugin data directory |
| `SWIFTBAR_PLUGIN_REFRESH_REASON` | `FirstLaunch`, `Schedule`, `MenuOpen` or `Manual` |
| `SWIFTBAR_LAUNCH_TIME` | RFC 3339 UTC application launch time, captured once |
| `SWIFTBAR_PLUGIN_PACKAGE_PATH` | bundle path (bundles only) |
| `OS_APPEARANCE` | `Light` or `Dark` |
| `OS_VERSION_MAJOR`, `OS_VERSION_MINOR`, `OS_VERSION_PATCH` | OS version components |
| `OS_LAST_SLEEP_TIME`, `OS_LAST_WAKE_TIME` | empty in M1 |
| `XBARDarkMode` | `true` or `false` |
| `TRAYSCRIPTER`, `TRAYSCRIPTER_VERSION` | `1` and tray version |

Bundles additionally receive `PACKAGE_DIR`, `PACKAGE_LIB_DIR`, `PACKAGE_BIN_DIR`, `PACKAGE_ASSETS_DIR` and `PACKAGE_RESOURCES_DIR`, joined under the bundle whether or not the directories exist.

Metadata variable defaults and vars-file values are applied without overwriting the computed variables above.

Data lives in the application data root: `dirs::data_dir()` on Unix/macOS and `dirs::data_local_dir()` on Windows, under `trayscripter/plugin-data/{fnv8}`. Cache lives in `dirs::cache_dir()/trayscripter/plugin-cache/{fnv8}`. Both directories are created before each run with owner-only permissions. On macOS these are under `~/Library/Application Support` and `~/Library/Caches`; on Windows both are under `%LOCALAPPDATA%`.

stdout is capped at 1,048,576 bytes and stderr at 65,536 bytes; a truncated stdout buffer appends `\n…` and logs a warning. The child is spawned with a process group on Unix, its PID is stored in a shared slot keyed by the run sequence, and it is polled every 50 ms until `timeout_secs`. On timeout the process tree is killed (`kill(-pid, SIGKILL)` on Unix, `taskkill /PID <pid> /T /F` on Windows) and `timed_out` is set. Reader threads deliver capped buffers over channels; after exit the runner waits at most 500 ms per stream so a descendant holding stdout cannot block `RunDone`. Output is decoded as UTF-8 lossily.

A non-zero exit status or a timeout is an error. Exit zero with empty stdout hides the plugin. Otherwise the run is a success.

## 10. Scheduling and state

`PluginState` holds the plugin, last `Output`, error, running flag, child handle slot, cancellation flag, next due time, current header index and enabled flag.

At startup `state.json` is read from `<data>/trayscripter/state.json`, where `<data>` is `dirs::data_dir()` on Unix/macOS and `dirs::data_local_dir()` on Windows; its shape is `{ "disabled": [ids] }`. Discovery then starts a `FirstLaunch` run for every enabled plugin.

After a run, `next_due` is `now + interval` when an interval exists, otherwise `None`. The event loop waits until the earliest of the next due time, the next cycle tick and the next theme poll.

Refresh reasons: `FirstLaunch` at startup, `Schedule` from the timer, `Manual` from the menu, `MenuOpen` when `refreshOnOpen` is set and the menu is opened.

A manual refresh or a schedule tick while a plugin is running cancels and kills the current child through the child slot and starts the new run.

After `RunDone` the output or error is stored, the output is parsed, and the tray and menu are updated.

The event loop runs a 1-second tick thread for due plugins and uses `ControlFlow::WaitUntil` for the next deadline. Every 5 seconds the header index advances modulo the number of header lines when there is more than one; trays and the app-level sentinel visibility are refreshed. A theme change also rebuilds menus so theme-dependent icons update. Disabling sets `enabled=false`, kills the child, hides the tray icon and persists the id in `state.json`; enabling reverses this and runs immediately.

`theme::current()` wraps `dark_light::detect()`; `Unspecified` maps to `Light`. The theme is polled every 5 seconds; a change rebuilds menus and re-renders tray icons. `Theme::text_color()` supplies the monochrome colour.

## 11. Tray rendering

There is one `TrayIcon` per plugin, built with the plugin id, a tooltip and a menu. An additional app-level tray is shown when no plugin tray is visible, or always when `always_show_app_tray` is set; it exposes Refresh all, per-plugin Enable/Disable and Quit.

The current header line is `header[header_index % header.len()]`. An empty header or empty output hides the tray icon.

On macOS the tray uses the native title: `set_title(Some(text_with_symbol_tokens_removed))` when text remains, otherwise no title; the icon is the symbol or decoded image, marked as a template when appropriate. Inline symbols are not rendered in the native title. `TrayIconBuilder::with_autosave_name` uses the 8-character identity hash.

On Linux and Windows the whole header line is rasterised into one RGBA icon; no title text is set. Leading and inline symbols, filled symbols, and `image=`/`templateImage=` are drawn into the pixmap. A line with no visible content hides the tray.

The tooltip is `tooltip`, else the metadata title when non-empty, else the plugin name. In the error state the icon is a rasterised `warning` glyph and the tooltip is `{name}: error`.

Pixmap parameters:

- `scale = primary_monitor.scale_factor().unwrap_or(2.0) * config.tray_scale`, clamped to `[1.0, 4.0]`.
- `height = round(22.0 * scale)`, `font_px = round(15.0 * scale)`, baseline `= height * 0.78`.
- Left and right padding `2.0 * scale`; maximum width `320.0 * scale`.
- Text and inline symbols use `font_px`; a leading resolved symbol is drawn first.
- Font families are queried in order: `SF Pro Text`, `Inter`, `Segoe UI`, `Cantarell`, `Noto Sans`, `DejaVu Sans`, at normal weight/style/stretch, then any face. The chosen `fontdue::Font` is cached. With no font, symbols still render and a warning is logged once.
- Missing glyphs are skipped. Text is truncated with `…` when it exceeds the width cap.
- Colour is white on dark and black on light, alpha-blended by glyph coverage.
- The result is `tray_icon::Icon::from_rgba`; a line with no visible content returns `None`.

## 12. Native menus and actions

A fresh `Menu` is built on every update and installed with `TrayIcon::set_menu`.

Menu order:

1. every header line as an item (unless `dropdown=false`);
2. a separator;
3. the body tree;
4. a separator;
5. built-in rows: `Refresh`; a `Variables` submenu when variables exist; error details when in the error state; an actionable `About {title}` item when metadata title/version/desc exist and `hideAbout` is false; `Disable {name}` unless `hideDisablePlugin`; a disabled `Last updated <age>` row unless `hideLastUpdated`; `Quit trayscripter`.

The `Variables` submenu shows one disabled `NAME = value` row per declared variable (vars-file value, else default), an error row when the vars file cannot be parsed, and an `Edit variables file` row that creates the file when absent and opens it with the OS opener. All user-derived text is `&`-escaped.

Body mapping: separators become `PredefinedMenuItem::separator()`; items with children become `Submenu::with_items`; items with a symbol/image or `image`/`templateImage` become `IconMenuItem::with_id`; otherwise `checked=true` becomes `CheckMenuItem::with_id`; everything else is `MenuItem::with_id`. An item is enabled when it is not `disabled` and has either an action or children. `&` in text is escaped as `&&`; an empty title with no icon becomes `" "`. Accelerators come only from `key=`, parsed as `+`-separated modifiers (`cmd|command|ctrl|control|alt|option|shift|super`) plus one character or `f1..f24`; invalid input means no accelerator. `shortcut=` is parsed but not registered. The ksni DBusMenu snapshot does not export accelerators on Linux; they are macOS/Windows-only in M1. Icon size is 18 logical pixels scaled by the primary monitor factor.

Menu ids are `"{fnv8(plugin.id)}:{path}"`, where `path` is `h{index}` for header lines and dot-separated indices for body items (`0.2.1`). A map from id to the target and a snapshot of its parameters is kept for dispatch, so a run completing between menu build and click cannot retarget the action.

Click routing: a header click runs the header line's actions; an item click runs the item's actions; a submenu parent with an action only opens the submenu.

Actions run in order:

1. `href` when non-empty and not `"."`: opened detached with `open` (macOS), `xdg-open` (Linux) or `rundll32 url.dll,FileProtocolHandler` (Windows). With `webview=true` and no `bash`/`stdin` action the URL opens in the system browser and `webview=true opens the external browser (no embedded webview)` is logged once per plugin.
2. `bash`/`shell` with `args()`: spawned with the plugin directory or bundle as working directory and the plugin environment, in its own process group on Unix, then awaited on a worker thread up to `timeout_secs`; stdout/stderr are capped and logged. The app tracks action PIDs and kills them on Quit.
3. `refresh=true`: after steps 1–2, waiting 500 ms if either ran, a `Manual` refresh is triggered.

`terminal=true` runs step 2 headless, logs stdout/stderr and one warning per occurrence.

A header line with an action sets `show_menu_on_left_click(false)` and `show_menu_on_right_click(true)`; the left click runs the actions and the right click opens the menu. Without an action both clicks open the menu.

With `refreshOnOpen` on macOS and Windows host auto-open is disabled; the click runs any header action, starts the plugin with `MenuOpen`, and the rebuilt menu is shown from the `RunDone` handler. On Linux the menu opens normally and `refreshOnOpen is unsupported with native menus on Linux` is logged once per plugin.

## 13. Planned features (unscheduled)

None of these is scheduled. The set, priority and order are decided by the user after M1. Mechanisms marked open must not be assumed.

### Rich formatting in the dropdown

`color`, `sfcolor*`, `font`, `size`, `md`, `tooltip` and `badge` are parsed and preserved but native `muda` menus cannot render them on any platform. Rendering requires a non-native dropdown or platform-specific attributed/owner-drawn menus. Mechanism open. Not in M1 because it replaces the native menu stack.

### Rich dropdown / webview

An alternative dropdown that can render rich formatting. Constraints: WebKitGTK 4.1 on Linux, WebView2 on Windows, WKWebView on macOS. A tray-anchored popup cannot be positioned with standard Wayland protocols; candidates are XWayland positioning, wlr-layer-shell where supported, or a compositor-placed window. Mechanism open.

### Embedded `webview=true` windows

M1 opens the URL in the system browser. A later implementation opens it in an embedded webview with `webvieww`, `webviewh` and `zoom`. Depends on the webview stack above.

### Variables editing form

M1 edits `<plugin>.vars.json` with the OS default editor. A form must support string, number, boolean and select variables with validation. UI mechanism open.

### Cron scheduling

`<swiftbar.schedule>` is parsed and ignored; M1 schedules from filename intervals only. A future implementation needs a cron-expression parser and integration with the existing scheduler; multiple schedules are separated by `|`.

### Configuration UI

M1 is configured by TOML only. A settings surface is wanted; mechanism open (native menu items, a webview form, or a separate window).

### Streamable plugins

`<swiftbar.type>streamable</swiftbar.type>` and `~~~` framing are recognised, but M1 runs the plugin once as a standard plugin. A future implementation needs a long-lived child and frame reset.

### Terminal launching

`terminal=true` runs headless in M1. A future implementation needs per-OS terminal detection: macOS `open -a Terminal`, Linux `$TERMINAL`/`x-terminal-emulator`, Windows `wt`/`cmd /k`.

### Global hotkeys

`shortcut=` is parsed but not registered. Candidate dependency: `global-hotkey`.

### URL scheme, ephemeral plugins, notifications API

None in M1. Requires per-OS scheme registration and an ephemeral plugin store.

### Native-menu badge and ANSI colour

Badge is not rendered in M1; ANSI is stripped and native menus cannot show the original attributed text. Requires platform-specific menu-item rendering.

### Long tail

`fold`, `alternate`, `stdin`, `persistentWebView`, `sfconfig`, `sfvalue`, `dropTypes` and `alwaysVisible` are recognised but not committed. Sleep/wake timestamps, a preferences UI, a plugin repository and translations are likewise not committed.

## 14. Configuration and data locations

Config path: `--config`, else `dirs::config_dir()/trayscripter/config.toml` (`~/Library/Application Support/trayscripter/config.toml` on macOS, `%APPDATA%\trayscripter\config.toml` on Windows). A missing file means defaults and is not created. A leading `~/` or `$HOME/` in paths is expanded.

```toml
plugin_dirs = []
timeout_secs = 120
auto_chmod = true
log_level = "info"
tray_scale = 1.0
always_show_app_tray = false
shell = ""
windows_bash = ""
overrides = []
```

`always_show_app_tray` defaults to `false` (sentinel only when no plugin tray is visible); `true` keeps the app-level tray visible permanently. `plugin_dirs` defaults to the platform plugin directory: `~/Library/Application Support/trayscripter/Plugins` on macOS, `$XDG_DATA_HOME/trayscripter/Plugins` on Linux, `%LOCALAPPDATA%\trayscripter\Plugins` on Windows. An override is `{ path = "<glob>", enabled = <bool> }`; the glob is matched against the canonical plugin path and against the path relative to its plugin root.

Data locations: state and per-plugin data under the application data root (`dirs::data_dir()`, or `dirs::data_local_dir()` on Windows), cache under `dirs::cache_dir()`, vars at `<entry>.vars.json` or `<bundle>.vars.json`, and logs at `<data>/trayscripter/logs/trayscripter.log` on Windows release builds.

## 15. Platform matrix

| OS | Tray backend | Menu backend | Execution | Known limitations |
|---|---|---|---|---|
| Linux | StatusNotifierItem via `tray-icon` feature `ksni` | `muda` snapshot exported as ksni DBusMenu (no GTK) | login shell | `refreshOnOpen` and accelerators are unsupported; tray popup position depends on the StatusNotifier host |
| macOS | `NSStatusItem` via `tray-icon` | `muda` (AppKit) | login shell | title and image are native; rich formatting unavailable |
| Windows | `Shell_NotifyIcon` via `tray-icon` | `muda` (Win32) | shebang, else `windows_bash` | requires a configured `windows_bash` for scripts without a runnable shebang; batch shebang interpreters run through `cmd /C` |

No libappindicator or GTK tray dependency is used. Phosphor fonts are bundled on all platforms.

## 16. Testing and verification

Test layers:

- Unit tests inside modules for pure helpers (parameter tokeniser, interval parsing, due-time arithmetic, OS-version parsing, click policy, text truncation).
- Integration tests in `tests/` for parsing, parameters, metadata, discovery, runner, scheduler, icons, tray rendering and menus.
- Fixtures in `testdata/plugins/` for manual desktop verification and CLI checks.

Commands: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo run -- --dump <plugin>`, `cargo run -- --render-tray <plugin> --out <png>`, and a manual desktop run.

Testing policy: there is no fixed coverage target. Non-trivial behaviour is tested with normal, error and edge cases where meaningful; trivial getters, setters and shorthands are exempt. Interfaces are designed testable with pure functions; the process spawner is isolated in `runner`/`menu::action`, and OS openers live in `platform`. Automated tests never require a display, network, elevated privileges or multi-second sleeps. Manual verification covers tray and menu surfaces that cannot be automated headlessly.

## 17. Known limitations and deferred features

See the feature-status table in section 3. In summary: rich formatting, rich/webview dropdowns, embedded webview windows, variables forms, cron schedules, a configuration UI, streamable plugins, terminal launching, global hotkeys, URL schemes, ephemeral plugins and notifications are planned but unscheduled. Native badge and ANSI colours, the long-tail parameters, sleep/wake timestamps, a preferences UI, a plugin repository and translations are deferred. Shortcuts plugins and binary-plugin xattrs are not supported.

## 18. Decision log

| Date | Decision | Reason | Approved by user |
|---|---|---|---|
| 2026-11-04 | Native `muda` menus for M1 | Only cross-platform menu stack that needs no webview | plan approval |
| 2026-11-04 | KSNI-only Linux tray backend | Avoids libappindicator/GTK tray dependency | plan approval |
| 2026-11-04 | macOS native title; Linux/Windows pixmap title | Native status titles do not exist off macOS | plan approval |
| 2026-11-04 | Bundled Phosphor fonts with SF-name aliases | Cross-platform symbols without platform assets | plan approval |
| 2026-11-04 | Windows: shebang then `windows_bash`, no shims | Scripts own their interpreter; no compatibility layer | plan approval |
| 2026-11-04 | App-level sentinel tray; `always_show_app_tray` makes it permanent | Prevented zero-plugin/all-disabled dead ends; user selected sentinel default with optional always-on | user approval (fix pass) |
| 2026-11-04 | Inline and filled symbols are preserved and rendered in Linux/Windows pixmaps | Multi-symbol titles lost content; user selected full inline rendering | user approval (fix pass) |
| 2026-11-04 | Windows plugin data/state use `%LOCALAPPDATA%` | Matches the default plugin folder and plan | user approval (fix pass) |
| 2026-11-04 | About is an actionable normal menu item; Linux accelerators documented as unsupported | Predefined About and accelerators were inert under the ksni snapshot; user selected actionable About and documentation | user approval (fix pass) |
| 2026-11-04 | M1 accepted; feature rows moved to `implemented` | User accepted the milestone after implementation, tests, adversarial reviews and a headless Linux tray run | user acceptance |
