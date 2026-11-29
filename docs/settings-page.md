# Configuration page: behaviour inventory

What the configuration page does, and the invariants its implementation keeps.
The page is `assets/settings/app.js` (the region builders) and `assets/settings/page/*.mjs` (the pure parts); `src/settings.rs` only inlines and serves them; every entry here is a behaviour the current page
has, and a behaviour that changes is changed here.

## Layout

- Tabs: `Plugins`, `Environments`, `Settings`, `Logs`, plus a top-right `Refresh all`.
- Plugins: toolbar (`Add plugin…`, `Reload plugins`, `Refresh all`), then a
  300 px plugin list on the left and the selected plugin's detail on the right.
- The list marks a running plugin with `*` and a failing one with `!`, and
  shows the interval as ` (1m)`. Disabled plugins follow under a `Disabled`
  heading.
- Selecting a plugin resets the preview and the detail tab.

## Plugin detail

- Title (metadata title or the plugin name), the display path, and the actions
  `Restart`, `Remove`, `Preview tray`.
- The preview is drawn at twice its pixel size.
- Sub-tabs: `Status`, `Output & logs`, `Source`, `Info`, and `Variables`
  only when the plugin declares any. A remembered `Variables` tab on a plugin
  without variables falls back to `Status`.
- Status: the `environment` dropdown (where this plugin's script runs; it
  applies at once), then an edit form for the file name — `name`, `interval`
  (`1m`, `30s`, … or empty) and `enabled` — whose `Save name and state` renames
  the file, since the name, the schedule and the `.disabled` suffix all live
  there; then title, version, author, entry, display path, root, running, next
  due, last updated, last run (`reason (status N)` or `terminated`), last error;
  the cron schedule with its parse errors; a collapsible effective environment.
- Output & logs: run status, `timed out` / `stdout truncated` warnings, stdout
  numbered per line with any line a diagnostic names shaded red and the
  diagnostics table directly beneath it (line, severity, message), stderr, the
  parsed tree, then the plugin's own log entries with a filter.
  The parsed tree prints `header: <line>` for header lines, then every body
  item indented by depth, `---` for a separator, and each line as
  `title | k=v k=v` (params space-separated, in key order). No lines prints
  `no lines`.
- Source: the plugin's script, read on first open and cached until `Reload`.
- `Logs` (the tab) starts with the viewport/scale report a troubleshooting
  session needs.
- Info: id, name, description, about url, dependencies, plugin type, schedule,
  run in bash, refresh on open, always visible; then the declared variables as
  a table (name, type, default, description).
- Variables: one row per declared variable with the input its kind needs
  (text, number with validation, checkbox, select), the description beside it,
  `Save variables` and `Revert`.
- The list prints `No plugins found.` when the directory holds none.
- Remove asks first: "This permanently deletes the file or bundle:", the path,
  `Cancel` and `Remove and delete file`, which also forgets the draft's
  remembered environment for that plugin.
- A selected disabled plugin shows its name, path, `Enable` and `Remove`.

## Settings

- A warning when command-line plugin directories are in force.
- Plugin directories as rows: label (`Managed plugin directory` for the first,
  then `Directory N`), a path field, `Browse…`, `Move up`, `Move down`,
  `Remove` (disabled for the first/last/only row), then `Add directory` and
  `Open plugin folder`.
- One row per setting under a `Settings` heading — a human-readable name on the
  left, the control in the middle, what it does on the right, with a hairline
  between rows and a tint on hover or keyboard focus. The configuration key is
  the row's tooltip. A toggle carries its sentence beside the box. The rows are: `timeout_secs`, `auto_chmod` (Unix only),
  `log_level`, `always_show_app_tray`, `run_at_startup`, `url_access`, `tray_compact` (macOS only), `menu_renderer`,
  `menu_backdrop`, `menu_surface` (Linux only), `menu_shadow`, `hide_empty_icon_column`, `webview_devtools`, and the
  three scales (`tray_scale`, `menu_scale`, `settings_scale`) under their own heading.
- A `Presentation` heading holds the presentation pair: the preset row, then
  `presentation_command` and `presentation_script` as text areas. A preset fills
  the two fields and any later hand edit reads back as `Custom`.
- A row is offered only where it means something: `menu_surface` is Linux's,
  `auto_chmod` is the Unix one. The page filters on `snapshot.platform`, so a
  value left in the file elsewhere is not shown. An `@`-prefixed entry in a
  row's list is a condition on the draft instead of a platform: the two action
  templates are shown only while `bash=` actions do not use the environment.
- Overrides: one row per pattern (path, `inherit` / `enabled` / `disabled`,
  `Remove`) and `Add override`.
- `URL permissions`: every remembered URL decision as `Allow`/`Deny <verb> for
  <plugin>` with `Revoke`; `Nothing is remembered: every external request asks.`
  when the list is empty.
- `Save and reload`, `Revert from snapshot`, `Open config folder`, and the
  configuration path.
- The form is a draft: a poll must never overwrite what is being edited.

## Environments

- A list on the left, one entry per environment, the default first and marked
  ` (default)`; the selected entry's detail on the right, in a pane that uses
  the window's width.
- Toolbar: `Add environment`.
- The default entry shows its name as text and cannot be deleted or renamed;
  every other entry has a name field (a committed name moves the plugins mapped
  to it) and `Delete` (which returns them to the default). A name being typed is
  a draft of its own, so a poll cannot reset it.
- An environment preset row, then `script`, `command`, `path`,
  `action_uses_environment` and the two action templates. `script` and the
  action body are code boxes; `command` and the action runner are runner boxes.
  A body or a runner row spans the form, so its box is as wide as the pane; the
  pane is not replaced while a box in it is being edited, and a pane that is
  replaced puts its own scroll position back.
- `Plugins using this environment`: every plugin the snapshot knows whose
  mapping names this entry, ` (disabled)` where relevant, and every mapping that
  names no plugin as ` (not found)`, or `No plugin uses this environment.`
- At the end of the form, as on `Settings`: an `Apply` heading, then
  `Save and reload`, `Revert from snapshot`, `Open config folder`, the form
  error and the configuration path.
- The plugin's own choice is the `environment` dropdown on its `Status` tab,
  which applies immediately and writes the configuration.

## Logs

- `Filter`, `Reload earlier runs`, `Open log file`, `Open log folder`, the log
  path, and a warning when earlier runs were truncated.
- Earlier runs are read from the log file up to the offset this run started at,
  bounded and tailed the same way the previous window did it; this run's
  entries follow, oldest first. No entries in this session prints
  `No log entries in this session.`; a filter that hides everything prints
  `No log entries match the filter.`
- The pane sticks to the bottom until the reader scrolls up.

## Polling

State that must survive a one-second poll: the selected plugin, the detail tab,
in-progress form edits, the log filter, the plugin log filter, scroll position,
focus, and the log tail.

The page is built once and then patched. Every pane that shows data is a
*region*: it compares what it would render with what is on screen and replaces
its own node only when they differ, and never while that node holds the caret,
an open dropdown or a text selection. A poll that brings news somewhere else
therefore touches nothing else — no scroll position, caret or open disclosure
moves. What a region replaces is put back: focus (without scrolling), the caret,
the disclosure states, and the scroll positions *after* the disclosures are
open again, since a collapsed one would clamp the offset.
