# Problems

This file holds the M5 review findings. Each entry is closed once the
implementer and a second reviewer (or the user) agree that the fix is complete;
the entry is removed then. Runtime constraints that are properties of the
engine, the compositor or this development VM are recorded in `ARCHITECTURE.md`
§17 instead.

Status legend: `fixed` means the fix is in the working tree and covered as
noted; the entry waits for the second acknowledgement.

## P1

### Two configuration saves into one directory shared a temporary file

- Symptom: a second save from the settings window (or a test, or the CLI) into a
  directory that had another save in flight failed with
  `cannot write <path>/config.toml: No such file or directory`, and the first
  save's rename had already consumed the temporary file.
- Mechanism: the temporary file was `.config.toml.tmp` in the target's
  directory, so every save anywhere shared one name; the writer renames it away
  and the loser finds nothing to rename.
- Fix: the temporary name carries the target's file name, the process id and a
  counter, so each write has its own path while the rename stays on the same
  filesystem.
- Regression: `src/store/mod.rs` runs four saves in parallel-safe temporary
  directories; before the fix three of them failed with the rename error.
- Status: fixed.


### `exitafter` overflow took the whole tray down

- Symptom: `setephemeralplugin?…&exitafter=18446744073709551615` kills the tray
  process; the CLI reports `no response from the application`.
- Mechanism: `url::parse` accepted any positive `u64`, and `Store::set`
  evaluated `Instant::now() + Duration::from_secs(seconds)`, which panics on
  overflow. The inline form runs on the event loop, so the panic was fatal.
- Fix: the expiry instant is computed with `checked_add` before anything is
  written and an unrepresentable value returns `exitafter … is too large`.
- Regression: `tests/ephemeral.rs::an_unrepresentable_exitafter_is_refused_before_writing`.
- Status: fixed.

### A folded row never expanded (`fold` was dead)

- Symptom: clicking a `fold=true` row did nothing in a real engine.
- Mechanism: the row carried `data-fold="fold0"` while the page looked up
  `document.getElementById('fold' + row.dataset.fold)` — `foldfold0`.
- Fix: the page looks up `row.dataset.fold` directly. Found by the reference
  review pass; verified in headless Chromium (block height 0 → 56 → 0).
- Regression: `tests/menu.rs::alternate_fold_and_always_visible_are_read` now
  pins that the `data-fold` value equals the folded block's id.
- Status: fixed.

## P2

### A session bus without a portal stalled every process start by ~25 s

- Symptom: on the GitHub ubuntu runner, `tests/cli.rs` took 240 s and
  `tests/dump.rs` 600 s while every test passed; on a desktop whose session bus
  runs but whose XDG portal cannot be started, the tray's first paint and every
  menu process paid the same delay.
- Mechanism: `theme::current()` called `dark_light::detect()`, which opens a
  blocking D-Bus session connection and asks
  `org.freedesktop.portal.Settings`. With no portal installed the bus tries to
  activate the service and answers only when its own activation timeout (~25 s)
  expires. The error is then mapped to the light theme, so the *result* was
  right and nothing looked broken — only slow, once per process.
- Fix: the ask is single-flight and bounded. The first caller waits 250 ms and
  then uses the light theme; the detector's late answer is stored and adopted by
  the next poll, which already rebuilds on a theme change; later calls never
  wait, so a repaint loop cannot block on the bus.
- Regression: `src/theme.rs` tests — a silent desktop (bounded wait, then
  immediate answers), a late answer replacing the guess, a prompt answer used at
  once.
- Status: fixed.

### An environment that never names the launcher still needed a writable cache directory

- Symptom: `nix build .#default` on macOS failed in `host::tests` with
  `status: None`; the same happens for a user whose cache directory is
  unwritable and whose environment command runs the script itself.
- Mechanism: `Environment::prepare` wrote the launcher unconditionally and then
  looked the program up by path. In the build sandbox `HOME` is
  `/homeless-shelter`, so `dirs::cache_dir()` is `None`, `launcher_dir` fell back
  to the relative `./trayscripter/run` under a read-only directory, the write
  failed, and a command like `{script}` — which needs no launcher at all —
  could not be prepared.
- Fix: the body is rendered without writing; the launcher is written only when a
  token names it (`{launcher}`, `{launcher_posix}`, `{launcher_dir}`,
  `{launcher_name}`) or when the command is empty (the body is the program), and
  before the program lookup, which finds the launcher by its path.
  `presentation()` still writes both launchers.
- Regression:
  `tests/exec.rs::an_environment_that_does_not_name_the_launcher_needs_no_directory`.
- Status: fixed.


### The base row was not hidden for an `alternate` row

- Symptom: holding Option showed the alternate row on top of the base row
  instead of replacing it.
- Mechanism: the page set `previous.hidden = true`, but the author rule
  `.row{display:flex}` beats the user-agent `[hidden]{display:none}` rule, so
  nothing was hidden.
- Fix: `.row[hidden]{display:none}` added; verified in headless Chromium
  (base `display:none` while Alt is down, both restored on release).
- Regression: the menu test renders the whole document and asserts the rule.
- Status: fixed.

### Ephemeral plugin paths never matched when the data root was a symlink

- Symptom: with `XDG_DATA_HOME` behind a symlink (Fedora Silverblue's
  `/home → /var/home`, a symlinked `~/.local/share`), `toggleplugin`,
  `disableplugin` and the settings window's Remove/Disable on an ephemeral
  plugin failed with "refusing to modify a path outside the plugin directories".
- Mechanism: discovery canonicalises the roots it walks, so the plugin's path
  was canonical while `Store`'s directory was built from `dirs` and not
  canonicalised; the parent comparison never matched.
- Fix: `Store::name_of` compares against the canonical store directory.
- Regression: `tests/ephemeral.rs::a_symlinked_directory_still_owns_its_scripts`.
- Status: fixed.

### Concurrent `addplugin?src=` calls could overwrite each other

- Symptom: several parallel `addplugin` requests for the same name all logged
  `added plugin`; the last download won and the earlier file was replaced.
- Mechanism: the existence check and the rename were separate, and a rename
  replaces its target; each request ran on its own worker thread.
- Fix: installs serialise on a process-wide lock held across the claim, so the
  check and the rename cannot interleave.
- Verification: six parallel requests against a loopback server now yield one
  `added plugin` and five `plugin already exists`.
- Status: fixed.

### macOS: the bundle received no URL, and the bundle executable was a wrapper

- Symptom (macOS only, inspection): a browser click opened the app and ran
  nothing, or started a second tray that took over the endpoint file.
- Mechanism: macOS delivers a registered scheme as an Apple Event
  (`application:openURLs:`), never in `argv`. `tao` already turns that into
  `Event::Opened`, but the tray's event loop had no arm for it, and the Nix
  bundle's `CFBundleExecutable` was a `#!/bin/sh` wrapper that exec'd a path
  LaunchServices does not associate with the bundle.
- Fix: the event loop handles `Event::Opened` and runs each URL through the same
  `run_scheme_command`; the bundle's executable is the binary itself
  (hard-linked); the home-manager launchd agent starts the bundle executable, so
  LaunchServices activates the running process. Recorded in `ARCHITECTURE.md`
  §17/§18; the guide says to start the tray from the app.
- Verification: compile-inspected only — no macOS SDK in this VM.
- Status: fixed, macOS runtime proof outstanding (manual guide).

### The released macOS bundle had no URL type, and registration reported success anyway

- Symptom: the release tarball's app bundle had no URL type to claim the scheme with;
  `--register-scheme` exited 0 while nothing was registered.
- Mechanism: `.github/workflows/release.yml`'s `Info.plist` lacked
  `CFBundleURLTypes`, and `register_scheme` ran `lsregister` without checking
  the plist.
- Fix: the release bundle declares the URL type, and `register_scheme` refuses a
  bundle whose plist does not declare `trayscripter`.
- Status: fixed.

### `--register-scheme` truncated through a pre-planted symlink

- Symptom: a symlink at `$XDG_DATA_HOME/applications/trayscripter-url.desktop`
  made registration overwrite the link's target.
- Mechanism: `std::fs::write` follows symlinks and truncates; every other
  predictable-path write in the tree uses `fsutil::write_private`.
- Fix: the desktop entry is written with `fsutil::write_private` (no-follow,
  owner-only).
- Status: fixed.

### The download fixtures were subject to the session proxy

- Symptom: with `HTTP_PROXY` set and no `NO_PROXY`, the loopback download tests
  would fail or hang until the 20 s timeout, contradicting the "no network"
  test rule.
- Mechanism: `ureq`'s default configuration reads `ALL_PROXY`/`HTTP(S)_PROXY`.
- Fix: the test binaries put loopback in `NO_PROXY` before the first download.
  Production keeps honouring the proxy deliberately (recorded in
  `ARCHITECTURE.md` §17).
- Status: fixed.

### Demo plugins that could not pass the guide

- Symptom (six sites): the `content=` demos sent a sentence where a script is
  required (`Made by a row`, `Hi`, `Hi there`) and became error plugins; the
  downloaded-plugin fixtures had no shebang and failed with `Exec format
  error`; `styled.5s.sh` put markdown and an inline symbol in the parameter
  region, so both were dropped and the rows were disabled; `person.crop.circle`
  and `waveform.path` do not resolve, so three demos showed literal `:name:`
  text; the dev harness's client commands omitted `XDG_DATA_HOME`, so they
  could not find the tray they had just started.
- Mechanism: the acceptance artifact was written against the intended behaviour
  rather than the parser's (documented, tested) rules.
- Fix: every `content=` demo carries a runnable script, every fixture has
  `#!/bin/sh`, markdown and symbols sit in the title, every header uses a symbol
  that resolves (`gear`, `sparkle`, `play.circle`, `user.circle`, `clock`,
  `waveform`, `exclamationmark.triangle`, `arrow.triangle.2.circlepath`), and
  the harness commands carry the data root. Verified with `--dump` (no
  diagnostics, every header icon resolved) and with a live row click.
- Status: fixed.

### A bad `sfconfig`/`sfvalue` warned on every menu-model build

- Symptom: with a rich menu open, `invalid sfconfig` appeared roughly 85 times
  a minute instead of once.
- Mechanism: the rich menu process polls `MenuRows` every 700 ms, and
  `Builder::style` logged on every build.
- Fix: both warnings go through the existing `warn_once` helper, keyed by plugin
  id; the guide's "one warning" checkpoint now holds.
- Status: fixed.

### `ephemeral-life.sh` was copied in as a plugin

- Symptom: the guide's `cp testdata/manual/*.sh <plugin dir>/` installed the
  helper as a plugin that set an ephemeral plugin on every start.
- Mechanism: discovery treats every regular file as a plugin.
- Fix: the helper lives in `testdata/manual/tools/`; the guide copies only the
  plugin files and runs the helper by hand.
- Status: fixed.

### A CLI test assumed the Linux-only window process, and the flag's error was misleading

- Symptom: `nix build .#default` on macOS failed at
  `tests/cli.rs::the_settings_window_flag_takes_no_url`: the binary answered
  `the configuration window needs the webview feature` instead of the expected
  "no running tray".
- Mechanism: `--settings-window` starts the separate window process, which
  exists only on Linux (`webview::run_settings_window` is
  `cfg(all(feature = "webview", target_os = "linux"))`); macOS and Windows draw
  the configuration window inside the tray. The test was written for Linux, and
  the fallback message blamed the feature even when the feature was on.
- Fix: the test is gated to Linux with the feature; the fallback names the real
  reason (`--settings-window is Linux-only`) when the feature is present.
- Status: fixed.

### The Nix package's check phase failed: a terminal test wrote into `$HOME`

- Symptom: `nix build .#default` failed with
  `terminal::tests::written_scripts_are_private_and_executable … cannot create /homeless-shelter/Library/Caches/trayscripter/terminal: Read-only file system`.
- Mechanism: the test called `write_script`, which resolved `dirs::cache_dir()`
  itself. In the build sandbox `HOME` is `/homeless-shelter`, so the writer had
  nowhere to put the script — the test depended on the environment, which the
  test rules forbid.
- Fix: the writer takes its directory as a parameter (`write_script_in`); the
  public wrapper resolves the cache directory, and the test uses a temporary
  directory. Recorded because this blocked packaging, not only the suite.
- Verification: the lib test binary run with `HOME=/homeless-shelter` passes all
  147 tests.
- Status: fixed.

### The demo plugins overflowed the macOS status bar, and the tooltip checkpoint could not pass there

- Symptom: with all demos installed, the macOS menu bar overflowed — every
  header carried a word — and the "hover for a tooltip" checkpoint failed
  because a macOS status item shows no tooltip (for any application).
- Mechanism: the demos were authored for a pixmap tray (Linux/Windows draw the
  header's text into one image and the host has tooltips); macOS draws the
  header text natively next to the symbol, and `NSStatusItem` tooltips are not
  presented. The guide asserted both as cross-platform.
- Fix: every demo header is a symbol alone except `overview` (kept long on
  purpose, cut with `length=8`) and `error` (`Errors`); the ANSI demonstration
  moved from the header to a body row. The guide explains the menu-bar width,
  and marks the tray-tooltip checkpoint Linux/Windows only while keeping the
  rich-menu row tooltip on every platform.
- Verification: `--dump` on each demo shows a resolved symbol, an empty title
  except `Overview…` and `Errors`, and no new diagnostics.
- Status: fixed.

### Rich menus opened far to the right of their icon on a Retina macOS display

- Symptom: on a MacBook's built-in display the rich panel appeared well to the
  right of its tray icon — worst for the icons left of the notch; on the KDE
  desktop (scale 1 at the time it was tested) it looked right.
- Mechanism: `tray-icon` reports the tray rect and the click point in **device**
  pixels on macOS and Windows, while the popup window is created with the
  monitor's *logical* size, so its page lays out in logical pixels.
  `page_anchor` assumed a logical host and had a "beyond the logical size"
  heuristic for a device host, which never fired for an icon at x=600 of a
  3024-pixel-wide display: the physical coordinate was used as a logical one,
  placing the panel at twice its distance from the left edge. The same unit
  mistake in `monitor_for` compared the device point against each monitor's
  logical rectangle, so on a multi-display Mac the point could resolve to the
  neighbouring display.
- Fix: `page_anchor` takes the host's unit explicitly and the macOS/Windows
  popup converts the device offset from the monitor's physical origin by the
  scale factor; `monitor_for` compares a device point against the physical
  rectangles. The Linux paths are unchanged, still using the logical-host
  branch.
- Regression: `tests` in `src/app.rs` — `a_device_pixel_host_is_divided_down_for_a_logical_page`.
- Status: fixed, macOS runtime proof outstanding (manual guide).

### The overview demo's second header state was wider than its first

- Symptom: the `overview` item alternated between `gear` + `Overview…` and
  `Header row`, and the item jumped in width in the macOS menu bar.
- Mechanism: header lines after the first are *cycling states* (every fifth
  second, `PluginState::advance_cycle`), and `dropdown=true` also puts such a
  line in the menu. The demo intended a menu row; the guide did not say the
  item cycles.
- Fix: the second state carries the same `length=8` text with a filled gear and
  `dropdown=false`, so the item animates without changing width and stays out of
  the menu; `Header row` is now an ordinary body row. The guide describes the
  cycling.
- Status: fixed.

### Parse diagnostics had no menu surface, and the guide named the wrong exit status

- Symptom: opening `error.1m.sh`'s menu showed nothing about its two parse
  warnings, and the guide promised `Plugin exited with status 3` while the
  plugin exits 0.
- Mechanism: diagnostics live in `Output::diagnostics` and were reachable only
  through the configuration window; a failed run discards the output entirely,
  so no demo could show both.
- Fix: a plugin whose output carries diagnostics now starts its menu with
  `N problems with this plugin`. The row opens the configuration window on that
  plugin's `Diagnostics` tab: the page URL carries `plugin=`/`tab=`, the tray
  remembers the place for the separate window process, and an open window is
  navigated to it (on Linux the separate window is only raised, so the place is
  dropped rather than left for a later window). `error.1m.sh` stays a diagnostics demo (exit 0), and a new
  `failing.1m.sh` exits 3 for the run-failure checkpoint.
- Verification: `--render-menu error.1m.sh` emits the row and `overview` does
  not; the deep-linked page opens on the Diagnostics tab (checked over CDP
  against the served page).
- Status: fixed.

### The plugin log pane was one unwrapped line, and its scroll was reset every second

- Symptom: `Output & logs` showed the plugin's log as a single line running off
  the right edge, one row high, and the reader's place was lost on every poll.
- Mechanism: `pre` used `white-space: pre` (a log line is one long line), and
  the page rebuilds whenever the snapshot changes — `next_due_ms` moves every
  second — while only the named panes had their scroll restored.
- Fix: `pre` wraps (`pre-wrap` with `overflow-wrap: anywhere`), `pre.tall` keeps
  a usable minimum height, and every `pre` in the detail body has its scroll
  position captured and restored across a rebuild of the same tab.
- Verification: measured over CDP — the log pane is 97 px tall and its content
  no longer exceeds its width.
- Status: fixed.

### `overview` opened as a rich menu under `menu_renderer = "auto"`

- Symptom: the guide called `overview` a native menu; the Info tab said `rich`.
- Mechanism: `length=` truncation records the full title as the row's tooltip,
  and a tooltip is a rich trigger (M4 decision). The demo's `length=8` therefore
  made the whole menu rich.
- Fix: `overview` is plain (`:gear: Overview`, no `length`, no tooltip), and the
  `length=` demonstration moved to `styled`, which is rich anyway.
- Verification: `--dump` shows `overview`'s header params empty; `needs_rich`
  is false for it.
- Status: fixed.

### A malformed render hint was logged instead of diagnosed

- Symptom: `error.1m.sh`'s bad `sfconfig` appeared in the plugin log, while the
  other two problems in the same output appeared under Diagnostics, and the
  log line was repeated for every menu build.
- Mechanism: `sfconfig`/`sfvalue` were validated in `menu::Builder::style` — a
  render-time path, therefore logged and deduplicated with `warn_once` — while
  everything the parser can see becomes a diagnostic.
- Fix: the parser validates both values (base64 + JSON for `sfconfig`, a finite
  number for `sfvalue`) and reports them as diagnostics; the renderer only
  interprets what the parser accepted. The demo now lists three problems and
  their lines are shaded in the window.
- Regression: `tests/parse.rs::render_hints_are_diagnostics`.
- Status: fixed.

### A demo's no-op action used a path macOS does not have

- Symptom: every clicked demo row logged
  `cannot run action /bin/true: No such file or directory (os error 2)` on
  macOS.
- Mechanism: the demos used an absolute `/bin/true` for "does nothing" rows;
  macOS ships `true` in `/usr/bin` (and has no `/bin/true`), so the action could
  not be spawned. The demos are shell scripts, so the guide only claims Unix
  hosts.
- Fix: the rows name `true` and `echo` without a path and let `PATH` find them,
  which is what a plugin author writes and what works on both systems; the guide
  states the demos need a Unix host and that Windows runs them only through
  `windows_bash`.
- Verification: `--dump` on the demos shows `bash=true` and `bash=echo` with the
  `bash` action planned, and no diagnostics.
- Status: fixed.

### A row's `key=` accelerator did nothing in the rich menu

- Symptom: pressing `ctrl+k` with `styled.5m.sh` open did nothing; the rich row
  only displayed the chord, and the guide promised it ran the row.
- Mechanism: `key=` reached the native menu as a toolkit accelerator only. The
  rich page rendered the text and never listened for the key.
- Fix: the row carries the chord in one canonical spelling (`data-key`, built
  from `key=` with the modifiers in a fixed order), and the page's keydown
  handler activates the matching row. An unknown modifier has no page-side form
  and stays display-only. Both renderers now run the same action.
- Regression: `tests/menu.rs::a_shortcut_row_carries_a_page_chord`, plus a
  headless-engine probe (the page posts `{"activate": …}` for `ctrl+k`).
- Status: fixed.

### The rich panel showed a thin black line where its shadow fades out

- Symptom: on macOS, with a transparent menu window, a very thin rounded black
  line at the outer fringe of a panel's shadow. It is absent when
  `menu_backdrop = "screenshot"`, where the page paints an opaque picture.
- Attempts, each with an engine probe: (1) a `box-shadow` ring layer and the
  panel's dark theme border; (2) stacked lighter `box-shadow` layers (the
  tightest layer's cut came closer and clearer); (3) `filter: drop-shadow` on a
  shade element (its filter region cuts the blur); (4) the same filter on a
  padded shade with the surface inset, so the region could not meet the blur;
  (5) a plain `box-shadow` on a dedicated, non-scrolling `.surface` element.
  All five left the line.
- Conclusion: it is macOS's compositing of a transparent window at a faint
  shadow's edge, not a CSS formulation this project can pick its way out of.
- Fix: `menu_shadow` (`auto|on|off`) decides whether rich panels cast a shadow,
  and `auto` is off on macOS — the panels keep their theme hairline and the page
  paints no shadow there. `on` restores it for anyone who prefers a shadow to a
  clean fringe.
- Status: closed by the setting; the platform default is the no-line choice.

### A live update closed an open submenu

- Symptom: with a submenu open, hovering one of its items made the submenu
  disappear after a few seconds — long enough to notice, too short to be a
  dismissal.
- Mechanism: a plugin that refreshes (e.g. `styled.5s.sh`) rebuilds the menu; its
  rows were pushed into the page by replacing `#menu`'s children, which drops
  every open submenu. The rows were replaced even when their rendered content
  was identical.
- Fix: an update whose rows are byte-identical to the last ones is skipped (the
  theme class alone still repaints if it changed), and a real replacement goes
  through `trayscripterSetRows`, which reopens the submenus that were open and
  re-marks their rows. A shade is emitted before its row, so a panel's previous
  sibling is still the row the script marks open and closed.
- Verification: engine probes — hovering inside an open submenu keeps it open,
  hovering a parent row closes it (row unmarked, shade hidden), and a rows
  replacement reopens the submenu that was open.
- Status: fixed.

### A malformed style value chose the rich renderer

- Symptom: `error.1m.sh` opened as a rich menu while its Info tab and the CLI
  said native, and nothing in it looked styled.
- Mechanism: its deliberately unterminated quote makes `color` swallow the rest
  of the line, and `Builder::style` counted *any* `color`/`sfcolor`/`font` as a
  rich trigger, even a value the renderer would drop. The menu therefore needed
  the rich renderer while the page's own snapshot (built from an earlier model)
  disagreed.
- Fix: the rich condition now counts only values that would actually be
  applied: `theme_value` must accept the colour, `css_font_family` the font.
  A malformed parameter is a diagnostic and nothing else.
- Regression: `tests/menu.rs::a_junk_style_value_does_not_choose_the_rich_renderer`.
- Status: fixed.

### The demo's `Edit` row and the Variables submenu's editor

- Symptom: `variables.1m.sh` carried an `Edit` row that did nothing (it ran
  `true`), and the app's own `Variables` submenu opened `<plugin>.vars.json` in
  a text editor instead of the window that validates it.
- Fix: the demo row is gone; `Edit variables…` creates the file if needed and
  opens the configuration window on that plugin's `Variables` tab, through the
  same deep link the diagnostics row uses.
- Status: fixed.

### The guide promised live updates from native menus, and the stream demo had nothing to watch

- Symptom: `overview` and `cron` only changed while open in the rich renderer;
  `stream.1m.sh` showed one frame no matter what, and there was no way to send
  it a line; its source looked like one line full of `\n`.
- Mechanism: macOS and Windows cannot rewrite an open native menu, so a native
  menu is a snapshot of the moment it opened. The stream demo emitted both
  frames at once (so it sat on the last one) and had no `stdin=` row; its script
  was a single `printf`, so the source genuinely holds `\n` escapes.
- Fix: the guide says which renderer follows a live plugin and that a native
  menu is a snapshot; the stream demo spaces its frames four seconds apart, has
  a `stdin=send` row, and is written as readable shell with no escapes in its
  text. The guide explains that a row's `stdin=` value *is* the line (there is
  no terminal to type into) and that the Source tab shows the file verbatim.
- Status: fixed.

### A reused menu kept the backdrop picture from when it was created

- Symptom: in `screenshot` mode the desktop picture behind a menu was the one
  taken on its first open; a moved window never appeared.
- Mechanism: the picture was painted by a document-start script, and a menu that
  was reused for a later open never ran it again — the window was created once.
- Fix: the paint script is idempotent (`window.trayscripterPaint()`), and every
  presentation of a `screenshot` menu takes a fresh grab and repaints through
  it. The menu process asks the tray per open already.
- Verification: the script is re-evaluated on each `present`; engine probes of
  the page still show the picture painting on load.
- Status: fixed.

### A Linux panel drew the tray symbol smaller than its neighbours

- Symptom: on Linux the gear icon was visibly smaller than the other apps' tray
  icons, and `tray_scale` changed nothing about it.
- Mechanism: the canvas is the menu-bar's 22px box with the symbol drawn at
  15px inside it, and a StatusNotifier host fits the *published bitmap* into its
  own slot — so the transparent margin was scaled with the glyph, and
  `tray_scale` only moved the resolution (the host still fits it), which the
  settings page already said.
- Fix: an icon-only line is trimmed to its ink (plus a hairline margin) before
  it is published, so the glyph fills the slot like its neighbours; a line with
  a title keeps the canvas, whose height fixes the text size. `README.md` and
  `ARCHITECTURE.md` now state the slot behaviour of `tray_scale`, and the
  guide's checkpoint reads the settings help instead of promising a size change.
- Verification: `a_symbol_only_icon_is_published_trimmed` (the published height
  is smaller than the canvas) and `trimming_leaves_the_ink_and_its_margin`.
- Status: fixed.

### macOS notifications carried Script Editor's identity and no link

- Symptom: on macOS a `notify` showed up with Script Editor's icon, only in the
  Notification Center rather than as a banner, and clicking it asked which
  program to open it with.
- Mechanism: the notification was posted by `osascript`'s `display notification`,
  so macOS attributed it to the script host (Script Editor): its icon, its alert
  style, and clicking it activated that host. A script host's notification also
  cannot carry a click action, so `href` was dropped.
- Fix: `src/notify_macos.m` posts through `UNUserNotificationCenter` *in this
  process* (compiled into the binary by `build.rs`), so the notification carries
  Trayscripter's bundle icon and follows its own alert style, and the delegate
  opens the `href` when it is clicked. The delegate is installed at startup
  (`notify::prepare`), because a click response only reaches a delegate that was
  in place before the notification was posted. Outside an app bundle (`cargo
  run` in a terminal) there is no identity to post from, so the `osascript` route
  remains as the fallback and says so in the log.
- Verification: the notification code type-checks (`rustc` over the module with
  the platform gate lifted); the Objective-C half is compiled and first run on
  macOS, which is where the bundle exists.
- Status: fixed and confirmed on macOS — the notification carries the app's own
  identity. Its delivery style (banner or Notification Center only) is a
  separate entry.

### macOS refused the app's own notification: `UNErrorDomain Code=1`

- Symptom: `trayscripter: cannot show a notification: Error Domain=UNErrorDomain
  Code=1` and the tray log's "the notification center refused it".
- Mechanism: two things, both about identity. (1) The post ran before the
  permission prompt had been answered — `requestAuthorization` is asynchronous,
  and a post that arrives first is refused as unauthorised. (2) The Nix bundle
  carries no code signature, and the notification center ties the permission to
  the app's signing identity; an unsigned copy is not allowed at all.
- Third mechanism, from the field: a bundle executed straight from its
  `Contents/MacOS` directory (or from a read-only Nix store path) was never
  registered with LaunchServices, so the permission request went unanswered —
  no prompt and no entry under System Settings → Notifications at all. The
  helper now registers the bundle with `lsregister -f` before asking, and the
  post distinguishes "the system said no" (System Settings) from "the system
  never answered" (registration), so the log names the right remedy.
- Fix: `trayscripter_notify` now waits (up to 10 s) for the authorization answer
  and logs whether it was allowed; the post returns a distinct code when the
  system does not allow the app, which the tray reports with the System Settings
  path and then falls back to the script host so a notification still appears.
  `scripts/bundle-macos.sh` ad-hoc signs the bundle (`codesign --force --sign -`,
  no certificate needed), and the flake signs again in `postFixup`, after Nix's
  fixup has rewritten the binary.
- Fourth mechanism, from the field: the packaged bundle was **unsigned**.
  `UNUserNotificationCenter` refuses an unsigned app with `UNErrorDomain Code=1`
  and leaves the status `notDetermined`, so no prompt is ever shown (the same
  error other Nix-packaged apps hit: wezterm#6731 names "the application must be
  code-signed for UNUserNotificationCenter to work"). The earlier signing step
  ran `codesign` through `command -v`, and a Nix build's PATH does not carry
  `/usr/bin`, so it silently did nothing. Signing now calls `/usr/bin/codesign`
  absolutely in both `bundle-macos.sh` and the flake's `postFixup`, and a failed
  signature fails the build instead of shipping an app whose notifications can
  never work.
- Note: `open -a` takes an application *name*, so `open -a
  result/Applications/Trayscripter.app` fails with "Unable to find application
  named …"; the path form is `open result/Applications/Trayscripter.app`.
- Verification: the Rust half type-checks; the Objective-C half is first compiled and run on the Mac.
- Status: fixed and confirmed on macOS — the app's own notification is posted.

### macOS delivered the notification to the Notification Center only

- Symptom: the notification appears with the app's own identity, and only as a
  Notification Center entry — no banner over other apps.
- Measured state, from the field: `notification status 2, alert style 1,
  notification center 2` — authorized, **Banners**, center enabled. The style is
  what it must be, so the setting is not the cause.
- Mechanism: macOS attributes a notification to the posting app's bundle and
  asks one question at delivery: is that bundle the frontmost application? If
  yes, the foreground path silences the banner and consults
  `willPresentNotification` (this app answers Banner|List|Sound, 26); if no, the
  background path shows the banner. The style read above is a person's setting,
  and no API changes it. A machine-wide macOS regression suppresses banners at
  that presentation layer even with everything the API requires satisfied —
  documented with the same evidence in a sibling project's runbook (authorized,
  style Banner, alerts enabled, no Focus assertion, `willPresent` firing and
  returning the correct value, and no banner rendered).
- What this app does now: logs the resolved style numbers at startup and per
  post, logs `notification while frontmost; presenting a banner` when the
  foreground path is taken, and returns the exact presentation options
  (`UNNotificationPresentationOptionBanner` is `1 << 4`). Those three together
  tell the two cases apart: the line present means the foreground path was
  taken; absent means the background path was, and the OS dropped the banner.
- Control test, run in the field: `osascript -e 'display notification "hello"
  with title "Other app"'` — a notification from Script Editor, an ordinary
  signed GUI app, on the reporter's macOS 27.2.1 "Golden Gate" (build 26B131) —
  also produced no banner and landed only in the Notification Center. The suppression is therefore
  machine-wide, not this app's: nothing in the tray's path is left unsatisfied.
- Remedy, outside the app, in this order: turn off Focus; System Settings →
  Notifications → bottom → enable "Allow notifications when mirroring or sharing
  the display" (recent releases block banners while mirroring or sharing by
  default);
  reboot, which clears a corrupted notification service (`killall
  ControlCenter` alone was reported not to help); then, with Full Disk Access,
  `rm -rf ~/Library/Group\ Containers/group.com.apple.UserNotifications/Library/UserNotifications/Remote/default/*`
  followed by a reboot; a Safe Mode boot rebuilds the caches if none of that
  helps. A nested helper app that is never frontmost (own bundle id, so its
  notifications always take the background path) is the documented escape hatch
  if the suppression ever proves durable; it is not built, and it would not help
  a machine-wide presentation fault like this one.
- Status: closed as not this app's defect — machine-wide banner suppression on
  the reporter's macOS 27.2.1, proven by the control test; the runbook above is
  the remedy. A scheduled "Notification Summary" or "Reduce interruptions" does
  the same thing on current releases and is worth ruling out first; an early
  release of a new major version is also a place where banner presentation
  breaks temporarily.

### `sfconfig`'s `scale` did not look like a size change

- Symptom: the demo's "Gradient and large" row was reported as not visibly
  larger than the other icons.
- Mechanism: `scale` multiplied the 1.23em icon box by 1.25, so a 13px menu drew
  a 20px box where the plain rows drew 16px — measured 20 vs 16 CSS pixels in
  the engine, four pixels of difference that read as "the same size".
- Fix: `large` is 1.5 (1.845em, 24px against the 16px default) and `small` is
  0.75; `medium` stays the row's text size. Measured after the change: 24 vs 16.
- Verification: `tests/menu.rs` pins `symbol_scale == Some(1.5)` and
  `width:1.845em`; the rendered document measured in the engine.
- Status: fixed.

### Windows could not run a single plugin: no shell

- Symptom: on Windows every plugin fails with `plugin has no runnable
  interpreter: set windows_bash`, even with MSYS2 installed — its `bash.exe`
  lives in `C:\msys64\usr\bin` and is not on `PATH`.
- Mechanism: plugins are `#!/bin/sh` scripts. The runner resolves the shebang's
  interpreter through `PATH` and otherwise starts the configured
  `windows_bash`; neither MSYS2 nor Git for Windows adds its `usr\bin`
  implicitly, and adding it globally shadows Windows' `find.exe`/`sort.exe`.
- Fix: `windows_script_path` lists the directories (the `usr\bin` of MSYS2 or
  Git for Windows) that are prepended to a plugin process's `PATH`, so the
  scripts' `grep`/`sed`/`printf` resolve while those directories stay out of the
  tray's own environment; `windows_bash` defaults to `bash` and is looked up in
  those directories before `PATH`. A shebang naming `sh`, `bash` or `python3` is
  resolved through the same list, so most plugins need no shell setting at all.
  The script path is passed with forward slashes (a quoted backslash stays
  literal to the shell), `.gitattributes` pins `*.sh` to LF so a CRLF checkout
  cannot break the shebang line, and the Windows-only code is now lint-clean
  under `cargo clippy --target aarch64-pc-windows-msvc --all-targets`.
- Verification: `cargo check --target aarch64-pc-windows-msvc` covers the
  runner change; the Windows manual run is the acceptance.
- Status: fixed pending the Windows manual pass.

### The URL guide stopped the tray and never started it again

- Symptom: the "no running instance" checkpoint said to stop the tray, and every
  later step in the section needs the tray running — followed strictly, those
  steps fail.
- Fix: the step names `Restart` → `Quit`, checks that the URL exits 1, then
  starts the tray again and checks the plugins are back, and says every later
  step needs it running.
- Status: fixed.

### Guide frictions from the macOS run

- Symptom: the scheduling checkpoints had become reactive prose; the add-plugin
  step named no file to pick; `tray_scale` showed no visible change on macOS.
- Mechanism: a native menu is a snapshot, so the checkpoints had grown
  per-renderer parentheticals; the guide assumed the tester would find a plugin
  to add; and AppKit sizes a status item's image itself, so `tray_scale` has no
  visible effect there.
- Fix: the scheduling section is four crisp checkpoints after one sentence about
  the snapshot; `testdata/manual/tools/add-me.1m.sh` is the file the add-plugin
  step names; the `tray_scale` step is gated to Linux/Windows and points at
  `menu_scale` on macOS, and `README.md` says the same.
- Status: fixed.

### The macOS app bundle had no icon, so its notifications had none

- Symptom: a notification from the tray had no icon of its own (the generic app
  icon), and the app itself showed none in Finder.
- Mechanism: `scripts/bundle-macos.sh` wrote an `Info.plist` with no
  `CFBundleIconFile`, and the bundle carried no icon resource.
- Fix: `assets/Trayscripter.icns` (the tray's gear in white on a blue rounded
  tile, 16 through 1024 px) is copied into the bundle's `Resources` and named by
  `CFBundleIconFile`; macOS draws it in Finder and on the app's notifications.
- Verification: the `.icns` parses as a container of seven PNG entries at the
  documented sizes; the bundle script, run over a built binary, writes the icon
  and the key.
- Status: fixed and confirmed on macOS — the app's notifications carry it.

### `--no-default-features` does not build

- Symptom: `cargo check --no-default-features` failed with `no field backdrop on
  MenuPopup` and `no method load on SettingsWindow`.
- Mechanism: `app.rs` uses both on the no-`webview` stubs, which carried only
  the members the tray called before the backdrop refresh and the settings
  navigation were added.
- Fix: the stub `MenuPopup` carries `backdrop`, and the stub `SettingsWindow`
  has `load` returning the not-compiled error, exactly as its other methods do.
- Verification: `cargo check --no-default-features --all-targets`.
- Status: fixed.

### The macOS build could not find `src/notify_macos.m`

- Symptom: `nix build .#default` on macOS failed in the build script with
  `clang: error: no such file or directory: 'src/notify_macos.m'`.
- Mechanism: a flake's source is the git tree. The file was new and untracked,
  so `lib.cleanSourceWith` never saw it although it passes every path it is
  given; Nix even said the tree was dirty while building from a copy that did
  not contain the file.
- Fix: the file is tracked (along with `assets/Trayscripter.icns` and
  `testdata/manual/tools/add-me.1m.sh`), and `build.rs` names the source by its
  absolute `CARGO_MANIFEST_DIR` path so no working directory can change what it
  compiles.
- Verification: `git ls-files` lists the three files; the absolute path is what
  `cc` receives.
- Status: fixed.

## P3

### `--register-scheme` silently dropped `--url`/`--trigger`/`--open-settings`

- Fix: the combination is rejected with exit 2.
- Regression: `tests/cli.rs::register_scheme_cannot_be_mixed_with_a_tray_command`.
- Status: fixed.

### Leading-dot names were accepted but never discovered

- Symptom: `setephemeralplugin?name=.hidden` reported success; the plugin never
  appeared and `refreshplugin` said `unknown plugin`.
- Mechanism: the name rule allowed a leading dot, and discovery skips dot names.
- Fix: one shared predicate (`url::valid_name`) rejects it for both the store
  and `addplugin`, and `name_from_url` does the same for a derived name.
- Regression: `tests/url.rs::a_plugin_name_cannot_start_with_a_dot`.
- Status: fixed.

### An undeclared oversized download reported the wrong error

- Symptom: `cannot read …: the response body is larger than request limit`
  instead of `plugin is larger than 1048576 bytes`.
- Mechanism: the limit reader returns `ureq::Error::BodyExceedsLimit`, which the
  `cannot read` mapping swallowed.
- Fix: that error maps to the size message; the length check stays for a body
  that reads to exactly one byte past the limit.
- Regression: `tests/url.rs::download_refuses_an_undeclared_oversized_body`.
- Status: fixed.

### The acceptance guide expected a log line that nothing writes

- Fix: the two shell checkpoints now name an observable effect (`Last updated`
  moves for all plugins, then for one).
- Status: fixed.

### README described `?index=` as one-based

- Fix: the README says the index is zero-based, so `?index=2` is the third
  enabled plugin, and the sentence is closed.
- Status: fixed.

## P4

### A runner test raced its own fixture

- Symptom: `tests/runner.rs::a_descendant_that_keeps_writing_does_not_hold_the_run`
  failed on the runner with a leading `.` in the output, and passed locally.
- Mechanism: the fixture started a descendant that writes a dot every 100 ms
  *before* printing the plugin's own line, and both share one pipe, so the order
  was never guaranteed; a loaded machine let the descendant win.
- Fix: the plugin prints its line first and then starts the descendant; the
  ordering is then the shell's, not the scheduler's. Five consecutive local runs
  pass.
- Status: fixed.


### Plugins could only ever run on this machine

- Symptom: a user asking for WSL2 (and, next, Docker or a remote host) could not
  express it. The runner chose the interpreter in Rust — shebang plus `shell` /
  `windows_bash` / `windows_script_path` — and there was no setting whose text
  could name `wsl.exe`, `docker` or `ssh`.
- Mechanism: one concept was split across five settings, and the only two knobs
  that mattered (`shell`, `windows_bash`) named a shell, not a place. The
  Terminal.app workaround had the mirror-image problem: it lived in a Rust
  branch selected by `terminal_mode`, so the person living with the quirk could
  not see or change it, and `terminal_mode` had no meaning for a template that
  was not `open -a Terminal`.
- Fix: two composed template pairs. The environment pair
  (`environment_command`, `environment_script`, `environment_path`) decides where
  a script runs; the presentation pair (`presentation_command`,
  `presentation_script`) decides which window shows it, with `{run}` carrying the
  environment line. `bash=` actions may override the environment pair. The
  Terminal.app wait is now the macOS presentation body's own text, and no launch
  policy, including that one, remains in Rust. Presets are the settings page's
  data, named by what they do, not a mode the program reads.
- Regression: `tests/exec.rs` (placeholders, quoting, launcher writing),
  `tests/runner.rs::the_environment_body_wraps_the_plugin` and
  `::the_body_reaches_a_runner_that_asks_for_it_on_stdin`,
  `tests/terminal.rs::a_window_runs_the_environment_which_runs_the_script`.
- Status: fixed pending the Windows, macOS and SSH manual passes.

### Quoting one value for four readers

- Symptom: the first draft quoted every substituted value for a POSIX shell. On
  Windows that produced `wt -d 'C:\a b' cmd /c 'C:\…'` (single quotes are
  literals to `cmd`), and a headless launch got `'/mnt/c/x.sh'` as an argv entry,
  quotes included — so the WSL2 and Docker presets could not have worked, and
  neither could the Windows presentation command for a path with a space.
- Mechanism: a launched value is read by whoever consumes the text, and that is
  not always a shell: a body is POSIX shell text, a Windows command line is
  `cmd.exe` text, an `osascript` body is AppleScript, and a headless launch takes
  an argv entry, which wants no quoting at all. One quoting for all four cannot
  be right for any two of them.
- Fix: `Quoting` is a parameter — `Shell` (POSIX), `Cmd` (`cmd.exe`, double
  quotes), `AppleScript` (a string literal) and `Argv` (verbatim). The layer
  picks it: bodies are `Shell`, a Windows line and a batch body are `Cmd`, an
  `osascript` body is `AppleScript` (so the default `presentation_script` gets
  `{run}` as one literal), and `{stdin}`/argv building uses `Argv`. A body that
  wants to *run* the environment line rather than pass it as one word uses
  `{run:raw}`; the default bodies do.
- Regression: `tests/exec.rs::the_environment_line_tries_its_candidates_with_the_window_shell`,
  `::raw_inserts_the_value_without_a_quoting_layer`,
  `::a_presentation_body_gets_the_environment_line_as_one_literal`.
- Status: fixed.

### A body named a path the target could not read

- Symptom: the first preset set only the environment command, keeping the
  default body. The WSL2 preset then ran `exec bash -l 'C:\…\a.sh'` inside a
  distro, and the Docker preset asked a container for a host path; the SSH
  preset sent a wrapper that named a file the remote host has never seen. Every
  one of them failed inside the target with "no such file", which reads like a
  broken preset rather than a wrong assumption.
- Mechanism: the environment body is what actually runs *there*, so it must name
  the script in that place's own terms — a mount, a `/mnt` path, or the script's
  text. One default body cannot be right for every place a script can run, and
  the remote case is stronger still: a host that cannot read this disk can only
  receive the script's bytes.
- Fix: a preset fills the body as well as the command — WSL2 names
  `{script_posix}`, Docker runs `./{script_name}` in the mounted plugin
  directory, and SSH/PuTTY use `{script_body}`, a new environment placeholder
  that is the script's own text (read only for a body that asks for it, capped
  at 1 MiB). A remote environment therefore does not receive item arguments; one
  that needs them mounts the plugin directory instead.
- Regression: `tests/runner.rs::the_script_itself_can_be_the_stdin_body`,
  `tests/exec.rs::the_script_body_is_inserted_as_written`.
- Status: fixed.

### Presentation had to sit outside the environment

- Symptom: with the environment layer in place, a `terminal=true` action under
  WSL2 or Docker would have had no window at all if the window were a property of
  the environment: the container or the distro cannot open a window on this
  desktop.
- Mechanism: the two layers answer different questions — *where* the script runs
  and *which window shows it* — and the window always belongs to the host, while
  the script may not. Nesting them the other way round works only for
  environments that can reach the desktop.
- Fix: the order is fixed at presentation → environment → script. The
  presentation body receives the rendered environment line as `{run}`, so a
  WSL2, Docker or SSH action still opens a window here and the window runs the
  remote command. `Config::environment()` is the single place the environment
  pair is read, which is where a named environment for a single plugin will
  slot in.
- Regression: `tests/terminal.rs::a_window_runs_the_environment_which_runs_the_script`
  and `::the_presentation_body_receives_the_environment_line`.
- Status: fixed.
