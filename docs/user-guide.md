# trayscripter user guide

For anyone running trayscripter: every setting in the configuration page, what it changes, and what a wrong value looks like. The page is the source of the labels and help text quoted here (`src/settings.rs`); the meaning of each value is the code's (`src/config.rs`). Plugin authors belong in [the plugin reference](plugin-reference.md), and what each platform draws is in [the feature matrix](feature-matrix.md).

## The window

The configuration page has four tabs: **Plugins**, **Environments**, **Settings** and **Logs**. Open it from **Settings** in the app tray menu — which lands on the **Settings** tab — or from a plugin's `Settings…` row in `trayscripter` → `Plugins`, or with `trayscripter --open-settings` against a running tray; the menu item is present while the tray answers the configuration protocol (`src/menu/mod.rs`, `trayscripter_items`).

The tray serves the page itself on a loopback address. A window asks the tray for a one-use ticket URL, redeems that ticket once, and receives the page with a control token in a `<meta>` tag (`src/control.rs`, `ticket_url` and `page_with_token`). The token reaches no URL, cookie or command line: the page sends it as a header on its own requests (`src/settings.rs`, `page_with_token`; `src/control.rs`).

The page patches what it shows once a second instead of rebuilding it, so typing, an open disclosure and a scroll position survive a poll (`src/settings.rs`, `region` and `captureView`). The visual checkpoints for the window are in [the manual checklist](manual-acceptance.md); how the window is served and embedded is in [the architecture](../ARCHITECTURE.md).

## What a plugin's menu looks like

![A plugin's dropdown: a header row with its symbol, checkbox rows, a disabled row, a submenu, then Refresh, Last updated and the trayscripter submenu](images/menu-overview.png)

The dropdown `testdata/manual/overview.1m.sh` produces: its first line is the
tray item, then the rows it prints, then the rows every plugin menu carries:
`Refresh`, `Last updated`, and — for a streamable plugin once a frame has
arrived — `Last frame`, followed by the `trayscripter` submenu. `Variables` and
`Disable …` live under `trayscripter` → `Plugins` → `<plugin>`; `Disable` is
hidden unless the plugin sets
`<swiftbar.hideDisablePlugin>false</swiftbar.hideDisablePlugin>`. The rich
renderer drew the image; the same menu in a platform's native menu drops the
symbol's colour, which [the feature matrix](feature-matrix.md) lists per
platform.

## Plugins tab

The left column lists every discovered plugin. The marker before the name is the plugin's state: `✕` red when the last run failed, `⚠` amber when its output produced parser diagnostics (the tooltip says how many), `*` while it runs, and blank otherwise; the interval follows the name when the file name carries one. A failing plugin has no tray item at all — the tray shows nothing for it until a run succeeds — so this list is where a broken plugin is found. Plugins switched off are listed under **Disabled** (`src/settings.rs`, `pluginStatus` and `pluginRows`).

Selecting a plugin shows its path and these controls (`src/settings.rs`, `detailView`):

|Control|What it does|
|---|---|
|**Restart**|Runs the plugin now (`ControlRequest::Restart`).|
|**Remove**|Asks for confirmation, then deletes the file or the whole package directory (`ControlRequest::RemovePlugin`).|
|**Preview tray**|Draws the first output line the way the tray item draws it, at the tray scale (`ControlRequest::Preview`).|
|**environment**|Chooses which environment this plugin's script runs in; the choice applies immediately and is stored as a plugin-to-environment mapping. **Default** removes the mapping.|
|**name**, **interval**, **state**|Rewrites the file name. The interval accepts `500ms`, `30s`, `1m`, `1h` or `1d`, or nothing. Saving renames the file or package directory, so one save changes the name, the interval and the enabled state.|
|**Save name and state**|Applies the rename (`ControlRequest::EditPlugin`).|

The detail pane has five tabs, and **Variables** appears only when the plugin declares variables (`src/settings.rs`, `detailView`):

|Tab|Contents|
|---|---|
|**Status**|Title, version, author, entry file, root, running state, next due, last updated, last run and reason, last error, the cron schedule with any rejected entries, and an **Effective environment** disclosure listing every variable the script receives.|
|**Output & logs**|Last run status, stdout with line numbers, stderr, parser diagnostics as a table with line numbers, the parsed output tree, and the plugin's own log entries with a substring filter. A `trayscripter://settingspage?tab=diagnostics` link and a row that asks for a plugin's diagnostics both land here.|
|**Source**|The entry file's text, capped at the first 256 KiB (`ControlRequest::PluginSource`).|
|**Info**|Metadata, the chosen renderer and the reason for it, and the declared variables with type, default and description.|
|**Variables**|One control per declared variable; **Save variables** writes them to the plugin's `<entry>.vars.json` beside the entry. A boolean is a checkbox, a select offers its options, and a number that is not a number blocks saving.|

The toolbar holds **Add plugin…**, **Add package…**, **Reload plugins** and **Refresh all** (`src/settings.rs`, `pluginsView`). Installs are written into the first configured plugin directory, the managed directory (`src/app.rs`, `begin_local_install`).

**Add plugin…** opens a file picker for a script or a `.zip` archive; **Add package…** opens a directory picker. Both stage the files and show the same preview dialog before anything is written. A path that discovery already walks is refused with `… is already a plugin here` instead of being copied over itself.

The preview dialog states what will be installed (`src/settings.rs`, `confirmationView`; `src/confirm.rs`):

- The source path, and a warning when a source uses plain `http` or when the code came with a link rather than from a file; an install from disk has neither.
- A name field pre-filled from the package root or the source URL, with a hint when the name is invalid or already taken; an existing name is replaced after the dialog says so.
- A file table (path, size, kind) when the package holds more than one file.
- A text preview for each readable file, cut at 16 KiB, and a picture for each image, scaled to at most 256 px; at most 24 files get a preview.
- A red frame and the sentence `"…" is not text or an image. A plugin can run anything it ships, so install it only if you trust whoever sent you this link.` when the package holds a binary (`src/confirm.rs`, `binary_warning`).
- **Install** and **Cancel**. A package is capped at 256 files, 8 MiB per file and 32 MiB in total; exceeding a cap refuses the install with a sentence (`src/package.rs`).

## Configuration errors

The settings page checks the draft before it saves. A value the program cannot run with — an unknown placeholder in a template, an environment name that is reserved or used twice, a first environment that is not `Default` — is listed beside the fields and `Save and reload` does nothing until it is fixed. A value the program can replace with a working one (a scale that is not positive, an unknown menu renderer, a mapping to an environment that no longer exists) is repaired on the way to the file, and the status line says what was written instead. The configuration file is edited, not regenerated: a setting you did not change keeps its text and its comments.

## Environments tab

An environment is a named place a script runs: the runner that starts it, the body that starts it, extra `PATH` directories and variables, plus the pair a `bash=` action uses when it does not reuse the environment's own. The first entry is **Default**; it cannot be deleted and every plugin without a mapping runs there (`src/config.rs`, `Environment`). The left column lists the environments and the detail pane edits one; **Add environment** copies the default's fields as a starting point.

The preset row fills all three templates for a known target: the local shell, MSYS2, Git for Windows, Cygwin, WSL2, Docker, SSH or PuTTY on the platforms that offer them (`src/settings.rs`, `environmentPresets`). Editing a field afterwards leaves the preset as custom. Recipes and the exact placeholders each target needs are in [the environments guide](environments.md).

An environment that cannot run anything is never used silently: its templates are kept as written, **Save and reload** reports the placeholder that is wrong, and every plugin mapped to it stops instead of running. Such a plugin shows an error glyph in the plugin list, its menu says `not run: environment "X": …` as a disabled row, and its **Status** tab repeats the sentence in the **not run** row (`src/host/mod.rs`, `block_if_broken`; `src/menu/mod.rs`). A mapping to an environment that no longer exists is different: that falls back to **Default**.

### command

The runner: argv templates separated by `;`, tried in order, with the first that starts winning. Empty runs the body file directly. `{script}` names that file — the rendered body, written under the cache directory — and `{script_dir}`, `{script_name}`, `{script_posix}` its directory, its file name and its WSL2 form; `{script_text}` is the body itself as one quoted argument, for a command that carries it to another machine (`ssh user@host sh -c {script_text}`) (`src/config.rs`, `Environment::command`; `src/exec.rs`). The default is the platform's own: `sh {script}` on Linux and macOS, and on Windows the first of Git's bash, MSYS2's bash and any `bash` on `PATH` (`src/platform/`).

A wrong value is visible at once: every plugin in that environment fails to start, and **Output & logs** shows the status and the runner's stderr. A template with an unknown placeholder is rejected by **Save and reload** with the placeholder named, and the environment runs nothing until it is fixed.

### script

The body that runs the plugin, or a `bash=` action. It names the plugin itself — `{plugin}`, `{plugin_dir}`, `{plugin_name}`, `{plugin_posix}` — and its `{args}`, `{shebang}`, `{cwd}`, `{path}`, `{command}`; `:raw` disables quoting. `{script_body}` inserts the plugin's own text instead, for a target that cannot read this disk. The full table is in [the environments guide](environments.md). The default is `#!/bin/sh\nexec {shebang} {plugin} {args}\n` (`src/platform/mod.rs`), which runs the plugin where it lives, so `$0` and a helper file beside it work.

A wrong body runs the plugin in the wrong place or cannot find it: the plugin's last error names the body that failed. A body that is not a valid template is an error, not a repair: the environment runs nothing and the page says which placeholder is wrong, so a plugin is never silently moved to another target (`src/config.rs`, `Config::audit`). A name that belongs to another layer is reported with where it belongs (`{script}` inside a body is `{plugin}`), and a `{launcher}` written for an older configuration is reported as `{script}`.

### path

Directories prepended to the script's `PATH`, separated by `;` on Windows and `:` elsewhere. The default is empty. This keeps a Unix `usr/bin` out of the tray's own `PATH`, where it would shadow Windows' `find.exe` and `sort.exe` (`src/config.rs`, `Environment::path`).

A wrong value shows as tools the plugin cannot find, or as the plugin picking up the wrong program. Empty entries are dropped, so a trailing separator is harmless.

### action_uses_environment

On by default. While it is on, a `bash=` action uses this environment's runner and body, and the two action fields are hidden. Switch it off to give actions their own pair; the fields appear in the page (`src/settings.rs`, `environmentFields`; `src/config.rs`, `Environment::action_uses_environment`).

### action_command

The runner for `bash=` actions, used only while **bash= actions use the environment** is off. Empty inherits `command` (`src/config.rs`, `Environment::action_command`). A wrong value makes an action fail while its plugin still refreshes, which is the signature to look for in the logs.

### action_script

The body for `bash=` actions, used only while the toggle is off. Empty inherits `script` (`src/config.rs`, `Environment::action_script`). The same symptom as `action_command`: the action fails and the plugin's own run does not.

### Environment variables

The table below the fields exports variables to every script the environment runs (`src/settings.rs`, `environmentVars`; `src/config.rs`, `EnvVar`). **Add variable** adds a row; **Remove** deletes one.

|Column|Rule|
|---|---|
|Name|1 to 64 characters; the first is an ASCII letter or `_`, the rest letters, digits or `_` (`src/config.rs`, `env_name_ok`).|
|Value|Used literally, with no expansion.|

A row whose name is empty is dropped when the configuration is saved. A name that cannot be exported is kept in the file and skipped at launch, with `ignoring unusable variable name "…"` in the log, so a typo stays visible instead of disappearing (`src/config.rs`, `normalize`; `src/runner.rs`).

Precedence, from weakest to strongest: the built-in variables, this table, and the variables a `refreshplugin` link supplies for one run. A later layer overwrites an earlier one of the same name; the plugin's declared `<xbar.var>` values and its vars file fill only a name neither set, so a link can never be silently overridden by a default (`src/runner.rs`, `prepared_command`). The built-in names a plugin can read are in [the plugin reference](plugin-reference.md).

The environment list enforces its own rules while saving: the first entry is named **Default**, later names are unique, at most 64 characters and free of control characters, and the name **Default** stays reserved for the first entry (`src/config.rs`, `validate_templates`).

## Settings tab

This tab edits the configuration file as a whole. **Save and reload** validates the draft and writes it; **Revert from snapshot** discards the draft; **Open config folder** opens the directory holding the file. The file is `~/.config/trayscripter/config.toml` on Linux, `~/Library/Application Support/trayscripter/config.toml` on macOS and `%APPDATA%\trayscripter\config.toml` on Windows (`src/config.rs`, `default_config_path`).

A save never rewrites that file. It writes the sibling `config.local.toml` with only the settings that differ from it, and the two are merged on load with the local file winning. That keeps a `config.toml` that a package manager installed (for example the home-manager module, which links it into the nix store) read-only and still lets the app save. Setting a value back to what `config.toml` says removes it from `config.local.toml`. If you edit settings by hand, put them in `config.toml` unless a package manager owns it.

### plugin_dirs

Directories scanned for plugins. The default is the platform's plugin folder: `$XDG_DATA_HOME/trayscripter/Plugins` on Linux, `~/Library/Application Support/trayscripter/Plugins` on macOS, `%LOCALAPPDATA%\trayscripter\Plugins` on Windows (`src/platform/`). The first entry is the managed directory: installs from the window land there. A Flatpak install sees `~/.local/share/trayscripter/Plugins` through the manifest's `--filesystem=xdg-data/trayscripter` permission.

**Add directory**, **Browse…**, **Move up**, **Move down** and **Remove** edit the list; at least one directory is required. Missing directories are created at startup. A `--plugin-dir` on the command line replaces the configured list for that run and is never written back, and the page says so with `Command-line plugin directories are authoritative until restart.`

A wrong order shows as installs landing in the wrong directory: the first entry is the managed directory, so **Move up** and **Move down** decide where the window writes.

Each directory is read one level deep, and only what a name declares becomes a tray item: a file with a `sh` extension, a file with a `#!` first line, a file with no extension and an executable bit, or a directory holding `plugin.*`. Everything else in the folder is an asset a plugin may read — a picture for `image=`, a document, a helper script — and a plain subdirectory is never read at all (`src/plugin.rs`, `scan_root`; [`Where a plugin lives`](plugin-reference.md#where-a-plugin-lives) lists the names). A folder of plugins must therefore be added as its own directory here, not reached through its parent; `Add plugin…` still copies any file you pick, so an extensionless or unfamiliar script is one dialog away from the folder.

### timeout_secs

Seconds one plugin run may take. The default is `120`; values above `86400` are capped there, and `0` is repaired to `120` with a warning (`src/config.rs`, `normalize`). A value that is not a whole number is refused by **Save and reload**.

Too low a value kills slow plugins mid-run and **Output & logs** reports `timed out`; too high a value lets a stuck plugin hold its slot.

### auto_chmod

Set the executable bit on plugin files that lack it. On by default; offered on Linux and macOS only (`src/settings.rs`, `SETTINGS_FIELDS`). A wrong value shows as plugins that never run with a permission error in the log; Windows has no executable bit and no such row.

### log_level

How much detail the log keeps (`src/logging.rs`, `passes`). The default is `info`.

|Value|Kept|
|---|---|
|`trace`|Everything, including dependency records.|
|`debug`|Every record this program writes, plus dependency records at warn or above.|
|`info`|Info, warn and error records from this program, plus dependency warnings.|
|`warn`|Warnings and errors.|
|`error`|Errors only.|

A value outside this list is refused by **Save and reload** with a sentence; a hand-edited file holding one is repaired at load (`src/app.rs`, `save_config`; `src/logging.rs`, `parse_level`). `debug` is the level to choose for a bug report; `trace` is noisy enough to bury the record you want.

### tray_scale

The resolution tray icons are rendered at. The default is `1.0`. On Linux the tray host picks the size it draws, so this sharpens the icon rather than enlarging it; the page says so.

### tray_compact

Draw one glyph per tray item instead of the item's text beside its icon. Off by default; offered on macOS only (`src/config.rs`, `tray_compact`). Windows and Linux items are always compact because their tray slot is one small bitmap.

### menu_scale

Scale of the rich menu popups. The default is `1.0`; raise it so a HiDPI session's menu matches its tray icons.

### settings_scale

Scale of the configuration page itself. The default is `1.0`; the page zooms to this value after **Save and reload** (`src/settings.rs`, `applyScaleCorrection`).

### always_show_app_tray

Always show the trayscripter tray item (`src/app.rs`, `update_app_tray`). Off by default: the app tray appears only when no plugin tray item is visible, so a single-plugin desktop shows one item instead of two.

A wrong value is cosmetic: with it on, the app icon stays beside the plugin icons; with it off, a desktop whose plugins all hide their items shows the app item only.

### run_at_startup

Start trayscripter when the desktop session starts. Off by default. Leave it off when a service manager already starts the tray, and the help text says so: two starters mean the tray is started twice at login.

### url_access

Which `trayscripter://` sources may run a command. The default is `all` (`src/url.rs`, `Access`).

|Value|Menu rows|`--url` and the registered OS handler|Links from other applications|
|---|---|---|---|
|`all`|yes|yes|yes|
|`cli`|yes|yes|no|
|`internal`|yes|no|no|
|`off`|no|no|no|

The OS handler is registered while the level is `all` and unregistered at every other level (`src/url.rs`, `register_scheme` and `unregister_scheme`, called from `src/app.rs` when the configuration is saved). A refused URL answers with one sentence naming the setting: `--url` prints it and exits non-zero, and a channel with no terminal writes it to the log.

A hand-edited value this build does not know is repaired to `off`, so a typo never widens access (`src/config.rs`, `normalize`). A link that does nothing while the level is right is the browser's problem; see [Troubleshooting](#troubleshooting).

### URL permissions

`url_access` says which origins may reach a command at all. Inside it, every
command a *link* asks for — a browser, a shortcut, another application — asks
first, in a prompt that names what it wants to do: run a plugin, run it with
variables, enable or disable one, refresh every plugin, or post a notification
(and, for a notification, the scheme of the address it links to).

The prompt answers "this once", or remembers the answer for that plugin and
that kind of request: **Always allow** and **Always deny** are the two
remembered answers, and **Revoke** under `Settings` → `URL permissions` removes
one so the next request asks again. Answers are kept in `url_rules` in the
configuration file, one entry per plugin and kind; the last matching entry wins
(`src/permission.rs`).

Two things never ask and are never remembered:

- a menu row's own `href` — that is code the plugin already installs (`internal`
  in the table above);
- an `addplugin` request from any origin. The prompt shows the source, the files
  and the warnings every time, because it installs a plugin that does not exist
  yet, so a remembered answer would be about a different file later.

`setephemeralplugin` is the exception among the installing verbs: a menu row may
create an ephemeral plugin without a prompt, because the plugin itself is the
caller; a link from outside asks.

A remembered **deny** is also how a request is refused from then on: the command
does not run and `--url` answers with the refusal sentence.

When no configuration window can open, the prompt is served to a browser
instead. That link carries a one-use **transfer** ticket: the page trades it for
a scoped token on its first request, the ticket is removed there and then, and
nothing else accepts it. The ticket lives 60 seconds. The remaining exposure is
the moment between the browser being started and its first request — a local
user reading the command line in that window could redeem the ticket first — and
it is the reason the prompt is offered in the app's own window wherever one can
open.

### presentation_command

The shell line that opens a window for a `terminal=true` action. It must name `{script}`, the body file written for that window; `{cwd}` is optional. An `osascript` line runs `presentation_script` as AppleScript instead of shell text (`src/config.rs`, `presentation_command`). The default is the platform's: `osascript {script}` on macOS with the Terminal.app body, the first installed terminal on Linux, and Windows Terminal or `cmd /c start` on Windows (`src/platform/`).

A line that does not name `{script}` is an error: the action would open a window that cannot run anything, so **Save and reload** refuses the value and the environment stays as it was. A window that opens and closes at once is usually a command the terminal rejects; the environment itself is not involved.

### presentation_script

The body that window runs. `{run}` is the full environment command line, so presentation wraps environment (`src/config.rs`, `presentation_script`). On macOS the default is AppleScript that opens a Terminal window, waits for its shell to settle and then sends the command; elsewhere it is `#!/bin/sh\nexec {run:raw}\n` or its batch equivalent (`src/platform/`; `src/settings.rs`, `SHELL_PRESENTATION_BODY`).

A body that is not valid for its interpreter falls back to the platform default with a warning. If actions open a window that prints nothing, check that `{run}` is where the command should be.

### menu_renderer

Which renderer presents plugin menus. The default is `auto` (`src/config.rs`, `valid_menu_renderer`; `src/menu/mod.rs`, `renderer_choice`).

|Value|Effect|
|---|---|
|`auto`|Draws a rich menu where a webview is available and the menu needs one, and the native menu otherwise.|
|`native`|Always uses the desktop's own menu.|
|`rich`|Always asks for the rich menu. Where the session cannot draw one, the menu falls back to native and the Settings tab shows the reason.|

A menu needs the rich renderer for a `color`, `sfcolor`, a valid `font` or `size`, `badge`, `tooltip`, `alternate`, `fold`, an `sfconfig` palette, `sfvalue`, `md`, `ansi`, or an SVG picture; `image=`, `checked`, `disabled`, `key=` and `shortcut=` do not force it ([the feature matrix](feature-matrix.md) has the full list). Setting `rich` while the session reports `rich_unavailable` gives native menus with a warning, not a broken menu.

### menu_backdrop

What a rich menu shows behind its panels (`src/config.rs`, `valid_menu_backdrop`). The default is `auto`.

|Value|Effect|
|---|---|
|`auto`|Transparent wherever the desktop can show through (macOS, Windows, Wayland), and a screenshot on an X11 session, where a compositor is not guaranteed.|
|`screenshot`|Grabs the screen everywhere. On macOS the grab needs Screen Recording permission; a Wayland session forbids a direct grab and uses the desktop portal, which asks for permission. Where the screen cannot be read, the menu stays transparent and the log names the reason.|
|`transparent`|Never grabs; the desktop shows through where the surface allows it.|

A wrong value is visible as an opaque or black panel behind the menu, or as a permission prompt the first time a menu opens.

### menu_surface

The surface a rich menu is drawn on. The default is `auto`; the row is offered on Linux only, because layer shell, fullscreen and X11 are Linux concepts (`src/config.rs`, `valid_menu_surface`).

|Value|Effect|
|---|---|
|`auto`|Prefers the compositor's layer shell, then a fullscreen window, then X11.|
|`layer-shell`|Forces the layer shell; needs a compositor that offers it.|
|`fullscreen`|Forces a fullscreen window.|
|`x11`|Forces an X11 surface; inside a Wayland session this is XWayland.|

A named value on another platform is ignored with a warning. A named surface is passed through to the menu process, which falls back to a Wayland surface when an X11 request would land on Wayland and logs the choice (`src/webview.rs`, `pick_surface`); the log also records the surface each menu uses, which is the first place to look when a menu appears in the wrong place.

### menu_shadow

Whether a rich menu's panels cast a shadow (`src/config.rs`, `menu_shadow_enabled`). The default is `auto`.

|Value|Effect|
|---|---|
|`auto`|A shadow everywhere except macOS, whose transparent windows draw a hairline at the edge of a faint shadow.|
|`on`|Always a shadow, macOS included.|
|`off`|Never a shadow.|

A wrong value is cosmetic: `on` on macOS draws the hairline, and `off` makes the panels sit flat against the desktop.

### hide_empty_icon_column

Off by default: a rich menu keeps the narrow column it uses for checkmarks and leading pictures, which is what lines a plugin's labels up with each other. Turn it on and a panel whose rows have neither a tick nor a column-sized picture drops the column entirely, so its labels start at the panel's edge instead of behind a space nothing fills (`src/menu/html.rs`, `panel_lead`). The change is per panel: a submenu that does have a check or an icon keeps its column, and a refresh that adds the first one makes that panel's column appear.

A picture the line sized with `width=`/`height=` never sits in the column, so it does not count as a reason to keep it; neither does an `sfsize` symbol larger than a glyph. The setting is about empty space, not about the size a plugin asked for.

### webview_devtools

Open the web engine's inspector in embedded webviews. Off by default. The inspector belongs to a webview window, so it does nothing for native menus; leave it off outside development.

Where it appears depends on the engine. macOS has no in-app inspector: the page becomes inspectable for Safari's Web Inspector, which you reach through Safari → Settings → Advanced → **Show features for web developers**, then Develop → trayscripter → the page (it must be open). On Linux, WebKitGTK shows it on a right click → **Inspect Element**. On Windows, WebView2 opens its DevTools with F12 or the context menu.

### refresh_env_allowed

Plugin names allowed to take variables from a `refreshplugin` link without asking again. Empty by default (`src/config.rs`, `refresh_env_allowed`). The list is filled by the **Always allow variables for this plugin** checkbox in the variables prompt and emptied here with **Revoke**.

A name that is allowed means a link can change what the plugin runs without a prompt; the prompt's warning lists the variables that redirect execution (`PATH`, `LD_PRELOAD`, `DYLD_INSERT_LIBRARIES`). Revoke anything you do not recognise.

### overrides

Glob rules that switch plugins off without renaming them. Each row is a glob and one of `inherit`, `enabled` or `disabled` (`src/config.rs`, `Override` and `Overrides`). Globs match the absolute path or the path relative to the plugin root; a rule later in the list wins, and a glob that does not compile is ignored with a warning (`src/config.rs`, `normalize`).

A plugin that disappears from the list while its file is present is the symptom: check the overrides first, then the log line `disabled by configuration override` (`src/plugin.rs`).


## Migrating

Four things a reader may need to do when moving an existing setup to this build:

- A plugin disabled in an older version's `state.json` is renamed to `<name>.disabled` once at startup, and a `state-migrated` marker beside the state file records that the list has been consumed. From then on `state.json` is not read at all; disabling and enabling happen through the file name (`src/plugin.rs`, `migrate_legacy_disabled_at`). What you see is the plugin under **Disabled**, not in the tray.
- An existing `config.toml` needs no change: no configuration key is renamed in this build. A value of the wrong type is refused at load and the file is left alone; a key this build does not know is logged as `ignoring unknown configuration key` and ignored, so a file written by a newer build still loads (`src/config.rs`).
- A SwiftBar packaged plugin that was copied into the plugin folder by hand keeps working; drop the directory in with or without its `.swiftbar` suffix. Its `plugin.*` entry is what makes it a package (`src/plugin.rs`, `is_bundle_dir`; [the plugin reference](plugin-reference.md)).
- A package installed from a link now arrives as a directory named after the source, and **Add package…** stages a directory through the preview dialog. Its files, pictures and binaries are listed before anything is written (`src/package.rs`).

## Logs tab and the log file

The tab shows this session's records followed by earlier runs from the log file, newest last, with a substring filter, **Reload earlier runs**, **Open log file** and **Open log folder** (`src/settings.rs`, `logsView`). When the earlier runs are cut, a warning says only the most recent lines are shown. The path is printed above the pane.

|OS|Log file|
|---|---|
|Linux|`$XDG_STATE_HOME/trayscripter/trayscripter.log`, falling back to the data directory (`src/platform/mod.rs`, `log_file_path`)|
|macOS|`~/Library/Logs/trayscripter/trayscripter.log`|
|Windows|`%LOCALAPPDATA%\trayscripter\logs\trayscripter.log`|

The file is append-only and shared by every process this program starts; `src/logging.rs`'s `LogFile` is its only writer. This session keeps its most recent 2000 records in memory as well. Set `log_level` to `debug` before reproducing a problem.

A useful report carries: the version printed by `trayscripter --version`, the OS and desktop session, the plugin's file name, the **Output & logs** text, and the matching lines from the log file. A hostile link is safe to include: the log keeps the whole URL, because that is what it is for.

## Command line

Every flag is in `USAGE` (`src/cli.rs`). Output commands are mutually exclusive, and the commands that talk to a running tray cannot be combined with them.

|Flag|What it does|Example|
|---|---|---|
|`--config <path>`|Use this configuration file.|`trayscripter --config ./test.toml`|
|`--plugin-dir <path>`|Scan this directory; repeatable, and it replaces the configured list for the run.|`trayscripter --plugin-dir ~/Plugins`|
|`--log-level <level>`|`trace`, `debug`, `info`, `warn` or `error` for this run.|`trayscripter --log-level debug`|
|`--dump <plugin>`|Run one plugin and print its parsed output and diagnostics as JSON, then exit. Takes a path.|`trayscripter --dump path/to/weather.1m.sh`|
|`--render-tray <plugin>`|Render the first output line to a PNG; requires `--out`.|`trayscripter --render-tray path/to/weather.1m.sh --out tray.png`|
|`--render-menu <plugin>`|Print the rich menu HTML for one plugin, or write it with `--out`.|`trayscripter --render-menu path/to/weather.1m.sh --out menu.html`|
|`--out <path>`|Output path for `--render-tray`, `--render-menu` or `--render-settings`.|`trayscripter --render-settings --out page.html`|
|`--webview <url>`|Open one embedded webview window and exit.|`trayscripter --webview https://example.com`|
|`--webvieww <px>`|Width of the `--webview` window, default 500.|`trayscripter --webview https://example.com --webvieww 800`|
|`--webviewh <px>`|Height of the `--webview` window, default 400.|`trayscripter --webview https://example.com --webviewh 600`|
|`--zoom <factor>`|Zoom of the `--webview` window, default 1.|`trayscripter --webview https://example.com --zoom 1.5`|
|`--render-settings`|Print the configuration page HTML, or write it with `--out`.|`trayscripter --render-settings`|
|`--open-settings`|Ask the running tray to open its configuration window.|`trayscripter --open-settings`|
|`--trigger <action>`|Run a menu action of the running tray: an action id, or `<plugin>:<row title>`.|`trayscripter --trigger "weather:Refresh"`|
|`--url <url>`|Run one `trayscripter://` command in the running tray.|`trayscripter --url "trayscripter://refreshallplugins"`|
|`--register-scheme`|Install the `trayscripter://` handler for this user.|`trayscripter --register-scheme`|
|`--version`|Print the version.|`trayscripter --version`|
|`--help`|Print this help.|`trayscripter --help`|

`--open-settings`, `--trigger`, `--url` and `--register-scheme` need a running tray; they report `no running instance` when there is none. The URL verbs are listed in [the plugin reference](plugin-reference.md); building the binary is in [the building guide](building.md).

## Troubleshooting

### A `trayscripter://` link does nothing

Check `url_access` first: the handler is registered only while the level is `all`, and `off` refuses a menu row's `href` too. At a level that allows it, the problem is usually the browser. Firefox resolves a scheme through GIO; Chromium and Brave hand it to `xdg-open`, which consults desktop entries only when `DISPLAY` or `WAYLAND_DISPLAY` is set and, on an `xdg-utils` older than 1.2, cannot resolve `x-scheme-handler/*` at all. Run `xdg-open '<url>'` in a terminal to see which of the two is missing, and click the URL as a link rather than typing it: a typed URL is not a protocol invocation in every Chromium build. On macOS the link must reach the running copy, which is why the app bundle is what LaunchServices activates; a tray started from the bare binary is a different process (`README.md`, macOS section).

### The tray does not start

`trayscripter` with no `DISPLAY` and no `WAYLAND_DISPLAY` exits 1 with `no display: set WAYLAND_DISPLAY or DISPLAY, or start trayscripter from the desktop session that owns the tray`. That is what a start from `ssh`, a container or a cron job looks like: the tray needs the session's display, and it cannot borrow one from a socket the way a child window can. Start it from the session itself — the autostart entry does — or export the variable the session uses before starting it.

### A plugin shows nothing

Run `trayscripter --dump path/to/plugin.1m.sh`. It prints the parsed header, menu and diagnostics, and the exit status of the run, so an empty output, a failing script and a parse problem look different. Check next that the file name carries a usable interval, that the script is executable (or that `auto_chmod` is on), and that its environment can find the tools it calls. A plugin whose `<swiftbar.schedule>` is invalid has its rejected entries listed in the **Status** tab.

### The menu falls back to native

`menu_renderer = auto` draws native when the menu needs nothing the native menu cannot show, or when no webview is available. The Settings tab prints `Rich menus are unavailable in this session: …` with the reason whenever the session refuses the rich renderer. Set `menu_renderer = rich` to make the request explicit, and use `webview_devtools` to inspect an embedded page when a rich menu draws the wrong thing. What each renderer honours is in [the feature matrix](feature-matrix.md).

### A plugin has disappeared from the tray

A run that fails — a non-zero exit status or a timeout — hides the plugin's tray item completely; it is not drawn as an error glyph, and the app tray appears if it was the last item showing. Look in `trayscripter` → `Plugins` for the row with the red `✕`, open its `Settings…` page, and read `Output & logs` for the failure (`Recent runs` shows the exit status and the last error lines). A plugin that was disabled by its file name is listed under **Disabled** there instead.

### The tray icon is blank

Ask the app to draw the first line: `trayscripter --render-tray path/to/plugin.1m.sh --out tray.png`. A PNG with the expected picture means the plugin's output is fine and the tray host is not drawing it; check the host's icon settings and the log for the item's registration. On Linux the host picks the square each icon is scaled into. An `sfimage=` name with no glyph in the bundled set is reported as `sfimage: "…" has no glyph`; a `templateimage=` is pre-tinted on Windows and macOS, so a dark-on-dark picture is expected there.

### A plugin cannot find a tool

The script's `PATH` depends on its environment. Put the directory that holds the tool into the environment's **path** field, separated by `:` (`;` on Windows), or choose the preset for the shell the plugin was written for. MSYS2, Git for Windows, Cygwin, WSL2, Docker, SSH and PuTTY each have a recipe in [the environments guide](environments.md). To see what a plugin actually receives, add a test plugin that prints `$PATH`, `uname -a` and `$PWD`, and read its **Output & logs** tab.
