# trayscripter architecture

> This document is the ground truth for how trayscripter is built. Implementation follows it. Changing its design, scope, milestone order or status (other than marking a verified feature `implemented`) requires the user's approval. If the code and this document diverge, work stops and the user is consulted.

## 1. Purpose and scope

trayscripter runs SwiftBar, xbar and BitBar plugins unchanged and presents their output as native system-tray icons and dropdown menus on Linux, macOS and Windows. It reproduces the reference implementations' plugin discovery, output grammar, metadata, variables and action semantics. It does not add compatibility shims around plugin scripts: the script's shebang, interpreter and environment are the plugin author's responsibility. It is written for a developer changing this code: it says how the pieces work, not how to use the program; the documents that answer other questions are mapped in section 19. The M1 deliverable is a native tray application with a native menu; rich rendering arrived with M4 (section 3), and the features still listed in section 13 are planned but unscheduled.

## 2. Milestones

| Milestone | Scope | State |
|---|---|---|
| M1 — native tray app | Discovery, parser, metadata, variables, runner, scheduler, tray, native menus, actions, packaging, process documents | accepted |
| M2 — configuration UI and terminal launching | Configuration page served over the control protocol, central log file, plugin add/remove/disable/enable, parser diagnostics, raw output and log views, `terminal=true` launching through a command template | accepted |
| M3 — plugin runtime, variables form, hotkeys | Cron schedules, streamable plugins, editable variables form, global hotkeys | accepted |
| M4 — webview windows and the rich renderer | Styled text spans, rich menu surface, embedded `webview=true` windows, `menu_renderer`/`menu_backdrop` configuration, inspection commands | accepted |
| M5 — compatibility surface | `trayscripter://` URL verbs and registration, ephemeral plugins, notifications, the six deferred menu parameters, a manual acceptance guide with demo plugins | awaiting review |
| Later milestones | Not defined or scheduled | — |

Milestone states are `in progress`, `awaiting review`, `awaiting acceptance`, `accepted`. A milestone moves to `awaiting review` at hand-off, to `awaiting acceptance` after the review phase passes, and to `accepted` after the user accepts. Features outside the current milestone are `planned (unscheduled)` and carry no milestone.

## 3. Feature status

Status vocabulary: `implemented`, `planned`, `deferred`, `not supported`.

| Feature | Status | Milestone | Verification |
|---|---|---|---|
| Output parsing: header/body split, `---`, `--` nesting, parameter tokeniser, quoting | implemented | M1 | `cargo test --test parse --test params` |
| Discovery: one level per plugin dir, plugin-name rule (extension, shebang, or extensionless executable), `.swiftbarignore`, hidden files, `.off`/`.disabled`, packages, assets left alone | implemented | M1 | `cargo test --test discovery` |
| Plugin lifecycle: add to the managed directory, disable/enable by `.disabled` suffix from menus and the window, permanent remove, disabled listing, legacy `state.json` migration | implemented | M2 | `cargo test --test lifecycle --test menu` |
| Parser diagnostics: unterminated quotes, missing `=`, empty keys, invalid or negative `length`, indentation jumps, malformed `sfconfig`/`sfvalue` render hints, with 1-based line numbers. The window shows them under the stdout, whose offending lines are shaded; a menu whose plugin has any starts with `N problems with this plugin`, which opens the window on that plugin's `Output & logs` | implemented | M2/M5 | `cargo test --test parse --test dump --test menu`; manual guide §M1/§M2 |
| Central log file on every platform, session ring buffer, plugin-scoped log records | implemented | M2 | `cargo test --test logging` |
| Configuration UI: web page with `Plugins`/`Settings`/`Logs`, forms for every configuration field, and per-plugin `Status` (rename: name, interval and enabled state as one file-name edit), `Output & logs` (numbered stdout with the offending lines shaded, diagnostics beneath it, parsed output, plugin logs), `Source`, `Info` and `Variables`; the viewport/scale report sits in `Logs` | implemented | M2/M5 | `cargo test --test cli --test parse --lib`; `--render-settings`; HTTP harness in `docs/development-environment.md`; manual guide §M2 |
| Loopback control protocol between the tray app and the UI process | implemented | M2 | `cargo test` (unit tests in `control`) |
| `terminal=true` launching through the `terminal` command template | implemented | M2 | `cargo test` (unit tests in `terminal`); manual desktop run |
| Interval parsing from file/bundle names (minimum across components) | implemented | M1 | `cargo test --test discovery` |
| Metadata tags `<xbar.*>`, `<swiftbar.*>` | implemented | M1 | `cargo test --test metadata` |
| `<xbar.var>`/`<swiftbar.var>` declarations, defaults, vars file, environment precedence | implemented | M1 | `cargo test --test metadata` |
| Metadata prefixes `xbar.`, `swiftbar.` and `trayscripter.` are interchangeable; `refreshOnOpen`, `refreshDelay` and `refreshRunningStreamable` | implemented | M2 | `cargo test --test metadata --lib` |
| Runner: environment templates (layer, candidates, path), environment contract, timeout, output caps | implemented | M1 | `cargo test --test runner --test exec` |
| Scheduler: intervals, cycle tick, refresh reasons, disable/enable, theme polling | implemented | M1 | `cargo test --test scheduler` |
| Native menus: order, IDs, item mapping, checkmarks, icons, accelerators | implemented | M1 | `cargo test --test menu` |
| Actions: `href`, `bash`/`shell`, `paramN`, `stdin=` for streamable plugins, `refresh`, `terminal=false`, `webview=true` external fallback | implemented | M1 | `cargo test --test menu --lib` |
| Tray: one icon per plugin, macOS native title, Linux/Windows pixmap title, tooltips, error state | implemented | M1 | `cargo test --test tray_render`; manual desktop run |
| App-level tray: sentinel when no plugin icon is visible, optional always-on, global Refresh/Quit, a `Plugins` submenu with per-plugin status icons and a `Settings…` row, and a Settings entry that opens the Settings tab | implemented | M1 | `cargo test --test menu`; manual desktop run |
| Phosphor symbol table, SF-name aliases, image/templateImage decoding | implemented | M1 | `cargo test --test icons` |
| Packaging: Nix flake, home-manager module, GitHub release workflow, `scripts/bundle-macos.sh` (macOS bundle) | implemented | M1 | file inspection; user-run Nix checks; `sh -n scripts/bundle-macos.sh` |
| Styled text spans: ANSI colours, markdown emphasis, symbol and emoji tokens, `length` truncation | implemented | M4 | `cargo test --test parse --test dump` |
| `color`, `sfcolor*`, `font`, `size`, `md`, `tooltip`, `badge` | implemented | M4 | rendered by the webview popup; native menus ignore them |
| Rich dropdown / webview popup (`menu_renderer = "auto"`/`"rich"`) | implemented | M4 | `cargo test --test menu --lib`; `--render-menu`; X11 harness in `docs/development-environment.md` |
| Embedded `webview=true` windows (`webvieww`, `webviewh`, `zoom`, `persistentWebView`) | implemented | M4 | `cargo test --lib`; `--webview` harness in `docs/development-environment.md` |
| Rich menu surface and backdrop: layer shell / fullscreen / X11, transparent / screenshot / portal-grabbed picture, per-monitor anchoring | implemented | M4 | `cargo test --lib --test menu`; X11 and Wayland harnesses with a stand-in portal |
| Variables editing form: one control per declared variable (string, number, boolean, select), inline validation, `Save variables` writes the vars file through the control protocol and reruns the plugin | implemented | M3 | `cargo test`; manual desktop run |
| Cron scheduling: `<swiftbar.schedule>` five-field expressions with `\|` alternatives, next occurrence in local time, filename interval as fallback | implemented | M3 | `cargo test --lib --test scheduler` |
| Configuration UI | implemented | M2 | web page served on loopback, embedded by `wry` (its own GTK process on Linux) |
| Streamable plugins: `<swiftbar.type>streamable</swiftbar.type>`, one long-lived child, `~~~` frame separators, `stdin=` writes | implemented | M3 | `cargo test --lib --test stream` (Unix only); manual desktop run |
| Terminal launching (`terminal=true`): presentation templates wrap environment templates | implemented | M2 | `cargo test --test terminal`; falls back to headless |
| Global hotkeys: `shortcut=` registered through `global-hotkey` on X11 and through `org.freedesktop.portal.GlobalShortcuts` on Wayland; `--trigger` for compositors that grant no shortcuts, performing the same action as a click | implemented | M3/M4 | `cargo test --lib --test menu --test cli`; portal test against a stand-in service; manual X11 run |
| URL scheme: `trayscripter://<verb>?<query>` for refreshallplugins, refreshplugin, enableplugin, disableplugin, toggleplugin, addplugin, notify and setephemeralplugin, handled by the running tray; a row whose `href` names the scheme runs in-process; `--url` and `--register-scheme` | implemented | M5 | `cargo test --test url --test scheme`; manual guide §M5 |
| `addplugin` from an `http(s)` source (downloaded with `ureq`) or from inline `content` with a `name` | implemented | M5 | `cargo test --test url`; manual guide §M5 |
| `setephemeralplugin` from inline `content` or an `http(s)` `src`, with `exitafter` expiry; the scripts live in a private directory that joins discovery for the run only | implemented | M5 | `cargo test --test url --test ephemeral`; manual guide §M5 |
| Desktop notifications through the platform notifier, with `title`/`subtitle`/`body`/`href`/`silent` | implemented | M5 | `cargo test --test notify`; manual guide §M5 |
| Native-menu badge and ANSI colours | deferred | — | native menus render none of it; the webview popup does |
| `fold` (in-place expansion), `alternate` (Option-held rows), `sfconfig` (symbol gradient and scale), `sfvalue` (partial fill) | implemented | M5 | `cargo test --test menu --test metadata`; `--render-menu`; manual guide §M5 |
| `alwaysVisible` and `dropTypes`: accepted and shown in the Info tab; neither has a surface here (no drop target, no always-visible promise to keep) | implemented | M5 | `cargo test --test menu --test metadata`; manual guide §M5 |
| Sleep/wake timestamps, preferences UI, plugin repository, translations | deferred | — | none |
| Shortcuts plugins, binary-plugin xattrs | not supported | — | outside the compatibility target |

## 4. Process invariants

- `ARCHITECTURE.md` is the ground truth. The user is the only authority for changing it.
- Implementation follows the architecture exactly. A needed mechanism, structure, API, name or scope change stops work and is presented to the user before it is made.
- Divergence between code and architecture is a process breach, reported immediately.
- Milestones proceed in order and finish only after implementation, tests, a separate review pass, resolution of every finding, and the user's acceptance.
- Problems are never ignored or suppressed. They are reproduced, explained, fixed at the root, guarded where practical, and recorded in `PROBLEMS.md`. Fixed entries are removed after the implementer and a second reviewer (adversarial reviewer or user) acknowledge them; `PROBLEMS.md` is empty at milestone completion.
- The AI may write code, tests and documentation, perform review passes, and run local builds/tests. It must not commit, push, publish, deploy or contact anyone; those actions go through the user.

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

The configuration window is a web page. The tray process serves it from its loopback control server (`GET /settings?ticket=…`, plus `settings.css` and `settings.js`, and `POST /rpc` carrying the same JSON requests the tooling uses). The URL carries a **single-use ticket** and never the token: a URL can be read from `/proc/<pid>/cmdline` by every local user, and a ticket read *before* use would otherwise hand out the token. Redeeming the ticket answers with the page, and the token reaches that document only — in a `meta` tag — so it is in no URL, no cookie and no command line; `/rpc` then requires it as `X-Trayscripter-Token` (a custom header, so no cross-origin page can send it without a preflight this server refuses). The window process asks for its ticket over the control protocol through the 0600 endpoint file, so `--settings-window` takes no URL at all; there is no browser fallback, because a browser needs the credential in a URL. The document itself is shown in a `wry` webview. On macOS and Windows the window belongs to the tray process; on Linux it runs as its own process, on every session: a WebKitGTK view inside the tray's process has taken the whole application down with `Error 71 (Protocol error) dispatching to Wayland display`, and no environment test predicts when (a launch over ssh carries the connection as an fd, a login shell can disagree with the session), so the window is always a plain GTK application (no `tao`) that the tray starts with `--settings-window` (no URL: the window asks for its page and registers itself), registers in `settings-window.json`, raises with a `focus` line on that socket and closes with `close`, and ties to itself with `PR_SET_PDEATHSIG`. It also carries the WebKitGTK-on-Wayland mitigations described in section 17: `__NV_DISABLE_EXPLICIT_SYNC=1` when the NVIDIA EGL stack is present, and one retry with `WEBKIT_DISABLE_DMABUF_RENDERER=1` if the window still dies on the display error. A failure in that window cannot reach the tray, and its stderr is forwarded into the tray's log. A build without the feature, or a Windows host without WebView2, gets no configuration window and reports that, because a browser would need the credential in a URL. One page, one protocol, one carrier to keep working; the endpoint file tells the tooling how to reach the tray, and the registration file tells the tray which process holds the window. The page keeps the layout the application always had: a tab bar, and on the plugins tab a fixed-width plugin list beside the selected plugin's detail (`Status`, `Output & logs`, `Diagnostics`, `Info`, `Variables`). It polls once a second and patches what it shows; the DOM is rebuilt only when the shape changes (tab, selection, detail tab), so typing, scroll position and open disclosures survive a poll. Values the page cannot reach itself come from the tray process: `pick_file`/`pick_directory` open the native pickers, `log_history` returns the part of the log file earlier runs wrote (bounded and tailed the same way the previous window did it), and `open_config_folder`/`open_log_file`/`open_log_folder`/`open_plugin_folder` open the application's own paths — the page never chooses a path to open. The server authorises every request: `/rpc` needs the token in `X-Trayscripter-Token`, `/settings` needs a single-use ticket, and the two static assets (`settings.css`, `settings.js`) carry no secret at all. It refuses any `Host` outside the loopback names it was bound to, so a rebinding name cannot reach it. A window needs a display, and a tray started outside the graphical session's environment (a systemd user service, a supervisor) has no `DISPLAY`/`WAYLAND_DISPLAY` to pass on, so `platform::display_env` discovers the session's sockets — the Wayland socket in `XDG_RUNTIME_DIR`, else the X11 socket in `/tmp/.X11-unix` — and the same discovery is handed to `xdg-open` and to a terminal action, which need a display just as much.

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
| `plugin.rs` | Discovery, ids, intervals, bundles, ignore rules, add/remove/disable/enable, rename (name, interval and state in one file-name edit), source reading, legacy state migration. |
| `fsutil.rs` | Private directory/file creation helpers. |
| `hex.rs` | Lowercase hex for the tokens and tickets that name a request. |
| `process.rs` | The one way a child starts: process group, pipes, timeout, cancel kill, output caps. |
| `runner.rs` | What a run is made of: environment, command, timeout policy, output capture. |
| `stream.rs` | Long-lived child of a streamable plugin, `~~~` framing, stdin slot. |
| `scheduler.rs` | Per-plugin state machine, due-time arithmetic and cron integration. |
| `store/mod.rs` | The loaded configuration and the file it came from: persist, save, and refusing a draft whose audit has errors. |
| `host/mod.rs` | The plugin set: discovery, reload, each plugin's state, starting and cancelling runs, the due scan. |
| `install/mod.rs` | Staging a source and writing what it produced: one script, or a package. |
| `cron.rs` | `<swiftbar.schedule>` parser and next-occurrence search. |
| `theme.rs` | Light/dark detection and theme text colours. |
| `icons.rs` | Phosphor map, alias table, glyph rasterisation, image decoding. |
| `icons/cache.rs` | Decoded and encoded pictures, kept between builds of the same menu. |
| `present/mod.rs` | What a row is (`RowView`, `Picture`), resolved once for every presenter. |
| `present/item/mod.rs` | The tray-item vocabulary: the `Item` handle the app holds, `ItemRequest`, the `ItemHost` that creates items, and `items()` — the one place the backend is chosen. |
| `present/item/trayicon.rs` | The `tray-icon` item backend (`NSStatusItem` on macOS, `Shell_NotifyIcon` on Windows). |
| `present/item/sni.rs` | The Linux item: the `StatusNotifierItem` this process owns, its menu-owner respawn, and the pixmap set it publishes. |
| `present/select.rs` | What this session's presenters can do (`Capabilities`: pictures, item shape, native menu, who opens the menu, whether a backdrop needs a picture) and the `cfg` that answers it. |
| `present/presentation.rs` | Every surface the user sees: tray items, the app tray, native and rich menus, menu processes, documents, the configuration window, the shortcut registry, and the renderer/placement/backdrop decisions behind them. Reads plugin facts from `PluginHost`. |
| `present/resolve.rs` | A line's parameters to a row: picture precedence, state, styling, accelerator. |
| `tray/mod.rs` | Tray policy: the click and event types, `compact_items`, `tooltip`, `row_for`/`app_row`, and the engine item's body until it moves behind `present::item::trayicon`. |
| `tray/render.rs` | Header line to RGBA tray icon, at one size or a set of sizes. |
| `tray/sni.rs` | Linux `StatusNotifierItem`: the item itself, its pixmap set and its published menu. |
| `menu/mod.rs` | Menu model (pure data), its native conversion, and id mapping. |
| `menu/html.rs` | The resolved rows to the transparent surface's HTML: panels, rows, page script. |
| `menu/action.rs` | Action pipeline, including a row whose `href` names the app's own scheme. |
| `webview.rs` | `webview=true` document requests, menu popup windows, `tao`/`wry` plumbing, placement arithmetic, the menu process's surface and backdrop decisions. |
| `portal.rs` | The screen as a picture through `org.freedesktop.portal.Screenshot`, and the global-shortcut bindings through `org.freedesktop.portal.GlobalShortcuts`. |
| `hotkey.rs` | Global `shortcut=` chord parsing, registration and lookup. |
| `url.rs` | The `trayscripter://` grammar, the download an `src=` form performs, and the per-platform scheme registration. |
| `ephemeral.rs` | The directory of scripts `setephemeralplugin` writes, their modes and their expiry. |
| `notify.rs` | One notification, in the platform's own notifier. On macOS it is posted in-process by `src/notify_macos.m` (compiled into the binary), so the notification carries this app's icon and alert style and its `href` opens on a click; outside an app bundle there is no identity to post from and `osascript` is used instead. |
| `events.rs` | `UserEvent` and the `Sink` trait behind it: every surface hands work back through a `Shared` sink, so the run loop is one implementation and a test can record the events instead. |
| `app.rs` | The `App` type: its fields, `new`/`for_test`, accessors, the event-loop handlers (`dispatch`, tray, menu, tick), run settling, and configuration saves. |
| `app/run.rs` | Starting the tray: the event loop, the control server, the sinks the tray and shortcuts report through, and the platform integrations installed before the first event. |
| `app/scheme.rs` | The `trayscripter://` pipeline: the access ceiling, the permission decision, the prompt it may need, and every verb. |
| `app/install.rs` | Installs and confirmations: staged files, the prompt that shows them, the answer, and the writes it performs. |
| `app/tests.rs` | The app decisions that can be checked without a loop (click policy, name rules, kept mappings). |
| `exec.rs` | Launch templates: the environment and presentation layers, placeholder rendering and quoting per reader, launcher files, the `ETXTBSY` retry. |
| `params/mod.rs` | The parameter and metadata-tag catalogue the parser, diagnostics and documentation are generated from. |
| `package.rs` | Packaged plugins: reading an archive or directory into staged files, entry and name rules. |
| `permission.rs` | The `trayscripter://` permission model: the access ceiling, remembered exceptions and the decision for one command. |
| `confirm.rs` | The prompt an external command must answer: its summary, the staged files it previews, and how long it stays open. |
| `jobs/mod.rs` | The run supervisor: how many runs are in flight, which wait for a slot, and when a plugin's slot is released. |
| `glob.rs` | Override and `.swiftbarignore` glob patterns. |
| `autostart.rs` | Starting the tray with the session: an XDG autostart entry, a LaunchAgent, or a per-user `Run` value. |
| `appicon.rs` | The program's own icon, drawn from the bundled glyph. |
| `control/mod.rs` | The control module's surface: re-exports, so a caller writes `control::…`. |
| `control/protocol.rs` | The wire: request and response DTOs, the endpoint file's contents, tokens, tickets and the scope a request is admitted under. |
| `control/http.rs` | One connection in either dialect: an HTTP request from the page, or the one JSON line the tooling sends. |
| `control/server.rs` | The listener, its connection budget, and the endpoint file. |
| `control/snapshot.rs` | The page's snapshot builder and the bounds it applies; it takes its inputs, so the DTO can be built without an `App`. |
| `control/service.rs` | `App::handle_control`: one arm per request, the control surface in one file. Takes `Option<&EventLoopWindowTarget>`: `None` is a test, and the arms that would open a window say so instead. |
| `control/windows.rs` | The configuration and menu processes: launching, publishing, signalling, X display and authority. |
| `control/log_history.rs` | Earlier runs of the log, bounded and tailed for the page. |
| `logging.rs` | `log` backend, central append-only log file, session ring buffer, plugin-scoped records. |
| `terminal.rs` | Action script generation and terminal command templates. |
| `settings.rs` | Configuration page: the HTML shell, its stylesheet and script, the form's field list, the per-plugin views (status form, output with diagnostics, source) and the one-second poll. |
| `platform/mod.rs` | `cfg` dispatch for OS-specific operations, and the one place the desktop's services are chosen. |
| `platform/seams.rs` | The small platform seams as traits: `Notifier`, `Autostart`, `Opener`, `FilePicker`, `HotkeyHost`. |
| `platform/unix.rs` | `xdg-open`, OS version, terminal default. |
| `platform/macos.rs` | URL opening, OS version, terminal default. |
| `platform/windows.rs` | URL opening, OS version, interpreter lookup, terminal default. |
| `build.rs` | Build-time Phosphor CSS to name/codepoint table. |
| `scripts/bundle-macos.sh` | Writes `Trayscripter.app` around a built binary, with the version it is told; used by the Nix package, the release workflow and the manual guide. |
| `nix/release.nix` | The current release: its version and one artifact hash per system. Written only by `scripts/release-hashes.sh`; `{ }` until a release is published, and `default` then builds from source. |
| `nix/binary.nix` | Installs a published artifact: unpack, patch the Linux interpreter and runpaths, expose the binary or the bundle. |
| `scripts/release-hashes.sh` | Writes `nix/release.nix` — the release pointer and its hashes — for one published version. |
| `testdata/plugins/` | Fixtures used by tests and manual verification. |
| `tests/` | Integration tests. |

## 7. Plugin discovery and identity

Plugin roots come from `plugin_dirs`, or `--plugin-dir` when supplied. Each root is walked depth-first with `read_dir`. Entries whose file name starts with `.` are skipped. Symlinks are followed, and a `HashSet` of canonical paths breaks cycles and deduplicates.

A `.swiftbarignore` file in a plugin root contains one glob per line (`src/glob.rs`); blank lines and lines starting with `#` are ignored. Patterns match the path relative to that plugin root using `/` separators; matching entries are skipped with their subtree.

An entry whose file name ends in `.disabled` is skipped before the file/directory branch, so a disabled bundle is never traversed.

A root that cannot be resolved because it does not exist holds no plugins and is skipped at debug level; other resolution errors are warnings. Discovery never creates directories.

Discovery reads one level of each plugin directory. A directory holds plugins and assets: a subdirectory with a `plugin.*` entry is a package, any other subdirectory is an asset store that discovery never enters, and a file is a plugin only when its name declares it — a `sh` extension, a `#!` first line, or, for a compiled or deliberately unnamed plugin, no extension and an executable bit (`plugin::is_plugin_file`). Everything else — a picture a row draws, a document, a lockfile, a helper script, a folder of assets — stays out of the tray; `auto_chmod` therefore only ever touches a file discovery has already accepted. Hidden names, `.vars.json` and `.off` are skipped, a `.disabled` name is listed by `discover_disabled` under the same rule, and `.swiftbarignore` patterns are matched against each root's entry names. On Unix, when `auto_chmod` is true and an accepted regular file has no execute bit, its mode is set to `0o755`; failure is logged and the plugin still loads. Symlinks are followed for discovery but their targets are never chmodded. A package's entry is the first non-hidden file named `plugin.*` in sorted order, and its working directory is the bundle. A bundle without an entry is logged as `bundle has no plugin.* entry` and skipped.

`plugin::PluginId` is the identity: the canonical absolute path of the entry file, or of the bundle for a bundle, wrapped in a newtype that is a bare string on the wire (`#[serde(transparent)]`), so the control protocol, the page and `state.json` never learn about it. Everything that names a plugin uses it — `ClickAction`, `UserEvent`, the control requests, a plugin's snapshot — and a position in the discovered list is only ever a lookup result, never a stored identity: a discovery between a menu being built and its row being clicked renumbers every position, and the action must still reach its plugin.

`plugin::PluginPaths` carries everything about a plugin's place, derived once at discovery: the entry, the display path, the root, the `.vars.json` sidecar, the per-plugin data and cache directories, the name, the name part an environment mapping is keyed on, and the interval with its name spelling. A rename updates the entry and the sidecar through `PluginPaths::set_entry`, so no caller can hold half of a move; `Plugin::vars_path`, `Plugin::fnv8`, `name_parts` and `environment_key` no longer exist as second derivations.

The identity hash used for autosave names, menu action prefixes and the data/cache directory names is `PluginId::fnv8`: the low 32 bits of FNV-1a-64 of the id, formatted as 8 lowercase hexadecimal characters.

Installing keeps the picked file name even when the selection is a symlink, because the refresh interval lives in that name and canonicalising first would copy the target's name. A file dialog that resolves the symlink before handing the path over yields the target's name; that is accepted rather than guessed at. A package names itself: a directory, or an archive whose entries all sit under one directory, is installed under that directory's name with a trailing `.swiftbar` removed, and a request that names the target keeps the name it was given. `disable_plugin` and `enable_plugin` only ever add or strip the `.disabled` suffix, and `remove_plugin` deletes; none of them rename a plugin to anything else.

### Plugin lifecycle

`plugin_dirs` keeps its order, and the first entry is the managed plugin directory. `Config::normalize` inserts the platform default when the list is empty, so a managed directory always exists; `--plugin-dir` replaces the list for the running process and its first entry is managed. A command-line override is never written back: the tray process keeps the file's value (command-line directories apply to one-shot CLI commands and to this run only), `App::file_plugin_dirs` is what the window edits and what `save_config` writes, and the override is re-applied to the running configuration afterwards.

Installing reads the selection into a package: `package::stage_path` takes a directory (a `plugin.*` entry required), a `.zip` (`stage_zip`, one directory level stripped, paths checked against traversal and symlinks), or a single file, under caps of 256 files, 8 MiB per file and 32 MiB in total. `package::write_package` stages the tree under a dot name inside the target directory, renames it into place under a name `valid_package_name` accepts, and makes the package entry executable; `write_plugin` does the same for one script. Both take `package::install_lock()`, because claiming a name is a check followed by a rename. `remove_plugin` deletes a file or a package directory and refuses any path outside the configured roots. `disable_plugin` renames a file or bundle to `<name>.disabled` and `enable_plugin` strips exactly one `.disabled` suffix; both refuse paths outside the roots and existing targets. `discover_disabled` walks the same roots with the same hidden-file and `.swiftbarignore` rules, collecting `.disabled` entries without descending into them; the reported name is the file name without the suffix, up to the first dot.

`state.json` is read only by the one-shot migration below. On the first start, `migrate_legacy_disabled` reads `<data>/trayscripter/state.json`, renames each listed plugin that still exists to its `.disabled` name, logs failures, removes the file and writes a `state-migrated` marker beside it. The marker is what makes the migration one-shot: a file re-created later is ignored, so no process can drive renames after the first start.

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

`Output.diagnostics` carries parser warnings with 1-based line numbers in the original stdout: header lines count from 1, body lines continue after the `---` line (`split_index + 2 + body_offset`). The parsed result is unchanged by a diagnostic. Reported cases are `parameter {key:?} has no '='`, `empty parameter key`, `unterminated quoted value for {key:?}`, `length is not an integer: {value}`, `length must not be negative: {value}`, `body indentation jumps from level {previous} to {level}` (previous starts at 0), `sfconfig: {reason}` (a gradient the renderer cannot use), `sfvalue is not a number: {value}`, `sfimage: {token:?} has no glyph`, `width and height size an image together` (one edge alone), `{width|height} is not a pixel count from 1 to 1024`, and `sfsize is not a positive number of pixels`. A render hint is reported here rather than at menu-build time, so a value the page cannot draw is visible in the plugin's own output. Output without `---` is valid and produces no diagnostics.

## 9. Plugin execution

The script is `plugin.entry`, with item arguments appended for item actions.

A run is composed from the environment pair the plugin's environment names: its `script` is the body that starts the script, its `command` is the argv template that body runs under, and its `path` is prepended to the child's `PATH`. `Config::environment(name)` resolves the name (a `[plugin_environments]` mapping, else the `Default` entry) into an `EnvironmentSpec`, whose `script`/`action` pairs and `vars` table are then all a launch reads. Both templates are rendered by `src/exec.rs`, and the body is written to a file under the cache directory (`trayscripter/run`), one per spawn because `{args}` varies per activation. The file is the transport: it has no argument-length limit, needs no quoting of the body into a command line, and leaves the child's stdin free for a streamable plugin's frames. Placeholders are rendered with POSIX shell quoting for a body, `cmd.exe` quoting for a Windows line, AppleScript string literals for an `osascript` body, and no quoting at all for an argv entry.

- Interpreter: `run_in_bash=true` (the default) names the login shell — `$SHELL`'s basename on Unix, `bash` on Windows — with `-l` for the shells that read their profile that way; the tray's own `PATH` is minimal, and the profile is where the user's comes from. `run_in_bash=false` (or a shebang that names an interpreter) uses the script's own first line: `{shebang}` is the interpreter name, `{shebang_abs}` its resolved path, `{shebang_raw}` the line itself. A shebang naming anything but a plain word is refused and `sh` is used, because the name goes into a shell command unquoted.
- Candidates: the `;`-separated entries of `environment_command` are tried in order, the first whose program resolves through `environment_path` and `PATH` winning; an unresolvable or unparsable one is logged at debug and skipped. All failing is an error naming `environment_command`/`environment_path`. An empty command runs the launcher itself.
- `{stdin}`: an argument that is exactly `{stdin}` is removed from the argv and marks that the body is written to the child's stdin before it is waited for. That is how `ssh user@host sh {stdin}` and `plink user@host sh {stdin}` receive a script without a local file; it is incompatible with a plugin that reads row input, because the body then owns stdin.

The working directory is the bundle directory or the entry's parent. `stdin` is null unless the environment asked for the body there.

Environment variables set for every run, overwriting inherited values:

| Variable | Value |
|---|---|
| `SWIFTBAR` | `1` |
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
| `XBARDarkMode`, `BitBarDarkMode` | `true` or `false` |
| `BitBar`, `XBAR` | `1` |
| `XBAR_PLUGINS_DIR` | plugin root |
| `TRAYSCRIPTER`, `TRAYSCRIPTER_VERSION` | `1` and tray version |

No variable claims a SwiftBar version: this program speaks the plugin surface and is not a SwiftBar release, and a plugin that branches on a version number would take a branch nothing here implements.

Bundles additionally receive `PACKAGE_DIR`, `PACKAGE_LIB_DIR`, `PACKAGE_BIN_DIR`, `PACKAGE_ASSETS_DIR` and `PACKAGE_RESOURCES_DIR`, joined under the bundle whether or not the directories exist.

Layers, lowest first: the table above, the environment's `vars` table (a name `env_name_ok` rejects is logged and skipped), the variables a `refreshplugin` URL passed for this run, then the plugin's declared variables and vars-file values, which fill only a name no earlier layer set.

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

A streamable plugin with `<trayscripter.refreshRunningStreamable>true</trayscripter.refreshRunningStreamable>` is restartable while it runs: `stream_started` sets `next_due` from the start of the stream, `now_due` admits a running restartable stream, and a due or manual refresh records `restart_after_stream` instead of killing the child immediately. The stream's cancellation path stops the child with SIGTERM, waits up to the 2 s grace reaping it, then kills the process group; the `StreamEnded` report takes the recorded reason and starts the new run. Without the tag a running stream is never scheduled and a refresh kills it immediately. `apply_frame` records `last_frame_ms` with each frame.

`refreshOnOpen` (the SwiftBar tag, `true` on click) runs the plugin before the menu is presented, so the menu is built from fresh output and the full interval starts again. Opening a menu also applies `refreshDelay`: a plugin that declares `refreshDelay` seconds has its next due time moved to `now + delay` when the refresh would land sooner, so a refresh does not replace — and close — the menu right after it opens. A scheduled plugin is never postponed this way: a cron occurrence is a fixed point in time and there is no interval that could cap the wait. The postponed wait is capped at one interval past the last run, so opening the menu repeatedly cannot starve a plugin. `refreshDelay` is skipped when `refreshOnOpen` triggered a run, because that run already reset the interval; it is accepted on every platform, while `refreshOnOpen` still needs a menu the app presents itself (macOS and Windows). The event loop waits until the earliest of the next due time, the next cycle tick and the next theme poll.

Refresh reasons: `FirstLaunch` at startup, `Schedule` from the timer, `Manual` from the menu, `MenuOpen` when `refreshOnOpen` is set and the menu is opened.

A manual refresh or a schedule tick while a plugin is running cancels and kills the current child through the child slot and starts the new run.

**Runs in flight.** At most `jobs::MAX_RUNS` (4) runs are admitted at once. A run that finds
every slot taken is queued with the reason it was asked for, and starts with that reason when
a slot frees; a queued run whose plugin disappeared by then is dropped. A slot is keyed by
`(plugin, sequence)`, so a run that a new refresh superseded frees its own slot and can never
release the newer run's.

**Blocked plugins.** A plugin whose configured environment cannot be resolved — an unknown
`environment` name, or a template the audit rejects — is `PluginState::blocked`: the sentence
is shown in its menu and on its Status tab, the scheduler starts nothing for it, and a manual
refresh returns before overwriting that state. A reload re-evaluates the environment, so a
fixed configuration unblocks the plugin without a restart.

**Disabled plugins.** Disabling renames the file with a `.disabled` suffix and enabling removes
it, so `plugin::discover` never lists a disabled plugin and every discovered plugin is
enabled. The page and the management menu read `plugin::discover_disabled`, which scans the
same roots one level deep with the same ignore rules, and marks a mapping whose plugin it does
not find.

A plugin reload — after add, remove, enable, disable or a configuration save — kills every child, increments every run sequence so late `RunDone` events are ignored, drops all trays and action ids, rediscovers the configured roots, and rebuilds the trays. A plugin that still exists keeps its output, error, run history and header index; a new plugin starts empty. Every plugin then starts a `Manual` run.

After `RunDone` the output or error is stored, the output is parsed, and the tray and menu are updated. `PluginState.last_run` keeps the raw stdout and stderr, exit status, timeout and truncation flags, the refresh reason and the finish time in Unix epoch milliseconds; `last_updated` and `next_due` stay `Instant` values and are converted to wall-clock milliseconds only when a snapshot is taken.

The event loop runs a 1-second tick thread for due plugins and uses `ControlFlow::WaitUntil` for the next deadline. Every 5 seconds the header index advances modulo the number of header lines when there is more than one; trays and the app-level sentinel visibility are refreshed. A theme change also rebuilds menus so theme-dependent icons update. Disabling from a menu renames the plugin file to `<name>.disabled` and reloads; enabling happens in the configuration window and reverses the rename.

`theme::current()` asks the platform: the portal `Settings` interface on Linux, `defaults read -g AppleInterfaceStyle` on macOS, `AppsUseLightTheme` in the registry on Windows; an answer of "no preference" or a failure maps to `Light`. The theme is polled every 5 seconds; a change rebuilds menus and re-renders tray icons. `Theme::text_color()` supplies the monochrome colour.

## 11. Tray rendering

There is one `TrayIcon` per plugin, built with the plugin id, a tooltip and a menu. A plugin whose last run failed has no item at all: `present::Presentation::update_tray` hides it instead of drawing an error glyph, so a session where nothing runs successfully shows the app-level tray and nothing else, and the failure is reported where it can be acted on — the `Plugins` submenu and the configuration window. An additional app-level tray is shown when no plugin tray is visible, or always when `always_show_app_tray` is set; it exposes the same application items as the `trayscripter` submenu of a plugin menu. Its status icon is the app icon alone (`src/appicon.rs`) — no title text on macOS and no text in the Linux/Windows pixmap — with the tooltip `trayscripter`.

The current header line is `header[header_index % header.len()]`. An empty header or empty output hides the tray icon.

On macOS the tray uses the native title: `set_title(Some(text_with_symbol_tokens_removed))` when text remains, otherwise no title; the icon is the symbol or decoded image, marked as a template when appropriate. Inline symbols are not rendered in the native title. `TrayIconBuilder::with_autosave_name` uses the 8-character identity hash.

On Linux and Windows the whole header line is rasterised into one RGBA icon; no title text is set. Leading and inline symbols, filled symbols, and `image=`/`templateImage=` are drawn into the pixmap. A line with no visible content hides the tray.

The tooltip is `tooltip`, else the metadata title when non-empty, else the plugin name. A failed run has no icon and no tooltip: the item is invisible until a run succeeds
(`present::Presentation::update_tray`).

Pixmap parameters:

- `scale = primary_monitor.scale_factor().unwrap_or(2.0) * config.tray_scale`, clamped to `[1.0, 4.0]`. Each platform's tray fits the published bitmap into a slot of its own size, so the setting decides the resolution behind the icon, not its visible size; Linux publishes the set at 1×, 1.5× and 2× of it, and an icon-only line is trimmed to its ink so the glyph fills the slot.
- `height = round(22.0 * scale)`, `font_px = round(15.0 * scale)`, baseline `= height * 0.78`.
- Left and right padding `2.0 * scale`; maximum width `320.0 * scale`.
- Text and inline symbols use `font_px`; a leading resolved symbol is drawn first.
- Font families are queried in order: `SF Pro Text`, `Inter`, `Segoe UI`, `Cantarell`, `Noto Sans`, `DejaVu Sans`, at normal weight/style/stretch, then any face. The chosen `fontdue::Font` is cached. With no font, symbols still render and a warning is logged once.
- Missing glyphs are skipped. Text is truncated with `…` when it exceeds the width cap.
- Colour is white on dark and black on light, alpha-blended by glyph coverage.
- The result is `tray_icon::Icon::from_rgba`; a line with no visible content returns `None`.

## 12. Native menus and actions

Menu construction is split in two. `menu::model` / `menu::app_model` (both in `src/menu/mod.rs`) decide what the menu contains and return a `MenuModel`: plain nodes with text, id, enabled/checked flags, an already-decoded icon image and accelerator, plus the id-to-action map. `to_native` turns that model into `muda` widgets. The split exists because `muda` may only create menus on the main thread on macOS: the model is pure data, so menu tests run on any thread of any platform, and the conversion happens where the event loop runs. A fresh `Menu` is installed when its content changed: on the click that is about to present it (macOS, Windows), or immediately (Linux).

Menu order:

1. every header line after the first as an item (unless `dropdown=false`); the first line is the tray icon and is not repeated in the menu, and no separator is inserted between the remaining header lines and the body;
2. the body tree;
3. a separator, only when at least one row precedes the built-ins;
4. built-in rows: `Refresh`; error details when in the error state; an actionable `About {title}` item when metadata title/version/desc exist and `hideAbout` is false; a disabled `Last updated HH:MM:SS` row in the user's timezone unless `hideLastUpdated`; a disabled `Last frame HH:MM:SS` row once `last_frame_ms` is set and `hideLastUpdated` is false;
5. a `trayscripter` submenu carrying the application items described below.

The application items are shared by every menu. `menu::trayscripter_items` builds `Refresh all`, `Settings` when the control server is running, a `Plugins` submenu, a separator and `Quit trayscripter`; `menu::build_app_menu` puts them under a disabled `trayscripter` title row for the app-level tray, and `menu::model` nests them as the `trayscripter` submenu of every plugin menu.

`Settings` opens the configuration window on the `Settings` tab (`open_settings_window_at(target, None, Some("settings"))`), not on the plugin list.

The `Plugins` submenu lists one submenu per enabled plugin — `Refresh`, `Settings…` when the control server is running, a `Variables` submenu when the plugin declares variables (with an `Edit variables…` action), and `Disable {name}` unless `hideDisablePlugin` (hidden by default) — then, after a separator, one `Enable {name}` row per disabled plugin. A plugin's own submenu row carries its state: a red `x-circle` when the last run failed, an amber `warning-circle` when its output produced parser diagnostics, and no icon otherwise (`menu::status_picture`; a native Linux menu has no row icons, so there the state is the configuration window's to show). `Settings…` opens the window on that plugin's page. Neither list repeats the application items, so there is no recursion. `Disable {name}` renames the plugin file to `<name>.disabled` and reloads; `Enable {name}` strips the suffix and reloads; the window performs the same two operations.

The disabled list is discovered once at startup, on every reload and on the five-second cycle tick, and cached in `App`, so building menus and answering snapshots never walks the plugin directories.

Actions for the application items keep stable ids across menus (`app:refresh`, `app:manage`, `app:quit`, `app:refresh:{index}`, `app:disable:{index}`, `app:enable:{path}`), so a menu built for one plugin can drive every plugin.

Menu updates are lazy where the platform allows it. On macOS and Windows the app presents menus itself: `tray::PRESENT_MENUS_OURSELVES` disables the platform's own menu-on-click, the click handler installs the pending content and then calls the item's `show_menu`
(`present::Presentation::present_menu`, `show_app_menu`). A run completion, theme change, disabled-list change or configuration reload therefore only *marks* a menu stale, and the installed menu is replaced at most once per click, from the handler that is about to present it — a menu is never replaced while it is open, without needing to know whether it is. `refreshOnOpen` presents the menu from the run handler and applies the pending content first.

On Linux the host (the StatusNotifier host) owns presentation: the item itself is ours (`tray/sni.rs`), so `PRESENT_MENUS_OURSELVES` is false there and changes are installed immediately; a host that supports `AboutToShow` reports the open through `menu_about_to_show`, which is handled as a click. There is no popup in our process to replace: `set_menu` swaps a snapshot handle and ksni emits `com.canonical.dbusmenu.LayoutUpdated`, which the host's `DbusmenuGtkMenu` applies to its live menu (waybar 0.9.24 creates the menu once and never rebuilds it). Refreshing therefore updates an open menu in place rather than dismissing it; whether a structural change is relaid out or the popup is dismissed is host and GTK-version behaviour. `refreshDelay` remains useful there to keep the content stable while it is read.

Signatures avoid needless work in both modes: `present::Presentation::app_menu_signature` covers the plugin set, their names and enabled flags, the disabled list, `always_show_app_tray` and whether the control server exists — no clock. `menu::plugin_menu_signature` covers theme, the plugin's parsed output, error, metadata flags, the rendered `Last updated` stamp, `last_frame_ms` and the shared application items. A click that finds no change installs nothing.

`Last updated` shows a fixed wall-clock time (`HH:MM:SS` in the user's timezone) taken from `last_run.finished_ms` rather than a relative age. An age would change on every tick and force periodic menu replacement; a stamp stays true without one. The configuration window shows relative ages live in the plugin `Status` tab. No menu currently carries time-relative content, so nothing on a timer closes a menu.

### Global shortcuts: X11 grabs, or the portal

A `shortcut=` chord is a global key: the same action as clicking its row, from
anywhere. `hotkey::Registry` keeps one table (`chord -> action`) and two
backends. An X11 session grabs the chord with the platform API, and a press
arrives as a hotkey id that maps back to the chord.

A Wayland session cannot grab a key at all: the compositor owns the keyboard and
delivers keys only to the focused surface, and an X11 grab through XWayland
fires only while an X11 window has focus — a silently dead chord, which is worse
than none. There the chords are asked of `org.freedesktop.portal.GlobalShortcuts`
instead (`portal::shortcuts`): `CreateSession`, then one `BindShortcuts` with a
`preferred_trigger` per chord (the XDG shortcuts specification's spelling —
`CTRL+ALT+t`, not our `ctrl+alt+t`), and every `Activated` signal is forwarded to
the event loop as `UserEvent::PortalShortcut`. The chord is the shortcut id, so
an activation names its own action.

The difference is not cosmetic: the binding belongs to the person, who binds,
rebinds or revokes it in the compositor's settings, and a chord they leave
unbound simply never fires. A session binds once, so a different set of chords
means closing that session and opening another — which is why an unchanged set
is never rebound. GNOME 48+, KDE Plasma and Hyprland implement the interface;
`xdg-desktop-portal-wlr` does not, so a wlroots compositor keeps the log line
and the `--trigger` route below.

`trayscripter --trigger '<plugin>:<row title>'` runs one menu action in the
running tray through the control protocol. It exists for the compositors that
will not hand out keys — the chord lives in their configuration — and it is also
the answer for a key the portal's dialog would not accept.

### Rich menus: their own process on Wayland

A Wayland client cannot place its own window, and the placement a menu needs at the tray icon would be an `xdg_popup` anchored to a surface the StatusNotifier host owns, not us. Which of the two draws it comes from the toolkit itself, not from the environment: `webview::rich_menu_in_process` asks GDK for the display it actually connected to. An environment-only test refused richer menus in sessions where the configuration window demonstrably works, and the two must not disagree.

The tray therefore does not draw a rich menu on a native Wayland session: it starts a **menu process** (`--menu-window <spec>`, one per open menu) that owns the surface while the tray owns the content and the actions. The process asks the tray for the document once (`MenuDocument`), then for the rows every 700 ms (`MenuRows`) so a refreshing plugin's menu follows its output, and reports what the person chose back over the same control protocol (`MenuEvent`), which the tray handles exactly as it handles the in-process page's messages. The menu ends when the process ends: the tray kills it to close the menu, and the process exits itself after reporting a dismissal. A dismissal the page reports closes the menu the ordinary way, by the tray ending the process. A process that ends *without* the tray asking — its window destroyed by the compositor, or a page that exited without reporting — is reported to the app, which drops the menu it can no longer show, so the next click opens a new process instead of doing nothing.

The surface comes from `menu_surface`, a Linux setting: macOS and Windows draw the menu in a window of their own, so the row is not offered there and a value left in the config file is ignored with a log line.

| Value | Surface | Notes |
|---|---|---|
| `auto` | layer shell, else fullscreen | the layer surface is `overlay`, anchored to every edge, exclusive zone 0, keyboard on demand |
| `layer-shell` | `zwlr_layer_shell_v1` | loaded at run time from `libgtk-layer-shell.so.0`, so a machine without the library still runs the tray |
| `fullscreen` | `xdg_toplevel` fullscreen | the fallback for a compositor without layer shell: `auto` and `transparent` leave it transparent, so the compositor decides what shows beneath (Mutter keeps drawing the desktop, sway stops drawing what a fullscreen window covers); `screenshot` paints its picture once one lands |
| `x11` | an X11 window, GDK forced to X11 | needs a reachable `DISPLAY` (XWayland counts); without one the tray warns and uses the layer shell |

A plugin with `refreshOnOpen` refreshes before its menu appears; where the host presents the menu it draws that menu again, and on Linux, where the app is the only presenter, the menu is drawn once the run ends (the click position is kept for it).

A menu process that cannot open its window — the engine aborting the Wayland connection, a dead `DISPLAY`, a missing document — is retried once with the dmabuf renderer disabled, and if that fails the plugin is latched to the native menu for the rest of the run. `menu::renderer_choice` holds both latches, so a native menu that cannot be built moves to the rich renderer once as well, and a plugin whose two renderers both failed stops trying instead of alternating.

Measured on sway: a normal window is tiled or compositor-placed, `set_maximized` is ignored for floating views, a transparent fullscreen composites to black, and only the layer surface lands where the menu belongs with the desktop visible through it.

### Rich menus: the rich renderer

A menu that carries formatting the native widgets cannot draw (`color`, `sfcolor*`, `font`, `size`, `md`, `ansi`, `badge`, `tooltip`, a styled span) is rendered as HTML and shown in a borderless `wry` popup instead. `menu_renderer` decides who draws a menu: `auto` (the default) hands a menu to the rich renderer only when it carries that styling, `rich` hands every menu to it, and `native` never does. In all three cases the build needs the `webview` feature and the platform must be able to place a window: macOS and Windows in a popup of the tray's own process, and Linux in a window of its own — in-process on an X11 session, a menu process on Wayland. A build without the feature and a plugin whose rich menu failed before keep the native menu; on Linux the menu process draws the rich menu on whatever display the toolkit connected to, so a Wayland session gets one too (`webview::rich_unavailable_reason` returns `None` there). `webview::rich_unavailable_reason` names anything that does prevent it, the tray logs it once at startup and on save, and the configuration page and the plugin `Info` tab show the same sentence, so a renderer that cannot run never looks like one that was ignored. `menu::renderer_choice` is the single place that decides, and it returns the reason with the answer, so the plugin `Info` tab can state which renderer draws that plugin's menu and what settled it — `rich`/`native` followed by, for example, `the menu is plain text, so native is enough`. The decision is re-evaluated on every presentation, not at startup.

The Linux item is owned directly (`tray/sni.rs`): it publishes the icon at three sizes for the host to pick from, and it decides `ItemIsMenu` from who presents the menu. Where the host presents it, `ItemIsMenu` is true, so a left click opens the menu — the host then calls `menu_about_to_show`, which is where the header action, `refreshOnOpen` and the menu-dwell timer run, the same work a click does elsewhere. Where the webview popup presents it, `ItemIsMenu` is false, so the left click arrives as `Activate` with the icon's screen position and the popup opens there. Changing the owner respawns the item, because `ItemIsMenu` is compiled into it.

`menu::MenuModel` carries a `present::RowView` per row, so a presenter draws what was resolved once for it: the text with its spans and one colour per inline symbol, the picture, `enabled`, `checked`, `color`, `font`, `size`, `badge`, `tooltip`, `alternate`, `fold`, whether the styling needs a rich presenter, and the accelerator in the two spellings — the text the row shows and the chord the page matches key events against. The rich page answers a row's `key=` itself: the row carries `data-key` and the page's keydown handler activates the matching row, so an accelerator works in both renderers (the native menu hands the parsed one to its toolkit). `MenuModel::needs_rich` is true when any row or submenu is rich. Native widgets continue to use text, icon, enabled, checked and accelerator only, so a native menu is byte-for-byte what it was; the styling simply reaches no widget there.

`menu::html` turns the model into a self-contained document: theme colours from `Theme`, one `.row` per entry, the text as spans, then the badge and the shortcut; separators become `.sep`. A row's left edge is one leading column: a checked row draws the tick there, an unchecked row with a tray-sized picture draws the picture there, and a checked row with a picture keeps the picture after the column (`present::RowView::picture_fits_column`). A picture the line sized with `width=`/`height=` keeps its own box after the column, because the column is one glyph wide and a chart inside it would paint over its own label; those numbers are the page's pixels, not the device's, so a plugin writes the size it wants on screen. A row that is only such a picture spans the whole width — no empty column, no empty label — and the panel grows to fit it. The column is always emitted by default; `hide_empty_icon_column` lets a panel whose rows have neither a tick nor a column-sized picture drop it (`panel_lead`), which is opt-in because the column is what lines the labels up. A folded group's children count with their parent, an ordinary submenu decides for itself. The icon is an inline PNG or an SVG data URI. `color`/`sfcolor` values of the form `light,dark` pick one by theme. An inline symbol is drawn as a CSS mask over its colour, so `sfcolorN` applies to symbol *N*. The popup is one monitor-sized surface: its window is sized to the monitor it covers (`monitor size / scale factor`), the page places the panels inside it, and a panel taller than the space scrolls (`max-height: calc(100vh - .62em)`). There is no per-row geometry in the app any more — the CSS owns it, in `em` around the desktop's own font size. A long label ellipsises instead of widening the window.

A rich menu is **one monitor-sized surface**, not a window per menu level. The window covers the monitor that holds the anchor, is borderless, always on top and takes focus; the page paints only its panels, so the rest of the screen shows whatever the window puts behind them. How that is done is `menu_backdrop`:

- `auto` (default) — transparent wherever a desktop can show through the window: macOS (`NSWindow` `opaque = false`), Windows (a DWM-composited layered window), a layer surface, a fullscreen window whose toolkit is Wayland, and an X11 window under a compositing desktop (`spec.composited`, which is the session's answer on Wayland and GDK's on an X server). A fullscreen window with an X11 toolkit, and an X11 window with no compositor behind it, carry a **screenshot** instead: the grab looks the same with or without a compositing manager, though it does not move while the menu is open, and on such a session a transparent window could paint whatever the buffer holds. A grab that fails leaves the window transparent where a compositor is there to show the desktop, and only an X server with none gets the flat sheet.
- `transparent` — always the transparent window, for a Linux session whose compositor is known to work.
- `screenshot` — always grab the monitor when the menu opens and paint that behind the panels: the tray's portal picture on any surface, or the process's own X11 grab where the tray says a grab of this session is possible. A menu waits up to 900 ms for a grab in flight, so the first menu of a run is painted too. Until a picture has landed the surface is transparent and the compositor shows whatever it draws behind the window — the desktop, or nothing under a compositor that stops drawing beneath a fullscreen surface — because the engine's grey over a live desktop is worse than a moment of the desktop itself. The backdrop then no longer moves while the menu is open, which is the price of needing no compositor. An X11 screen is read through GDK, macOS (CoreGraphics, which needs the Screen Recording permission) and Windows (GDI) through `xcap`, and a Wayland session through `org.freedesktop.portal.Screenshot` — `interactive=false`, `modal=false`, `parent_window=""`, the answer read from the `Response` signal on the request path derived from our own `handle_token`. The portal's answer may wait for the compositor's consent dialog, so it is never awaited on the thread that owns the window: `portal::Cache` refreshes in the background while no menu is open, and a menu paints the last grab or stays transparent. Only the tray asks: the permission belongs to the application, and the menu process asks the tray for the cropped picture over the control protocol (`MenuBackdrop`). That happens whatever surface the menu is drawn on — a menu on an X11 *surface* inside a Wayland session cannot grab either, because its XWayland root shows only X11 clients — and the answer says whether this process may take an X11 grab of its own (`direct`), so a session that can be read directly keeps the in-process grab and a Wayland session gets the portal picture or nothing. Where the screen cannot be read at all the menu is not left with a flat sheet if it can be avoided: `webview::plan_backdrop` resolves the request before the window is built, and on a platform that blends transparent windows the menu shows the live desktop instead. A surface that can neither be grabbed nor blended keeps the flat dark sheet, so the panels are never left on black. Either way the reason is logged once at `warn` — a silent grey menu tells the user nothing.

`menu_backdrop` is offered on every platform; `menu_surface` is not, because layer shell, fullscreen and X11 are what a Linux compositor or an X server offer — macOS and Windows draw the menu in a window of their own, and a value left in the config file there is ignored with a log line. The settings page filters its rows by `snapshot.platform`, and an `@`-prefixed entry in a row's list is a condition on the draft rather than a platform: the two action templates appear only while `action_uses_environment` is off. The executable-bit row is Unix-only.

The capture is downscaled to 640 pixels wide before it is embedded, because it travels into the page as a data URI, and it is re-taken every time the menu is presented so the backdrop reflects the screen as it is then.

The document holds the whole tree. A submenu is a `.panel` nested inside its parent row (`data-panel="panel3"`, `hidden` until opened), so a chain is one subtree: the pointer moving from a row into its submenu never leaves the menu, and no cross-window enter/leave exists to lose. The page script does the interaction: hovering a `.row.sub` for 150 ms or clicking it positions that panel from the row's own `getBoundingClientRect` (to the row's right, flipped to its left when it would leave the viewport, clamped inside it), closes any panel opened at that level, and marks the row `.open`; hovering a row that opens nothing closes the panels of that level. The root panel is placed once from the anchor the app writes into the document (`data-anchor="tray"`/`"click"` plus its position), centred under the icon and flipped above it when there is no room below.

Because the panels are content-sized by CSS there is no window sizing, no resize race, and no empty band under a short menu. A click outside every panel asks the app to close the menu and is consumed, as a menu grab does; Escape and an item click close it too, and an item click runs its action first.

The page talks to the app through its navigation policy: it sets `location.href` to `trayscripter://message/<percent-encoded JSON>`, the handler decodes it with `webview::message_from_url`, feeds it to `webview::parse_ipc` and cancels the navigation, so nothing leaves the process. Only two messages exist — `{"activate":"<id>"}` (run the action, then close) and `{"close":true}` (a backdrop click or Escape) — because everything about submenus happens inside the page. The page's own document load is the only navigation allowed; every later one is refused. `wry`'s script-message bridge (`window.ipc.postMessage`) and `WebViewBuilder::with_html` were both tried first: on WebKitGTK 4.1 here the bridge never reaches the host and `with_html` renders an empty page, so the popup loads a percent-encoded `data:` URL and speaks through navigation instead (recorded in `PROBLEMS.md`). The menu itself is dismissed by a backdrop click, by Escape, by running an item, or by losing focus to another application; the pointer leaving it does not close it, as with a native menu. Open submenus are part of the same document, so they are drawn, positioned and highlighted without the app's involvement.

On macOS a borderless window of an accessory app may not become key, so Escape may not reach the page there; the backdrop click, an item click and the focus loss remain. That is a platform constraint, recorded in section 17 rather than worked around with a global event tap. Mapping or re-placing one of our own windows briefly takes the focus away from the menu, and a focus-follows-mouse setup moves it to whichever window the pointer is over, so a focus loss within 400 ms of placing a window is ignored and the focus taken back. That time guard is the whole rule: nothing tracks which window took the focus (`tao` does expose `cursor_position()`, so the pointer test is available, but it is not written). Any other focus loss dismisses the menu. The rule was intended to ask who took the focus; nothing tracks `Focused(true)` yet, so in practice the 400 ms guard is the whole rule (`PROBLEMS.md`, "The focus-loss rule runs ahead of the implementation" — `tao` does expose `cursor_position()`, so the alternative is available). The renderer trades native arrow-key navigation for rich text: rows are not focusable and there is no keyboard traversal. An open popup is updated in place — `document.getElementById('menu').innerHTML` — so a stream frame or a theme change does not dismiss it; a new popup is only created when none is open. Placement is `webview::place`: a `Tray` anchor centres on the reported icon rect and prefers the side away from the monitor's nearest edge; a `Click` anchor puts the top-left at the click. Everything is clamped inside the monitor.

On macOS and Windows the popup replaces `TrayIcon::show_menu` for rich menus and the native menu stays attached but is never shown by the platform, because the app presents menus itself. On a Linux X11 session the StatusNotifier host would show its own menu first, so a rich plugin's item is created with no menu and with `ItemIsMenu` false (`tray::create`'s `attach_menu` false, re-applied on every rebuild), which sends the left click to the app as `Activate` with the icon's position; a rich plugin whose popup could not be created is logged once, falls back to the native menu and is not retried until the next reload. On Wayland the same item is created with no attached menu, because the menu process presents the rich menu itself and the host never shows one.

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

When `terminal=true`, step 2 writes the action to its own script (working directory, plugin environment and variables, then `exec` of the command), then composes the two layers: the environment body wraps that script, the presentation body runs the environment command line, and `presentation_command` opens the window. `src/terminal.rs` renders `presentation_command` with the launcher path and runs it through `/bin/sh -c` on Unix and `cmd /C` on Windows with null stdio; the presentation body is AppleScript when the command's first word is `osascript`, a batch file on Windows, and a POSIX shell script elsewhere. The terminal owns the process from then on, so it is not tracked or killed on quit. On any failure the action logs `action {command}: cannot open terminal: {error}; running headless` and continues headless.

A `webview=true` document is a resizable `tao` window titled `{plugin name} — trayscripter`, holding a `wry` webview: WKWebView on macOS, WebView2 on Windows, WebKitGTK 4.1 inside the window's GTK vbox on Linux. `webvieww`/`webviewh` set the logical size (default 500×400) and `zoom` scales the page with SwiftBar's `transform: scale(…)` plus a compensating width, re-applied whenever the page finishes loading; values outside `0.1..=5.0` clamp into it and an unparsable one means 1. Documents navigate freely, unlike the popup. `persistentWebView=true` keeps an open window for the same plugin and URL, raises it instead of reloading; otherwise a new request replaces the previous window. Closing the window drops it, `webview_devtools = true` opens the engine's developer tools, and a creation failure — WebView2 missing, WebKitGTK unavailable — logs once per plugin and opens the URL in the system browser instead.

On macOS and Windows a header line with an action sets `show_menu_on_left_click(false)` and `show_menu_on_right_click(true)`; the left click runs the actions and the right click opens the menu. Without an action both clicks open the menu. On Linux the item always opens its menu, so the header action runs when the menu opens (see below).

With `refreshOnOpen` on macOS and Windows host auto-open is disabled; the click runs any header action, starts the plugin with `MenuOpen`, and the rebuilt menu is shown from the handler of that run — `RunDone` for a one-shot plugin, the first `StreamFrame` for a streamable one. A run superseded by the click (for example the stream it restarts) does not consume the pending presentation; only the run the click started presents it, and a stream that dies before its first frame drops it. On Linux the host opens the menu and reports that through `menu_about_to_show`, so the same handler runs there — header action, `MenuOpen` run, then the rebuilt menu is published for the host to draw.

### Permission model

The model is exceptions-only: everything that is not the documented default asks once, and the answer can be remembered.

- Fixed default: `internal` origins (menu rows) are allowed; `cli` and `handler` origins
  **ask** for every command kind — run, run-with-variables, enable, disable, refresh-all,
  notify, install, ephemeral.
- Remembered exceptions are `{ plugin, kind, decision }` with `plugin: Option<String>` for
  the verbs that name no plugin (`refreshallplugins`, `notify`, a `toggleplugin` without a
  name). Listed in the settings page with **Revoke**, replacing the current `URL variables`
  list, whose entries migrate to `RunWithVariables` allowances.
- **`addplugin` always asks** and is never rememberable, from any origin.
  **`setephemeralplugin`** asks only for external origins: a menu row may create an
  ephemeral plugin without a prompt.
- The notification `href` may use any absolute scheme; the prompt shows the scheme when it is
  not `http(s)`.
- `url_access` stays as the outer ceiling and the registration gate; the decision function
  consults it first.
- The prompt names the intent — "Run `overview` now", "Enable `x`", "Post a notification,
  linking to `file://…`", "Install plugin `p` from https://…" — with **Allow once**,
  **Always allow** (this plugin/kind), **Always deny**, **Cancel**.

## 13. Planned features (unscheduled)

None of these is scheduled. The set, priority and order are decided by the user.

### What the environment model does not do yet

- An environment cannot inherit another, so two recipes that differ in one field
  are two full entries.
- A secret (an SSH key path, a token) has no home but the configuration file,
  which is readable by its owner and no one else; there is no encrypted store.
- Deleting an environment rewrites the mappings that named it in the same edit,
  and a mapping left behind by hand is dropped at the next normalisation with a
  warning.

### Native-menu badge and ANSI colour

Native menus render neither; the rich renderer does. Only a platform-specific attributed or owner-drawn native menu item would change that.

### Long tail

Sleep/wake timestamps (`OS_LAST_SLEEP_TIME`/`OS_LAST_WAKE_TIME` are exported empty), a plugin repository, translations and a preferences surface are not committed. Shortcuts plugins and binary-plugin xattrs are outside the compatibility target and not supported.

## 14. Configuration and data locations

Config path: `--config`, else `dirs::config_dir()/trayscripter/config.toml` (`~/Library/Application Support/trayscripter/config.toml` on macOS, `%APPDATA%\trayscripter\config.toml` on Windows). A missing file means defaults; the tray app writes the effective configuration on startup when it had to fall back to the platform `terminal` template, so first start creates the file and logs `wrote configuration <path>`. A configured plugin directory that does not exist is created at startup (`created plugin directory <path>`). A leading `~/` or `$HOME/` in paths is expanded.

The base file is read-only when a package manager owns it (the home-manager module links it into the store), so a save never writes it: settings go to the sibling override `<stem>.local.toml` (`config.local.toml`), which load merges over the base table by table, and which is regenerated on every save as exactly the keys that differ from the base (`Config::write_override`, `override_path`). A key set back to the base value leaves the override. A base key the configuration can no longer express (an optional value cleared to its skipped default) cannot be unset through the override and is logged as `cannot unset`. Without a base file the override holds the whole configuration and loads as the default path's file.

```toml
plugin_dirs = []
timeout_secs = 120
auto_chmod = true
log_level = "info"
tray_scale = 1.0
tray_compact = false
menu_scale = 1.0
settings_scale = 1.0
always_show_app_tray = false
run_at_startup = false
url_access = "all"
presentation_command = "osascript {script}"
presentation_script = "on run\n  set target to {run}\n  …\nend run\n"
menu_renderer = "auto"
menu_backdrop = "auto"
menu_surface = "auto"
menu_shadow = "auto"
hide_empty_icon_column = false
webview_devtools = false
refresh_env_allowed = []
overrides = []

[[environments]]
name = "Default"
command = "sh {script}"
script = "#!/bin/sh\nexec {shebang} {script} {args}\n"
path = ""
vars = [{ name = "DEMO", value = "1" }]
action_uses_environment = true
action_command = ""
action_script = ""
```

`[[environments]]` is the environment layer: where a script runs. The first
entry is named `Default` and cannot be deleted; a later one is picked per plugin
through `[plugin_environments]` (plugin name part → environment name). Its
`vars` table is exported above the built-in variables and below a
`refreshplugin` URL's export. `presentation_command` and `presentation_script`
are the presentation layer: which window shows a `terminal=true` action, with
`{run}` carrying the environment command line, so presentation always wraps
environment. `action_uses_environment` gives `bash=` actions the plugin's
environment; when it is false, `action_command` and `action_script` are used,
and a blank field inherits the environment's.

The placeholder vocabulary is per layer, and the layer decides what a name means: a command template knows the body file it starts — `{script}`, `{script_dir}`, `{script_name}`, `{script_posix}` and `{script_text}` (the body itself, for a command that carries it elsewhere, e.g. `ssh host sh -c {script_text}`) — plus `{cwd}`, `{cwd_posix}` and `{path}`; a body template knows the plugin — `{plugin}`, `{plugin_dir}`, `{plugin_name}`, `{plugin_rel}` (the plugin inside `{cwd}`, which is how a container reaches it), `{plugin_posix}` — plus `{args}`, `{cwd}`, `{path}`, `{shebang}`, `{shebang_abs}`, `{shebang_raw}`, `{command}` (the rendered `{shebang} {plugin} {args}`) and `{script_body}` (the plugin's own text, up to 1 MiB, read only for a body that asks for it); a presentation body knows `{run}`. `:raw` inserts a value with no quoting layer and `:slash` writes a path's `\` as `/`; both may be combined. `validate_templates` refuses an unknown name, an unknown modifier, a placeholder from the other layer, and a `presentation_command` without `{launcher}`; `normalize` replaces a template that fails with the platform default so one typo cannot fail every run, and the settings window reports the error instead of saving it.

`Config::write_to` edits the document instead of regenerating it. The file is parsed as a `toml_edit::DocumentMut`, a fresh document is merged in, and every item that already says the same thing keeps its text, its spacing and its comment — `[plugin_environments]` and `[plugin_environments] = {}` count as the same setting, so a table form is not rewritten into an inline one. An `[[environments]]` or `[[overrides]]` array that changed is written fresh, because an array of tables has no identity to match entries by, so comments inside those entries are dropped. A key absent from the file is added at the end. The temporary file is named per write (target name, process id, counter) and renamed into place, because two saves into one directory at the same moment must not share a path.

Launchers are written to `dirs::cache_dir()/trayscripter/run`, one per spawn, mode 0700 on Unix, and entries older than ten minutes are removed before each write.

`environment_path` is a `;`-separated list on Windows (a `:`-separated one elsewhere) of directories prepended to a script process's `PATH`. The directories deliberately stay out of the tray's own environment: an MSYS2 or Git-for-Windows `usr\bin` shadows Windows' `find.exe` and `sort.exe`, which native tools and build systems call.

`menu_shadow` is `auto`, `on` or `off`: whether a rich menu's panels paint a shadow. `auto` is `on` everywhere except macOS, whose transparent window draws a hairline at the edge of a faint shadow whichever way it is drawn (a `box-shadow` is cut at its extent, a `drop-shadow` filter at its filter region); `on` and `off` force it. The shadow lives on a `.surface` element behind each panel — never on the scrolling panel, and never on an element that is an ancestor of the nested submenu panels, which are `position: fixed`.

`hide_empty_icon_column` (default `false`) lets a rich menu's panel drop the column it keeps for ticks and leading pictures when nothing in that panel uses it; the column stays by default because it is what lines a plugin's labels up, and a picture the line sized with `width=`/`height=` does not count as a user of it.

`menu_renderer` is `auto`, `native` or `rich`: `auto` draws a rich menu in the webview popup where the platform allows it, `native` always uses the platform menu. Any other value logs a warning and means `auto`. `menu_backdrop` is `auto`, `screenshot` or `transparent` and chooses what a rich menu puts behind its panels; `auto` means a transparent window on macOS, Windows and a Wayland session, and a screenshot on an X11 session, where a compositor is not guaranteed. `webview_devtools` opens the web engine's developer tools in every embedded webview, the menu included.

`always_show_app_tray` defaults to `false` (sentinel only when no plugin tray is visible); `true` keeps the app-level tray visible permanently. `plugin_dirs` defaults to the platform plugin directory: `~/Library/Application Support/trayscripter/Plugins` on macOS, `$XDG_DATA_HOME/trayscripter/Plugins` on Linux, `%LOCALAPPDATA%\trayscripter\Plugins` on Windows. An override is `{ path = "<glob>", enabled = <bool> }`; the glob is matched against the canonical plugin path and against the path relative to its plugin root.

`presentation_command` is a trusted command template for `terminal=true` actions and must name `{script}`, the body file written for that window. When it is absent or empty it takes the platform default: `osascript {launcher}` on macOS (with the AppleScript body above, which waits for Terminal.app's shell), `$TERMINAL -e {launcher}` when `TERMINAL` is set, otherwise the first installed of `x-terminal-emulator -e`, `gnome-terminal --`, `konsole -e`, `alacritty -e`, `kitty {launcher}`, `wezterm start --`, `foot {launcher}`, `xterm -e`, each in the syntax its program takes, on Linux, and `wt -d {cwd} cmd /c {launcher}` when `wt` exists or `cmd /c start "" /k {launcher}` otherwise on Windows. `environment_command`'s default is `{launcher}` on Unix and, on Windows, Git for Windows' bash, then MSYS2's, then any `bash` on `PATH`. On a first run — no configuration file — the effective configuration is written, so the platform's own templates are there to read and edit.

The settings window's presets are UI-only data: a label, the platforms it applies to, and the fields it fills. Nothing in the program reads them, so a new preset is a row in the page and a named environment later needs no new mechanism — only a table of environments and a name on the plugin.

The configuration window saves through the tray process, which validates the submitted templates (before normalisation, so a typo is reported rather than repaired), normalises the rest of the `Config`, rejects an invalid `log_level`, `menu_renderer`, `menu_surface` or `menu_shadow`, keeps the command-line plugin directories authoritative, and writes a per-write temporary file in the target directory before renaming. A failed validation or write leaves both the active configuration and the file unchanged.

Data locations: per-plugin data and the UI endpoint under the application data root (`dirs::data_dir()`, or `dirs::data_local_dir()` on Windows), cache under `dirs::cache_dir()`, vars at `<entry>.vars.json` or `<bundle>.vars.json`, and launch scripts under `dirs::cache_dir()/trayscripter/run/` (one per spawn, pruned after ten minutes).

The central log file is `~/Library/Logs/trayscripter/trayscripter.log` on macOS, `$XDG_STATE_HOME/trayscripter/trayscripter.log` (falling back to the data root) on Linux, and `<data>/trayscripter/logs/trayscripter.log` on Windows. Both processes append to it with owner-only permissions on Unix; on Windows it inherits the per-user profile ACL. It is never rotated, truncated or deleted in M2. The configuration window reads it directly and shows the last 8 MiB when it is larger.

## 15. Platform matrix

| OS | Tray backend | Menu backend | Execution | Known limitations |
|---|---|---|---|---|
| Linux | `StatusNotifierItem` owned directly through `ksni` (no GTK) | the menu model published as a DBusMenu; rich menus on one monitor-sized `wry`/WebKitGTK surface with a screenshot backdrop | environment templates (login shell by default) | accelerators are passed to the host but most hosts draw no shortcut text; the backdrop is a still image, so nothing behind the menu animates while it is open |
| macOS | `NSStatusItem` via `tray-icon` | `muda` (AppKit); rich menus on one transparent monitor-sized `wry`/WKWebView surface | environment templates (login shell by default) | title and image are native; a borderless accessory-app window may not take key focus, so Escape may not reach the page (backdrop click, item click and focus loss still close it) |
| Windows | `Shell_NotifyIcon` via `tray-icon` | `muda` (Win32); rich menus on one transparent `wry`/WebView2 surface | environment templates (a POSIX shell is required) | a plugin is a POSIX shell script, so the default names Git for Windows' bash, MSYS2's and then `PATH`, and a machine with none of them fails with the error from `environment_command`; WebView2 is a runtime component, without it documents open in the browser and rich menus stay native |

No libappindicator or GTK tray dependency is used. Phosphor fonts are bundled on all platforms.

## 16. Testing and verification

Test layers:

- Unit tests inside modules for pure helpers (parameter tokeniser, interval parsing, due-time arithmetic, OS-version parsing, click policy, text truncation).
- Integration tests in `tests/` for parsing and diagnostics, parameters, metadata, discovery, plugin lifecycle, logging, configuration, runner, scheduler, streamable-plugin framing and `stdin`, icons, tray rendering, menus and the CLI. The stream suite is Unix-only: its fixtures are shell scripts. Menu tests assert on the `MenuModel` rather than native widgets, which is also what keeps them runnable on macOS.
- Fixtures in `testdata/plugins/` for manual desktop verification and CLI checks.

The desktop verification of M2 was performed by the user on macOS: menus refresh on open without closing, `terminal=true` actions launch through the configured template and behave like SwiftBar, the configuration window is single-instance and raises rather than duplicating, and `Quit trayscripter` closes it.

Commands, with the pinned toolchain: `cargo +1.99.1 fmt --check`, `cargo +1.99.1 clippy --all-targets -- -D warnings`, `cargo +1.99.1 test`, `cargo +1.99.1 build --release`, `cargo run -- --dump <plugin>`, `cargo run -- --render-tray <plugin> --out <png>`, and a manual desktop run of the tray and of `Settings`.

Testing policy: there is no fixed coverage target. Non-trivial behaviour is tested with normal, error and edge cases where meaningful; trivial getters, setters and shorthands are exempt. Interfaces are designed testable with pure functions; the process spawner is isolated in `runner`/`menu::action`, and OS openers live in `platform`. Automated tests never require a display, network, elevated privileges or multi-second sleeps. Manual verification covers tray, menu, configuration-window and terminal surfaces that cannot be automated headlessly.

## 17. Known limitations and deferred features

See the feature-status table in section 3. In summary: native badge and ANSI colours, sleep/wake timestamps, a preferences UI, a plugin repository and translations are deferred. Shortcuts plugins and binary-plugin xattrs are not supported. Nothing is planned for the rich formatting, the rich dropdown, the embedded windows, the URL scheme or the long-tail parameters any more: they are implemented.

### Runtime constraints that are not defects

These are properties of the engines, the compositors and this development VM. They are recorded here so a reader does not mistake them for open bugs; `PROBLEMS.md` holds only open defect work, and is empty at milestone completion.

- **The WebKit engine can die on a Wayland session with the NVIDIA EGL stack**, before any page paints, and the failure is upstream (WebKit 280210, fixed in 2.54.2). Every process that hosts the engine sets `__NV_DISABLE_EXPLICIT_SYNC=1` before the toolkit starts, and a menu process that dies with the display error is restarted once with the dmabuf renderer and accelerated compositing off. The settings window retries with the dmabuf renderer alone, because the software compositor path costs rendering for nothing there.
- **A session that publishes no XSettings DPI** (`gtk-xft-dpi` at `-1`, as KDE's "scaled by the system" does) makes WebKit multiply a negative factor into its device pixel ratio, and the page then lays out in a negative viewport. The DPI is pinned to 96 before the engine is created, and a page that still reports an unusable viewport leaves with a distinct exit status so the tray can respawn it with the DPI pinned and then on another surface.
- **The stylesheet is written in viewport units** (`calc(N * 0.1vw)`, design width 1000) because that is the one formulation every engine here draws at the right size whatever the layout viewport turns out to be.
- **An X11 window repaints only what it is told to damage, whether or not a compositor sits above it**; on an X11 surface the page therefore damages its whole viewport on hover (coalesced per frame), an update damages the engine's widget, and the toplevel is damaged once after mapping. That follows the window the toolkit creates (`webview::toolkit_is_wayland`), not the session: an X11 window inside a Wayland session needs the workaround exactly as much as one on an X server.
- **XWayland cannot see Wayland-native windows**: a grab of its root window is black wherever the desktop shows them, so no grab is taken for an X11 window inside a Wayland session — the menu is transparent there (or carries the portal's picture) and only an X11 session's grab is painted. That includes the case where the tray cannot be asked: a menu without an answer takes no grab of its own.
- **A fullscreen surface is only as good as the compositor behind it.** Where the compositor has no layer shell the menu uses a fullscreen window: Mutter keeps drawing the desktop below it, so the page stays transparent there, while a compositor that stops drawing what a fullscreen window covers (sway) leaves the panels over black. That is still preferred to the theme sheet, which would hide the desktop on the compositors that do show it; the theme background is only painted where the desktop genuinely cannot show (an X11 window with no compositor).
- **macOS needs Screen Recording** for a screenshot backdrop; without it the menu keeps the live desktop and the reason is logged at `warn`. The same is true on Wayland, where the portal asks once and remembers the answer per app id.
- **A grab that dies must not take the next one with it.** `portal::Cache` keeps one grab in flight; the flag is cleared in a `catch_unwind` guard and released after 15 s even if a grab never returns, because a bus-layer panic that leaves it set turns every later `screenshot` menu into a silent, picture-less surface. The tray also logs `menu backdrop: asking the portal for a grab` and the reason when it does not ask, so "no picture" is never invisible.
- **A renderer retry keeps the surface that was asked for, and the renderer choice is sticky.** `AsAsked` means the surface the spec currently names (so an `x11` menu stays X11 across a renderer or DPI retry), an explicit `Wayland` retry is the only one that leaves it, and once the accelerated path has failed no later retry turns it back on. An `x11` menu whose engine hits the GBM failure otherwise returns on the Wayland surfaces, where the software renderer's partial repaints leave only a few rows of the menu painted.
- **Global shortcuts are the compositor's to grant.** GNOME 48+, KDE Plasma and Hyprland implement `org.freedesktop.portal.GlobalShortcuts`; `xdg-desktop-portal-wlr` does not, so a wlroots compositor is served by `trayscripter --trigger` from its own configuration instead.
- **A macOS borderless window of an accessory app may not become key**, so Escape may not reach the page there; the backdrop click, an item click and the focus loss remain as dismissal paths.
- **Action ids are namespaced by 32 bits** (the low half of FNV-1a-64). Two plugin files can share a prefix in theory; placing the second file already runs code as the user, so the namespace is accepted as is.
- **The macOS target cannot be compiled in this VM**: no SDK and no `xcrun`, and the host `cc` rejects `-arch`/`-mmacosx-version-min`. The non-Linux `cfg` arms are shared with Windows and compile there.
- **The configuration window's signal socket is a loopback port.** Only the token from the 0600 registration file can actually raise or close the window, each connection is read one byte at a time under a 2 s total deadline on its own thread, and at 64 concurrent connections a further one is dropped. What remains is availability, not access: a local user who holds those connections can *delay* a signal, never forge one. A signal that goes unanswered keeps the registration and is reported as "the configuration window did not answer", so the tray never opens a second window behind the first (a window that really is gone is the one case that deletes the registration and starts a new one). The alternative — serialising every connection on one thread — hands the same user a cheaper delay. The control server has the same shape: 32 connections, each with an 8 MiB request budget, a 2 s deadline over the whole request, a 64 KiB header-block cap and a 64-header cap. The size caps are enforced before the body is read, and the token is checked before the body is parsed.
- **`addplugin` downloads through `ureq`** (rustls with the ring provider and the bundled webpki roots, so no system TLS library, `pkg-config` target or flake input is involved) and refuses a body over 1 MiB. The declared `Content-Length` is checked first and one byte past the cap is read otherwise, so an undeclared oversized body is caught too.
- **A notification cannot open its `href` everywhere.** Linux subscribes to the notifier's `ActionInvoked` for one second and opens the URL through the platform opener when the default action is clicked; macOS and Windows have no such channel from `osascript` or a balloon tip, so the `href` is dropped there with a warning in the log.
- **A macOS scheme click reaches the app, not an arbitrary tray process.** LaunchServices activates the bundle's own executable, which is why the home-manager agent starts `Trayscripter.app/Contents/MacOS/trayscripter` and not `bin/trayscripter`. The bundle is written by `scripts/bundle-macos.sh`, which the Nix package and the release workflow both call. A tray started by hand from `bin/` is not that process: a click then starts a second instance, which writes its own endpoint file over the first one's. The bundle is the supported start on macOS.
- **Terminal.app takes a command as input to its shell, not as a child process.** Opening a `.command` document or sending `do script` both end up as text typed into a login shell, so a slow shell start (a large zsh or bash profile alike) loses the command. The default macOS `presentation_script` therefore opens the window, waits for the shell to be idle (`busy of tab`, 15 s at most) and only then sends the command. The wait is template text, not code: a terminal that execs the script (`alacritty -e {launcher}`, `kitty`, `wezterm start --`) is handed the launcher directly and has no shell in the path to race with.
- **A scheme download honours the session's proxy.** `ureq` reads `ALL_PROXY`/`HTTP_PROXY`/`HTTPS_PROXY` and bypasses a host matched by `NO_PROXY`, as any HTTP client does; a session behind a mandatory proxy needs no extra configuration, and the test fixtures set `NO_PROXY` for loopback so their listeners are never proxied.
- **The URL handler needs a registration**: `--register-scheme` writes the Linux desktop entry and the Windows `HKCU\Software\Classes` keys; macOS needs a bundle, which the Nix package installs as `Trayscripter.app` and the home-manager module registers with `lsregister`. A menu row whose `href` names the scheme needs none of this: the tray runs it itself.
- **The harness needs process headroom**: this VM's cgroup allows 2048 pids, and each WebKitGTK menu spends a web process plus threads, so harness runs are re-run when `/sys/fs/cgroup/pids.current` leaves little room.

## 18. Constraints and why

Every row is a constraint the code obeys, with the failure it prevents. Dates,
review rounds and approvals are process, and live in the working agreement and
the plan files rather than here.

| Decision | Why |
|---|---|
| Native menus are `muda` on every platform; the Linux item is a `ksni` `StatusNotifierItem`, and `tray-icon` serves macOS and Windows | One cross-platform menu stack that needs no webview, and a Linux item this process owns: `tray-icon`'s Linux backend cannot set `ItemIsMenu` (the constant is fixed per type) and publishes one pixmap, so the menu opened only on the host's own gesture and the icon could not be published at several sizes |
| A macOS item carries its title; elsewhere the item is one pixmap | A status title exists only on macOS — Windows and Linux give an item one 16–24 px bitmap, where text is illegible |
| Symbols are bundled Phosphor fonts with SF-name aliases, and a title's inline symbols are preserved and drawn in the Linux and Windows pixmaps | The same glyphs must exist on three platforms without a platform asset, and an inline symbol is content: dropping it loses what the plugin shows |
| Windows runs a script through its shebang, then `windows_bash`, with no compatibility shim, and keeps plugin data under `%LOCALAPPDATA%` | The script owns its interpreter, so a shim can only be wrong; data sits beside the default plugin folder |
| An app-level tray item exists as a sentinel, permanently with `always_show_app_tray` | Without it, a session whose plugins are all disabled has no route back to the configuration window |
| A menu is dismissed by a focus loss only after a 400 ms guard | The click that opens a menu also moves the focus; dismissing on it would close every menu immediately |
| `tooltip=` selects the rich renderer | A native menu item has no tooltip, so the parameter would otherwise reach no surface |
| The configuration window is a web page served over a loopback JSON control server and embedded by `wry` | The page cannot share the tray's `tao` event loop, and one stack draws both the page and the rich menu; a browser tab was dropped because the page needs a credential in its URL |
| Disabling a plugin is a `.disabled` file-name suffix; `state.json` is consumed once behind a `state-migrated` marker | The file name is the single source of truth for what runs, and the marker stops a re-created file from driving renames a second time |
| One append-only central log file on every platform, written by a custom `log` backend | `env_logger` writes one target only; the custom sink is the one place a rotation policy would touch |
| Every plugin menu ends in an icon-only `trayscripter` submenu, whose `Plugins` entry nests one submenu per plugin plus `Enable` rows | The sentinel tray is hidden when a plugin tray exists, so management actions must be reachable from any menu, and re-enabling a plugin must not need the window |
| The window entry is named `Settings` and opens the `Settings` tab | A user looks for settings, not for plugin management |
| The first header line and the header separator are not menu rows, and the app tray item carries the app icon without text | The first line is the status item, as in SwiftBar; menu icons do not render on every platform, so an icon-only row would be unlabelled |
| A menu is replaced only when its rendered content changes; `Last updated` is an absolute stamp in local time and the shared submenus carry no time-dependent row | Replacing an installed menu closes it, a relative age would force a replacement on a timer, and a UTC stamp reads as wrong beside the wall clock |
| `refreshDelay` is a tag of its own, `refreshOnOpen` is reused for a forced refresh, and the `xbar.`, `swiftbar.` and `trayscripter.` prefixes are interchangeable | SwiftBar defines `refreshOnOpen` and no delay tag, and a plugin author should not have to know which prefix a plugin was written for |
| `fold` expands in place and `alternate` shows only while Option/Alt is held (the rich page); `sfconfig` and `sfvalue` paint and fill the leading symbol; `alwaysVisible` and `dropTypes` are accepted and surfaced in the Info tab | Neither `ksni` nor `tray-icon` offers a drop target and no tray icon can promise always-visible, so a native meaning would be a wrong promise; the parameters exist so a plugin that writes them still runs |
| A command-line `--plugin-dir` never reaches `config.toml`; the window edits and writes the file's directories | A silent rewrite of the user's file cannot be undone, and saving from the window while an override was active discarded the edits |
| Every snapshot field is bounded, with a shared inline-symbol budget and an oversized-response guard; a truncated `.swiftbarignore` drops its partial line | A plugin's output must not break the configuration window or hide its neighbours |
| Drawing decisions follow the window the toolkit created (`toolkit_is_wayland`), and hover damage applies to every X11 window | An X11 window repaints only what it is told to damage, whether or not a compositor sits above it, and the window's own type is what decides that — not the session's |
| `auto` stays transparent on every surface that composites, including a fullscreen window; the theme background is painted only for an X11 window with no compositor, and `screenshot` stays transparent until a picture lands | Painting the theme over a fullscreen window hides the desktop on the compositors that do show it, which reads as a dark rectangle |
| A menu process that ends without the tray asking is reported as `MenuProcessEnded` and dropped without latching the native fallback; a dismissal the page reports closes the menu through `close_menu` | Holding a menu whose window the compositor destroyed leaves every later click doing nothing while the control protocol answers `ok` |
| On Linux a `refreshOnOpen` click presents the rich menu when the run it started ends, at the click position | The Linux item declares `ItemIsMenu` only when the host owns the menu, so the click reaches the app and nothing else would show the menu |
| The rich menu's shadow is a setting (`menu_shadow`), `auto` off on macOS, painted by a `.surface` element behind each panel; a reused menu takes its backdrop picture again on every open | A transparent macOS window draws a hairline at the edge of a faint shadow under every formulation tried, and the picture behind a menu must show the desktop as it is now, not as it was when the window was created |
| A tray anchor is converted out of the unit the host speaks: macOS and Windows report device pixels, a Wayland host reports logical ones, and monitor rectangles are physical | Treating a Retina tray rect as logical places the rich panel at twice its distance from the edge, and compares a device point against logical rectangles |
| Diagnostics are the parser's report on plugin output, render hints are validated by the parser rather than by the renderer, and a plugin's name, interval and enabled state are one file-name edit | The plugin log is the plugin's runtime voice, and a value the parser can see is not a runtime event; the file name already carries the schedule and the suffix, so three separate edits would be three renames |
| On macOS the URL arrives through `tao`'s `Event::Opened`, the bundle's executable is a copy of the binary, and the home-manager agent starts it from inside the bundle | macOS never passes a scheme URL in `argv`, and a shell wrapper would exec a path LaunchServices does not associate with the bundle, which starts a second tray |
| The scheme grammar is `trayscripter://<verb>?<query>`: the verb sits in the authority position, no path segment is accepted, keys are lowercased, values are percent-decoded by the decoder the menu page already uses, `+` stays literal and the last duplicate wins; `refreshplugin` exports its other parameters for one run | The grammar has to be writable by hand in a browser or a shortcut, and one decoder means one set of escapes to reason about |
| macOS notifications are posted in-process through `UNUserNotificationCenter`, wait for the permission answer, and the packaged bundle is ad-hoc signed | `osascript display notification` is attributed to Script Editor — its icon, its alert style, and a click that opens Script Editor without the `href` — and the notification center ties the permission to the app's identity, which only a signed bundle has |
| A scheme command answers before its work finishes and reports the outcome in the log; a written file is staged under a dot name beside its target | The control reply times out at ten seconds and the event loop must not block on a download or a notifier, and discovery skips dot names, so a partial file never runs |
| One configuration window: the tray raises a registered window instead of spawning another, and `Quit` closes it | Several settings windows were possible and quitting left them behind |
| One composed launch model: an environment pair (`command`/`script`/`path`) decides where a script runs, a presentation pair decides which window shows it, and a `bash=` action may override the environment. Quoting is POSIX shell for a body, `cmd.exe` for a Windows line, an AppleScript literal for an `osascript` body and none for an argv entry | One mechanism covers every target without per-OS detection code, and every launch quirk is template text: Terminal.app has no API that executes a command as a child, so its wait belongs in the template, not in Rust. Presets are UI data, so a new target needs no new mechanism |
| Installing writes a package: `stage_path` reads a directory, a zip or one file under fixed caps, `write_package` stages the tree and renames it into place, and one lock spans the name check and the rename | A half-written package runs the moment discovery looks, a zip entry can name a path outside the package or a symbolic link, and claiming a name is a check followed by a rename |
| An environment's variable table sits above the built-in variables and below a `refreshplugin` URL's export, which in turn sits below nothing | A built-in the program sets must be overridable by the reader who configured that environment, and a URL that was just approved is the most specific layer; the order is what makes "the most recent decision wins" true |
| A row's picture is `templateimage`, else `image` (a data URI or a path to a file), else `sfimage` (the SF table, then the SwiftUI-style lookup), else the `:symbol:` span, and only the rich renderer embeds SVG | The order is the specificity of the request, and a native menu item and a tray bitmap have no SVG form: drawing something else there would show a wrong picture |
| The app's own icon comes from `src/appicon.rs`, which the app tray item and every window icon call | One switch for the icon, so changing the artwork cannot leave the tray and the window list disagreeing |
| A line is resolved once into `RowView` — text, picture, state, styling, accelerator — and every presenter draws that; decoded pictures and their data URIs are cached by file state and by pixels | Each presenter used to answer the picture precedence, the enablement rule and the styling checks for itself, so the rich page, a native menu and the tray bitmap could disagree about one line; and a menu rebuilt on every refresh re-read, re-decoded and re-encoded the same pictures |
| Every child starts through `process::ProcessSpec`, which owns the process group, the pipes, the timeout and the kill | A spawn that skips the process group leaves a plugin's descendants running, and a kill that misses them holds the output pipe until the reader gives up |
| The desktop's theme is asked through a bounded wait (250 ms for the first ask); the guess is the light theme and a late answer is adopted by the next poll | The Linux ask is a blocking D-Bus call to `org.freedesktop.portal.Settings`, and a session bus whose portal cannot be activated answers only when the bus' own activation timeout expires — around 25 seconds. Unbounded, every process start (a menu process, `--render-menu`, `--dump`) paid that, which is what made the suite take minutes on a runner with a bus but no portal |
| Feature code asks `present::select::capabilities()` instead of `cfg!(target_os …)` — "can an item show a title", "does the host open the menu", "must the backdrop paint a picture" — and the `cfg` that knows lives in `select.rs` and the backend modules | A `cfg!` in a feature branch is a second, silent platform decision that drifts from the backend the rest of the code uses; one table keeps the answer in one place and makes a sixth question a field, not a search |
| The desktop's own services are reached through one trait each — `Notifier`, `Autostart`, `Opener`, `FilePicker`, `HotkeyHost` — chosen in `platform/mod.rs` | A caller that branches on the platform drifts from the backend the other call sites use, and a new platform then means finding every `cfg` instead of adding one module. The picker is the case that proved it: `rfd` in `app.rs` was invisible to the platform matrix |
| For the first release one tray item belongs to one plugin, and the app-level item remains the fallback when none is visible | Grouping several plugins under one item turns item ↔ plugin into many-to-one; deciding that before the plugin surface is frozen is cheaper than after |

## 19. Documentation map

The table below is the index of the project's documents: one row per document,
so a reader knows which file answers a question and a writer knows which file
owns a fact. A document that is added, renamed or deleted is a change to this
table in the same commit, and a fact has exactly one owner — the document named
in `Owns`.

| Document | Audience | Purpose | Contents | Owns |
|---|---|---|---|---|
| [README.md](README.md) | someone evaluating or installing | The front page and quick start | What the program is with examples of what you might put in the tray, the features (environments and compatibility with SwiftBar, xbar and BitBar among them), the install steps per platform, a first tray item in three lines, and the index of documents. | The claim, the install steps per platform, the first-tray-item walkthrough |
| [docs/user-guide.md](docs/user-guide.md) | anyone running the tool | Explains every setting and every control | The window and its tabs, each configuration field with its default, the environments fields, migration steps, the log file, the command line, and troubleshooting by symptom. | Every configuration field and window control, `url_access`, the log file, the CLI |
| [docs/plugin-reference.md](docs/plugin-reference.md) | plugin authors | The output grammar and every parameter, for a programmer | How output becomes a menu, the metadata tags, the line parameters, packaged plugins, streaming, schedules, variables, actions, the variables a plugin can read, keyboard handling, the URL verbs, and what is not implemented. | Output grammar, every tag and parameter, packaged plugins, streaming, schedules, variables, actions, plugin-facing environment variables, URL verbs |
| [docs/feature-matrix.md](docs/feature-matrix.md) | anyone asking "does this work here" | What each renderer and platform honours | How the renderer is chosen, one row per menu feature across rich/macOS/Windows/Linux/tray, platform notes, and what each plugin shape supports. | What each renderer, platform and plugin shape honours |
| [docs/environments.md](docs/environments.md) | someone making a plugin run elsewhere | A recipe book for environments | The two pairs, every template placeholder and modifier, one recipe per target (MSYS2, Git for Windows, Cygwin, WSL2, Docker, SSH, PuTTY, local shell), presentation presets, and how to test one. | The template placeholders and every remote/container recipe |
| [docs/building.md](docs/building.md) | someone compiling it | Build, test and package it | Requirements per platform, the build and run commands, the macOS bundle, tests and lints, cross-checks, and packaging. | Prerequisites and build/package steps |
| [docs/development-environment.md](docs/development-environment.md) | a developer working in this VM | The toolchain and harnesses this VM provides | Installed toolchains, package names, the headless harnesses, and the platform caveats of this machine. | The exact toolchain of this VM and its harnesses |
| [docs/manual-acceptance.md](docs/manual-acceptance.md) | a reviewer | The per-milestone manual checkpoints | What to click, what to expect, and the demo plugins that exercise each surface. | The per-milestone manual checkpoints |
| [docs/settings-page.md](docs/settings-page.md) | maintainers of the settings page | The page's behaviour inventory | Each capability of the configuration page and the invariants its implementation keeps. | The page's behaviour inventory |
| [docs/plugin-compatibility.md](docs/plugin-compatibility.md) | a developer deciding what to support | The corpus survey and its numbers, dated | How the survey was taken, what the reference hosts do, the parameter and tag tables, and the gaps found. | The corpus survey and its numbers |
| [docs/nightly.md](docs/nightly.md) | a developer or tester wanting the latest `main` | The rolling preview build | What the `nightly` release is, its stable asset names and `SHA256SUMS`, the Pages-hosted nightly flake and the consumer swap, and what a hash mismatch or 404 means. | The nightly release, the Pages nightly flake and how to refresh it |
| [docs/release.md](docs/release.md) | the maintainer cutting a release or maintaining distribution channels | The release checklist and channel architecture | Cutting a release and verifying it, prerequisites and secrets, and how the release workflow, nightly, Pages deployment, Nix, Homebrew tap, Scoop and Flatpak channels work. | The release checklist, distribution prerequisites and secrets, channel architecture and the generator scripts |
| [ARCHITECTURE.md](ARCHITECTURE.md) | a developer changing the code | Design ground truth | Data flow, module boundaries, algorithms, invariants, the feature table and the constraints. | Design, data flow, algorithms, invariants, feature status |
| [AGENTS.md](AGENTS.md) | an AI agent or a contributor | The working agreement | Authority, documentation rules, milestones, the review phase, testing rules, and the interaction boundary. | The working agreement and the documentation rules |
| [PROBLEMS.md](PROBLEMS.md) | the implementer | Open problems for this milestone | One entry per confirmed problem: symptom, reproduction, mechanism, status, fix. | Open problems for the current milestone |

A question that no row's `Owns` covers is a gap in this map — add the document
or the row, not a paragraph in this file.
