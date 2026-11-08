# trayscripter architecture

> This document is the ground truth for how trayscripter is built. Implementation follows it. Changing its design, scope, milestone order or status (other than marking a verified feature `implemented`) requires the user's approval. If the code and this document diverge, work stops and the user is consulted.

## 1. Purpose and scope

trayscripter runs SwiftBar, xbar and BitBar plugins unchanged and presents their output as native system-tray icons and dropdown menus on Linux, macOS and Windows. It reproduces the reference implementations' plugin discovery, output grammar, metadata, variables and action semantics. It does not add compatibility shims around plugin scripts: the script's shebang, interpreter and environment are the plugin author's responsibility. The M1 deliverable is a native tray application with a native menu; rich rendering and the other features listed in section 13 are planned but unscheduled.

## 2. Milestones

| Milestone | Scope | State |
|---|---|---|
| M1 — native tray app | Discovery, parser, metadata, variables, runner, scheduler, tray, native menus, actions, packaging, process documents | accepted |
| M2 — configuration UI and terminal launching | Native egui window, control protocol, central log file, plugin add/remove/disable/enable, parser diagnostics, raw output and log views, `terminal=true` launching through a command template | accepted |
| M3 — plugin runtime, variables form, hotkeys | Cron schedules, streamable plugins, editable variables form, global hotkeys | in progress |
| M4 — webview windows and the rich menu renderer | Styled text spans, rich menu surface, embedded `webview=true` windows, `menu_renderer`/`menu_backdrop` configuration, inspection commands | awaiting review |
| Later milestones | Not defined or scheduled | — |

Milestone states are `in progress`, `awaiting review`, `awaiting acceptance`, `accepted`. A milestone moves to `awaiting review` at hand-off, to `awaiting acceptance` after the review phase passes, and to `accepted` after the user accepts. Features outside the current milestone are `planned (unscheduled)` and carry no milestone.

## 3. Feature status

Status vocabulary: `implemented`, `planned`, `deferred`, `not supported`.

| Feature | Status | Milestone | Verification |
|---|---|---|---|
| Output parsing: header/body split, `---`, `--` nesting, parameter tokeniser, quoting | implemented | M1 | `cargo test --test parse --test params` |
| Discovery: plugin dirs, `.swiftbarignore`, hidden files, `.off`/`.disabled`, bundles, symlink cycles | implemented | M1 | `cargo test --test discovery` |
| Plugin lifecycle: add to the managed directory, disable/enable by `.disabled` suffix from menus and the window, permanent remove, disabled listing, legacy `state.json` migration | implemented | M2 | `cargo test --test lifecycle --test menu` |
| Parser diagnostics: unterminated quotes, missing `=`, empty keys, invalid or negative `length`, indentation jumps, with 1-based line numbers | implemented | M2 | `cargo test --test parse --test dump` |
| Central log file on every platform, session ring buffer, plugin-scoped log records | implemented | M2 | `cargo test --test logging` |
| Configuration UI: native egui window, `Plugins`/`Settings`/`Logs` tabs, forms for every configuration field, raw output, diagnostics, logs, tray preview | implemented | M2 | `cargo test --test cli`; manual desktop run |
| Loopback control protocol between the tray app and the UI process | implemented | M2 | `cargo test` (unit tests in `control`) |
| `terminal=true` launching through the `terminal` command template | implemented | M2 | `cargo test` (unit tests in `terminal`); manual desktop run |
| Interval parsing from file/bundle names (minimum across components) | implemented | M1 | `cargo test --test discovery` |
| Metadata tags `<xbar.*>`, `<swiftbar.*>` | implemented | M1 | `cargo test --test metadata` |
| `<xbar.var>`/`<swiftbar.var>` declarations, defaults, vars file, environment precedence | implemented | M1 | `cargo test --test metadata` |
| Metadata prefixes `xbar.`, `swiftbar.` and `trayscripter.` are interchangeable; `refreshOnOpen` and `refreshDelay` menu-open behaviour | implemented | M2 | `cargo test --test metadata --lib` |
| Runner: Unix login shell, Windows shebang/`windows_bash`, environment contract, timeout, output caps | implemented | M1 | `cargo test --test runner` |
| Scheduler: intervals, cycle tick, refresh reasons, disable/enable, theme polling | implemented | M1 | `cargo test --test scheduler` |
| Native menus: order, IDs, item mapping, checkmarks, icons, accelerators | implemented | M1 | `cargo test --test menu` |
| Actions: `href`, `bash`/`shell`, `paramN`, `stdin=` for streamable plugins, `refresh`, `terminal=false`, `webview=true` external fallback | implemented | M1 | `cargo test --test menu --lib` |
| Tray: one icon per plugin, macOS native title, Linux/Windows pixmap title, tooltips, error state | implemented | M1 | `cargo test --test tray_render`; manual desktop run |
| App-level tray: sentinel when no plugin icon is visible, optional always-on, global Refresh/Quit, plugin Disable list and Manage window entry | implemented | M1 | `cargo test --test menu`; manual desktop run |
| Phosphor symbol table, SF-name aliases, image/templateImage decoding | implemented | M1 | `cargo test --test icons` |
| Packaging: Nix flake, home-manager module, GitHub release workflow | implemented | M1 | file inspection; user-run Nix checks |
| Styled text spans: ANSI colours, markdown emphasis, symbol and emoji tokens, `length` truncation | implemented | M4 | `cargo test --test parse --test dump` |
| `color`, `sfcolor*`, `font`, `size`, `md`, `tooltip`, `badge` | implemented | M4 | rendered by the webview popup; native menus ignore them |
| Rich dropdown / webview popup (`menu_renderer = "auto"`) | implemented | M4 | `cargo test --test menu --lib`; `--render-menu`; X11 harness in `docs/development-environment.md` |
| Embedded `webview=true` windows (`webvieww`, `webviewh`, `zoom`, `persistentWebView`) | implemented | M4 | `cargo test --lib`; `--webview` harness in `docs/development-environment.md` |
| Variables editing form: one control per declared variable (string, number, boolean, select), inline validation, `Save variables` writes the vars file through the control protocol and reruns the plugin | implemented | M3 | `cargo test`; manual desktop run |
| Cron scheduling: `<swiftbar.schedule>` five-field expressions with `\|` alternatives, next occurrence in local time, filename interval as fallback | implemented | M3 | `cargo test --lib --test scheduler` |
| Configuration UI | implemented | M2 | native egui window in a separate process |
| Streamable plugins: `<swiftbar.type>streamable</swiftbar.type>`, one long-lived child, `~~~` frame separators, `stdin=` writes | implemented | M3 | `cargo test --lib --test stream` (Unix only); manual desktop run |
| Terminal launching (`terminal=true`) | implemented | M2 | command template with `{script}`/`{cwd}`; falls back to headless |
| Global hotkeys: `shortcut=` registered through `global-hotkey`, performing the same action as a click | implemented | M3 | `cargo test --lib --test menu`; manual desktop run |
| URL scheme, ephemeral plugins, notifications API | planned | unscheduled | none in M1 |
| Native-menu badge and ANSI colours | deferred | — | native menus render none of it; the webview popup does |
| `fold`, `alternate`, `sfconfig`, `sfvalue`, `dropTypes`, `alwaysVisible` | deferred | — | parsed or ignored |
| Sleep/wake timestamps, preferences UI, plugin repository, translations | deferred | — | none |
| Shortcuts plugins, binary-plugin xattrs | not supported | — | outside the compatibility target |

## 4. Process invariants

- `ARCHITECTURE.md` is the ground truth. The user is the only authority for changing it.
- Implementation follows the architecture exactly. A needed mechanism, structure, API, name or scope change stops work and is presented to the user before it is made.
- Divergence between code and architecture is a process breach, reported immediately.
- Milestones proceed in order and finish only after implementation, tests, a separate review pass, resolution of every finding, and the user's acceptance.
- Problems are never ignored or suppressed. They are reproduced, explained, fixed at the root, guarded where practical, and recorded in `PROBLEMS.md`. Fixed entries are removed after the implementer and a second reviewer (adversarial reviewer or user) acknowledge them; `PROBLEMS.md` is empty at milestone completion.
- The AI may write code, tests, documentation and reviews and run local builds/tests. It must not commit, push, publish, deploy or contact anyone; those actions go through the user.

Snapshots are bounded: stdout/stderr to 32 KiB per stream, every rendered string and log message to 1 024 characters, every collection to 2 000 entries and inline symbols to 4 096 across the whole payload, so the size does not depend on what a plugin printed. Responses have their own 64 MiB read limit, separate from the 4 MiB request limit, and a response that would still exceed it is replaced by a plain error rather than sent truncated.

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
        menu::model ──► menu::to_native ──► TrayIcon::set_menu
                    │
                    └──► menu::html ──► webview popup (rich rows)
                    │
              action ids ──► menu::action
```

`App::new` and every reload first create any missing plugin directory with `plugin::ensure_plugin_dirs` (owner-only, logged at info), so the default directory exists instead of being reported as missing. Discovery then reads the configured plugin roots. For each enabled plugin the scheduler starts a run on a worker thread. The runner executes the plugin, captures stdout/stderr and returns a `RunResult`. The parser turns stdout into header lines and a body tree. The tray presenter renders the current header line, and the menu builder converts the header and body into a native `muda` menu. Actions are dispatched by menu-item id back to the owning plugin.

All plugin runs happen on worker threads; results reach the UI thread through a `tao` `EventLoopProxy`. The UI thread owns every `TrayIcon` and `Menu`.

The configuration window is a second process, because `eframe` cannot share the `tao` event loop. The tray process binds a loopback JSON control server and writes `ui-endpoint.json` with the address and a random token. `Settings` spawns the same executable with `--ui --endpoint <file> --ui-tab settings`; if a window is already registered it is raised instead, and `Quit` asks it to close, so at most one window exists and none outlives the tray app; the window polls snapshots over a fresh TCP connection and sends commands back, which the event loop executes as `UserEvent::Control`. No webview and no HTTP framework are involved.

Parsing, interval arithmetic, due-time computation, menu mapping and pixmap rendering are pure functions over plain data. The process spawner is behind the runner/action modules, and the OS URL opener is isolated in `platform`; automated tests need no display, network, privileges or multi-second sleeps.

## 6. Modules and responsibilities

| Path | Responsibility |
|---|---|
| `main.rs` | Logging initialisation, CLI dispatch, event-loop start. |
| `cli.rs` | Hand-parsed flags and one-shot subcommands. |
| `config.rs` | `Config`, defaults, platform paths, path expansion, overrides. |
| `model.rs` | `Params`, `MenuLine`, `Span`, `Item`, `Output` and action helpers. |
| `parse.rs` | Output splitting, parameter tokeniser, body tree, span pipeline. |
| `metadata.rs` | `<xbar.*>`/`<swiftbar.*>` metadata, variable declarations, vars files. |
| `plugin.rs` | Discovery, ids, intervals, bundles, ignore rules, add/remove/disable/enable, legacy state migration. |
| `fsutil.rs` | Private directory/file creation helpers. |
| `runner.rs` | Process construction, environment, timeout, output capture. |
| `stream.rs` | Long-lived child of a streamable plugin, `~~~` framing, stdin slot. |
| `scheduler.rs` | Per-plugin state machine, due-time arithmetic and cron integration. |
| `cron.rs` | `<swiftbar.schedule>` parser and next-occurrence search. |
| `theme.rs` | Light/dark detection and theme text colours. |
| `icons.rs` | Phosphor map, alias table, glyph rasterisation, image decoding. |
| `tray/mod.rs` | The tray icon of one plugin and of the app: platform split, click events, visibility and tooltip. |
| `tray/render.rs` | Header line to RGBA tray icon, at one size or a set of sizes. |
| `tray/sni.rs` | Linux `StatusNotifierItem`: the item itself, its pixmap set and its published menu. |
| `menu/mod.rs` | Menu model (pure data), row styling and its native conversion, plus id mapping. |
| `menu/html.rs` | Menu model to the transparent surface's HTML: panels, rows, page script. |
| `menu/action.rs` | Action pipeline. |
| `webview.rs` | `webview=true` document requests, menu popup windows, `tao`/`wry` plumbing, placement arithmetic. |
| `hotkey.rs` | Global `shortcut=` chord parsing, registration and lookup. |
| `app.rs` | `UserEvent`, event-loop wiring, dispatch, snapshots, control commands, plugin reload. |
| `control.rs` | Control protocol DTOs, endpoint file, loopback server, UI launcher. |
| `logging.rs` | `log` backend, central append-only log file, session ring buffer, plugin-scoped records. |
| `terminal.rs` | Action script generation and terminal command templates. |
| `ui.rs` | Native egui configuration window. |
| `platform/mod.rs` | `cfg` dispatch for OS-specific operations. |
| `platform/unix.rs` | `xdg-open`, OS version, terminal default. |
| `platform/macos.rs` | URL opening, OS version, terminal default. |
| `platform/windows.rs` | URL opening, OS version, interpreter lookup, terminal default. |
| `build.rs` | Build-time Phosphor CSS to name/codepoint table. |
| `testdata/plugins/` | Fixtures used by tests and manual verification. |
| `tests/` | Integration tests. |

## 7. Plugin discovery and identity

Plugin roots come from `plugin_dirs`, or `--plugin-dir` when supplied. Each root is walked depth-first with `read_dir`. Entries whose file name starts with `.` are skipped. Symlinks are followed, and a `HashSet` of canonical paths breaks cycles and deduplicates.

A `.swiftbarignore` file in a plugin root contains one `globset::Glob` per line; blank lines and lines starting with `#` are ignored. Patterns match the path relative to that plugin root using `/` separators; matching entries are skipped with their subtree.

An entry whose file name ends in `.disabled` is skipped before the file/directory branch, so a disabled bundle is never traversed.

A root that cannot be resolved because it does not exist holds no plugins and is skipped at debug level; other resolution errors are warnings. Discovery never creates directories.

A file is a plugin when it is not a directory, does not end in `.vars.json`, and does not end in `.off` or `.disabled`. On Unix, when `auto_chmod` is true and a regular file has no execute bit, its mode is set to `0o755`; failure is logged and the plugin still loads. Symlinks are followed for discovery but their targets are never chmodded. A directory ending in `.swiftbar` is a bundled plugin; its entry is the first non-hidden file named `plugin.*` in sorted order, and its working directory is the bundle. A bundle without an entry is logged as `bundle has no plugin.* entry` and skipped.

`Plugin::id` is the canonical absolute path of the entry file, or of the bundle for a bundle. `Plugin::name` is the first dot-separated component of the file or bundle name. The identity hash used for autosave names and data directories is FNV-1a 64 of `id`, formatted as 8 lowercase hexadecimal characters.

`add_plugin` keeps the picked file name even when the selection is a symlink, because the refresh interval lives in that name and canonicalising first would copy the target's name. A file dialog that resolves the symlink before handing the path over yields the target's name; that is accepted rather than guessed at. `disable_plugin` and `enable_plugin` only ever add or strip the `.disabled` suffix, and `remove_plugin` deletes; none of them rename a plugin to anything else.

### Plugin lifecycle

`plugin_dirs` keeps its order, and the first entry is the managed plugin directory. `Config::normalize` inserts the platform default when the list is empty, so a managed directory always exists; `--plugin-dir` replaces the list for the running process and its first entry is managed. A command-line override is never written back: the tray process keeps the file's value (command-line directories apply to one-shot CLI commands and to this run only), `App::file_plugin_dirs` is what the window edits and what `save_config` writes, and the override is re-applied to the running configuration afterwards.

`add_plugin(path, dirs, auto_chmod)` canonicalises the selection and requires a regular file whose name does not end in `.vars.json`, `.off` or `.disabled`. A file already under a configured root is returned unchanged. Otherwise it is copied into the first configured directory (created owner-only) as `plugin already exists: <target>` when the name is taken, and made executable on Unix when `auto_chmod` is set. `remove_plugin` deletes a file or a bundle directory and refuses any path outside the configured roots. `disable_plugin` renames a file or bundle to `<name>.disabled` and `enable_plugin` strips exactly one `.disabled` suffix; both refuse paths outside the roots and existing targets. `discover_disabled` walks the same roots with the same hidden-file and `.swiftbarignore` rules, collecting `.disabled` entries without descending into them; the reported name is the file name without the suffix, up to the first dot.

`state.json` is no longer maintained. On the first start, `migrate_legacy_disabled` reads `<data>/trayscripter/state.json`, renames each listed plugin that still exists to its `.disabled` name, logs failures, removes the file and writes a `state-migrated` marker beside it. The marker is what makes the migration one-shot: a file re-created later is ignored, so no process can drive renames after the first start.

Inputs are bounded: a plugin file is read up to 256 KiB for its metadata tags (the rest is never needed), `vars.json` and the legacy state file up to 1 MiB, `.swiftbarignore` up to 64 KiB, and the Windows shebang reader up to 4 KiB. `vars.json` must be a regular file, so a FIFO or device cannot block or exhaust a read. A plugin directory is not a place to keep large assets.

An interval is parsed from every dot-separated component after the first of the file or bundle name. Components matching `^(\d+)(ms|s|m|h|d)$` are parsed to a duration, and the minimum is kept. A plugin without an interval runs once at startup and afterwards only on manual refresh — unless it declares a schedule.

`<swiftbar.schedule>` holds one or more five-field cron expressions separated by `|`. A plugin with at least one valid expression runs on the earliest next occurrence in local time, with Vixie semantics: `*`, `?` in the day fields, numbers, three-letter month (`JAN`..`DEC`) and weekday (`SUN`..`SAT`) names, comma lists, ranges and `/step`; `0` and `7` are both Sunday. The two day fields follow Vixie's `DOM_STAR`/`DOW_STAR` rule: when either raw field starts with `*` — which includes `*/2` — both day fields must match, and when neither does, either may. Expressions are searched 2922 days ahead, enough for the February 29 that falls between 2096 and 2104. Invalid expressions are logged once and the valid ones still apply; the filename interval is used only when no expression yields a next occurrence. The next occurrence is computed in the UTC offset in force at the previous run, so an occurrence on the other side of a DST transition fires up to an hour early or late; the following run uses the new offset, so the error does not accumulate. Plugins are sorted by `(name.to_lowercase(), id)`.

## 8. Plugin output grammar

The output is normalised by replacing `\r\n` with `\n`, splitting on `\n`, and stripping one trailing `\r` from each line.

The first line whose trimmed text is exactly `---` splits header from body and is dropped. If there is no such line, every line is header and the body is empty.

Every header line is parsed into a `MenuLine`. Empty header lines are dropped unless they carry parameters.

The body uses a stack equivalent to SwiftBar's `MenuItemNode::buildMenuTree` and xbar's `ancestorItems`. `parse_line` counts leading `--` pairs (`----` is level 2). After stripping them, a line whose trimmed text is `---` is a separator at that level. While the stack top has a level greater than or equal to the new level it is popped; the node is appended to the new top and pushed. Nodes whose `dropdown` parameter is `false` are dropped together with their subtree.

`parse_line` splits the line at the first `|`. Everything before is the title, untrimmed. Everything after is tokenised.

The tokeniser skips spaces and tabs, reads a key up to `=` (allowing spaces before the sign), lowercases and trims it, and stops parsing entirely when no `=` remains. After `=` it skips spaces. A value starting with `"` or `'` is read to the matching unescaped quote, preserving backslash and the following character verbatim; otherwise the value runs to the next space or tab. Every key is stored, including unknown keys.

Metadata tags accept the `xbar.`, `swiftbar.` and `trayscripter.` prefixes interchangeably; the prefix only has to match its own closing tag, so a plugin can use whichever flavour it was written for. Tag names are matched case-insensitively, and the values use the reference names (`refreshOnOpen`, `hideLastUpdated`, …).

`Params` provides `get`, `bool` (case-insensitive `true`/`false`, invalid falls back to the default), `int`, `f32` and `args()` (`paramN` sorted numerically for `N >= 1`).

Parameter defaults: `dropdown=true`, `trim=true`, `emojize=true`, `symbolize=true`, `ansi=false`, `terminal=true`, `refresh=false`, `alternate=false`, `checked=false`, `disabled=false`.

The title text pipeline runs in this order:

1. `ansi=true`: SGR escapes are parsed; the plain text form strips them.
2. `md=true`: `**`, `*` and `` ` `` delimiters are removed, inner text kept.
3. `symbolize=true`: every `:name:` that `icons::resolve` knows is replaced. Unresolved tokens stay literal. The first resolved token becomes the leading item icon; later resolved tokens are recorded with their character offsets for the Linux/Windows pixmap and removed from native-menu text. Filled variants keep their fill flag.
4. `emojize=true`: `:shortcode:` tokens known to `emojis::get_by_shortcode` are replaced.
5. `trim=true`: the text is trimmed.
6. `length=N`: the text is truncated to N `char`s plus `U+2026`; the untruncated text becomes the tooltip when no `tooltip` parameter is present.

A body item with no action and no children is rendered disabled. Callers use `model::has_action`.

`Output.diagnostics` carries parser warnings with 1-based line numbers in the original stdout: header lines count from 1, body lines continue after the `---` line (`split_index + 2 + body_offset`). The parsed result is unchanged by a diagnostic. Reported cases are `parameter {key:?} has no '='`, `empty parameter key`, `unterminated quoted value for {key:?}`, `length is not an integer: {value}`, `length must not be negative: {value}`, and `body indentation jumps from level {previous} to {level}` (previous starts at 0). Output without `---` is valid and produces no diagnostics.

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

Data lives in the application data root: `dirs::data_dir()` on Unix/macOS and `dirs::data_local_dir()` on Windows, under `trayscripter/plugin-data/{fnv8}`. Cache lives in `dirs::cache_dir()/trayscripter/plugin-cache/{fnv8}`. Both directories are created before each run with owner-only permissions on Unix; on Windows they inherit the per-user profile ACL. On macOS these are under `~/Library/Application Support` and `~/Library/Caches`; on Windows both are under `%LOCALAPPDATA%`.

stdout is capped at 1,048,576 bytes and stderr at 65,536 bytes; a truncated stdout buffer appends `\n…` and logs a warning. The child is spawned with a process group on Unix, its PID is stored in a shared slot keyed by the run sequence, and it is polled every 50 ms until `timeout_secs`. On timeout the process tree is killed (`kill(-pid, SIGKILL)` on Unix, `taskkill /PID <pid> /T /F` on Windows) and `timed_out` is set. Reader threads deliver capped buffers over channels; after exit the runner waits at most 500 ms per stream so a descendant holding stdout cannot block `RunDone`. Output is decoded as UTF-8 lossily.

A non-zero exit status or a timeout is an error. Exit zero with empty stdout hides the plugin. Otherwise the run is a success.

### Streamable plugins

`<swiftbar.type>streamable</swiftbar.type>` starts one long-lived child per run instead of one short-lived process. Its stdout is split on lines whose trimmed text is exactly `~~~`: every frame goes through the normal parser and replaces the tray icon and menu without restarting the process, and the child keeps its stdin.

No timeout applies. A frame, or a single line without a terminator, larger than 1 MiB is truncated with a warning, so an unterminated stream cannot grow without bound; stderr is captured up to 64 KiB, drained after the child exits, and reported when the stream ends. A stream is never restarted automatically: an unexpected exit sets the plugin error and keeps the last frame, and the next due time is cleared. `Refresh` or `Restart` kills the process group and starts a new stream, and a descendant that keeps the output pipe open after the child exits is killed. `stdin=<text>` in a menu item writes the text plus a trailing newline to the running child — taken out of its slot for the duration of the write, so a blocked write cannot stall the event loop — and warns when the plugin is not streaming. `useTrailingStreamSeparator` is not distinguished: frames always end at `~~~`, and bytes left at exit are flushed as a final frame.

## 10. Scheduling and state

`PluginState` holds the plugin, last `Output`, error, running flag, child handle slot, cancellation flag, next due time, current header index and enabled flag.

At startup the legacy `state.json` is migrated to `.disabled` file names (section 7) and then removed; disabled plugins are absent from discovery, so every discovered plugin is enabled. Discovery then starts a `FirstLaunch` run for every plugin.

After a run, `next_due` is the earliest cron occurrence declared by the plugin; when no expression yields one it is `now + interval` when an interval exists, otherwise `None`. A stream clears `next_due` when it ends.

`refreshOnOpen` (the SwiftBar tag, `true` on click) runs the plugin before the menu is presented, so the menu is built from fresh output and the full interval starts again. Opening a menu also applies `refreshDelay`: a plugin that declares `refreshDelay` seconds has its next due time moved to `now + delay` when the refresh would land sooner, so a refresh does not replace — and close — the menu right after it opens. A scheduled plugin is never postponed this way: a cron occurrence is a fixed point in time and there is no interval that could cap the wait. The postponed wait is capped at one interval past the last run, so opening the menu repeatedly cannot starve a plugin. `refreshDelay` is skipped when `refreshOnOpen` triggered a run, because that run already reset the interval; it is accepted on every platform, while `refreshOnOpen` still needs a menu the app presents itself (macOS and Windows). The event loop waits until the earliest of the next due time, the next cycle tick and the next theme poll.

Refresh reasons: `FirstLaunch` at startup, `Schedule` from the timer, `Manual` from the menu, `MenuOpen` when `refreshOnOpen` is set and the menu is opened.

A manual refresh or a schedule tick while a plugin is running cancels and kills the current child through the child slot and starts the new run.

A plugin reload — after add, remove, enable, disable or a configuration save — kills every child, increments every run sequence so late `RunDone` events are ignored, drops all trays and action ids, rediscovers the configured roots, and rebuilds the trays. A plugin that still exists keeps its output, error, run history and header index; a new plugin starts empty. Every plugin then starts a `Manual` run.

After `RunDone` the output or error is stored, the output is parsed, and the tray and menu are updated. `PluginState.last_run` keeps the raw stdout and stderr, exit status, timeout and truncation flags, the refresh reason and the finish time in Unix epoch milliseconds; `last_updated` and `next_due` stay `Instant` values and are converted to wall-clock milliseconds only when a snapshot is taken.

The event loop runs a 1-second tick thread for due plugins and uses `ControlFlow::WaitUntil` for the next deadline. Every 5 seconds the header index advances modulo the number of header lines when there is more than one; trays and the app-level sentinel visibility are refreshed. A theme change also rebuilds menus so theme-dependent icons update. Disabling from a menu renames the plugin file to `<name>.disabled` and reloads; enabling happens in the configuration window and reverses the rename.

`theme::current()` wraps `dark_light::detect()`; `Unspecified` maps to `Light`. The theme is polled every 5 seconds; a change rebuilds menus and re-renders tray icons. `Theme::text_color()` supplies the monochrome colour.

## 11. Tray rendering

There is one `TrayIcon` per plugin, built with the plugin id, a tooltip and a menu. An additional app-level tray is shown when no plugin tray is visible, or always when `always_show_app_tray` is set; it exposes the same application items as the `trayscripter` submenu of a plugin menu. Its status icon is the gear glyph alone — no title text on macOS and no text in the Linux/Windows pixmap — with the tooltip `trayscripter`.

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

Menu construction is split in two. `menu::model` / `menu::app_model` decide what the menu contains and return a `MenuModel`: plain nodes with text, id, enabled/checked flags, an already-decoded icon image and accelerator, plus the id-to-action map. `to_native` turns that model into `muda` widgets. The split exists because `muda` may only create menus on the main thread on macOS: the model is pure data, so menu tests run on any thread of any platform, and the conversion happens where the event loop runs. A fresh `Menu` is installed when its content changed: on the click that is about to present it (macOS, Windows), or immediately (Linux).

Menu order:

1. every header line after the first as an item (unless `dropdown=false`); the first line is the tray icon and is not repeated in the menu, and no separator is inserted between the remaining header lines and the body;
2. the body tree;
3. a separator, only when at least one row precedes the built-ins;
4. built-in rows: `Refresh`; a `Variables` submenu when variables exist; error details when in the error state; an actionable `About {title}` item when metadata title/version/desc exist and `hideAbout` is false; `Disable {name}` unless `hideDisablePlugin`; a disabled `Last updated HH:MM:SS` row in the user's timezone unless `hideLastUpdated`;
5. a `trayscripter` submenu carrying the application items described below.

The application items are shared by every menu. `menu::trayscripter_items` builds `Refresh all`, `Settings` when the control server is running, a `Plugins` submenu, a separator and `Quit trayscripter`; `menu::build_app_menu` puts them under a disabled `trayscripter` title row for the app-level tray, and `menu::model` nests them as the `trayscripter` submenu of every plugin menu.

The `Plugins` submenu lists one submenu per enabled plugin — `Refresh` and `Disable {name}` unless `hideDisablePlugin` — then, after a separator, one `Enable {name}` row per disabled plugin. Neither list repeats the application items, so there is no recursion. `Disable {name}` renames the plugin file to `<name>.disabled` and reloads; `Enable {name}` strips the suffix and reloads; the window performs the same two operations. `Settings` opens the configuration window on the `Settings` tab (`--ui-tab settings`).

The disabled list is discovered once at startup, on every reload and on the five-second cycle tick, and cached in `App`, so building menus and answering snapshots never walks the plugin directories.

Actions for the application items keep stable ids across menus (`app:refresh`, `app:manage`, `app:quit`, `app:refresh:{index}`, `app:disable:{index}`, `app:enable:{path}`), so a menu built for one plugin can drive every plugin.

Menu updates are lazy where the platform allows it. On macOS and Windows the app presents menus itself: `tray::PRESENT_MENUS_OURSELVES` disables the platform's own menu-on-click, the click handler installs the pending content and then calls `TrayIcon::show_menu` (`show_plugin_menu`, `show_app_menu`). A run completion, theme change, disabled-list change or configuration reload therefore only *marks* a menu stale, and the installed menu is replaced at most once per click, from the handler that is about to present it — a menu is never replaced while it is open, without needing to know whether it is. `refreshOnOpen` presents the menu from the run handler and applies the pending content first.

On Linux the host (the StatusNotifier host) owns presentation: the item itself is ours (`tray/sni.rs`), so `PRESENT_MENUS_OURSELVES` is false there and changes are installed immediately; a host that supports `AboutToShow` reports the open through `menu_about_to_show`, which is handled as a click. There is no popup in our process to replace: `set_menu` swaps a snapshot handle and ksni emits `com.canonical.dbusmenu.LayoutUpdated`, which the host's `DbusmenuGtkMenu` applies to its live menu (waybar 0.9.24 creates the menu once and never rebuilds it). Refreshing therefore updates an open menu in place rather than dismissing it; whether a structural change is relaid out or the popup is dismissed is host and GTK-version behaviour. `refreshDelay` remains useful there to keep the content stable while it is read.

Signatures avoid needless work in both modes: `App::app_menu_signature` covers the plugin set, their names and enabled flags, the disabled list, `always_show_app_tray` and whether the control server exists — no clock. `menu::plugin_menu_signature` covers theme, the plugin's parsed output, error, metadata flags, the rendered `Last updated` stamp and the shared application items. A click that finds no change installs nothing.

`Last updated` shows a fixed wall-clock time (`HH:MM:SS` in the user's timezone) taken from `last_run.finished_ms` rather than a relative age. An age would change on every tick and force periodic menu replacement; a stamp stays true without one. The configuration window shows relative ages live in the plugin `Status` tab. No menu currently carries time-relative content, so nothing on a timer closes a menu.

### Rich menus: the webview renderer

A menu that carries formatting the native widgets cannot draw (`color`, `sfcolor*`, `font`, `size`, `md`, `ansi`, `badge`, `tooltip`, a styled span) is rendered as HTML and shown in a borderless `wry` popup instead, when `menu_renderer = "auto"` (the default), the build has the `webview` feature, and the platform can place a window: macOS and Windows, or a Linux session with `DISPLAY` set and `WAYLAND_DISPLAY` unset (an X11 session or an XWayland-hosted client). `menu_renderer = "native"`, a Wayland session and a build without the feature keep the native menu, and that decision is re-evaluated on every presentation, not at startup.

The Linux item is owned directly (`tray/sni.rs`): it publishes the icon at three sizes for the host to pick from, and it decides `ItemIsMenu` from who presents the menu. Where the host presents it, `ItemIsMenu` is true, so a left click opens the menu — the host then calls `menu_about_to_show`, which is where the header action, `refreshOnOpen` and the menu-dwell timer run, the same work a click does elsewhere. Where the webview popup presents it, `ItemIsMenu` is false, so the left click arrives as `Activate` with the icon's screen position and the popup opens there. Changing the owner respawns the item, because `ItemIsMenu` is compiled into it.

`menu::MenuModel` carries the styling alongside the widget fields in `EntryStyle`: the line's spans, `color`, `font`, `size`, `badge`, `tooltip`, `sfcolor`, one colour per inline symbol, and the `key=` text. `MenuModel::needs_webview` is true when any row or submenu is rich. Native widgets continue to use text, icon, enabled, checked and accelerator only, so a native menu is byte-for-byte what it was; the styling simply reaches no widget there.

`menu::html` turns the model into a self-contained document: theme colours from `Theme`, one `.row` per entry with a check column, the icon as an inline PNG, the text as spans, then the badge and the shortcut; separators become `.sep`. `color`/`sfcolor` values of the form `light,dark` pick one by theme. An inline symbol is drawn as a CSS mask over its colour, so `sfcolorN` applies to symbol *N*. Popup size is `(widest label × 7.2 + 72).clamp(200, 560)` by `(8 + Σ row heights).min(0.7 × monitor height)`, where a row is 28 pixels high, a separator 9, and the 8 is the padding above and below. There is no height floor: the window is exactly as tall as its rows, so no empty band is left at the bottom. Content past the cap scrolls. A long label ellipsises instead of widening the window.

A rich menu is **one monitor-sized surface**, not a window per menu level. The window covers the monitor that holds the anchor, is borderless, always on top and takes focus; the page paints only its panels, so the rest of the screen shows whatever the window puts behind them. How that is done is `menu_backdrop`:

- `auto` (default) — transparent where the platform composites one (macOS `NSWindow` `opaque = false`, a DWM-composited layered window on Windows), and a **screenshot** on Linux, where GTK could not be made to hand alpha to the window here.
- `transparent` — always the transparent window, for a Linux session whose compositor is known to work.
- `screenshot` — always grab the monitor when the menu opens and paint that behind the panels. The backdrop then no longer moves while the menu is open, which is the price of needing no compositor. The grab is in-process on every platform: GDK reads the X11 screen, `xcap` covers macOS (CoreGraphics, which needs the Screen Recording permission) and Windows (GDI). When the grab fails the page paints a neutral surface, so the panels are never left on black.

The capture is downscaled to 640 pixels wide before it is embedded, because it travels into the page as a data URI, and it is re-taken every time the menu is presented so the backdrop reflects the screen as it is then.

The document holds the whole tree. A submenu is a `.panel` nested inside its parent row (`data-panel="panel3"`, `hidden` until opened), so a chain is one subtree: the pointer moving from a row into its submenu never leaves the menu, and no cross-window enter/leave exists to lose. The page script does the interaction: hovering a `.row.sub` for 150 ms or clicking it positions that panel from the row's own `getBoundingClientRect` (to the row's right, flipped to its left when it would leave the viewport, clamped inside it), closes any panel opened at that level, and marks the row `.open`; hovering a row that opens nothing closes the panels of that level. The root panel is placed once from the anchor the app writes into the document (`data-anchor="tray"`/`"click"` plus its position), centred under the icon and flipped above it when there is no room below.

Because the panels are content-sized by CSS there is no window sizing, no resize race, and no empty band under a short menu. A click outside every panel asks the app to close the menu and is consumed, as a menu grab does; Escape and an item click close it too, and an item click runs its action first.

The page talks to the app through its navigation policy: it sets `location.href` to `trayscripter://message/<percent-encoded JSON>`, the handler decodes it with `webview::message_from_url`, feeds it to `webview::parse_ipc` and cancels the navigation, so nothing leaves the process. Only two messages exist — `{"activate":"<id>"}` (run the action, then close) and `{"close":true}` (a backdrop click or Escape) — because everything about submenus happens inside the page. The page's own document load is the only navigation allowed; every later one is refused. `wry`'s script-message bridge (`window.ipc.postMessage`) and `WebViewBuilder::with_html` were both tried first: on WebKitGTK 4.1 here the bridge never reaches the host and `with_html` renders an empty page, so the popup loads a percent-encoded `data:` URL and speaks through navigation instead (recorded in `PROBLEMS.md`). The menu itself is dismissed by a backdrop click, by Escape, by running an item, or by losing focus to another application; the pointer leaving it does not close it, as with a native menu. Open submenus are part of the same document, so they are drawn, positioned and highlighted without the app's involvement.

On macOS a borderless window of an accessory app may not become key, so Escape may not reach the page there; the backdrop click, an item click and the focus loss remain. That is recorded in `PROBLEMS.md` rather than worked around with a global event tap. Mapping or re-placing one of our own windows briefly takes the focus away from the menu, and a focus-follows-mouse setup moves it to whichever window the pointer is over, so a focus loss is ignored — and the focus taken back — while it is within 400 ms of placing a window, or when the window that took the focus is one of the menu's own. Any other focus loss dismisses the menu: `tao` exposes no cursor query, so the rule asks who took the focus rather than where the pointer is. The renderer trades native arrow-key navigation for rich text: rows are not focusable and there is no keyboard traversal. An open popup is updated in place — `document.getElementById('menu').innerHTML` — so a stream frame or a theme change does not dismiss it; a new popup is only created when none is open. Placement is `webview::place`: a `Tray` anchor centres on the reported icon rect and prefers the side away from the monitor's nearest edge; a `Click` anchor puts the top-left at the click. Everything is clamped inside the monitor.

On macOS and Windows the popup replaces `TrayIcon::show_menu` for rich menus and the native menu stays attached but is never shown by the platform, because the app presents menus itself. On a Linux X11 session the StatusNotifier host would show its own menu first, so a rich plugin's item is created with no menu and with `ItemIsMenu` false (`tray::create`'s `attach_menu` false, re-applied on every rebuild), which sends the left click to the app as `Activate` with the icon's position; a rich plugin whose popup could not be created is logged once, falls back to the native menu and is not retried until the next reload. On Wayland the host keeps the native menu.

When the `webview` feature is off, both renderers fall back: documents open in the system browser and rich menus stay native, each reported once per plugin.

Deferring a replacement until an open menu closes is not possible with `tray-icon`/`muda`: neither exposes an open/closed notification on any platform, and replacing an installed menu dismisses it. Lazy updates remove the need to know: the installed menu is only ever replaced from the click handler that is about to present it.

The `Variables` submenu shows one disabled `NAME = value` row per declared variable (vars-file value, else default), an error row when the vars file cannot be parsed, and an `Edit variables file` row that creates the file when absent and opens it with the OS opener. All user-derived text is `&`-escaped.

Body mapping: separators become `PredefinedMenuItem::separator()`; items with children become `Submenu::with_items`; items with a symbol/image or `image`/`templateImage` become `IconMenuItem::with_id`; otherwise `checked=true` becomes `CheckMenuItem::with_id`; everything else is `MenuItem::with_id`. An item is enabled when it is not `disabled` and has either an action or children. `&` in text is escaped as `&&`; an empty title with no icon becomes `" "`. Accelerators come only from `key=`, parsed as `+`-separated modifiers (`cmd|command|ctrl|control|alt|option|shift|super`) plus one character or `f1..f24`; invalid input means no accelerator. `shortcut=` uses the same chord syntax, is registered globally through `global-hotkey`, and performs the same action as clicking the item instead of appearing as a menu accelerator; chords are stored canonically, so `CTRL+ALT+T`, `alt+ctrl+t` and `control+option+T` are one key and the later declaration wins. A chord that cannot be parsed or registered is logged once and skipped, and only items that can actually be actioned register one: a hidden header (`dropdown=false`) or a `disabled=true` item is skipped. On Linux the registrations use X11, so a session without an X11 display — and a Wayland session, where native clients never route keys to the X server — logs `global hotkeys unavailable` once at startup and registers nothing. The ksni DBusMenu snapshot does not export accelerators on Linux; they are macOS/Windows-only in M1. Icon size is 18 logical pixels scaled by the primary monitor factor.

Menu ids are `"{fnv8(plugin.id)}:{path}"`, where `path` is `h{index}` for header lines and dot-separated indices for body items (`0.2.1`). A map from id to the target and a snapshot of its parameters is kept for dispatch, so a run completing between menu build and click cannot retarget the action.

Click routing: a header click runs the header line's actions; an item click runs the item's actions; a submenu parent with an action only opens the submenu.

Actions run in order:

1. `href` when non-empty and not `"."`. With `webview=true` and an `http`/`https`/`data`/`file` URL the pipeline yields `Action::WebView` instead, and the app opens an embedded window (see below); `bash`, `stdin` and `refresh` are planned independently, so a line can run a command and open a window. Any other URL is opened detached with `open` (macOS), `xdg-open` (Linux) or `rundll32 url.dll,FileProtocolHandler` (Windows).
2. `bash`/`shell` with `args()`: spawned with the plugin directory or bundle as working directory and the plugin environment, in its own process group on Unix, then awaited on a worker thread up to `timeout_secs`; stdout/stderr are capped and logged. The app tracks action PIDs and kills them on Quit.
3. `stdin=<text>`: writes `text` plus a trailing newline to the stdin of the plugin's running streamable child and flushes; a one-shot plugin has no stream and logs `stdin action ignored: plugin is not streaming`.
4. `refresh=true`: after steps 1–3, waiting 500 ms if an external step ran, a `Manual` refresh is triggered.

When `terminal=true`, step 2 writes an action script into `dirs::cache_dir()/trayscripter/terminal/` and renders `config.terminal` with the quoted `{script}` and `{cwd}` paths. The script changes directory, exports the plugin environment and variables, and replaces itself with the command. The rendered template runs through `/bin/sh -c` on Unix and `cmd /C` on Windows, detached with null stdio; the terminal owns the process, so it is not tracked or killed on quit. A template without `{script}` is rejected. On any failure the action logs `action {command}: cannot open terminal: {error}; running headless` and continues headless. Scripts stay in the cache for inspection.

A `webview=true` document is a resizable `tao` window titled `{plugin name} — trayscripter`, holding a `wry` webview: WKWebView on macOS, WebView2 on Windows, WebKitGTK 4.1 inside the window's GTK vbox on Linux. `webvieww`/`webviewh` set the logical size (default 500×400) and `zoom` scales the page with SwiftBar's `transform: scale(…)` plus a compensating width, re-applied whenever the page finishes loading; values outside `0.1..=5.0` clamp into it and an unparsable one means 1. Documents navigate freely, unlike the popup. `persistentWebView=true` keeps an open window for the same plugin and URL, raises it instead of reloading; otherwise a new request replaces the previous window. Closing the window drops it, `webview_devtools = true` opens the engine's developer tools, and a creation failure — WebView2 missing, WebKitGTK unavailable — logs once per plugin and opens the URL in the system browser instead.

On macOS and Windows a header line with an action sets `show_menu_on_left_click(false)` and `show_menu_on_right_click(true)`; the left click runs the actions and the right click opens the menu. Without an action both clicks open the menu. On Linux the item always opens its menu, so the header action runs when the menu opens (see below).

With `refreshOnOpen` on macOS and Windows host auto-open is disabled; the click runs any header action, starts the plugin with `MenuOpen`, and the rebuilt menu is shown from the handler of that run — `RunDone` for a one-shot plugin, the first `StreamFrame` for a streamable one. A run superseded by the click (for example the stream it restarts) does not consume the pending presentation; only the run the click started presents it, and a stream that dies before its first frame drops it. On Linux the host opens the menu and reports that through `menu_about_to_show`, so the same handler runs there — header action, `MenuOpen` run, then the rebuilt menu is published for the host to draw.

## 13. Planned features (unscheduled)

None of these is scheduled. The set, priority and order are decided by the user after M1. Mechanisms marked open must not be assumed.

### URL scheme, ephemeral plugins, notifications API

None in M1. Requires per-OS scheme registration and an ephemeral plugin store.

### Native-menu badge and ANSI colour

Native menus render neither; the webview renderer does. Only a platform-specific attributed or owner-drawn native menu item would change that.

### Long tail

`fold`, `alternate`, `sfconfig`, `sfvalue`, `dropTypes` and `alwaysVisible` are recognised but not committed. Sleep/wake timestamps, a plugin repository and translations are likewise not committed.

## 14. Configuration and data locations

Config path: `--config`, else `dirs::config_dir()/trayscripter/config.toml` (`~/Library/Application Support/trayscripter/config.toml` on macOS, `%APPDATA%\trayscripter\config.toml` on Windows). A missing file means defaults; the tray app writes the effective configuration on startup when it had to fall back to the platform `terminal` template, so first start creates the file and logs `wrote configuration <path>`. A configured plugin directory that does not exist is created at startup (`created plugin directory <path>`). A leading `~/` or `$HOME/` in paths is expanded.

```toml
plugin_dirs = []
timeout_secs = 120
auto_chmod = true
log_level = "info"
tray_scale = 1.0
always_show_app_tray = false
shell = ""
windows_bash = ""
terminal = "open -a Terminal {script}"
menu_renderer = "auto"
menu_backdrop = "auto"
webview_devtools = false
overrides = []
```

`menu_renderer` is `auto` or `native`: `auto` draws a rich menu in the webview popup where the platform allows it, `native` always uses the platform menu. Any other value logs a warning and means `auto`. `menu_backdrop` is `auto`, `screenshot` or `transparent` and chooses what a rich menu puts behind its panels; `auto` means transparent on macOS and Windows and a screenshot on Linux. `webview_devtools` opens the web engine's developer tools in every embedded webview, the menu included.

`always_show_app_tray` defaults to `false` (sentinel only when no plugin tray is visible); `true` keeps the app-level tray visible permanently. `plugin_dirs` defaults to the platform plugin directory: `~/Library/Application Support/trayscripter/Plugins` on macOS, `$XDG_DATA_HOME/trayscripter/Plugins` on Linux, `%LOCALAPPDATA%\trayscripter\Plugins` on Windows. An override is `{ path = "<glob>", enabled = <bool> }`; the glob is matched against the canonical plugin path and against the path relative to its plugin root.

`terminal` is a trusted command template for `terminal=true` actions and must contain `{script}`; `{cwd}` is optional. When it is absent or empty it takes the platform default: `open -a Terminal {script}` on macOS, `$TERMINAL -e {script}` when `TERMINAL` is set and `x-terminal-emulator -e {script}` otherwise on Linux, `wt -d {cwd} cmd /c {script}` when `wt` exists and `cmd /c start "" /k {script}` otherwise on Windows. A defaulted template is written to the configuration file on startup so the syntax is visible, and the settings form can reset it.

The configuration window saves through the tray process, which normalises the submitted `Config`, rejects an empty or placeholder-less `terminal` and an invalid `log_level`, keeps the command-line plugin directories authoritative, and writes `.config.toml.tmp` before renaming. A failed validation or write leaves both the active configuration and the file unchanged.

Data locations: per-plugin data and the UI endpoint under the application data root (`dirs::data_dir()`, or `dirs::data_local_dir()` on Windows), cache under `dirs::cache_dir()`, vars at `<entry>.vars.json` or `<bundle>.vars.json`, and terminal action scripts under `dirs::cache_dir()/trayscripter/terminal/`.

The central log file is `~/Library/Logs/trayscripter/trayscripter.log` on macOS, `$XDG_STATE_HOME/trayscripter/trayscripter.log` (falling back to the data root) on Linux, and `<data>/trayscripter/logs/trayscripter.log` on Windows. Both processes append to it with owner-only permissions on Unix; on Windows it inherits the per-user profile ACL. It is never rotated, truncated or deleted in M2. The configuration window reads it directly and shows the last 8 MiB when it is larger.

## 15. Platform matrix

| OS | Tray backend | Menu backend | Execution | Known limitations |
|---|---|---|---|---|
| Linux | `StatusNotifierItem` owned directly through `ksni` (no GTK) | the menu model published as a DBusMenu; rich menus on one monitor-sized `wry`/WebKitGTK surface with a screenshot backdrop | login shell | accelerators are passed to the host but most hosts draw no shortcut text; the backdrop is a still image, so nothing behind the menu animates while it is open |
| macOS | `NSStatusItem` via `tray-icon` | `muda` (AppKit); rich menus on one transparent monitor-sized `wry`/WKWebView surface | login shell | title and image are native; a borderless accessory-app window may not take key focus, so Escape may not reach the page (backdrop click, item click and focus loss still close it) |
| Windows | `Shell_NotifyIcon` via `tray-icon` | `muda` (Win32); rich menus on one transparent `wry`/WebView2 surface | shebang, else `windows_bash` | requires a configured `windows_bash` for scripts without a runnable shebang; batch shebang interpreters run through `cmd /C`; WebView2 is a runtime component, without it documents open in the browser and rich menus stay native |

No libappindicator or GTK tray dependency is used. Phosphor fonts are bundled on all platforms.

## 16. Testing and verification

Test layers:

- Unit tests inside modules for pure helpers (parameter tokeniser, interval parsing, due-time arithmetic, OS-version parsing, click policy, text truncation).
- Integration tests in `tests/` for parsing and diagnostics, parameters, metadata, discovery, plugin lifecycle, logging, configuration, runner, scheduler, streamable-plugin framing and `stdin`, icons, tray rendering, menus and the CLI. The stream suite is Unix-only: its fixtures are shell scripts. Menu tests assert on the `MenuModel` rather than native widgets, which is also what keeps them runnable on macOS.
- Fixtures in `testdata/plugins/` for manual desktop verification and CLI checks.

The desktop verification of M2 was performed by the user on macOS: menus refresh on open without closing, `terminal=true` actions launch through the configured template and behave like SwiftBar, the configuration window is single-instance and raises rather than duplicating, `Quit trayscripter` closes it, and the window title shows `<Tab> | trayscripter <version>`.

Commands, with the pinned toolchain: `cargo +1.99.1 fmt --check`, `cargo +1.99.1 clippy --all-targets -- -D warnings`, `cargo +1.99.1 test`, `cargo +1.99.1 build --release`, `cargo run -- --dump <plugin>`, `cargo run -- --render-tray <plugin> --out <png>`, and a manual desktop run of the tray and of `Settings`.

Testing policy: there is no fixed coverage target. Non-trivial behaviour is tested with normal, error and edge cases where meaningful; trivial getters, setters and shorthands are exempt. Interfaces are designed testable with pure functions; the process spawner is isolated in `runner`/`menu::action`, and OS openers live in `platform`. Automated tests never require a display, network, elevated privileges or multi-second sleeps. Manual verification covers tray, menu, configuration-window and terminal surfaces that cannot be automated headlessly.

## 17. Known limitations and deferred features

See the feature-status table in section 3. In summary: URL schemes, ephemeral plugins and notifications are planned but unscheduled. Native badge and ANSI colours, the long-tail parameters, sleep/wake timestamps, a preferences UI, a plugin repository and translations are deferred. Shortcuts plugins and binary-plugin xattrs are not supported. Nothing is planned for the rich formatting, the rich dropdown or the embedded windows any more: they are implemented.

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
| 2026-11-08 | `tooltip=` is a rich trigger: a menu that carries any tooltip is drawn by the popup | A tooltip has no native rendering at all, so the parameter would otherwise reach no surface | user decision |
| 2026-11-08 | Focus-loss dismissal asks who took the focus, not where the pointer is | `tao` exposes no cursor query; the alternative was three platform cursor calls no test here can exercise | user decision |
| 2026-11-08 | CI and release follow the `stable` toolchain instead of a pinned version | The pin (`1.90.0`) was older than the crate's own `rust-version` (`1.95`), so the workflows could not build | user decision |
| 2026-11-08 | Linux owns its `StatusNotifierItem` through `ksni`; `tray-icon` stays on macOS and Windows | `tray-icon`'s Linux backend cannot set `ItemIsMenu` (the ksni constant is fixed per type), so a host opened the menu only on its own gesture, and it publishes a single pixmap. Owning the item fixes the left click and lets the icon be published in several sizes | user decision |
| 2026-11-05 | Configuration UI is a separate egui process driven by a loopback JSON control server | `eframe` cannot share the `tao` event loop; a separate process needs no webview or HTTP framework | plan approval |
| 2026-11-05 | Plugin disable is a `.disabled` file-name suffix; `state.json` is migrated once and removed | Keeps disabled plugins visible in the file system and removes a second source of truth | plan approval |
| 2026-11-05 | One append-only central log file on every platform, written by a small custom `log` backend | `env_logger` cannot write two targets; the custom sink is the only place a later rotation policy touches | plan approval |
| 2026-11-05 | `terminal=true` uses a generic command template with `{script}`/`{cwd}` and falls back to headless | One mechanism covers every terminal without per-OS detection code | plan approval |
| 2026-11-05 | Every plugin menu ends in an icon-only `trayscripter` submenu with the application items, and `Plugins` nests a submenu per plugin plus `Enable` rows for disabled plugins | Management actions were only reachable from the sentinel tray, which is hidden when plugins are present; re-enabling needed the window | user request |
| 2026-11-05 | The window entry is named `Settings` and opens the `Settings` tab | Users looked for settings, not for plugin management | user request |
| 2026-11-05 | The first header line and the header separator are not menu items; the app tray is a gear without text | Matches SwiftBar, where the first line is only the status item; menu icons are not rendered on every platform, so an icon-only entry would be unlabelled | user request |
| 2026-11-05 | Menus are replaced only when their rendered content changes; `Last updated` is an absolute stamp and the shared submenus carry no time-dependent row | Replacing an installed menu closes it, and a relative age would force a replacement on a timer | user request |
| 2026-11-05 | `refreshDelay` is a per-plugin metadata tag; `refreshOnOpen` is reused for forced refreshes; metadata prefixes are interchangeable | SwiftBar already defines `refreshOnOpen` and no delay tag, and plugin authors should not have to care which prefix a plugin was written for | user request |
| 2026-11-05 | A command-line `--plugin-dir` never reaches `config.toml`; the window edits and writes the file's directories | The flag used to rewrite the user's configuration silently, and saving from the window discarded edits while the override was active | review round 2 |
| 2026-11-06 | Snapshot payloads are bounded in every field, with a shared inline-symbol budget and an oversized-response guard; a truncated `.swiftbarignore` drops its partial line | A plugin's output must not be able to break the configuration window or hide its neighbours | review round 3 |
| 2026-11-05 | `Last updated` renders the user's local time | A UTC stamp differed from the wall clock by the timezone offset, which reads as wrong | user request |
| 2026-11-05 | One configuration window: the tray raises a registered window instead of spawning another, and `Quit` closes it; the window title is `<Tab> | trayscripter <version>` with no in-window header | Several settings windows were possible and quitting left them behind; the tab already identifies the window | user request |
