# Problems

One entry per confirmed problem, from the full adversarial audit of 2026-11-25. IDs match
the audit report (`local://audit-2026-11-25.md`); `Status` moves to `fixed` when the fix is
in the working tree with its regression, and the entry is removed once the user has
acknowledged it. The final section lists claims the auditors could not settle — they are
not defects yet.

Legend: `open`, `fixed`, `needs confirmation`.

## Critical

### C1 — A superseded or cancelled run never releases its supervisor slot

- Symptom: after a few refreshes of a running plugin, or one configuration save with four
  plugins running, no plugin runs again until restart.
- Mechanism: `Supervisor::submit` increments `running`; only `finished()` decrements. A
  `RunDone` for a stale sequence is dropped by `current_run(id, seq)?`, so
  `apply_result`'s `start_queued()` is never reached; `reload`/`stop_at` cancel running
  runs and call only `forget` (queue-only). With `MAX_RUNS = 4`, four leaks queue every
  later submission forever.
- Fix: release the slot for every completion, current or stale, and drain the queue.
- Regression: `src/jobs/mod.rs` tests — a superseded run frees its own slot, a
  completion that holds no slot frees none, cancelling frees the queued entry, and a
  queued run keeps its reason.
- Fixed: slots are held by `(plugin, sequence)`; `release` is idempotent, `release_plugin`
  and `release_all` cover cancellation, `take_queued` hands the slot on with its reason.
- Location: `src/host/mod.rs:138-163`, `:268-291`, `:395-410`, `src/jobs/mod.rs:39-47`,
  `src/app.rs:2989-2994`.
- Status: fixed, verified by `nix build path:.#default`.

## High

### H1 — Theme polling is frozen after the first answer

- Symptom: switching the desktop to dark mode changes nothing until restart.
- Mechanism: `Detector::current` returns the cached answer forever; the 5-second poll
  compares that value with itself, so `Presentation::set_theme`/`repaint` are unreachable.
- Fix: expire the cached answer (TTL or `refresh()`), so the poll observes changes.
- Regression: `a_cached_answer_expires_after_its_lifetime` — inside the lifetime the
  answer is reused without asking, past it the desktop is asked again and the new answer
  wins; callers keep seeing the old answer while the new question is in flight.
- Fixed: `ANSWER_TTL` is the poll period (5 s); the app's existing
  `detected != presentation.theme()` comparison now fires.
- Location: `src/theme.rs:47-56`, `:186-220`, `src/app.rs:825-836`.
- Status: fixed.

### H2 — Menu signatures omit other plugins' status

- Symptom: a plugin fails or recovers and every other menu keeps a stale warning icon.
- Mechanism: `plugin_menu_signature` hashes this plugin's error and only the *names* of the
  others, while `trayscripter_items` embeds an icon derived from every plugin's error and
  diagnostics; `settle` rebuilds only the plugin that ran.
- Fix: hash each plugin's error/diagnostics presence into both signatures; rebuild every
  menu whose signature changed.
- Regression: `tests/menu.rs::a_failing_neighbour_changes_a_menu_signature`.
- Fixed: both signatures hash every plugin's error and diagnostics presence; `settle`
  rebuilds the other menus too (signature-guarded).
- Location: `src/menu/mod.rs:855-930`, `src/present/presentation.rs:548-570`, `:1345-1360`.
- Status: fixed, verified by `nix build path:.#default`.

### H3 — The installer keeps the configuration from start-up

- Symptom: after saving a different plugin directory, "Add plugin" reports success and the
  plugin never appears.
- Mechanism: `Installer` holds the `Config` captured in `App::new`; `Installer::refresh`
  has no caller, so writes go to the old directory while overwrite checks use the new one.
- Fix: refresh the installer after a successful save, or pass `&Config` into `add`/`install`.
- Regression: none — nothing constructs `App`; the save path is covered by review.
- Fixed: `save_config` calls `installer.refresh(&saved)` next to the presentation and host.
- Location: `src/app.rs:2391-2400`, `:2570-2580`, `src/install/mod.rs:26-39`.
- Status: fixed.

### H4 — Renaming a plugin orphans its variables file

- Symptom: renaming through Status loses the user's saved variable values.
- Mechanism: `apply_edit` renames the entry (or bundle) only; `<entry>.vars.json` keeps the
  old name and becomes an ignored asset.
- Fix: move the sidecar with the entry; or derive the vars name so a rename cannot split them.
- Regression: `tests/discovery.rs::a_rename_moves_the_variables_file`.
- Fixed: `apply_edit` moves the sidecar before the entry, moves it back if the entry rename
  fails, and refuses a pre-existing sidecar at the new name.
- Location: `src/plugin.rs:726-770`, `src/metadata.rs:329-334`, `ARCHITECTURE.md:177`.
- Status: fixed.

### H5 — `scale=` is documented as working and does nothing

- Symptom: a plugin author sets `scale=2`; nothing resizes, while the matrix and the
  generated reference both say it works.
- Mechanism: no code reads the row parameter; `sfsize` and `sfconfig`'s `scale` are the
  real mechanisms, and the same reference elsewhere says no code reads `scale`.
- Fix: delete the matrix row and the registry entry, or mark it `no` everywhere with a
  pointer to `sfsize`/`sfconfig`.
- Regression: `tests/docs.rs` matrix coverage fails while the row exists unhandled.
- Location: `docs/feature-matrix.md:81`, `docs/plugin-reference.md:383`, `:656`,
  `src/params/mod.rs:131`, `src/present/resolve.rs:221-226`, `:257`.
- Status: fixed — the row parameter and its matrix row are gone; the registry no longer advertises it. `sfsize` and `sfconfig` are the documented mechanisms.

### H6 — A hostile link speaks as the app and re-enables disabled code

- Symptom: a link posts a notification carrying the app's identity and an attacker's text
  and link, or re-enables a plugin the user disabled.
- Mechanism: only `addplugin`, `setephemeralplugin` and `refreshplugin`-with-vars prompt;
  `url_access` defaults to `all`; `notify` accepts any absolute `href`, including `file:`.
- Fix: the permission system (see the design recorded below) — every externally-triggered
  verb asks by default, with per-plugin remembered exceptions.
- Regression: `src/permission.rs` tests (decision table, ceiling first, last rule wins,
  install always asks, remembered deny refuses) plus
  `src/app.rs::every_external_command_asks_by_default`.
- Fixed: `decide` (ceiling, remembered rule, else ask) in `run_scheme_command`; the prompt
  shows `permission::intent` and offers Allow once / Always allow / Always deny / Cancel;
  answers are stored in `url_rules` and listed under Settings → URL permissions with
  Revoke; `refresh_env_allowed` migrates to `run_with_variables` rules on load and is not
  written again.
- Location: `src/permission.rs`, `src/app.rs:1030-1210`, `:1664-1700`, `src/confirm.rs`,
  `assets/settings/app.js`, `docs/user-guide.md`.
- Status: fixed, verified by `nix build path:.#default`.

## Medium — correctness

### M1 — A backdrop is grabbed before the menu is hidden

- Mechanism: `close_menu`/`close_all_menus` refresh the picture, then hide; the comments
  claim the opposite order, so the closing menu can be baked into the next backdrop.
- Fix: hide/kill first, then refresh.
- Location: `src/present/presentation.rs:1495-1520`. Status: fixed — menus hide before the backdrop grab.

### M2 — The Linux X11 popup uses the macOS/Windows frame convention

- Mechanism: `show_rich_menu` treats the anchor as physical pixels, but a StatusNotifier
  host reports logical ones; wrong placement, possibly wrong monitor on HiDPI X11.
- Fix: choose the frame flags per surface as `show_menu_process` does.
- Location: `src/present/presentation.rs:975`, `:1004`, `:1085`. Status: fixed — the frame flags follow the surface: the Linux in-process popup gets logical pixels.

### M3 — `send_stdin` restores a stale handle after a stream restart

- Mechanism: unconditional restore replaces a newer run's stdin; the new child sees EOF and
  later rows write to a dead pipe.
- Fixed: `action::restore` writes the pipe back only when the slot is still empty, so a
  restart that installed a newer child's pipe keeps it; a failed write still drops its handle.
- Regression: `src/menu/action.rs::stdin_slot_tests` with two real `cat` children — the pipe a
  restart installed is the one that answers, and an empty slot gets its pipe back.
- Location: `src/menu/action.rs:215`, `:239`, `src/stream.rs:126`, `:189`, `:205`, `:216`.
  Status: fixed.

### M4 — The picture cache never evicts its URI map

- Mechanism: `Inner.uris` grows for the process lifetime; a plugin with a fresh image each
  refresh leaks one base64 string per image.
- Fixed: `uris` has its own oldest-first order and a `MAX_URIS` bound of 128; the newest
  encoding survives an eviction.
- Regression: `src/icons/cache.rs::the_uri_map_is_bounded`.
- Location: `src/icons/cache.rs:78`, `:24`. Status: fixed.

### M5 — Symbols are rasterised and encoded on every menu rebuild

- Mechanism: `push_symbol` re-rasterises and re-encodes each glyph per render; menus rebuild
  on every run completion and every 700 ms poll.
- Fixed: `icons::symbol_image_resolved` keeps glyph rasters in a bounded process-wide cache
  (`MAX_SYMBOLS` 256, oldest first), and the page encoding comes from `PictureCache`, which
  is content-keyed and bounded.
- Regression: `src/icons/mod.rs::a_glyph_is_rasterised_once` and `the_glyph_cache_is_bounded`.
- Location: `src/menu/html.rs:547-562`, `src/icons/mod.rs:318-360`. Status: fixed.

### M6 — The opaque page variant is produced by string surgery on CSS

- Mechanism: `css(...).replace("background:transparent", "background:var(--bg)")`; any
  reformat silently yields a transparent "opaque" menu.
- Fixed: `css(font_px, shadow, opaque)` writes the page background it means; no caller edits
  the stylesheet afterwards.
- Location: `src/menu/html.rs:123`, `:669-680`. Status: fixed. (The existing test at
  `:1138` still asserts the opaque page paints `var(--bg)` and the transparent one does not.)

### M7 — The Wayland menu process re-implements the rows update

- Mechanism: it writes `innerHTML`, restores focus and damages inline instead of calling
  `trayscripterSetRows`, so an open submenu closes on refresh there only.
- Fixed: the menu process calls `trayscripterSetRows`, the page's one live-update function:
  open panels are reopened, the focused row is found by id, and the root is placed there.
  The process keeps only what is its own (the theme class and the X11 damage call).
- Location: `src/present/linux_window.rs:547-556`, `src/menu/html.rs:805-819`. Status: fixed.

### M8 — Non-click tray events become `MenuOpened`

- Mechanism: Enter/Move/Leave are reported as an event the app discards: one message per
  mouse move on macOS/Windows.
- Fix: return `Option<Event>` and drop non-clicks.
- Location: `src/present/item/trayicon.rs:350`, `src/app.rs:632`. Status: fixed — `tray::convert` answers `Option<Event>`; hover events are dropped at the source.

### M9 — Shortcut changes during a pending portal bind are lost

- Mechanism: `requested` is committed before `bind` can fail, and a later `sync` returns
  early: the hotkeys stay unregistered for the session.
- Fixed: `requested` is committed only after `bind` succeeds, and the in-flight flag and the
  queued set live under one mutex, so a set that arrives while the task is finishing is taken
  before the flag clears. The task binds the newest queued set in a loop.
- Location: `src/portal.rs:495-600`. Status: fixed. (No automated test: a bind needs a real
  portal session; the state machine cannot be observed without one.)

### M10 — The reference says `md` defaults to true; the parser defaults to false

- Location: `src/params/mod.rs:127-128`, `docs/plugin-reference.md:381`, `src/parse.rs:372`.
- Status: fixed — the generated row says the parameter is off unless written, matching the parser.

### M11 — `_italic_` unsupported and unmatched `*` silently dropped

- Mechanism: `2 * 3` renders as `2  3`; the reference documents both behaviours differently.
- Fixed: a marker only opens when a closer exists ahead (flanking: text before it, no space
  after it, and for `_` not inside a word); unmatched markers stay in the text. `_italic_` is
  supported as documented, and a single marker is never closed by half of a doubled one.
- Regression: `src/parse.rs::unmatched_markers_stay_in_the_text` (`2 * 3`, `2 ** 3`) and
  `an_underscore_italicises_only_between_words` (`_ital_`, `plugin_name`).
- Location: `src/parse.rs:730-790`, `docs/plugin-reference.md:577`. Status: fixed.

### M12 — A plugin's `name` disagrees with its `name_part`

- Mechanism: `my.weather.1m.sh` is named `my` in menus and `my.weather` everywhere else.
- Fix: derive `name` from `name_parts()`.
- Location: `src/plugin/paths.rs:49-63`. Status: fixed — `PluginPaths.name` is `name_part`.

### M13 — `refreshOnOpen` runs twice on Linux

- Mechanism: the early return is macOS/Windows-only, and the menu-open refresh fires again.
- Location: `src/host/mod.rs:336-343`, `src/app.rs:639-653`. Status: fixed — `delay_for_menu` returns early whenever `refreshOnOpen` is set.

### M14 — Streams bypass the `ETXTBSY` retry

- Mechanism: `stream.rs` spawns directly instead of `exec::spawn_launcher`; the losing
  stream fails permanently with "Text file busy".
- Fixed: the stream starts through `exec::spawn_launcher`, so the same retry the other
  launchers use covers it.
- Location: `src/stream.rs:104-110`, `src/exec.rs:792-829`. Status: fixed — the retry loop
  itself is pinned by `exec::tests::a_busy_launcher_is_retried`.

### M15 — `prepared_command`'s `stdin` parameter has no effect

- Mechanism: `ProcessSpec::spawn` overwrites stdin from `capture`/`stdin_pipe`.
- Location: `src/runner.rs:151-154`, `src/process.rs:87-101`. Status: fixed — `prepared_command` lost its inert `stdin` parameter.

### M16 — `RemovePlugin` persists the environment mapping before removing

- Mechanism: a failed removal returns an error after the user's mapping is gone.
- Location: `src/app.rs:1867-1878`. Status: fixed — the mapping is forgotten only after a successful removal.

### M17 — An accepted confirmation keeps its scoped token

- Mechanism: `drop_confirmation` returns before `drop_scoped` on the accepted path.
- Location: `src/app.rs:1558-1566`, `:1685-1697`, `src/control.rs:1356`. Status: fixed — the scoped token is revoked by id on the accepted path.

### M18 — The Windows presentation path does not quote for `cmd.exe`

- Mechanism: `environment_line` substituted every placeholder with POSIX quoting, so a
  value quoted with single quotes carried `&`, `|`, `>` and `<` straight into `cmd.exe`,
  which split the line before the interpreter saw it; `docs/environments.md` promises one
  `cmd.exe` argument.
- Fixed: every placeholder is quoted for the reader the caller names — `Cmd` for a batch
  body, shell for a shell and for AppleScript (which wraps the whole line afterwards).
- Regression: `src/exec.rs::cmd_line_tests`, Windows-gated so the `windows-2022` CI job
  runs it: a path containing `&` reaches the command whole, and a path containing `>`
  creates no redirected file. `shell_line_tests` pins the POSIX side elsewhere.
- Residual: `cmd.exe` expands `%NAME%` even inside double quotes, so a path containing a
  real variable reference cannot be protected by quoting; the shell has no way to hand cmd
  a literal `%`. Documented, not fixed.
- Location: `src/exec.rs:1037-1070`, `:559-570`, `src/terminal.rs:42-48`,
  `docs/environments.md:89-94`. Status: fixed — the user's Windows run passed
  (incl. the default pair from a path with a space and one with `&`).

### M19 — Pre-authentication HTTP limits are enforced too late

- Mechanism: the header budget is checked only after a full header block exists, so a peer
  without `\r\n\r\n` buffers 8 MiB (×32 slots); bodies are read before the token check;
  `Host: 127.0.0.1:PORT` is accepted.
- Location: `src/control.rs:1025-1052`, `:684`, `:44`, `:52`, `:1129`. Status: fixed — the header budget is enforced while reading; a body needs a valid token.

### M20 — A confirmation's ticket travels in argv

- Mechanism: the browser fallback passes the one-use prompt URL to `xdg-open`/`open`;
  `/proc/<pid>/cmdline` exposes it to other local users, who can redeem it first.
- Location: `src/app.rs:1500-1504`, `src/control.rs:512-543`,
  `src/present/linux_window.rs:792-800`. Status: fixed — documented residual window.

### M21 — A confirmation-scoped token answers name checks for any path

- Mechanism: `PluginName` is allowed for any scope and `taken` joins the unvalidated name: a
  local file-existence oracle.
- Location: `src/control.rs:619-633`, `src/app.rs:2200-2216`, `src/ephemeral.rs:41-45`.
- Status: fixed — an invalid name is answered before it is joined onto a directory.

### M22 — macOS notifications render the subtitle twice

- Mechanism: the body already contains subtitle + body, and the subtitle is also set; both
  the in-process notifier and the `osascript` fallback do it.
- Location: `src/notify.rs:9-18`, `:124-128`, `:236-246`, `src/notify_macos.m:185-187`.
- Status: fixed — macOS passes `notification.body` and keeps the subtitle for its own field.

### M23 — `start_run` bypasses the blocked lifecycle

- Mechanism: `now_due` honours `Blocked`, `start_run` does not; `begun` overwrites the state.
- Location: `src/app.rs:386-399`, `src/host/mod.rs:140-142`, `:490-500`,
  `src/scheduler.rs:187-190`. Status: fixed — `start_run`/`launch` refuse a blocked plugin.

### M24 — Backdrop scripts are built with the wrong scale factor

- Mechanism: `plan_backdrop` passes `1.0` for a physical-pixel monitor; `MenuPopup::present`
  refreshes `monitor` but never `factor`.
- Location: `src/webview.rs:1481-1495`, `:955-966`. Status: fixed — `plan_backdrop` takes the monitor factor and the grab uses it.

### M25 — `docs/settings-page.md` is incomplete and partly wrong

- Fixed: the row list matches `SETTINGS_FIELDS` in order (including `run_at_startup`,
  `url_access` and `menu_shadow`), `URL permissions` is documented with its empty sentence,
  the plugin list's `No plugins found.` is stated, and Remove is described as `Cancel` then
  `Remove and delete file`, which also forgets the draft's environment for that plugin.
- Location: `docs/settings-page.md:55-72`, `assets/settings/page/fields.mjs:12-35`.
- Status: fixed.

### M26 — `control.rs` is five subsystems in one file

- Mechanism: one 2 800-line file held the DTOs, the HTTP/JSON connection, the server and
  endpoint file, the UI and menu processes, and the log tail.
- Fixed: `src/control/` splits them into `protocol.rs`, `http.rs`, `server.rs`,
  `windows.rs` and `log_history.rs`; `mod.rs` re-exports every item, so no caller changed.
  The connection code no longer shares a file with process launching and X display discovery.
- Location: `src/control/`. Status: fixed. (X display discovery still lives in
  `control/windows.rs`; moving it to `platform/unix.rs` is the remaining tidy-up, tracked
  as a note in that review rather than a defect.)

### M27 — The platform seam is bypassed by half its callers

- Mechanism: each service trait has one implementation and the free function stays public.
- Fixed: `platform::open_url` is no longer re-exported; the implementation is reached only
  through `platform::opener().open_url`, which is now what the action pipeline and the
  notification `href` call too, so the seam has one route.
- Location: `src/platform/mod.rs:17-24`, `:88`, `src/menu/action.rs:110`, `:124`, `:142`,
  `src/notify.rs:106`. Status: fixed.

### M28 — `App` is a god object with untested methods

- Fixed:
  1. `events::Sink` is the one event seam (`UserEvent` lives with it); `Presentation`,
     `ControlServer` and the window hosts no longer name tao, and
     `tests/control_server.rs` drives a real server with a recording sink.
  2. The 594-line `handle_control` match moved to `src/control/service.rs` (`impl App`);
     `App`'s fields and the methods it needs are `pub(crate)`.
  3. The remaining tao parameter became explicit: `handle_control(request, Option<&…>)`.
     The six arms that open something answer `this request needs the desktop session` when
     there is none, instead of a fake success.
  4. `App::for_test(dir)` builds an `App` whose configuration, plugin directory and ephemeral
     store live in `dir`, with a sink that drops events. `App::new` takes the ephemeral store
     as an argument, so the constructor no longer reaches the user's data root on its own.
- Coverage: `control::service::tests` drives six arms through the real match — a snapshot that
  lists a discovered plugin, unknown-plugin errors for `Restart`/`PluginSource`, the
  no-session answer, `PluginName` validation (including `CON`), `RemovePlugin` on a missing
  path, and `LogHistory` before the session's start.
- What is still not covered: the arms that hand `presentation` a window and expect it to open
  (menu documents, rows, popups, the settings window). Covering them needs a fake item/window
  backend behind `present::item::Item`, which is the next slice if those arms are to be
  tested rather than only their refusal.
- Location: `src/events.rs`, `src/control/service.rs`, `src/app.rs:206-300`. Status: fixed in
  part, with the remaining gap named.

### M29 — Four "start every plugin" loops with different filters

- Fixed: `PluginState::enabled` is gone. A discovered plugin is enabled by definition —
  disabling renames the file out of discovery — so `start_run`, `launch`, `now_due`,
  `next_deadline`, the tray visibility test and the app-menu signature no longer consult a
  flag that could only ever be `true`. The four loops are one `App::start_all(reason)`.
- The page still receives `enabled: true` in the snapshot, with a comment saying why: the
  discovered plugin is on, and the switch's off position is the file name.
- Regression: `tests/scheduler.rs::only_listed_plugins_are_scheduled` replaces the old
  disabled-flag test and pins the new rule.
- Location: `src/scheduler.rs:90-145`, `src/host/mod.rs:140-185`, `src/app.rs:800-815`,
  `src/present/presentation.rs:530-560`, `:1450`. Status: fixed.
### M31 — The `key=` modifier vocabulary exists three times

- Mechanism: page chord, StatusNotifier accelerator and global hotkey each accept/emit their
  own spelling; an unknown modifier gives a chord to none and an accelerator to Linux.
- Fixed: `hotkey::modifier` is the one alias table (`cmd`/`command`/`super`/`meta`,
  `ctrl`/`control`, `alt`/`option`, `shift`), `hotkey::MODIFIERS` is the one order, and
  `hotkey::accelerator_modifier` gives the host spelling from the same table. The page chord,
  `AcceleratorView.chord` and `shortcut_keys` all read through them.
- Regression: `src/hotkey.rs::modifier_tests` pins the aliases and the accelerator spelling;
  the existing `present::resolve::tests::an_accelerator_carries_both_spellings` still passes.
- Location: `src/hotkey.rs:25-60`, `src/present/resolve.rs:270-330`, `src/menu/mod.rs:673-695`.
  Status: fixed.

### M32 — `warn_once` exists twice

- Fixed: one `logging::warn_once(key, closure)`; both call sites use it and the two private copies are gone.
- Location: `src/logging.rs:374`, `src/present/resolve.rs:45`, `src/menu/mod.rs:406`. Status: fixed.

### M33 — Picture and byte helpers are triplicated

- Fixed in full, with the strict policy chosen:
  1. `src/hex.rs::hex` is the one byte-to-hex loop (`new_token`, `new_ticket`, the endpoint
     token, `portal::random_token`).
  2. Every page PNG data URI goes through `PictureCache::get_uri`.
  3. `webview::percent_decode` is strict: `%` not followed by two hex digits, or an escape
     that does not decode to UTF-8, is an error naming the byte. The URL parser turns it into
     a parse error naming the link; the control server answers 400 with the value's name; the
     page's own message URL is logged and ignored.
- Regression: `webview::percent_tests`, `tests/url.rs::a_malformed_escape_is_a_parse_error`,
  and `message_urls_decode` now pins the refusal.
- Location: `src/hex.rs`, `src/webview.rs:118-160`, `src/url.rs:415-440`,
  `src/control/http.rs:170-190`. Status: fixed.
### M34 — The plugin data/cache layout is implemented twice

- Fixed: `plugin::paths::data_dir(id, root)` and `cache_dir(id, root)` are the one definition;
  `PluginPaths` passes `None` and the runner passes its override root, so the two copies
  cannot disagree about `trayscripter/plugin-data/<hash>`.
- Location: `src/plugin/paths.rs:88-110`, `src/runner.rs:155`, `:280`. Status: fixed.

### M35 — `Config::repair` repeats one block eight times

- Fixed: `Config::repair_choice` trims, lowercases, validates against the accepted list and
  replaces an invalid value with the default, reporting the same sentence as before. The
  five enumerated settings (`menu_shadow`, `menu_backdrop`, `menu_surface`, `menu_renderer`,
  `url_access`) call it; the numeric and glob repairs stay as they are.
- Location: `src/config.rs:715-740`, `:839-915`. Status: fixed.

### M36 — `nix build path:.` copies an untracked 5 GB `target-macos/`

- Mechanism: the source filter excluded only `target`, `.git` and `result`.
- Fixed: `target-*` is excluded by the filter and ignored by git.
- Location: `flake.nix:13-18`, `.gitignore`. Status: fixed — verified by the next build.

### M37 — The Nix check phase runs the tests but not clippy

- Symptom: `nix build path:.#default` passed while `cargo clippy --all-targets -D warnings`
  failed on three warnings (an unused `Stdio`, two unused test imports, a redundant guard).
  They were found only by the Windows cross-clippy run.
- Mechanism: `rustPlatform.buildRustPackage`'s check phase is `cargo test`; clippy is a
  separate tool the package does not put in `nativeBuildInputs`.
- Fixed: `pkgs.clippy` and `pkgs.rustfmt` are in `nativeBuildInputs`, and `preCheck` runs
  `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` before the tests.
- Regression: proved both ways — the green tree passes, and a deliberately added unused
  import fails `nix build` (`error: unused import: std::collections::HashMap`).
- Location: `flake.nix:24-35`. Status: fixed.

### M40 — Advisories that cannot be fixed within the current majors

- Mechanism: `cargo audit` reports six advisories that no patch release closes, because
  the fix is a dependency-major bump this tree cannot take yet.
- Findings and their unblock conditions:
  - `glib 0.18.5` (RUSTSEC-2024-0429, unsound `glib::VariantStrIter`) and
    `proc-macro-error 1.0.4` (unmaintained, reached through `glib-macros`/`gtk3-macros`):
    both need the gtk-rs 0.19 train. `tao 0.38` requires gtk 0.19, but `wry 0.57.3` still
    requires `gtk ^0.18`, so the resolver refuses the pair: `gtk-sys` may only be linked
    once. Unblocked by a wry release on gtk 0.19, then `tao 0.38` + `gtk 0.19` + `glib 0.20`.
  - `zbus_names`/`zvariant`/`zvariant_derive` 5.x (unmaintained): need `zbus 6` on both
    sides. `ksni 0.3.7` (latest) still requires `zbus ^5`, so bumping only this crate would
    leave a second 5.x stack in the binary. Unblocked by a ksni release on zbus 6.
  - `ttf-parser 0.25.1` (unmaintained): reached through `fontdue 0.9.5`, the latest release.
    Nothing to do but track `fontdue`.
- Resolved as far as this repository can act: the fix is upstream. The gate is now in
  place — `rustsec/audit-check` in CI, and `cargo audit` in `scripts/verify.sh` and, when the
  tool is installed, `scripts/verify.ps1` — so a new advisory is reported on every run, and
  these six stay visible in the job output. On Windows the local step is optional: `cargo
  install cargo-audit` builds `aws-lc-sys`, whose assembly step fails on Windows ARM64, and
  the prebuilt release binary is the documented route (`docs/building.md`); the audit reads
  only `Cargo.lock`, so CI's Linux job checks the same thing. Reopen when a wry or ksni release lands, or if an advisory
  gains a fixed version within the majors in use.
- Location: `Cargo.toml`, `.github/workflows/ci.yml`, `scripts/verify.sh`. Status: resolved
  (by upstream), guarded.

### M38 — `app.rs` was one 3 700-line file

- Mechanism: the event loop, every `trayscripter://` verb, the install and
  confirmation flow, the page's snapshot and the startup wiring were one module.
- Fixed, in cohesive pieces (each verified by the full build):
  - `src/control/service.rs` — the request match (594 lines).
  - `src/app/scheme.rs` — the URL pipeline: access ceiling, permission decision,
    prompt, and the verbs (324 lines, plus `Origin`).
  - `src/app/install.rs` — installs and confirmations: staged files, the prompt,
    the answer, the writes (757 lines).
  - `src/control/snapshot.rs` — the page's snapshot builder and the bounds it
    applies (348 lines); it takes its inputs rather than an `App`.
  - `src/app/run.rs` — the startup: loop, control server, sinks, platform
    integrations (412 lines).
  - `src/app/tests.rs` — the tests that need no loop.
  `app.rs` is 1 113 lines: the struct, its constructors, accessors and the event
  handlers that are genuinely its own.
- Location: `src/app.rs`, `src/app/`, `src/control/`. Status: fixed.

### M39 — Blind spots the test suite could not see

- What was added, each because nothing exercised the rule:
  - **The tray item seam.** `present::item::fake` is an `ItemHost`/`Item` recorder;
    `Presentation::with_items` takes one, so the tray decisions are tested without a
    toolkit or a session: one item per plugin drawn from that plugin's own header, a plugin
    with no output has no visible item, the app item stands in while no plugin item shows,
    and an unchanged menu is not reinstalled. (The fake is Linux-gated: on macOS and
    Windows `menu::to_native` creates real toolbar menus, which need the main thread.)
  - **Admission rules** (`control/protocol.rs`): a confirmation-scoped token answers its own
    prompt, its resolve and the name check, and nothing else; a ticket is spent once and only
    on its route, expires, and a wrong token buys nothing; tokens compare exactly.
  - **Snapshot bounds** (`control/snapshot.rs`): the character-not-byte cut with an ellipsis,
    the inline-symbol budget shared across the whole output, and an oversized body cut to
    `SNAPSHOT_ITEMS_LIMIT` rather than dropped.
  - **Private paths** (`fsutil.rs`): a created directory is `0700` and an existing one keeps
    its mode, a private file is `0600` and replaced whole, and a symlink at the name is
    refused with the target untouched.
  - **The install prompt** (`app/install.rs`): a package's own root names the prompt unless
    one was chosen, the file list carries sizes and kinds, `overwrite` is set only for a name
    the package brought, and an ephemeral body keeps its lifetime.
  - **Plugin name parts** (`plugin.rs`): interval as the last interval component, no
    extension, dots inside the name, several intervals (shortest wins), `.disabled`, and no
    interval at all.
- Remaining, and why: `control/windows.rs` (the menu process), `present/linux_window.rs`,
  `tray/sni.rs` and `webview.rs`'s window hosts need a compositor or a StatusNotifier host;
  `notify.rs` and `platform/*` post through the desktop. Their decisions that can be pure are
  already out of them (renderer choice, placement arithmetic, the menu document).
- Location: `src/present/item/mod.rs`, `src/present/presentation.rs`,
  `src/control/protocol.rs`, `src/control/snapshot.rs`, `src/fsutil.rs`,
  `src/app/install.rs`, `src/plugin.rs`. Status: fixed.

### D1 — `ARCHITECTURE.md` §6 omits twelve modules and describes moved code

- Fixed: the ten unlisted modules are rows of their own (`events`, `exec`, `params`,
  `package`, `permission`, `confirm`, `jobs`, `glob`, `autostart`, `appicon`), and `app.rs`
  no longer claims `UserEvent`, which lives in `events.rs`.
- Location: `ARCHITECTURE.md:106-175`. Status: fixed.

### D2 — The run supervisor, blocked state and disabled rescan are undocumented

- Fixed: §10 now states the slot count and the queue (including the per-run slot key that a
  superseded run frees), the blocked lifecycle and what unblocks it, and how a disabled
  plugin is renamed out of discovery while still being listed.
- Location: `ARCHITECTURE.md:293-320`, `src/jobs/mod.rs:15`, `src/scheduler.rs:199`,
  `src/plugin.rs:951`. Status: fixed.

### D3 — The placeholder list omits `{plugin_rel}`; the temp-file name is stale

- Location: `ARCHITECTURE.md:534`, `:554`, `src/exec.rs:140`, `src/config.rs:667`.
- Status: fixed — `{plugin_rel}` documented; the temp-file sentence now matches the per-write name.

### D4 — §11/§12 name functions and behaviour that no longer exist

- Fixed: the sections name the code that exists — `present::Presentation::update_tray` (not
  `Tray::update`/`tray::update`), `menu::status_picture` (not `status_icon`),
  `present::Presentation::present_menu`/`show_app_menu` (not `show_plugin_menu`), and the
  signature that covers the plugin set lives on `Presentation`, not `App`. The model
  functions are named with their file, since they are not module paths.
- Location: `ARCHITECTURE.md` §11/§12. Status: fixed.

### D5 — The diagnostics list documents six of thirteen messages

- Fixed: the paragraph lists all thirteen, including the six render-hint diagnostics
  (`sfconfig`, `sfvalue`, `sfimage`, the picture box pair, the pixel count and `sfsize`) and
  says why those are reported by the parser.
- Location: `ARCHITECTURE.md:228`, `src/parse.rs:53-302`. Status: fixed.

### D6 — The metadata tag table lists two phantom tags and omits eight

- Location: `src/params/mod.rs:186-202`, `src/metadata.rs:103-158`. Status: fixed — the tag table now lists the eight tags the parser has arms for and neither of the two it ignored; the reference was regenerated.

### D7 — README's instructions do not match the menu or the discovery rule

- Location: `README.md:52`, `:72`, `:83`, `:16-18`. Status: fixed — README opens `Settings` and states the discovery rule.

### D8 — `docs/settings-page.md` cites Rust functions that moved to the page assets

- Location: `docs/settings-page.md:4`, `:111`. Status: fixed — the page doc points at the assets.

### D9 — This file narrated review history; fixed by this rewrite

- Location: `PROBLEMS.md`. Status: fixed.

### D10 — Doc comments detached from their items by mechanical moves

- Fixed: the orphaned "Items every trayscripter menu carries" block moved to
  `trayscripter_items`, the duplicated `presentation.rs` line is gone, and the body-file
  paragraph in `tests/exec.rs` sits on `prepare_writes_the_body_and_names_it_in_the_command`.
  The other three sites (`app.rs:2818`, `webview.rs:996`, `settings.rs:167`) were checked:
  each comment describes the item directly below it.
- Location: `src/menu/mod.rs:205`, `src/present/presentation.rs:874`, `tests/exec.rs:376`.
  Status: fixed.

### D11 — Stale citations and tables across the documentation set

- Mechanism: `feature-matrix.md:63,174` (`icon_for` module, macOS note),
  `plugin-reference.md:968` (`src/action.rs` does not exist), `building.md:131,221` (test
  table), `manual-acceptance.md:82,103,527` (ten vs eleven demos, `styled.5m.sh`, duplicate
  numbering).
- Status: fixed — the citations and tables listed were corrected.

## Low and nit

- Dead capability vocabulary read only by its own test while `ARCHITECTURE.md:660` claims
  feature code asks it: `src/present/select.rs:8-135`.
- Unreferenced wrappers: `ControlServer::{page_url,settings_url}` (`src/control.rs:1292`,
  `:1335`), `is_script_name` (`src/package.rs:109`), `take_plugins` (`src/host/mod.rs:84`),
  `replace_region` (`src/params/render.rs:104`), `Installer::{refresh,taken,dir}`
  (`src/install/mod.rs:26-39`).
- Test-only API shipped in the binary: `load_with_default`, `Store::with_dir`,
  `with_cache_root`, `PluginPaths::set_entry`, `symbol_image`, `migration_marker_path`,
  `parse_line`/`parse_params`, `matrix_names_parameter`.
- Dead state: `PluginState::blocked` (`src/scheduler.rs:94`), `Prepared`'s phantom body file
  (`src/exec.rs:778`), `Kind` metadata unread and mislabelling units
  (`src/params/mod.rs:13-31`).
- JS dead code: `loadScale()` never called, `scaleRow`'s `initial` never passed, orphaned
  comment blocks (`assets/settings/app.js:2232`, `:2097`, `:111-117`, `:148`, `:243`,
  `:2136`); `deepLinkFrom` returns `"diagnostics"` that no consumer accepts
  (`assets/settings/page/deeplink.mjs:21`); the page-test import guard omits `deeplink`
  (`tests/page/page.test.mjs:108`).
- Dead fixtures and tools: `testdata/macos/*` unreferenced (and uses `bash=/bin/true`),
  `scripts/doc-images.sh` referenced nowhere, `testdata/plugins/{vars,webview}` reachable
  only through the directory-wide flag.
- Duplicated test scaffolding: the private-home helper in `tests/cli.rs:9-25`,
  `tests/dump.rs:28-43`, `tests/logging.rs:74-100`, `tests/dump_windows.rs:7-25`,
  `tests/scheme.rs:19-31`; duplicated parse assertions between `src/parse.rs` tests and
  `tests/parse.rs`.
- `menu/html.rs` keeps a 200-line JS program in a Rust string (`:747`) and mangles a comment
  with `include_str!(...).replace("export ", "")`; `assets/menu/nav.mjs:37` repeats the row
  query three times.
- Security nits: `metadata::write_vars` follows a symlink (`src/metadata.rs:468-485`);
  `write_launcher` chmods by name (`src/exec.rs:714-729`); `prune_launchers` deletes
  everything older than 600 s (`:733-757`); `cmd_quote` doubles `"` (`:559-570`);
  `Config::write_to` replaces a symlinked config while `write_vars` follows it
  (`src/config.rs:628-680`).
- D-Bus surface: SNI accepts menu events from any session peer with no rate limit
  (`src/tray/sni.rs:141-161`); `menu_about_to_show` runs plugin code
  (`src/app.rs:620-700`); the settings-window token is compared with `==`
  (`src/present/linux_window.rs:836`); the CSP lacks `frame-ancestors`
  (`src/control.rs:1150`).
- `$TERMINAL` hardcodes `-e` despite the candidate table (`src/platform/unix.rs:79-95`); an
  empty `src=` is refused as a source (`src/url.rs:352-357`); unregister skips the cache
  cleanup when the entry is missing (`:979-1019`); the picker failure names Linux tools
  everywhere (`src/platform/mod.rs:119`); `plugin-reference` credits `src/url.rs` with
  resolution that lives in `app.rs` (`docs/plugin-reference.md:1049`); the menu process
  sorts X displays lexicographically (`src/control.rs:2016`).

## Needs confirmation — not defects yet

Each needs the stated evidence before it becomes an entry:

1. **ZIP decompression bomb**: the cap sums declared `entry.size()`; whether `zip 9.6.0`
   bounds the actual expansion. Settle with a crafted archive. (`src/package.rs:170-230`)
2. **https→http redirect downgrade**: whether `ureq 3.5` follows one; the plain-http warning
   is computed from the original URL. (`src/url.rs:569-625`, `src/confirm.rs:99-108`)
3. **Windows device names** (`CON`, `NUL`) as archive members — settled and fixed:
   `url::is_reserved_device_name` refuses `CON`, `PRN`, `AUX`, `NUL`, `COM1`..`COM9` and
   `LPT1`..`LPT9` (with or without an extension) in both naming rules, so a package or a
   plugin that could not be written on Windows is refused everywhere. Pinned by
   `tests/url.rs::windows_device_names_are_refused` and the `PluginName` arm test.
4. **macOS backdrop temp file** `$TMPDIR/trayscripter-backdrop-<pid>.png`: whether
   `screencapture` follows a pre-planted symlink. (`src/webview.rs:912-955`)
5. **`url_env` NUL values** stop a plugin's runs until consumption.
   (`src/runner.rs:222-238`)
6. **Mixed-case closing tags** are rejected while the architecture says tags match
   case-insensitively. (`src/metadata.rs:189`)
7. **`Config::write_to` never drops removed keys** while `Config` denies unknown fields —
   latent until the first field removal. (`src/config.rs:335-344`)
8. **`ephemeral` expiry uses `Instant`**, which does not advance across suspend on Linux.
   (`src/ephemeral.rs:110`)
9. **Positional panel ids** may reopen the wrong submenu after a rows update.
10. **`Presentation.desktop` is captured once**, so a monitor hot-plug is not observed.
11. **Unreachable non-Linux/macOS/Windows cfg arms** in four files: decide whether BSD is a
    supported target.
12. **home-manager module plus `run_at_startup`** can create two autostart entries.
13. **`symbolize=false` in the Linux native column**: what `no` means there.
14. **`PluginSettings` lands on Status** because `"diagnostics"` is not a page tab.

## The permission design chosen for H6

Exceptions-only model, recorded so the implementation matches the decision:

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
