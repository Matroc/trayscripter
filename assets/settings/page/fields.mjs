// The settings rows: which configuration key each one edits, what it is
// called, how it is drawn, and where it applies. Data only — the page turns
// them into controls — so `node --test` can check the rows themselves.

export const LEVELS = ["trace", "debug", "info", "warn", "error"];
/* Labels and help for the settings rows, mirroring the previous window. The
   last element names the platforms a row applies to; a row without one shows
   everywhere. A surface choice, an executable bit or a bash path means nothing
   on the other systems, so they are not offered there. */
export const SETTINGS_FIELDS = [
  ["timeout_secs", "Timeout", "narrow", "seconds a plugin run may take", null, null],
  ["auto_chmod", "Executable bit", "toggle", "set it on plugin files that lack it", null, ["linux", "macos"]],
  ["log_level", "Log level", "choice", "detail kept in the session log", LEVELS, null],
  ["always_show_app_tray", "App tray icon", "toggle", "always show the trayscripter icon", null, null],
  ["run_at_startup", "Run at startup", "toggle",
    "start trayscripter when the desktop session starts; leave it off when a service manager already starts the tray", null, null],
  ["url_access", "URL access", "choice",
    "which trayscripter:// links may run: all (menu rows, the command line and links from other applications), cli (menu rows and the command line), internal (menu rows only), off (none); changing this registers or unregisters the OS handler", ["all", "cli", "internal", "off"], null],
  ["tray_compact", "Compact items to one icon", "toggle",
    "draw one glyph instead of the text beside the icon: the item's own icon, else the first character of its text", null, ["macos"]],
  ["menu_renderer", "Menu renderer", "choice", "rich draws styled menus in the app's own window; native uses the desktop's menu; auto picks per menu",
    ["auto", "native", "rich"], null],
  ["menu_backdrop", "Menu backdrop", "choice", "what a rich menu shows behind its panels; auto is transparent wherever the desktop can show through and takes a screenshot on an X11 session, screenshot always grabs, transparent never does",
    ["auto", "screenshot", "transparent"], null],
  ["menu_surface", "Menu surface", "choice", "auto prefers the compositor's layer shell, then a fullscreen window, then X11",
    ["auto", "layer-shell", "fullscreen", "x11"], ["linux"]],
  ["menu_shadow", "Menu shadow", "choice", "auto gives the panels a shadow everywhere except macOS, whose transparent windows draw a hairline at a faint shadow's edge; on always, off never",
    ["auto", "on", "off"], null],
  ["hide_empty_icon_column", "Hide empty icon column", "toggle",
    "let a rich menu drop the column it keeps for checkmarks and icons when a panel has neither", null, null],
  ["webview_devtools", "Developer tools", "toggle", "open the web engine's inspector", null, null]
];
/* The environment pair and the action pair, per environment: the Environments
   tab edits these; the default entry is `form.environments[0]`. */
export const ENVIRONMENT_FIELDS = [
  ["script", "Environment script", "code",
    "runs the plugin; {plugin} {plugin_dir} {plugin_name} {plugin_rel} {args} {shebang} {command} {cwd} {path}; :raw disables quoting", null, null],
  ["command", "Environment runner", "area",
    "argv templates separated by ; tried in order; {script} is the body file; empty runs the body directly", null, null],
  ["path", "Environment PATH", "wide",
    "directories prepended to PATH for scripts; ; on Windows, : elsewhere", null, null],
  ["action_uses_environment", "bash= actions use the environment", "toggle",
    "off shows the two action fields", null, null],
  ["action_script", "Action script", "code",
    "used when the toggle is off; empty inherits the environment script", null, ["@actions"]],
  ["action_command", "Action runner", "area",
    "used when the toggle is off; empty inherits the environment runner", null, ["@actions"]]
];
/* The presentation pair is global: one window style for every environment. */
export const PRESENTATION_FIELDS = [
  ["presentation_command", "Presentation command", "wide",
    "shell line; must contain {script}, the body file; an osascript line runs the presentation body as AppleScript", null, null],
  ["presentation_script", "Presentation script", "code",
    "what the window runs; {run} is the full environment command line", null, null]
];
