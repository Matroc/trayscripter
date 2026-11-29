# Manual acceptance guide

This guide checks every feature of every milestone by hand: what the automated
suite cannot see — the real tray, the real host menu, the real compositor, the
real notifier. Each checkpoint is `Do:` (what to do) and `Expect:` (what must
happen). Anything else is a defect; note the checkpoint number with it.

## Prerequisites

1. Build the binary you will test.
   - Linux / Windows: `cargo +1.99.1 build --release` produces
     `target/release/trayscripter` (`trayscripter.exe` on Windows); a debug
     build works the same.
   - macOS: a plain `cargo build` produces a binary macOS will not route a
     `trayscripter://` URL to, so the test target is an app bundle. Pick one:
     - Nix: `nix build .#default` → `result/Applications/Trayscripter.app`
     - no Nix: `cargo +1.99.1 build --release`, then
       `scripts/bundle-macos.sh target/release/trayscripter dist`
       → `dist/Trayscripter.app`
     - a release archive already contains `Trayscripter.app`
2. Put the executable on `PATH`. Every `trayscripter …` command below — the
   tray and the CLI alike — uses this one.
   - Linux / Windows: `export PATH="$PWD/target/release:$PATH"`
   - macOS: `export PATH="$PWD/dist/Trayscripter.app/Contents/MacOS:$PATH"`
     (adjust the path if the bundle came from Nix or from a release archive)
3. The URL handler registers itself: a start with `url_access = "all"` (the
   default) registers it and every other level unregisters it, so there is
   normally nothing to run. `trayscripter --register-scheme` forces it on,
   whatever the level.
   - Linux: the entry is `$XDG_DATA_HOME/applications/trayscripter-url.desktop`,
     the scheme is associated with it in `$XDG_CONFIG_HOME/mimeapps.list` and
     `$XDG_DATA_HOME/applications/mimeapps.list`, and the entry is indexed in
     `$XDG_DATA_HOME/applications/mimeinfo.cache`. `xdg-mime query default
     x-scheme-handler/trayscripter` must name the entry, which it does even
     without `desktop-file-utils` installed; `xdg-open
     'trayscripter://refreshallplugins/'` then runs the handler. A file a
     package manager owns — a store symlink from the home-manager module — is
     left alone, and the log names the association line to add. A new session
     picks the entry up; the browser caches its own handlers, so restart it after
     a change of level.
     A `trayscripter://` URL must be **clicked as a link**:
     `testdata/manual/url-links.html` carries one per verb. A typed URL is not a
     protocol invocation in every Chromium build — Windows asks and launches it,
     Linux searches for the text and sends nothing — while a click raises the
     "open with xdg-open?" question on both. Chromium hands that click to
     `xdg-open`, which needs a display variable and either `gio`/`kde-open` or
     `xdg-utils` 1.2 or newer.
   - Windows: the keys are under `HKCU\Software\Classes\trayscripter`, and the
     command names the executable by its plain path (`reg query
     "HKCU\Software\Classes\trayscripter\shell\open\command"`). The shell hands
     the handler `trayscripter://verb/` — the trailing slash is accepted.
   - macOS: the bundle is registered with LaunchServices; `all` and any other
     level are only as good as the bundle's `Info.plist`, which keeps declaring
     the URL type, so the level is what refuses a link there. Registration
     fails if the bundle does not declare the URL type, which means the `PATH`
     entry is not the bundle's executable from step 1. The home-manager module
     does this for you when it manages the package.
   The demos are shell scripts: they need a Unix host, so their actions call
   `true` and `echo` by name and let `PATH` find them (macOS has no
   `/bin/true`). On Windows, apply the `MSYS2` (or `Git for Windows`)
   environment preset on `Environments` to the default entry: it names that
   install's `bash` and its `usr/bin`, so their `grep`/`sed`/`printf` resolve.
   Those directories must stay off the tray's own `PATH` — they shadow
   `find.exe` and `sort.exe`.
4. Copy the whole demo tree into your plugin directory
   (`$XDG_DATA_HOME/trayscripter/Plugins` on Linux,
   `~/Library/Application Support/trayscripter/Plugins` on macOS,
   `%LOCALAPPDATA%\trayscripter\Plugins` on Windows):
   `cp -r testdata/manual/* <plugin dir>/`. The copy is deliberate: `images.1m.sh`
   reads `assets/line-chart.svg` and `assets/dot.png` from beside itself. Only
   the eleven `*.sh` files at the top become tray items — `assets/`, `tools/` and
   `url-links.html` are assets and are not read by discovery
   ([the plugin reference](plugin-reference.md#where-a-plugin-lives));
   `tools/ephemeral-life.sh` is a helper to run by hand, and
   `tools/add-me.1m.sh` is the file the window's `Add plugin…` checkpoint picks.
5. Start the tray and leave it running: `trayscripter`. On macOS this must be
   the copy inside the bundle — macOS delivers a scheme URL to the running
   *app*, and a tray started from `target/release/trayscripter` is a different
   process, so the browser checkpoints would open a second instance instead.

| Demo plugin | What it exercises |
|---|---|
| `overview.1m.sh` | tray icon line, cycling header states, checked/disabled rows, two-level submenu (plain, so `auto` draws it natively) |
| `styled.5s.sh` | ANSI (on a row), `color`, `sfcolor` on an inline symbol, `font`, `size`, `badge`, `md`, `tooltip`, `key`, `length`, `alternate`, `alwaysVisible` |
| `params.1m.sh` | `fold`, `sfconfig`, `sfvalue`, `alwaysVisible`, `dropTypes` metadata |
| `actions.1m.sh` | `href`, `bash`+`paramN`, `terminal=true`, `webview=true`, `refresh=true` |
| `variables.1m.sh` | the four variable kinds and their values |
| `cron.2m.sh` | `<swiftbar.schedule>` |
| `stream.1m.sh` | streamable frames |
| `error.1m.sh` | parser diagnostics, invalid `sfconfig`, the `N problems` row |
| `failing.1m.sh` | a run failure: exit status 3, the tray's error state |
| `scheme.1m.sh` | rows that carry `trayscripter://` in `href` |
| `testdata/plugins/vars.1h.sh` | `<xbar.var>` declarations and their values (`--plugin-dir testdata/plugins`) |
| `testdata/plugins/webview.5m.sh` | a `webview=true` row that opens a document window (`--plugin-dir testdata/plugins`) |
| `testdata/macos/smoke.10s.sh` | macOS: tray title, a symbol, an action and a submenu, on the platform whose menu is a real `NSMenu` |
| `testdata/macos/refresh-on-open.1m.sh` | macOS: a `refreshOnOpen` run replaces the menu the click opened |

`testdata/manual/tools/ephemeral-life.sh` is not a plugin: it asks the running
tray for an ephemeral plugin that expires after 15 s, so the guide can watch one
appear and vanish.

## M1 — tray and icons

The first line of a plugin is its menu-bar/tray item. Its symbol and its text
are both drawn, so a demo header is a symbol alone or one short word: eleven
items with text overflow a Mac's status bar. `length=` cuts a title and keeps
the full text as a tooltip (`styled.5m.sh` shows it on one row); `overview` is
deliberately plain, so `auto` draws it natively.

1. `Do:` look at the tray, and at `overview` for half a minute.
   `Expect:` one icon per plugin, each with the symbol its header line names:
   `gear` (`overview`), `sparkle` (`styled`), `list` (`params`), `play.circle`
   (`actions`), `user.circle` (`variables`), `clock` (`cron`), `waveform`
   (`stream`), `exclamationmark.triangle` (`error`) and
   `arrow.triangle.2.circlepath` (`scheme`); plus an app-level icon when no
   plugin icon is visible. Every five seconds `overview` alternates between the
   outline and the filled gear — its two header states — without changing
   width; a second state is how a plugin animates its item.
2. `Do:` hover `styled`'s icon (Linux and Windows only).
   `Expect:` the tooltip is "The styled demo plugin", from `tooltip=` on its
   header line; the other demos fall back to their name. On macOS a status item
   has no tooltip — not for these icons and not for any other application's —
   so this checkpoint does not apply there; a `tooltip=` on a menu *row* is
   still shown, by the rich menu, on every platform.
3. `Do:` open `overview.1m.sh`'s menu with `menu_renderer = "auto"`.
   `Expect:` a native menu: the plugin carries no styling, so the rich renderer
   is not used.
4. `Do:` open `error.1m.sh`'s menu, then `trayscripter` → `Plugins`.
   `Expect:` the menu starts with `3 problems with this plugin`; clicking that
   row opens the configuration window on that plugin's `Output & logs`, where
   the diagnostics are listed under the shaded output lines (`error.1m.sh`
   exits 0; its three problems are the parse and render-hint warnings). The
   plugin's own submenu row under `Plugins` carries an amber warning icon and
   the configuration window's plugin list marks the same plugin with `⚠`. The
   tray item itself carries the plugin's symbol, not a warning glyph. With the
   window already open the row takes it to that view (on Linux the window is
   only raised).
5. `Do:` look at the tray while `failing.1m.sh` fails.
   `Expect:` there is no item for it at all — a failed plugin is hidden, not
   drawn as an error glyph — and the app tray is present whenever it was the
   last plugin still showing. `trayscripter` → `Plugins` → `failing` carries a
   red error icon and its menu names the failure (`Plugin exited with status 3`)
   instead of rows, because a failed run has no output. `Settings…` in that
   submenu opens the configuration window on `failing`'s page.
6. `Do:` disable every plugin (tray menu → `Plugins` → the plugin → `Disable`).
   `Expect:` the app-level tray remains, so `Settings` and `Quit` stay
   reachable; re-enable from the same place. Its `Settings` entry opens the
   configuration window on the `Settings` tab, not on the plugin list.

## M1/M4 — native and rich renderers

`menu_renderer` is saved in the configuration, so it outlives a test run: this
section starts from the default and ends by restoring it. Every checkpoint says
which setting it needs. If a menu is richer than you expect, the plugin's `Logs`
tab has one line per change naming the deciding input — `menu renderer: rich
(the Menu renderer is set to rich)` means the setting did it, not the menu.

1. `Do:` with `menu_renderer = "auto"` (the default), open `overview.1m.sh`,
   then `styled.5s.sh`.
   `Expect:` the plain menu stays native; the styled one opens rich. The
   `Info` tab of each plugin states the renderer and why, and the plugin's
   `Logs` tab has the same sentence as one line per change
   (`menu renderer: native (…)`), which is the one to copy.
2. `Do:` set `menu_renderer = "native"` in `Settings`, save, and open
   `styled.5s.sh`.
   `Expect:` a plain host menu with the same rows and actions, no colours, no
   badge, no tooltip; the log says `the Menu renderer is set to native`.
3. `Do:` set `menu_renderer = "rich"` and open `overview.1m.sh`.
   `Expect:` even the plain menu is now rich, with the log reason naming the
   setting.
4. `Do:` on a session where the rich renderer cannot run (no WebKit), open a
   styled plugin.
   `Expect:` a warning in the log naming the reason, and the native menu.
5. `Do:` set `menu_renderer` back to `auto`, save, and open `overview.1m.sh`.
   `Expect:` native again. **Leave it on `auto`**: the rest of this guide
   assumes it.

## M1/M4 — menus

1. `Do:` open `overview.1m.sh` and click the checked row, then the disabled row.
   `Expect:` the checked row shows a checkmark and runs; the disabled row is
   greyed out and does nothing.
2. `Do:` hover the `Submenu` row and then its `Child`.
   `Expect:` the submenu opens beside the menu, the second level beside the
   first, and the rows are reachable without clicking.
3. `Do:` open `styled.5s.sh` with `menu_renderer = "rich"`.
   `Expect:` `ctrl+k` appears as text at the right of the row; the host's
   navigation keys are not captured (known difference, `ARCHITECTURE.md` §12).
4. `Do:` press Escape, then click outside the menu, then click a row.
   `Expect:` each of the three closes it, on every surface.

## M1/M2 — actions

1. `Do:` `actions.1m.sh` → `Open the browser`.
   `Expect:` the default browser opens `https://example.com`.
2. `Do:` `Run a command`.
   `Expect:` the log shows the action's stdout (`hello world`, since `param1`
   and `param2` are passed as arguments).
3. `Do:` `In a terminal`.
   `Expect:` a terminal opens in the plugin's working directory running the
   echo, and exits. Without a presentation command the log says so and the
   command still runs headless. The other rows carry `terminal=false` on
   purpose: `terminal` defaults to `true`, so a row that should only run and log
   must opt out. On macOS the default presentation body waits for Terminal.app's
   shell (`busy of tab`, 15 s at most) before sending the command; the `kitty`
   preset opens a tab in a running kitty and a window when none runs, the
   `Ghostty` preset opens a window, and a terminal that execs the launcher needs
   no wait at all.
4. `Do:` `Embedded page`.
   `Expect:` a 420×260 window opens with the page and behaves like any document
   window: it closes with its own close button, not with Escape or a click
   beside it (those dismiss *menus*), and `zoom`/`webvieww`/`webviewh` take
   effect on the next open.
5. `Do:` `Refresh this plugin`.
   `Expect:` the menu closes, as every row click does, and the plugin runs
   again (its `Last updated` stamp moves on).
6. `Do:` click the `Header row` row of `overview.1m.sh`.
   `Expect:` the log gains `action echo stdout: header` — the row's `param1`
   reached the command.
7. `Do:` with `styled.5s.sh` open, press `ctrl+k`, the chord on its `Shortcut`
   row.
   `Expect:` the row runs and the log gains `action echo stdout: shortcut`, in
   the native menu (the toolkit's accelerator) and in the rich one (the page
   matches the chord itself). On Wayland the global `shortcut=` binding is a
   different mechanism: the desktop's portal asks once, a compositor without it
   logs the reason, and `trayscripter --trigger 'styled:Shortcut'` runs the same
   action from outside.

## M1/M3 — variables

1. `Do:` open `variables.1m.sh` → `Variables` and click `Edit variables…`.
   `Expect:` the configuration window opens on that plugin's `Variables` tab
   (the file itself is created first if it does not exist); the submenu also
   lists each variable's effective value.
2. `Do:` in `Settings` → `Variables`, set the string to `Bye`, the number to
   `3`, the boolean on and the select to `upper`, then `Save variables`.
   `Expect:` the plugin reruns and shows `BYE (0)`, `BYE (1)`, `BYE (2)`, each
   with the trailing `!`; an invalid number is refused with a message instead
   of written.

## M1/M3 — scheduling

A native menu is a snapshot of the moment it opened; the rich renderer follows a
live plugin.

1. `Do:` keep `overview.1m.sh` open for a minute (rich), or reopen it after a
   minute (native).
   `Expect:` its `Last updated` row has moved on by one interval.
2. `Do:` do the same with `cron.2m.sh` for two minutes.
   `Expect:` its timestamp moves on the two-minute boundary, not on the filename
   interval.
3. `Do:` open `stream.1m.sh` and watch it for ten seconds.
   `Expect:` `First frame`, then `Second frame` after about four seconds — in
   place when the rich renderer draws it, on reopening when native does.
4. `Do:` click the `Second frame` row.
   `Expect:` the row's `stdin=send` writes `send` into the running script, which
   answers with an `Echo: send` frame. There is no terminal to type into: a
   row's `stdin=` value *is* the line.
5. `Do:` open `stream.1m.sh` → `Source`.
   `Expect:` the script verbatim, line by line as the file holds it.

## M2 — configuration window

1. `Do:` tray menu → `trayscripter` → `Settings`; then
   `trayscripter --open-settings` a second time.
   `Expect:` one window, raised rather than duplicated; the second command
   exits 0.
2. `Do:` visit every tab.
   `Expect:` `Plugins` lists every plugin with its state, `Settings` shows the
   whole configuration, `Logs` shows the central log with the viewport/scale
   report at its top (and no such line above the other tabs); the plugin detail
   has `Status`, `Output & logs`, `Source`, `Info` and — when declared —
   `Variables`.
3. `Do:` select `error.1m.sh` and open `Output & logs`.
   `Expect:` the stdout is numbered; lines 1, 3 and 4 are shaded red and listed
   under `Diagnostics` directly below, with no separate diagnostics tab.
4. `Do:` open `Source`.
   `Expect:` the plugin's script is shown, with its path above it.
5. `Do:` on `Status`, rename `error.1m.sh` to the name `renamed` and interval
   `5m`, clear `enabled`, and save.
   `Expect:` the file becomes `renamed.5m.sh.disabled`, the plugin moves to the
   `Disabled` group, and the detail pane clears; renaming it back (enable, name
   `error`, interval `1m`) restores it. An invalid interval is refused with a
   message and nothing is renamed.
6. `Do:` open `Settings` and read the `Scale` section, under `Tray icons` and
   `Rich menu`.
   `Expect:` it says the tray icons and the rich menu can be scaled, with
   sliders covering 0.25 to 4 and a field beside each that takes any number. On
   Linux the section adds that the tray host picks the size it draws, so `Tray
   icons` sets the resolution the icon is rendered at and sharpens it rather
   than enlarging it. A symbol-only line, which the panel draws as an icon,
   fills its slot the same as its neighbours; `Rich menu` is what changes a
   rich menu's size.
7. `Do:` look at the tray items of the demo plugins on Windows or Linux, then
   open one's dropdown.
   `Expect:` each item is a single glyph — the line's own symbol or image, or
   the first character of its text — large enough to read, and the text itself
   is the first row of the dropdown and the tooltip. A one-character line gets
   no dropdown row (the glyph already is the text). A plugin whose script sets
   `tooltip=` shows that text instead. On macOS the same items keep the text
   beside the icon until `Compact items to one icon` is enabled.
8. `Do:` on `Environments`, select the default entry and apply the `MSYS2`
   environment preset (Windows), then `Save and reload`.
   `Expect:` the two environment fields hold that install's `bash` and its
   `usr/bin`, the plugins render, and the preset row reads `MSYS2` until a
   field is edited, when it reads `Custom`. Applying `WSL2` instead renders the
   same plugins with output from the distro; with Docker Desktop running, the
   `Docker` preset renders a plugin and `docker ps` shows the container ran.
   Applying `SSH` (or `PuTTY` on Windows) against a reachable host renders a
   demo plugin — that preset sends the script's text on stdin, so item
   arguments are not passed — and a wrong host shows the plugin's error state
   with the connection message in the log. Emptying the environment's command
   with no POSIX shell installed shows the error state and `cannot start plugin`
   in the log.
9. `Do:` with the `WSL2` environment applied, click a `terminal=true` action.
   `Expect:` a Windows Terminal window opens on Windows, and its output comes
   from the distro: presentation wraps environment.
10. `Do:` add `testdata/manual/tools/add-me.1m.sh` through the window's
   `Add plugin…` dialog, disable it from its status page, then remove it.
   `Expect:` the new `add-me` icon appears, disable moves it to the `Disabled`
   group, remove deletes the file from the plugin directory.
11. `Do:` `Quit` from the tray.
   `Expect:` the configuration window closes with it.

## M4 — backdrops and surfaces

For each combination below, open a rich menu and look behind the panels.

1. `Do:` `menu_backdrop = "transparent"`.
   `Expect:` the desktop shows through between and beside the panels.
2. `Do:` `menu_backdrop = "screenshot"` on a Wayland session.
   `Expect:` the desktop's picture is painted (the portal asks once for
   permission), and the page still composites correctly. Move a window, close
   the menu, and open it again: the picture is taken again, so it shows the new
   position.
3. `Do:` `menu_backdrop = "screenshot"` on an X11 session.
   `Expect:` each open shows the screen as it is at that moment, from the tray's
   own grab.
4. `Do:` `menu_backdrop = "auto"`.
   `Expect:` transparency where the session composites, a picture where it does
   not, and the log names what was chosen.
5. `Do:` `menu_surface = "fullscreen"`, then `"x11"` where it is offered.
   `Expect:` the menu is drawn on that surface, or a warning names the fallback
   and the native menu still works.
6. `Do:` set `menu_shadow` to `on`, open a rich menu, then set it to `off` and
   reopen.
   `Expect:` `on` draws a shadow under the panel (and, on macOS, a hairline at
   its outer edge — the reason `auto` is `off` there); `off` leaves the theme
   border alone.

## M5 — URL scheme

### From the shell

1. `Do:` note the `Last updated` row inside `overview.1m.sh` and
   `styled.5s.sh`, then run
   `trayscripter --url 'trayscripter://refreshallplugins'; echo $?`.
   `Expect:` exit 0, and every plugin's `Last updated` row has moved on.
2. `Do:` note both `Last updated` rows again, then run
   `trayscripter --url 'trayscripter://refreshplugin?name=styled'; echo $?`.
   `Expect:` exit 0, the styled plugin's stamp moved on, and the overview's did
   not.
3. `Do:` `trayscripter --url 'trayscripter://toggleplugin?name=styled'`, twice.
   `Expect:` exit 0 each time; the first hides the styled icon and renames the
   file to `.disabled`, the second brings it back.
4. `Do:` `trayscripter --url 'trayscripter://bogus'; echo $?`
   `Expect:` exit 1 and `trayscripter: unknown url command: bogus`.
5. `Do:` stop the tray with `Restart` → `Quit` (rich) or the item's `Quit`,
   repeat step 1, then start `trayscripter` again and open a menu.
   `Expect:` the URL exits 1 with `trayscripter: no running instance: …`, and
   the restarted tray draws the same plugins. Every later step in this section
   needs the tray running.
6. `Do:` `trayscripter --url 'trayscripter://setephemeralplugin?name=inline&content=echo%20Hi&exitafter=30'`
   `Expect:` exit 0 at once; a new plugin appears in the tray within a second;
   `$XDG_DATA_HOME/trayscripter/ephemeral/inline.sh` exists with mode 700 and
   the shebang plus `echo Hi`; after 30 s the icon and the file are gone, and
   the log says `ephemeral plugin inline expired`.
7. `Do:` `trayscripter --url 'trayscripter://setephemeralplugin?name=inline'`
   `Expect:` exit 0 and the plugin disappears (an empty body removes it).
8. `Do:` serve a script over loopback and add it:
   `mkdir -p /tmp/serve && printf '#!/bin/sh\necho Hi\n---\necho Body\n' > /tmp/serve/hi.1m.sh`,
   `python3 -m http.server 8099 --bind 127.0.0.1 --directory /tmp/serve &`
   (any static file server will do; on a Mac without `python3`,
   `nix run nixpkgs#python3 -- -m http.server 8099 --bind 127.0.0.1 --directory /tmp/serve &`),
   then `trayscripter --url 'trayscripter://addplugin?src=http://127.0.0.1:8099/hi.1m.sh'`.
   `Expect:` exit 0 within a second (accepted, not completed); within two
   seconds `<plugin dir>/hi.1m.sh` exists, mode 700, and the log says
   `added plugin …`; the plugin appears and **survives a tray restart**.
9. `Do:` repeat step 8.
   `Expect:` exit 0, and the log reports `plugin already exists: …` — the
   second download changes nothing.
10. `Do:` `trayscripter --url 'trayscripter://addplugin?src=http://127.0.0.1:8099/missing.sh'`
    `Expect:` exit 0; the log gains a warning `cannot download …` and no file
    appears.
11. `Do:` `trayscripter --url 'trayscripter://addplugin?name=inline.5m.sh&content=%23!%2Fbin%2Fsh%0Aecho%20Inline'`
    `Expect:` the file exists **before** the command returns (the inline path
    is not deferred); a second identical call exits 1 with
    `plugin already exists: …`.
12. `Do:` `trayscripter --url 'trayscripter://addplugin?src=ftp://example.com/x.sh'`
    `Expect:` exit 1 with `addplugin needs ?src=http(s)://…`.
13. `Do:` `trayscripter --url 'trayscripter://notify?title=Title&subtitle=Sub&body=Body&href=https://example.com'`
    `Expect:` exit 0 and a notification; see §M5 notifications for the click.
14. `Do:` `trayscripter --url 'trayscripter://setephemeralplugin?name=down&src=http://127.0.0.1:8099/hi.1m.sh&exitafter=5'`
    `Expect:` exit 0; within two seconds the downloaded script's plugin is in
    the tray and the log says `ephemeral plugin down set`; after five seconds it
    is gone.

### From a browser

1. `Do:` paste `trayscripter://refreshallplugins` into the address bar.
   `Expect:` the browser offers to open "trayscripter URL handler"; accepting
   refreshes every plugin. If the browser refuses the scheme, the desktop entry
   is not registered — redo prerequisite 2 and start a new session.
2. `Do:` paste the notify URL from step 13.
   `Expect:` the notification appears without the tray taking focus.

### From a menu row

1. `Do:` open `scheme.1m.sh` and click `Ephemeral item`.
   `Expect:` a new tray item appears within two seconds **without
   `--register-scheme`** (its icon line is `Made by a row`, its menu carries a
   `From a row` row), and the log says `ephemeral plugin row set`; the item
   disappears after 20 s.
2. `Do:` click `Notify me`.
   `Expect:` the notification appears; the log says `notification shown`.
3. `Do:` click `Refresh everything`.
   `Expect:` every plugin refreshes.
4. `Do:` click `Install a plugin`.
   `Expect:` `row.5m.sh` appears in the plugin directory and in the tray (it
   prints `Row plugin`); it survives a restart.
5. `Do:` click `CLI helper` with the binary on `PATH`.
   `Expect:` the styled plugin toggles out of the tray (its icon disappears),
   which proves the row ran the CLI, which ran the scheme.
6. `Do:` click `Rejected source`.
   `Expect:` nothing visible happens, and the `Logs` tab holds
   `addplugin needs ?src=http(s)://…`. This is the expected-error case: a row
   click has no caller to report to, so the reason lands in the log.

## M5 — notifications

1. `Do:` with no `href`: `trayscripter --url 'trayscripter://notify?title=Plain&body=No%20action'`.
   `Expect:` the notification shows the title and body; it has no action.
2. `Do:` `silent=true`, then `silent=false`.
   `Expect:` the first makes no sound (on a notifier that honours
   `suppress-sound`), the second uses the notifier's default.
3. `Do:` on Linux, send the `href` notification from the shell and click it.
   `Expect:` the default browser opens the URL; the log shows no warning.
4. `Do:` the same on macOS from the app bundle — `open <path to
   Trayscripter.app>`, which takes a path; `open -a Trayscripter` only finds an
   app name that LaunchServices already knows — then from a bare `cargo run` in
   a terminal. Starting `Contents/MacOS/trayscripter` directly also works now
   that the binary registers its bundle, but `open` is the path a person uses.
   `Expect:` the first bundle run asks for permission to send notifications; the
   log records `trayscripter: notifications allowed` (or `not allowed`), and the
   notification carries Trayscripter's own icon and follows Settings →
   Notifications → Trayscripter; clicking it opens the URL. That pane decides
   whether it is a banner: with the style `Banners` it appears over other apps,
   with `Notification Center only` it does not, and no app can override it — the
   log then says so (`macOS is set to deliver this app's notifications quietly
   … choose Banners`) and records the style numbers (`status 2, alert style 1,
   notification center 2` is authorized, Banners, center enabled — the state in
   which a banner must appear). If no banner appears with those numbers, the
   suppression is in macOS: `notification while frontmost; presenting a banner`
   in the log means the app was the active app when it posted (the foreground
   path), and nothing there means the background path was used and the system
   dropped it. Run the control before blaming the tray — `osascript -e 'display
   notification "hello" with title "Other app"'` from a non-frontmost Script
   Editor; no banner there either means the machine suppresses every banner
   (Focus, "Allow notifications when mirroring or sharing the display", or the
   notification-service regression of the running release), and the remedies are
   those, not this app. `codesign -dv <path to
   Trayscripter.app>` must print `Signature=adhoc` — macOS refuses an unsigned
   app's notifications with `UNErrorCode 1`, and a build that skipped signing
   says so. Two log lines say where the permission
   stands: `macOS did not answer the notification permission request` means the
   system never saw the app — start it with `open <path to Trayscripter.app>`
   and, if it persists, run `trayscripter --register-scheme` once (it registers
   the bundle, as a start with `url_access = "all"` does); `macOS has
   not allowed notifications for Trayscripter` means it saw it and the answer
   is no — enable the app in System Settings. Either way the notification still
   appears through the script host, with Script Editor's icon, until the app's
   own notifications are allowed. From the bare binary there is no app identity:
   Script Editor's icon, the log warns `notify href is not supported by the
   script host`, and the URL is not opened.
5. `Do:` the same on Windows (a bare `cargo run` is enough).
   `Expect:` the balloon appears and the log warns of the unsupported `href`.
6. `Do:` stop the session's notification daemon (Linux) and send a notification.
   `Expect:` the command still exits 0, and the log warns
   `cannot show a notification: …`.

## M5 — deferred parameters

1. `Do:` open `params.1m.sh` with the rich renderer.
   `Expect:` `Folded group` expands inline on a click, with the children
   indented in place; a row with a submenu arrow is still a normal popup.
2. `Do:` open `styled.5s.sh` and hold Option (Alt).
   `Expect:` `Alternate row` appears in place of `Base row` and disappears when
   the key is released.
3. `Do:` look at `Gradient and large` in `params.1m.sh`.
   `Expect:` the gear symbol is painted with a red-to-green gradient and is
   larger than the other symbols.
4. `Do:` look at `Partial fill`.
   `Expect:` the gear is filled for its left 40 % only.
5. `Do:` open `Always visible`.
   `Expect:` it is an ordinary row — accepted, with no visible change, as
   `ARCHITECTURE.md` §3 says.
6. `Do:` open `params.1m.sh` → `Info`.
   `Expect:` `drop types` lists `public.png, public.file-url`; the log has one
   `droptypes has no effect: this tray exposes no drop target` warning, not one
   per refresh.
7. `Do:` open `error.1m.sh` → `Output & logs`.
   `Expect:` three parse diagnostics — `length is not an integer: banana` on the
   header line, `unterminated quoted value for "color"`, and `sfconfig: cannot
   decode base64` for the body row — each under its shaded output line; a
   render hint this renderer cannot use is reported there rather than in the
   plugin log.

## Regressions to watch

These broke before and are the cheapest ones to notice:

1. Hovering rows of an open rich menu on an X11 surface must not make rows
   disappear — every row stays painted while the pointer moves.
2. The first `menu_backdrop = "screenshot"` menu of a session shows its
   picture; a second menu does not lose it.
3. The menu closes on Escape, on a row click and on a click outside it (a
   document window, by contrast, closes only with its own close button).
4. A *scheduled* refresh does not close an open menu whose content did not
   change, and a refresh that does change rows keeps an open submenu open; a
   click that asks for one closes the menu as any click does.
5. A submenu stays open while the pointer is over its own items, and closes only
   when the menu closes or another row in a parent menu is hovered.
5. `Quit` leaves no ephemeral scripts behind (`$XDG_DATA_HOME/trayscripter/ephemeral`
   is gone) and no configuration window.

## Release artifacts

What a published release hands a new user. Do this once per platform, with the
artifact the release actually published — not a binary built in the tree — so
the checksums, the bundle and the packaging are all what a download gives.

1. Download `trayscripter-<target>.tar.gz` and `SHA256SUMS` from the release
   page.
2. Check the archive: `sha256sum -c --ignore-missing SHA256SUMS` on Linux and
   macOS, `Get-FileHash trayscripter-<target>.tar.gz -Algorithm SHA256` on
   Windows.
3. Unpack it: `tar xf trayscripter-<target>.tar.gz`.
4. Run it and check the two things a release must show:
   - the tray item appears in the panel, menu bar or notification area;
   - `Settings` in its menu opens the configuration window.
5. Confirm the version: `./trayscripter --version` (on Windows the release build
   has no console, so only the exit code is observable there), and on macOS
   `PlistBuddy -c 'Print :CFBundleShortVersionString'
   Trayscripter.app/Contents/Info.plist`. Both must equal the tag.
6. macOS only: the first start of the ad-hoc signed copy needs `System Settings`
   → `Privacy & Security` → `Open Anyway`, once. After that the bundle starts
   from `Applications` without a prompt.
