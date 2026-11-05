# Problems

Open problems for the current milestone (M2). Each entry states symptom, reproduction, mechanism, impact and the decision needed.

## P1 — Dependency logging floods the central log file and the session ring

**Status:** fixed — awaiting the second acknowledgement. Dependency records whose target is not ours now pass only at `warn` and above (`logging::passes`, unit-tested). A healthy Linux startup with `--log-level debug` now writes exactly the records this crate and its plugins produce.

**Symptom:** on Linux the central log file and the window's `Logs` tab are almost entirely `zbus`/`tracing` protocol dumps (`write_command`, `dispatch_call`, …). `logging::recent(500)` returns those records, so the ring buffer evicts our own lines; the file grows quickly.

**Reproduction:** run the tray app on Linux with a StatusNotifier host (`waybar` in a headless `sway` session), then open `Logs` in the configuration window or read `$XDG_STATE_HOME/trayscripter/trayscripter.log`.

**Mechanism:** `logging::init` installs one global `log` backend at the configured level. `tray-icon`'s ksni backend logs through the same `log` facade at `INFO`/`DEBUG`, so dependency records share our level, our file and our ring. M1 wrote the same records to stderr; M2 is the first milestone that surfaces them in a UI and in a ring buffer that drops our own lines first.

**Impact:** the global log view is unusable without a manual filter, and plugin/application lines are pushed out of the session ring. Plugin-scoped logs are unaffected (`logging::plugin_recent` filters on the `plugin:` target).

**Options:** (a) third-party floor — records whose target is not ours pass only at `warn` and above, so dependency errors stay visible but protocol chatter stops; (b) an explicit allow-list of targets; (c) leave as is and rely on the UI filter. (a) departs from the approved rule that the configured level is the single source, so it needs approval.

## P2 — A blocked stderr write froze the whole application

**Status:** fixed — awaiting the second acknowledgement. The mechanism below was confirmed with `gdb`; the fix is a dedicated stderr writer thread with a bounded queue.

**Symptom:** the application froze indefinitely — control requests timed out, the configuration window showed `not connected`, scheduled runs and menus stopped — after a management command. Once observed for 98 s, ending only when the session bus disappeared.

**Reproduction:** Linux, headless `sway` + `waybar`, one plugin, `--log-level debug`, and the tray app started with an unread `stderr` pipe (as a parent process that never drains it). Send `restart`, then `save_config`, then `add_plugin` over the control protocol. Every request after the second reload times out and the app never recovers. The same sequence with `stderr` redirected to a file completes every step in ≤0.12 s.

**Evidence:** the main-thread stack while stalled was `Mutex<LogSink>::lock` ← `logging::AppLogger::log` ← `App::handle_control` ← the `tao` event loop, i.e. the event loop was waiting for the logging mutex, not for a tray host.

**Mechanism:** the logger wrote to `stderr` while holding the sink mutex. A parent that stops draining `stderr` fills the 64 KiB pipe buffer, the writing thread blocks inside `write_all` and never releases the mutex, and every other thread that logs — including the event loop — blocks behind it. The duration was bounded only by whoever closed the pipe. Dependency logging at info/debug (P1) made the pipe fill within seconds.

**Impact:** any unread or stalled `stderr` could freeze the tray app, including a paused terminal and a launcher that does not drain the pipe. The tray-icon/ksni suspicion recorded earlier was wrong: tray creation itself was not blocking.

**Fix:** `logging` now hands `stderr` lines to a dedicated writer thread through a bounded queue (`try_send`); the logging call never waits for `stderr`, and overflow drops the line with a one-time note in the file. Covered by the regression test `logging_never_blocks_on_an_unread_stderr`.

## P5 — A missing plugin directory logged a warning on every discovery

**Status:** fixed — awaiting the second acknowledgement.

**Symptom:** `WARN trayscripter::plugin plugin directory <path>: No such file or directory (os error 2)` repeated continuously, several times per second while the configuration window was open.

**Reproduction:** start the tray app on a fresh profile where the default plugin directory does not exist yet, with `log_level = "info"`.

**Mechanism:** `plugin::discover` and `plugin::discover_disabled` logged every canonicalization failure at warning level, and the default plugin directory legitimately does not exist until something creates it. The window asks for a snapshot once per second, and each snapshot calls `discover_disabled`, so one missing directory produced one warning per second for the lifetime of the process.

**Impact:** an expected first-run state was reported as a fault and buried every useful log line.

**Fix:** `plugin::ensure_plugin_dirs` runs before discovery in `App::new` and in `reload_plugins`, creating missing roots owner-only and logging `created plugin directory <path>` at info. `canonical_root` treats `NotFound` as an empty root (debug level) and keeps the warning for other errors such as permission failures. Discovery never creates directories. Covered by `ensure_plugin_dirs_creates_missing_roots_privately` and `a_missing_root_is_empty_rather_than_an_error`.

## P6 — The log view asked the user to find a button, and used half the window

**Status:** fixed — awaiting the second acknowledgement.

**Symptom:** the `Logs` tab showed `The log file has not been read yet.` until `Refresh log file` was clicked, with no hint that a click was required, and the two log sections were capped at 260 px so most of the frame stayed empty and the file needed a second, separate pane.

**Mechanism:** the file view was opt-in state (`log_file: Option<...>` rendered as a second section), and both `ScrollArea`s had a fixed `max_height`.

**Fix:** the tab now reads the earlier runs automatically on open (`read_history`, bounded by `snapshot.log_start` so this run's records are not duplicated) and shows one chronological list: earlier runs from the file, then the live session records, in a scroll area that fills the frame with `stick_to_bottom`. The button is now `Reload earlier runs`; the misleading sentence is gone and empty states say `No log entries yet.` or `No log entries match the filter.` Covered by `history_holds_only_earlier_runs`, `history_is_empty_for_a_fresh_log` and `history_drops_a_partial_last_line`.

## P7 — The trayscripter menu was rebuilt, and therefore closed, every five seconds

**Status:** fixed — awaiting the second acknowledgement.

**Symptom:** any open menu closed within a few seconds; the app-level `trayscripter` menu most visibly, because it was rebuilt on a timer.

**Mechanism:** `App::app_menu_signature` included `now_millis() / 5_000` so the `Last updated <age>` rows in the per-plugin submenus would stay current. A changed signature rebuilds the menu and calls `TrayIcon::set_menu`, which dismisses an open menu, so the app menu was replaced every five seconds whether or not anything had changed. Plugin menus also carried a relative age, which changed on every run and forced a replacement per run.

**Fix:** the signature no longer contains a clock; `Last updated` is an absolute wall-clock stamp from `last_run.finished_ms`, and the shared submenus no longer carry the row. `menu::plugin_menu_signature` plus the `rebuild_menu` guard skip a replacement when the rendered content is unchanged. Measured over twelve seconds with a plugin running every two seconds: one app-menu rebuild (startup), four plugin-menu rebuilds for that plugin, none from a timer. Covered by `menu_signature_tracks_rendered_content_only` and `plugins_submenu_nests_refresh_and_disable_per_plugin`.

**Remaining limitation:** a plugin whose output really changed while its own menu is open closes that menu. Deferring the replacement until the menu closes is not implementable with `tray-icon`/`muda`; no open/closed notification is exposed on any platform, and replacing an installed menu dismisses it on macOS and Linux alike.

## P8 — Adding a symlinked plugin lost its name and refresh interval

**Status:** fixed — awaiting the second acknowledgement.

**Symptom:** a plugin added through `Add plugin…` appeared under a different name without a refresh interval. Reported as `dotfiles.30s.sh` becoming `swiftbar-updates`.

**Reproduction:** make `dotfiles.30s.sh` a symlink to a file called `swiftbar-updates` (the usual dotfiles layout), then `add_plugin`. The copy was created as `swiftbar-updates`, so discovery found no interval component and the plugin stopped refreshing.

**Mechanism:** `plugin::add_plugin` canonicalised the selection first and used `source.file_name()`, which is the symlink *target's* name.

**Fix:** the destination name comes from the path as picked; canonicalisation is used only for the containment check and the copy source. Covered by `add_keeps_the_picked_name_of_a_symlink`.

**Accepted limitation:** a native file dialog may resolve a symlink before handing the path over, in which case only the target's name is available and the interval in the link's name is lost. Recovering it would need a directory scan or a naming prompt; that is more machinery than the case is worth, so the tool uses the name it was given. `disable_plugin`/`enable_plugin` only add or strip `.disabled` and were verified not to rename anything (add → disable → enable round trip keeps names and intervals). Covered by `add_keeps_the_picked_name_of_a_symlink`.

## P9 — Quit left the configuration window running

**Status:** fixed — awaiting the second acknowledgement.

**Symptom:** after `Quit trayscripter` the settings window stayed open against a dead control server, and `ui-endpoint.json` remained on disk.

**Mechanism:** the window is a separate process; `ClickAction::Quit` killed plugin children and called `process::exit`, which neither closed the window nor ran the endpoint-file cleanup.

**Fix:** the window registers `ui-window.json` (address, token, pid) and serves `focus`/`close` signals. `Quit` sends `close`, waits up to two seconds for the pid to disappear, drops the control server so the endpoint file is removed, then exits. A repeat `Settings` click sends `focus` instead of spawning a second window; the window itself refuses to start when another one answers. Verified end to end by firing the `Quit trayscripter` item over D-Bus: tray app gone, window process gone, both files removed.

## P3 — Manual desktop verification of M2 is still pending

**Status:** open — cannot be closed in a headless VM.

**Verified here:** under a headless `sway` + `waybar` session the window opens (window `trayscripter`, app id `trayscripter`), renders all three tabs, and its worker polls snapshots once per second. The control protocol was exercised end to end: `snapshot` (plugins, environment, plugin logs, diagnostics, last run), `preview` (valid PNG), `restart`, `save_config` (accepted, written to TOML, validated rejects for a missing `{script}` and an invalid log level), `add_plugin`, `set_plugin_enabled` (rename both ways), `remove_plugin` (deletion and outside-root refusal), `reload_plugins`, and endpoint-file creation (`0600`) and removal on exit.

**Still needs a real desktop:** the tray menu entry `Manage plugins…` spawning the window, the `rfd` file and folder dialogs, a real terminal opening a `terminal=true` action with the default and a custom template, `Preview tray` on a plugin with a header, and macOS/Windows behaviour.

## P4 — Integration tests modify tracked fixture permissions

**Status:** fixed — awaiting the second acknowledgement. The dump tests copy each fixture into a temporary directory before loading it, so `auto_chmod` no longer touches tracked files.

**Symptom:** after `cargo test`, `git status` shows eight files under `testdata/plugins/` with mode `100644 → 100755`.

**Mechanism:** the dump tests run the real binary with `--dump testdata/plugins/<fixture>`. `plugin::load_one` goes through `load_file`, which applies `auto_chmod` (default `true`) to the canonical fixture path, so discovery-time chmod is applied to files inside the repository.

**Impact:** the working tree is dirty after every test run, which hides real changes and forces reviewers to restore modes by hand.

**Fix:** `tests/dump.rs` copies each fixture with `fixture_copy` before loading it, so production behaviour is unchanged and the tracked files keep their modes. The eight mode changes already present in the working tree are untouched; restoring them is a separate decision.
