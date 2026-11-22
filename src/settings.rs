//! The configuration page: one HTML document that talks to the control
//! protocol over the loopback server.
//!
//! The page is served by the tray process and embedded in a `wry` window (its
//! own process on Linux). There is no browser carrier: a browser would need the
//! control token in a URL, so a build without the engine has no configuration
//! window and says so.
//!
//! Layout: a tab bar, then — on the plugins tab — a fixed-width plugin list on
//! the left and the selected plugin's detail on the right. The page polls once
//! a second and *patches* what it shows: the frame of the page is built once,
//! and every pane is a region replaced only when what it shows changed — never
//! while it holds the caret, an open dropdown or a text selection. Typing, a
//! scroll position and an open disclosure therefore survive a poll untouched.

pub fn page() -> String {
    // The window is a known size, so the layout viewport is stated instead of
    // left to the engine: with `width=device-width` (or none) some WebKitGTK
    // builds on scaled Wayland sessions report a viewport 48x the window and
    // draw every glyph at a fraction of a pixel. `initial-scale=1` keeps the
    // page from being zoomed to fit.
    "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
     <meta name=\"viewport\" content=\"width=1000, initial-scale=1\">\
     <title>trayscripter</title><link rel=\"stylesheet\" href=\"settings.css\">\
     </head><body><div id=\"app\"></div>\
     <script src=\"settings.js\"></script></body></html>"
        .to_string()
}

/// The page with the control token in it, as the one response that redeems a
/// ticket serves it.
///
/// The token reaches no URL, no cookie and no command line: it exists in this
/// document only, and the page sends it as a header on its own requests. The
/// value is 64 hex characters, so it cannot break out of the attribute.
pub fn page_with_token(token: &str) -> String {
    // The token is 32 random bytes in hex; anything else is not one, and must
    // not be able to break out of the attribute it is written into.
    if !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        log::warn!("refusing to serve a page with a malformed control token");
        return page();
    }
    page().replace(
        "<meta charset=\"utf-8\">",
        &format!("<meta charset=\"utf-8\"><meta name=\"trayscripter-token\" content=\"{token}\">"),
    )
}

/// The stylesheet: one flat sheet, dark by default and light with the system.
pub const CSS: &str = r#":root{--u:calc(0.1vw);--fg:#e9e9ec;--bg:#18181a;--panel:#212124;--line:#37373c;
--muted:#9b9ba3;--accent:#3b82f6;--error:#f87171;--warn:#fbbf24;--ok:#4ade80}
*{box-sizing:border-box}
input,select,textarea,button,option{font-family:inherit;font-size:inherit;line-height:inherit}
html,body{height:100%}
body{margin:0;font-size:1.3vw;
line-height:1.45;
font-family:system-ui,sans-serif;color:var(--fg);background:var(--bg);
display:flex;flex-direction:column;overflow:hidden}
/* A CSS pixel can be worth a fraction of a device pixel (WebKitGTK reading a
   broken screen resolution on Wayland). The engine's own zoom cannot express the
   correction it would need, so the page does it: lay out over 1/k of the viewport
   and magnify by k. At k = 1 this is exactly the plain layout. */
#app{display:flex;flex-direction:column;height:100%;min-height:0}
header{display:flex;align-items:center;gap:calc(6 * var(--u));padding:calc(8 * var(--u)) calc(12 * var(--u));border-bottom:calc(1 * var(--u)) solid var(--line)}
header .brand{font-weight:600;margin-right:calc(10 * var(--u))}
nav{display:flex;gap:calc(2 * var(--u))}
nav button{background:none;border:calc(1 * var(--u)) solid transparent;color:var(--muted);padding:calc(3 * var(--u)) calc(10 * var(--u));
border-radius:calc(6 * var(--u));font:inherit;cursor:pointer}
nav button[aria-selected=true]{color:var(--fg);background:var(--panel);border-color:var(--line)}
.spacer{flex:1}
.messages{padding:0 calc(12 * var(--u))}
.messages:empty{display:none}
.messages div{padding:calc(6 * var(--u)) 0;border-bottom:calc(1 * var(--u)) solid var(--line);font-size:calc(12 * var(--u))}
.messages .err{color:var(--error)}
.messages .warn{color:var(--warn)}
.messages .ok{color:var(--ok)}
.toolbar{display:flex;gap:calc(6 * var(--u));align-items:center;padding:calc(8 * var(--u)) calc(12 * var(--u));border-bottom:calc(1 * var(--u)) solid var(--line);
flex-wrap:wrap}
main{flex:1;min-height:0;display:flex;flex-direction:column}
main.pane{overflow:auto;padding:0}
.split{flex:1;min-height:0;display:flex}
button.action{background:var(--panel);border:calc(1 * var(--u)) solid var(--line);color:var(--fg);
padding:calc(4 * var(--u)) calc(10 * var(--u));border-radius:calc(6 * var(--u));font:inherit;cursor:pointer;white-space:nowrap}
button.action:hover:not([disabled]){border-color:var(--accent)}
button.action[disabled]{opacity:.45;cursor:default}
button.tab{background:none;border:calc(1 * var(--u)) solid transparent;color:var(--muted);padding:calc(3 * var(--u)) calc(9 * var(--u));
border-radius:calc(6 * var(--u));font:inherit;cursor:pointer}
button.tab[aria-selected=true]{color:var(--fg);border-color:var(--line);background:var(--panel)}
aside{width:calc(300 * var(--u));flex:none;border-right:calc(1 * var(--u)) solid var(--line);overflow:auto;padding:calc(6 * var(--u)) 0}
aside .group{padding:calc(8 * var(--u)) calc(12 * var(--u)) calc(2 * var(--u));color:var(--muted);font-size:calc(11 * var(--u));text-transform:none}
aside .item{display:block;width:100%;text-align:left;background:none;border:0;color:var(--fg);
font:inherit;padding:calc(5 * var(--u)) calc(12 * var(--u));cursor:pointer;white-space:nowrap;overflow:hidden;
text-overflow:ellipsis}
aside .item:hover{background:var(--panel)}
aside .item[aria-selected=true]{background:var(--accent);color:#fff}
aside .item .marker{display:inline-block;width:1em;color:var(--muted)}
/* A failing plugin and a plugin whose output the parser had to correct are
   told apart at a glance, the same way the management menu draws them. */
aside .item .marker.error{color:var(--error)}
aside .item .marker.warning{color:var(--warn)}
aside .item[aria-selected=true] .marker{color:#fff}
aside .item .interval{color:var(--muted);font-size:calc(11 * var(--u))}
aside .item[aria-selected=true] .interval{color:#eef}
aside .empty{padding:calc(8 * var(--u)) calc(12 * var(--u));color:var(--muted)}
section.detail{flex:1;min-width:0;display:flex;flex-direction:column}
.detail-head{padding:calc(12 * var(--u)) calc(16 * var(--u)) 0}
.detail-head h2{margin:0 0 calc(2 * var(--u));font-size:calc(16 * var(--u))}
.detail-head .path{color:var(--muted);font-size:calc(12 * var(--u));word-break:break-all}
.detail-actions{display:flex;gap:calc(6 * var(--u));flex-wrap:wrap;padding:calc(10 * var(--u)) calc(16 * var(--u))}
.detail-tabs{display:flex;gap:calc(2 * var(--u));padding:0 calc(16 * var(--u));border-bottom:calc(1 * var(--u)) solid var(--line)}
.detail-body{flex:1;min-height:0;overflow:auto;padding:calc(12 * var(--u)) calc(16 * var(--u))}
/* Only the detail body is width-limited; the settings and logs views use the
   whole window. */
.pane{max-width:none}
.detail-body .pane{max-width:calc(900 * var(--u))}
/* An environment is edited in full-width fields, so its pane is not limited the
   way a plugin's detail is. */
.detail-body .pane.wide{max-width:none}
main.pane{max-width:none}
h3{font-size:calc(13 * var(--u));margin:calc(16 * var(--u)) 0 calc(6 * var(--u))}
h3:first-child{margin-top:0}
dl.grid{display:grid;grid-template-columns:max-content 1fr;gap:calc(3 * var(--u)) calc(14 * var(--u));margin:0 0 calc(10 * var(--u))}
dl.grid dt{color:var(--muted);font-size:calc(12 * var(--u))}
dl.grid dd{margin:0;font-family:ui-monospace,monospace;font-size:calc(12 * var(--u));word-break:break-all}
table{width:100%;border-collapse:collapse;font-size:calc(12 * var(--u))}
th,td{text-align:left;padding:calc(4 * var(--u)) calc(8 * var(--u));border-bottom:calc(1 * var(--u)) solid var(--line);vertical-align:top}
th{color:var(--muted);font-weight:500}
pre{background:var(--panel);border:calc(1 * var(--u)) solid var(--line);border-radius:calc(6 * var(--u));padding:calc(8 * var(--u));
overflow:auto;max-height:calc(220 * var(--u));font-family:ui-monospace,monospace;font-size:calc(12 * var(--u));margin:0 0 calc(8 * var(--u));
white-space:pre-wrap;overflow-wrap:anywhere}
pre.tall{max-height:calc(340 * var(--u));min-height:calc(90 * var(--u))}
pre.code{max-height:calc(300 * var(--u));min-height:calc(90 * var(--u))}
pre.code .src{display:block;white-space:pre-wrap;overflow-wrap:anywhere}
pre.code .ln{display:inline-block;width:calc(16 * var(--u));margin-right:calc(4 * var(--u));
color:var(--muted);text-align:right;user-select:none}
pre.code .warn-line{background:rgba(248,113,113,.16)}
pre.code .warn-line .ln{color:var(--error)}
.edit{margin-bottom:calc(10 * var(--u))}
.edit .row{margin-bottom:calc(4 * var(--u))}
.edit input.text{width:calc(240 * var(--u))}
.edit .toggle{display:inline-flex;align-items:center;gap:calc(6 * var(--u));cursor:pointer}
.edit .toggle input{width:auto;margin:0}
pre.fill{flex:1;max-height:none;min-height:calc(120 * var(--u))}
/* The whole plugin source, as the prompt shows it. No max-height: the page
   scrolls, and the buttons below the code must be reachable without scrolling a
   box inside a box. */
.confirm-source{background:var(--panel);border:calc(1 * var(--u)) solid var(--line);
border-radius:calc(6 * var(--u));padding:calc(8 * var(--u));margin:0 0 calc(10 * var(--u));
font-family:ui-monospace,monospace;font-size:calc(12 * var(--u));white-space:pre-wrap;
overflow-wrap:anywhere}
table.vars{width:100%;border-collapse:collapse}
table.vars td{padding:calc(3 * var(--u)) 0}
.confirm-danger{border:calc(2 * var(--u)) solid var(--error);background:color-mix(in srgb, var(--error) 12%, transparent);
padding:calc(8 * var(--u));border-radius:calc(4 * var(--u));font-weight:600;margin:0 0 calc(10 * var(--u))}
.file-list{width:100%;border-collapse:collapse;margin:0 0 calc(10 * var(--u))}
.file-list td,.file-list th{padding:calc(4 * var(--u)) calc(8 * var(--u)) calc(4 * var(--u)) 0;
border-bottom:calc(1 * var(--u)) solid var(--line);text-align:left}
.file-list td:first-child{font-family:ui-monospace,monospace}
.logs-view{display:flex;flex-direction:column;gap:calc(6 * var(--u));flex:1;min-height:0;padding:calc(12 * var(--u)) calc(16 * var(--u))}
.logs-view pre{flex:1;min-height:calc(120 * var(--u));max-height:none;overflow:auto;margin:0}
/* The tray icon is a transparent PNG in the theme's text colour, so it needs a
   background that contrasts with both black and white glyphs. */
.preview-box{display:inline-block;padding:calc(6 * var(--u));border:calc(1 * var(--u)) solid var(--line);border-radius:calc(6 * var(--u));
background:repeating-conic-gradient(#9aa0a6 0% 25%, #d5d8dc 0% 50%) 50%/calc(12 * var(--u)) calc(12 * var(--u))}
img.preview{image-rendering:pixelated;display:block}
/* A setting is one row: its name, its control, then what it does. A hairline
   and a tint on hover or keyboard focus tie the three together without
   drawing a table. */
/* Flex rows that wrap: at any viewport width a field can never sit on top of
   its neighbour — the description drops to its own line first. */
.setting{display:flex;flex-wrap:wrap;gap:calc(4 * var(--u)) calc(16 * var(--u));align-items:center;font-size:calc(12 * var(--u));
padding:calc(5 * var(--u)) calc(8 * var(--u));border-radius:calc(6 * var(--u));
border-bottom:calc(1 * var(--u)) solid color-mix(in srgb,var(--line) 45%,transparent)}
.setting:last-child{border-bottom:0}
.setting:hover{background:color-mix(in srgb,var(--fg) 5%,transparent)}
.setting:focus-within{background:color-mix(in srgb,var(--accent) 10%,transparent);
box-shadow:inset 0 0 0 calc(1 * var(--u)) color-mix(in srgb,var(--accent) 45%,transparent)}
.setting .name{color:var(--fg);font-weight:500;flex:0 0 calc(170 * var(--u))}
.setting .control{display:flex;align-items:center;gap:calc(6 * var(--u));flex:0 1 auto}
.setting .help{flex:1 1 calc(220 * var(--u));min-width:0}
.setting .control>input,.setting .control>select{width:18em}
.setting .control>textarea{width:calc(430 * var(--u));min-height:calc(140 * var(--u));
font-family:ui-monospace,monospace;white-space:pre;resize:vertical}
.setting .control>textarea.code{min-height:calc(300 * var(--u))}
/* A body or a runner gets the row to itself and the full width: it is the text
   read and edited most, and a long line belongs on one screen. */
.setting.stacked .control{flex:1 1 100%}
.setting.stacked .control>textarea{width:100%}
.setting .control>input.text.narrow{width:7em}
.setting .control>input.text.wide{width:26em}
.setting .toggle{display:inline-flex;align-items:center;gap:calc(7 * var(--u));cursor:pointer}
.setting .toggle input{width:auto;margin:0}
.setting .help{color:var(--muted);font-size:calc(11 * var(--u));display:flex;flex-direction:column;
align-items:flex-start;gap:calc(4 * var(--u));flex:1 1 calc(220 * var(--u));min-width:0}
.setting .help button{font-size:calc(11 * var(--u));padding:calc(2 * var(--u)) calc(8 * var(--u))}
input.text{font:inherit;color:var(--fg);background:var(--bg);border:calc(1 * var(--u)) solid var(--line);
border-radius:calc(6 * var(--u));padding:calc(5 * var(--u)) calc(7 * var(--u))}
input.text.wide{width:calc(420 * var(--u))}
input.text.narrow{width:calc(120 * var(--u))}
input.text.mid{width:calc(260 * var(--u))}
textarea.text{font:inherit;color:var(--fg);background:var(--bg);border:calc(1 * var(--u)) solid var(--line);
border-radius:calc(6 * var(--u));padding:calc(5 * var(--u)) calc(7 * var(--u))}
.row{display:flex;gap:calc(6 * var(--u));align-items:center;flex-wrap:wrap;margin-bottom:calc(6 * var(--u))}
.row .label{min-width:calc(150 * var(--u))}
.row .index{min-width:calc(150 * var(--u));color:var(--muted);font-size:calc(12 * var(--u))}
.hint{color:var(--muted);font-size:calc(12 * var(--u))}
.error,.err{color:var(--error)}
input.invalid,select.invalid,textarea.invalid{border-color:var(--error);color:var(--error)}
.warn{color:var(--warn)}
.override select{font:inherit;color:var(--fg);background:var(--bg);border:calc(1 * var(--u)) solid var(--line);
border-radius:calc(6 * var(--u));padding:calc(4 * var(--u)) calc(6 * var(--u))}
details{border:calc(1 * var(--u)) solid var(--line);border-radius:calc(6 * var(--u));padding:calc(4 * var(--u)) calc(10 * var(--u));margin-bottom:calc(8 * var(--u))}
details summary{cursor:pointer;color:var(--muted);font-size:calc(12 * var(--u))}
details pre{border:0;background:none;padding:calc(6 * var(--u)) 0;margin:0}
.modal{position:fixed;inset:0;background:rgba(0,0,0,.45);display:flex;align-items:center;
justify-content:center}
.modal .box{background:var(--panel);border:calc(1 * var(--u)) solid var(--line);border-radius:calc(10 * var(--u));
padding:calc(16 * var(--u)) calc(18 * var(--u));max-width:calc(520 * var(--u));box-shadow:0 calc(20 * var(--u)) calc(50 * var(--u)) rgba(0,0,0,.4)}
.modal .box h2{margin:0 0 calc(8 * var(--u));font-size:calc(14 * var(--u))}
.modal .box .path{font-family:ui-monospace,monospace;font-size:calc(12 * var(--u));word-break:break-all;
margin-bottom:calc(12 * var(--u))}
.modal .box .row{justify-content:flex-end}
#toast{position:fixed;right:calc(14 * var(--u));bottom:calc(14 * var(--u));background:var(--panel);border:calc(1 * var(--u)) solid var(--line);
border-radius:calc(8 * var(--u));padding:calc(8 * var(--u)) calc(12 * var(--u));max-width:calc(420 * var(--u));visibility:hidden;z-index:10}
#toast[data-kind=error]{border-color:var(--error)}

/* A narrow viewport (a small window, or a surface reporting a larger device
   scale than the layout expects) must still lay out readably. */
"#;

/// The page script.
///
/// Everything mutable lives in `state`; a poll replaces `state.snapshot` and
/// patches the DOM, and only a change of `shape()` (tab, selection, detail tab,
/// form epoch) rebuilds it.
pub const JS: &str = r##""use strict";
/* The token arrives in the document that a redeemed ticket served, in a meta
   tag, and goes out as a header on every request. It is in no URL, no cookie and
   no command line, so neither another local user reading `ps` nor another origin
   sending a request can use it. */
const TOKEN = (document.querySelector('meta[name="trayscripter-token"]') || {}).content || "";
const POLL_MS = 1000;

/* A page served for one prompt (the browser fallback) answers only that prompt:
   its id is in the URL, and the page never polls a snapshot. */
const confirmParam = Number(new URLSearchParams(location.search).get("confirm")) || 0;

/* Everything mutable lives here. The DOM is a function of this state, and every
   pane is patched in place: a region is replaced only when what it shows
   changed, and never while it holds the reader's caret or selection. */
const state = {
  snapshot: null,
  tab: "plugins",
  selection: null,          // {kind:"enabled", id} | {kind:"disabled", path}
  detailTab: "status",
  form: null,               // draft configuration while editing
  // Which environment of the draft the Environments tab shows; index 0 is the
  // default entry.
  envSelection: 0,
  // The name being typed for that entry, kept in the state rather than in the
  // DOM so a poll cannot reset it: {index, name}.
  envNameDraft: null,
  overrideDirs: [],         // command-line plugin directories
  formError: null,
  variableDrafts: {},       // plugin id -> {name: value}
  openDetails: {},          // key -> open
  pluginLogFilter: "",
  globalLogFilter: "",
  history: null,            // {text, lines, truncated} | {error}
  historyLoaded: false,
  historyLoading: false,
  preview: null,            // {url, width, height}
  previewError: null,
  status: "",
  error: "",
  confirmRemove: null,
  logPinned: true,
  sources: {},              // plugin id -> {state:"loading"} | {state:"ready", text, truncated}
  edit: null,               // the rename draft of the selected plugin
  // {plugin, tab} from the page URL, applied to the first snapshot: a menu row
  // that reports problems opens the window on that plugin's diagnostics.
  deepLink: (() => {
    const query = new URLSearchParams(location.search);
    const plugin = query.get("plugin");
    return plugin ? { plugin, tab: query.get("tab") || "diagnostics" } : null;
  })(),
  // The prompt an external URL is waiting on. A window gets it from the
  // snapshot; a browser page gets it from the URL and asks for it directly.
  confirmId: confirmParam,
  // The prompt was opened from this page (`Add plugin…`/`Add package…`), so
  // answering it returns here instead of showing a tab's "done" card.
  confirmInPage: false,
  confirmSummary: null,
  confirmBody: null,        // {id, text} once the code arrived
  confirmName: null,        // {id, value, valid, taken, checking, timer}
  confirmLoading: null,     // the id whose code is being fetched
  confirmError: null,
  confirmDone: null         // {accept} once this page answered its prompt
};

const LEVELS = ["trace", "debug", "info", "warn", "error"];


/* Labels and help for the settings rows, mirroring the previous window. The
   last element names the platforms a row applies to; a row without one shows
   everywhere. A surface choice, an executable bit or a bash path means nothing
   on the other systems, so they are not offered there. */
const SETTINGS_FIELDS = [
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
const ENVIRONMENT_FIELDS = [
  ["script", "Environment body", "code",
    "starts a plugin or bash= action; {script} {args} {shebang} {command} {launcher} {cwd} {path}; :raw disables quoting", null, null],
  ["command", "Environment runner", "area",
    "argv templates separated by ; tried in order; {launcher} is the script; empty runs the launcher directly", null, null],
  ["path", "Environment PATH", "wide",
    "directories prepended to PATH for scripts; ; on Windows, : elsewhere", null, null],
  ["action_uses_environment", "bash= actions use the environment", "toggle",
    "off shows the two action fields", null, null],
  ["action_script", "Action body", "code",
    "used when the toggle is off; empty inherits the environment body", null, ["@actions"]],
  ["action_command", "Action runner", "area",
    "used when the toggle is off; empty inherits the environment runner", null, ["@actions"]]
];

/* The presentation pair is global: one window style for every environment. */
const PRESENTATION_FIELDS = [
  ["presentation_command", "Presentation command", "wide",
    "shell line; must contain {launcher}; an osascript line runs the presentation body as AppleScript", null, null],
  ["presentation_script", "Presentation body", "code",
    "what the window runs; {run} is the full environment command line", null, null]
];

/* A body that hands the environment line to the window's shell. */
const SHELL_PRESENTATION_BODY = "#!/bin/sh\nexec {run:raw}\n";
const BATCH_PRESENTATION_BODY = "@echo off\n{run:raw}\n";
/* Terminal.app takes a command as input to its login shell, so the window is
   opened, its shell waited for, and only then the command sent. The wait is
   bounded so a shell that never settles still gets it. */
const TERMINAL_APP_BODY = `on run
  set target to {run}
  tell application "Terminal"
    activate
    set t to do script ""
    set waited to 0
    repeat while (busy of t) and waited < 150
      delay 0.1
      set waited to waited + 1
    end repeat
    do script target in t
  end tell
end run
`;

/* The platform's own templates, so Default is a real reset. */
function launchDefaults() {
  const snapshot = state.snapshot;
  return (snapshot && snapshot.launch_defaults) || {
    environment_command: "", environment_script: "",
    presentation_command: "", presentation_script: ""
  };
}

/* Named by what they do, because that is what the fields hold: the same three
   templates, filled in for a place a script can run. Each names the script in
   the form the place that runs it can read — a path for this machine, a mount
   for a container, the script itself for a host that cannot read this disk. */
function environmentPresets() {
  const defaults = launchDefaults();
  const body = defaults.environment_script;
  const fill = (command, path, script) => ({
    command,
    script: script === undefined ? body : script,
    path
  });
  // A body that names the script in the form the place reads: the distro sees
  // this disk under /mnt, the container sees the plugin directory at /w, and a
  // remote host sees only what arrives on stdin.
  return [
    { label: "Default", fields: fill(defaults.environment_command, "") },
    { label: "MSYS2 — bash and Unix tools from C:/msys64", platforms: ["windows"],
      fields: fill("C:/msys64/usr/bin/bash.exe {launcher}", "C:/msys64/usr/bin") },
    { label: "Git for Windows — bash and Unix tools from Git", platforms: ["windows"],
      fields: fill("\"C:/Program Files/Git/bin/bash.exe\" {launcher}", "C:/Program Files/Git/usr/bin") },
    { label: "Cygwin — bash and Unix tools from C:/cygwin64", platforms: ["windows"],
      fields: fill("C:/cygwin64/bin/bash.exe {launcher}", "C:/cygwin64/bin") },
    { label: "WSL2 — scripts run in the default distro", platforms: ["windows"],
      fields: fill("wsl -- sh {launcher_posix}", "",
        "#!/bin/sh\nexec {shebang} {script_posix} {args}\n") },
    { label: "Docker — scripts run in a container", platforms: null,
      fields: fill(platformName() === "windows"
        ? "docker run --rm -v {launcher_dir:slash}:/l:ro -v {cwd:slash}:/w -w /w alpine sh /l/{launcher_name}"
        : "docker run --rm -v {launcher_dir}:/l:ro -v {cwd}:/w -w /w alpine sh /l/{launcher_name}",
        "", "#!/bin/sh\nexec sh ./{script_name} {args}\n") },
    { label: "SSH — scripts run on a remote host", platforms: null,
      fields: fill("ssh user@host sh {stdin}", "", "{script_body}") },
    { label: "PuTTY — scripts run on a remote host", platforms: ["windows"],
      fields: fill("plink user@host sh {stdin}", "", "{script_body}") }
  ];
}

/* Named by the window they open. A value of null means the shell body above. */
function presentationPresets() {
  const defaults = launchDefaults();
  const entry = (label, platforms, command, script) => ({
    label, platforms, fields: {
      presentation_command: command,
      presentation_script: script === undefined ? SHELL_PRESENTATION_BODY : script
    }
  });
  return [
    { label: "Default", fields: {
      presentation_command: defaults.presentation_command,
      presentation_script: defaults.presentation_script
    } },
    entry("Terminal.app — waits for its shell, then runs the action", ["macos"],
      "osascript {launcher}", TERMINAL_APP_BODY),
    entry("kitty — tab in a running instance, else a new window", ["linux", "macos"],
      "kitten @ launch --type=tab {launcher} 2>/dev/null || kitty --detach {launcher}"),
    entry("Ghostty — new window", ["linux"], "ghostty -e {launcher}"),
    entry("Ghostty — new window (macOS)", ["macos"], "open -na Ghostty.app --args -e {launcher}"),
    entry("WezTerm — new window", ["linux", "macos"], "wezterm start -- {launcher}"),
    entry("Alacritty — new window", ["linux", "macos"], "alacritty -e {launcher}"),
    entry("GNOME Terminal — new window", ["linux"], "gnome-terminal -- {launcher}"),
    entry("Konsole — new window", ["linux"], "konsole -e {launcher}"),
    entry("foot — new window", ["linux"], "foot {launcher}"),
    entry("xterm — new window", ["linux"], "xterm -e {launcher}"),
    entry("Windows Terminal — new window", ["windows"],
      "wt -d {cwd} cmd /c {launcher}", BATCH_PRESENTATION_BODY)
  ];
}

function platformName() {
  return (state.snapshot && state.snapshot.platform) || "";
}

/* A row names the platforms it applies to, and `@`-prefixed entries are
   conditions on the environment being edited rather than platforms: the action
   templates exist only while actions may use their own environment. */
function rowVisible(platforms, environment) {
  if (!platforms) return true;
  return platforms.every((entry) => entry === "@actions"
    ? !environment || !environment.action_uses_environment
    : entry === platformName());
}

/* The preset that matches `target`, or null when a field was edited by hand. */
function matchingPreset(presets, target) {
  if (!target) return null;
  return presets.find((preset) => Object.keys(preset.fields)
    .every((key) => String(target[key] === undefined ? "" : target[key]) === preset.fields[key])) || null;
}

/* The presets that mean something on this machine. */
function visiblePresets(presets) {
  return presets.filter((preset) => !preset.platforms || preset.platforms.includes(platformName()));
}

function presetRow(title, presets, target) {
  const row = el("div", "setting");
  row.append(el("label", "name", title));
  const control = el("span", "control");
  const select = el("select");
  select.id = "preset-" + title.toLowerCase();
  const chosen = matchingPreset(presets, target);
  for (const preset of presets) {
    const node = el("option", null, preset.label);
    node.value = preset.label;
    if (chosen && chosen.label === preset.label) node.selected = true;
    select.append(node);
  }
  if (!chosen) {
    const custom = el("option", null, "Custom");
    custom.value = "";
    custom.selected = true;
    select.append(custom);
  }
  control.append(select);
  control.append(button("Apply", () => {
    const preset = presets.find(entry => entry.label === select.value);
    if (preset) applyFields(target, preset.fields);
  }, { disabled: false }));
  row.append(control);
  row.append(el("span", "help", chosen ? "" : "edited by hand"));
  return row;
}

/* Write every field of a preset into `target`: a whole environment pair, or the
   presentation pair of the form. */
function applyFields(target, fields) {
  if (!target) return;
  for (const key of Object.keys(fields)) target[key] = fields[key];
  render(true);
}

function $(selector, root) { return (root || document).querySelector(selector); }
function $$(selector, root) { return Array.from((root || document).querySelectorAll(selector)); }

function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function button(label, onclick, options) {
  const node = el("button", "action", label);
  node.type = "button";
  if (options && options.disabled) node.disabled = true;
  node.onclick = async () => {
    node.disabled = true;
    try {
      await onclick();
    } catch (e) {
      state.formError = null;
      toast(e.message, "error");
    }
    node.disabled = Boolean(options && options.disabled);
  };
  return node;
}

function toast(message, kind) {
  const node = $("#toast");
  if (!node) return;
  node.textContent = message;
  node.dataset.kind = kind || "ok";
  node.style.visibility = "visible";
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { node.style.visibility = "hidden"; }, 4000);
}

/* How long a status sentence stays on screen. It says what just happened, and
   the answer that caused it carries the same sentence the app logged, so the
   line and the log agree. */
const STATUS_MS = 10000;
let statusTimer = 0;

function setStatus(message) {
  state.status = message || "";
  clearTimeout(statusTimer);
  if (state.status) {
    statusTimer = setTimeout(() => {
      state.status = "";
      render();
    }, STATUS_MS);
  }
}

async function rpc(request) {
  const response = await fetch("rpc", {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Trayscripter-Token": TOKEN },
    body: JSON.stringify(request)
  });
  const body = await response.json();
  if (body.type === "error") throw new Error(body.message);
  return body;
}

/* Any request clears the stale status line, the way the previous window's
   send() did. */
async function send(request) {
  setStatus("");
  state.error = "";
  const body = await rpc(request);
  return body;
}

/* ---------- formatting, mirrored from the previous window ---------- */

function formatInterval(seconds) {
  if (seconds < 1) return Math.max(1, Math.round(seconds * 1000)) + "ms";
  return formatDuration(Math.round(seconds));
}

function formatDuration(seconds) {
  const total = Math.max(0, Math.round(seconds));
  if (total < 60) return total + "s";
  if (total < 3600) {
    const rest = total % 60;
    return rest ? Math.floor(total / 60) + "m" + rest + "s" : Math.floor(total / 60) + "m";
  }
  const minutes = Math.floor((total % 3600) / 60);
  return minutes ? Math.floor(total / 3600) + "h" + minutes + "m" : Math.floor(total / 3600) + "h";
}

function formatAge(ms) {
  if (!ms) return "never";
  return formatDuration((Date.now() - ms) / 1000) + " ago";
}

function formatUntil(ms) {
  if (!ms) return "not scheduled";
  return "in " + formatDuration((ms - Date.now()) / 1000);
}

function formatLog(entry) {
  return entry.time + " " + String(entry.level) + " " + entry.target + " " + entry.message;
}

function matches(filter, line) {
  return !filter || line.toLowerCase().includes(filter.toLowerCase());
}

function metadataTitle(plugin) {
  return plugin.metadata.title || plugin.name();
}

function formatParam(value) {
  return typeof value === "string" ? value : JSON.stringify(value);
}

function paramsText(params) {
  return Object.keys(params || {}).sort().map((key) => key + "=" + formatParam(params[key]))
    .join(" ");
}

function lineText(line) {
  const params = paramsText(line.params);
  return params ? line.title + " | " + params : line.title;
}

function outputTree(output) {
  if (!output) return "No parsed output";
  const lines = (output.header || []).map((line) => "header: " + lineText(line));
  const walk = (items, depth) => {
    for (const item of items || []) {
      const pad = "  ".repeat(depth);
      if (item.separator) lines.push(pad + "---");
      else if (item.line) lines.push(pad + lineText(item.line));
      if (item.children) walk(item.children, depth + 1);
    }
  };
  walk(output.body, 0);
  return lines.length ? lines.join("\n") : "no lines";
}

function runStatus(run) {
  return run && run.status !== null && run.status !== undefined ? String(run.status) : "terminated";
}

/* ---------- regions ---------- */

/* The page is built once and then patched. Everything that shows data is a
   region: a node replaced only when what it shows actually changed, and never
   while it holds the reader's caret, an open dropdown or a text selection. A
   poll that brings news somewhere else therefore leaves every scroll position,
   every draft and every open disclosure exactly where it was. */
const regions = new Map();
const ui = { tab: "", shell: null, parts: {}, confirmShell: false };
let replacements = 0;
let forced = false;

/* What a node shows, as one string: the value a region compares to decide
   whether it has to be replaced at all. */
function signature(node) {
  const parts = [];
  const walk = (item) => {
    if (!item || item.nodeType !== 1) return;
    parts.push(item.tagName, item.id || "", item.className || "");
    // `attributes` is a NamedNodeMap in a browser, so it is read as a list of
    // attribute nodes rather than as an object.
    for (const attribute of Array.from(item.attributes || [])) {
      parts.push(attribute.name + "=" + attribute.value);
    }
    for (const key of Object.keys(item.dataset || {}).sort()) {
      parts.push("d:" + key + "=" + item.dataset[key]);
    }
    if (item.title) parts.push("t=" + item.title);
    if (item.value !== undefined) parts.push("v=" + item.value);
    if (item.checked !== undefined) parts.push("c=" + String(item.checked));
    if (item.selected !== undefined) parts.push("s=" + String(item.selected));
    if (item.open !== undefined) parts.push("o=" + String(item.open));
    const children = item.children || [];
    // Only a leaf carries its own text: a parent reports its descendants'.
    if (!children.length) parts.push("x=" + (item.textContent === undefined ? "" : item.textContent));
    for (const child of children) walk(child);
  };
  walk(node);
  return parts.join("|");
}

/* Whether replacing `node` would take something out from under the reader. A
   button is not that: the reader clicked it, and it is replaced with its pane. */
function holdsReaderInput(node) {
  const active = document.activeElement;
  if (active && active !== document.body && node.contains && node.contains(active)
    && (active.tagName === "INPUT" || active.tagName === "TEXTAREA" || active.tagName === "SELECT")) {
    return true;
  }
  const selection = window.getSelection();
  if (selection && !selection.isCollapsed && String(selection).length > 0
    && selection.anchorNode && node.contains && node.contains(selection.anchorNode)) {
    return true;
  }
  return false;
}

/* Fill `parent` with the pane `create` builds, replacing what is there only when
   it differs. Returns whether it replaced anything.
   
   A pane's view is built on every poll, so it must be idempotent: it may seed a
   draft or start a cached request, but it must not depend on being the node that
   is kept. */
function region(parent, id, create) {
  const node = create();
  const mark = signature(node);
  const kept = regions.get(id);
  if (kept && kept.node.parentNode === parent) {
    if (kept.mark === mark) return false;
    if (!forced && holdsReaderInput(kept.node)) return false;
    parent.replaceChild(node, kept.node);
  } else {
    parent.append(node);
  }
  regions.set(id, { mark, node });
  replacements += 1;
  return true;
}

/* A region's DOM was written in place: tell it what is now on screen, so the next
   poll does not replace the pane for a change it already shows. */
function syncRegion(id) {
  const kept = regions.get(id);
  if (kept) kept.mark = signature(kept.node);
}

function applySnapshot(snapshot) {
  state.snapshot = snapshot;
  state.overrideDirs = snapshot.plugin_dir_override || [];
  // A prompt takes the page over until it is answered. The body is asked for
  // separately, and only once per prompt.
  state.confirmSummary = snapshot.confirmation || null;
  if (state.confirmSummary
    && (!state.confirmBody || state.confirmBody.id !== state.confirmSummary.id)) {
    state.confirmBody = null;
    state.confirmError = null;
    state.confirmName = null;
    seedConfirmName(state.confirmSummary);
  }
  if (state.deepLink) {
    const wanted = state.deepLink;
    state.deepLink = null;
    if ((snapshot.plugins || []).some((plugin) => plugin.id === wanted.plugin)) {
      state.tab = "plugins";
      state.selection = { kind: "enabled", id: wanted.plugin };
      const tabs = ["status", "output", "source", "info", "variables"];
      state.detailTab = tabs.includes(wanted.tab) ? wanted.tab : "status";
    }
  }
  if (state.selection) {
    const found = state.selection.kind === "enabled"
      ? snapshot.plugins.some((plugin) => plugin.id === state.selection.id)
      : snapshot.disabled_plugins.some((plugin) => plugin.path === state.selection.path);
    if (!found) state.selection = null;
  }
  if (state.form === null && (state.tab === "settings" || state.tab === "environments")) {
    state.form = draftFrom(snapshot.config);
  }
  if (state.form) {
    // A poll can bring a shorter list than the draft had; the selection must
    // stay inside it.
    const count = (state.form.environments || []).length;
    if (!(state.envSelection >= 0 && state.envSelection < count)) state.envSelection = 0;
  }
  document.title = state.tab + " | trayscripter " + snapshot.version;
}

async function loadHistory() {
  // A poll can ask again before the answer arrives; one request is enough.
  if (state.historyLoading) return;
  state.historyLoading = true;
  try {
    const body = await send({ type: "log_history" });
    state.history = { text: body.text, lines: body.lines, truncated: body.truncated };
  } catch (e) {
    state.history = { error: e.message };
  }
  state.historyLoading = false;
  state.historyLoaded = true;
}

async function poll() {
  try {
    const body = await rpc({ type: "snapshot" });
    state.error = "";
    applySnapshot(body.snapshot);
  } catch (e) {
    state.error = "cannot reach trayscripter: " + e.message;
  }
  render();
}

function draftFrom(config) {
  return JSON.parse(JSON.stringify(config));
}

/* ---------- the confirmation of an external URL command ---------- */

/* The prompt's code, fetched once per prompt: a snapshot carries only the
   summary, because the code can be a megabyte. */
function loadConfirmation(id) {
  if (state.confirmLoading === id || state.confirmBody) return;
  state.confirmLoading = id;
  send({ type: "confirmation", id }).then((body) => {
    state.confirmLoading = null;
    if (!body.confirmation) return;   // still being fetched
    state.confirmSummary = body.confirmation.summary;
    state.confirmBody = { id, text: body.confirmation.body, files: body.confirmation.files || [] };
    seedConfirmName(body.confirmation.summary);
    // The pane is being built when this was asked for from one, so it is
    // rebuilt after the build returns.
    setTimeout(() => render(true), 0);
  }).catch((e) => {
    state.confirmLoading = null;
    state.confirmError = e.message;
    setTimeout(() => render(true), 0);
  });
}

/* The browser fallback's own poll: there is no snapshot to poll, only the
   prompt the URL named. */
async function pollConfirm() {
  if (state.confirmDone || state.confirmError) return;
  let body;
  try {
    body = await rpc({ type: "confirmation", id: state.confirmId });
  } catch (e) {
    state.confirmError = e.message;
    render(true);
    return;
  }
  if (!body.confirmation) return;
  const confirmation = body.confirmation;
  const same = state.confirmBody && state.confirmBody.id === state.confirmId
    && state.confirmBody.text === confirmation.body
    && state.confirmSummary && state.confirmSummary.id === confirmation.summary.id;
  state.confirmSummary = confirmation.summary;
  state.confirmBody = { id: state.confirmId, text: confirmation.body, files: confirmation.files || [] };
  seedConfirmName(confirmation.summary);
  // A poll every half second must not take the caret out of the name field.
  if (!same) render(true);
}

/* The name the reader is typing, seeded from the prompt once. */
function seedConfirmName(summary) {
  if (!summary) return;
  if (state.confirmName && state.confirmName.id === summary.id) return;
  state.confirmName = {
    id: summary.id,
    value: summary.name,
    valid: true,
    taken: Boolean(summary.overwrite),
    checking: false,
    timer: null
  };
}

/* The extensions a single-file plugin is written with. A name without one is a
   package, which is a directory (src/package.rs, SCRIPT_EXTENSIONS). */
function isScriptName(name) {
  return /\.(sh|bash|zsh|py|rb|js|ts|mjs|pl|php|swift)$/i.test(String(name || ""));
}

/* Ask whether the typed name is one the writer would take, and whether a
   plugin already sits there. The verdict is written into the pane in place: a
   re-render would take the caret out of the field being typed in. */
function checkConfirmName() {
  const name = state.confirmName;
  if (!name) return;
  const summary = state.confirmSummary;
  name.checking = true;
  updateConfirmName();
  send({
    type: "plugin_name",
    name: name.value,
    ephemeral: Boolean(summary && summary.kind === "ephemeral"),
    // A package is a directory, whose name rule is the installer's, not a
    // script's: spaces and parentheses are fine there and refused here.
    package: Boolean(summary) && !isScriptName(name.value)
  }).then((body) => {
    name.checking = false;
    name.valid = Boolean(body.valid);
    name.taken = Boolean(body.taken);
    updateConfirmName();
  }).catch((e) => {
    name.checking = false;
    toast(e.message, "error");
    updateConfirmName();
  });
}

function updateConfirmName() {
  const name = state.confirmName;
  const hint = document.getElementById("confirm-name-hint");
  if (name && hint) {
    if (!name.valid) {
      hint.className = "hint err";
      hint.textContent = "a file name may hold letters, digits, dot, dash and underscore, and may not start with a dot";
    } else if (name.taken) {
      hint.className = "hint err";
      hint.textContent = "a plugin named " + name.value + " is already here and will be replaced";
    } else {
      hint.className = "hint";
      hint.textContent = "";
    }
  }
  const go = document.getElementById("confirm-go");
  if (go) go.disabled = confirmDisabled();
}

/* Why the button that accepts a prompt is not available. */
function confirmDisabled() {
  const summary = state.confirmSummary;
  if (!summary || summary.preparing || state.confirmBody === null) return true;
  const name = state.confirmName;
  if (summary.kind !== "variables" && name && (!name.valid || name.checking)) return true;
  return false;
}

/* Answer the prompt. In a window the page it interrupted comes back; in a
   browser tab there is nothing left to show. The answer carries the sentence
   the app logged, so the status line and the log agree. */
async function resolveConfirmation(accept) {
  const id = state.confirmId || (state.confirmSummary && state.confirmSummary.id) || 0;
  const box = document.getElementById("confirm-always");
  let body;
  try {
    body = await send({
      type: "resolve_confirmation",
      id,
      accept,
      name: state.confirmName ? state.confirmName.value : null,
      always_allow: Boolean(box && box.checked)
    });
  } catch (e) {
    state.confirmError = e.message;
    // The window keeps the sentence after the prompt is gone; a browser tab has
    // nowhere else to put it than the prompt's own pane.
    if (!state.confirmId || state.confirmInPage) {
      state.error = e.message;
      forgetInPagePrompt();
    }
    render(true);
    return;
  }
  const message = body.message || (accept ? "done" : "cancelled");
  state.confirmSummary = null;
  state.confirmBody = null;
  state.confirmName = null;
  state.confirmLoading = null;
  if (state.confirmId && !state.confirmInPage) {
    // A browser tab for one prompt has nothing else to show.
    state.confirmDone = { accept, message };
    render(true);
    return;
  }
  // The prompt was opened from this page, or in the window: it is gone and the
  // plugin list comes back.
  forgetInPagePrompt();
  setStatus(message);
  await poll();
}

/* Answering a prompt the page opened itself returns to the page, not to a
   browser tab's "done" card, so the prompt state is dropped while the poll
   keeps running. */
function forgetInPagePrompt() {
  state.confirmInPage = false;
  state.confirmId = null;
  state.confirmSummary = null;
  state.confirmBody = null;
  state.confirmLoading = null;
}

/* The prompt itself: what it does, the warnings, the name, the whole source,
   then the buttons. The page scrolls; the source is not a box inside it. */
function confirmationView() {
  const wrap = el("div");
  wrap.style.cssText = "padding:calc(12 * var(--u)) calc(16 * var(--u));max-width:calc(900 * var(--u))";
  if (state.confirmDone) {
    wrap.append(el("h3", null, "Done"));
    wrap.append(el("div", state.confirmDone.accept ? "ok" : "hint", state.confirmDone.message));
    wrap.append(el("div", "hint", "You can close this tab."));
    return wrap;
  }
  if (state.confirmError) {
    wrap.append(el("div", "err", state.confirmError));
    return wrap;
  }
  const summary = state.confirmSummary;
  if (!summary) {
    // The browser page was served before the prompt's summary arrived.
    wrap.append(el("div", "hint", "Fetching the plugin…"));
    return wrap;
  }
  const head = el("div", "detail-head");
  head.append(el("h2", null, summary.kind === "variables"
    ? "Run " + (summary.name || summary.plugin) + " with variables?"
    : summary.kind === "ephemeral" ? "Run an ephemeral plugin?" : "Install a plugin?"));
  head.append(el("div", "path", summary.source || "the code came with the link"));
  wrap.append(head);
  for (const warning of summary.warnings || []) wrap.append(el("div", "err", warning));

  if (summary.kind === "variables") {
    const table = el("table");
    const headRow = el("tr");
    headRow.append(el("th", null, "Variable"), el("th", null, "Value"));
    table.append(headRow);
    const variables = summary.variables || {};
    for (const name of Object.keys(variables).sort()) {
      const row = el("tr");
      row.append(el("td", null, name), el("td", null, String(variables[name])));
      table.append(row);
    }
    wrap.append(table);
  } else {
    const row = el("div", "row");
    row.append(el("span", "label", "name"));
    const input = document.createElement("input");
    input.type = "text";
    input.id = "confirm-name";
    input.className = "text mid";
    input.value = state.confirmName ? state.confirmName.value : summary.name;
    input.oninput = () => {
      seedConfirmName(summary);
      state.confirmName.value = input.value;
      clearTimeout(state.confirmName.timer);
      state.confirmName.checking = true;
      updateConfirmName();
      state.confirmName.timer = setTimeout(checkConfirmName, 200);
    };
    row.append(input);
    const hint = el("div", "hint");
    hint.id = "confirm-name-hint";
    row.append(hint);
    wrap.append(row);
  }

  const files = (state.confirmBody && state.confirmBody.files) || [];
  if (summary.kind === "variables") {
    // A variables prompt carries no code: the answer to its request is what
    // tells the pane the prompt is ready to answer.
    if (state.confirmBody === null) loadConfirmation(summary.id);
  } else if (summary.preparing || state.confirmBody === null) {
    wrap.append(el("div", "hint", "Fetching the plugin…"));
    if (!summary.preparing) loadConfirmation(summary.id);
  } else {
    if (summary.danger) {
      const danger = el("div", "confirm-danger",
        (summary.warnings || []).filter((warning) => warning.indexOf("is not text") >= 0)[0]
          || "This package ships files that are not text or images.");
      danger.id = "confirm-danger";
      wrap.append(danger);
    }
    if ((summary.files || []).length > 1) {
      const table = el("table", "file-list");
      table.id = "confirm-files";
      const headRow = el("tr");
      headRow.append(el("th", null, "File"), el("th", null, "Size"), el("th", null, "Kind"));
      table.append(headRow);
      for (const file of summary.files) {
        const row = el("tr");
        row.append(el("td", null, file.path),
          el("td", null, humanBytes(file.bytes)),
          el("td", null, file.kind));
        table.append(row);
      }
      wrap.append(table);
    }
    // One block per readable file, and a picture where there is one.
    for (const file of files) {
      if (file.image) {
        const picture = document.createElement("img");
        picture.className = "preview";
        picture.src = file.image;
        picture.alt = file.path;
        const frame = el("div", "preview-box");
        frame.append(picture);
        wrap.append(el("div", "hint", file.path), frame);
      }
      if (file.text !== null && file.text !== undefined) {
        wrap.append(el("div", "hint", file.path + (file.truncated ? " (first 16 KiB)" : "")));
        const source = el("pre", "confirm-source");
        source.id = "confirm-source";
        source.textContent = file.text;
        wrap.append(source);
      }
    }
    if (!files.length && state.confirmBody.text) {
      const source = el("pre", "confirm-source");
      source.id = "confirm-source";
      source.textContent = state.confirmBody.text;
      wrap.append(source);
    }
  }

  if (summary.kind === "variables") {
    const row = el("div", "row");
    const label = el("label", "toggle");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.id = "confirm-always";
    label.append(box, el("span", null, "Always allow variables for this plugin"));
    row.append(label);
    wrap.append(row);
  }

  const actions = el("div", "detail-actions");
  actions.append(button("Cancel", () => resolveConfirmation(false)));
  const go = button(summary.kind === "variables" ? "Run" : "Install", () => resolveConfirmation(true));
  go.id = "confirm-go";
  go.disabled = confirmDisabled();
  actions.append(go);
  wrap.append(actions);
  // The name check and the readiness of the source are known after this pane
  // was built; the hint and the button catch up once it is in the document.
  setTimeout(updateConfirmName, 0);
  return wrap;
}

/* ---------- render ---------- */

const SCROLL_IDS = ["plugin-list", "detail-body", "settings", "environment-list", "environment-body", "log-pane"];

function captureView() {
  const focus = document.activeElement;
  const saved = { focus: null, scroll: {}, details: {}, tab: state.tab };
  if (focus && focus.id && (focus.tagName === "INPUT" || focus.tagName === "SELECT"
    || focus.tagName === "TEXTAREA" || focus.tagName === "BUTTON")) {
    saved.focus = {
      id: focus.id,
      start: focus.selectionStart === undefined ? null : focus.selectionStart,
      end: focus.selectionEnd === undefined ? null : focus.selectionEnd,
      scrollTop: focus.scrollTop,
      scrollLeft: focus.scrollLeft
    };
    saved.focusTag = focus.tagName;
  }
  for (const id of SCROLL_IDS) {
    const node = document.getElementById(id);
    if (node) saved.scroll[id] = node.scrollTop;
  }
  // A log line is long and its pane scrolls both ways; a rebuild every second
  // must not throw the reader back to the start of it.
  saved.pres = $$(".detail-body pre").map((node) => [node.scrollTop, node.scrollLeft]);
  for (const node of $$("details[data-detail]")) {
    state.openDetails[node.dataset.detail] = node.open;
  }
  return saved;
}

function restoreView(saved) {
  // A tab switch starts at the top; only a rebuild of the same tab keeps the
  // reader where they were.
  const sameTab = saved.tab === state.tab;
  // Focusing an element scrolls it into view, which would undo the reader's
  // scroll position on every rebuild: the restore happens afterwards.
  let again = null;
  if (saved.focus) {
    again = document.getElementById(saved.focus.id);
    if (again) {
      again.focus({ preventScroll: true });
      if (saved.focus.start !== null && again.setSelectionRange) {
        try { again.setSelectionRange(saved.focus.start, saved.focus.end); } catch (e) { /* select */ }
      }
    }
  }
  // A collapsed disclosure makes its pane shorter, and a scroll offset set while
  // it is closed is clamped to that shorter height: open them first.
  for (const node of $$("details[data-detail]")) {
    if (state.openDetails[node.dataset.detail]) node.open = true;
  }
  for (const id of SCROLL_IDS) {
    const node = document.getElementById(id);
    if (!node) continue;
    if (sameTab && saved.scroll[id] !== undefined) node.scrollTop = saved.scroll[id];
    if (id === "log-pane" && state.logPinned) node.scrollTop = node.scrollHeight;
  }
  if (sameTab && saved.pres) {
    $$(".detail-body pre").forEach((node, index) => {
      const kept = saved.pres[index];
      if (!kept) return;
      node.scrollTop = kept[0];
      node.scrollLeft = kept[1];
    });
  }
  // A body being edited scrolls inside itself too, and the rebuilt box starts
  // at its first line unless the position is put back.
  if (again && saved.focus.scrollTop !== undefined) {
    again.scrollTop = saved.focus.scrollTop;
    again.scrollLeft = saved.focus.scrollLeft;
  }
}

function render(force) {
  applyScaleCorrection();
  // `force` replaces a pane even when it holds the caret: a control that has
  // just been used knows its own edit is over.
  forced = Boolean(force);
  const saved = captureView();
  replacements = 0;
  build();
  if (replacements) restoreView(saved);
}

function build() {
  const app = $("#app");
  // The placeholder the page starts with says only that the first snapshot is
  // on its way; it must not survive it.
  const loading = document.getElementById("loading");
  if (loading) loading.remove();
  if (state.confirmSummary || state.confirmId) {
    // A prompt takes over the page: the tab bar and the toolbars are not
    // rendered, so the reader answers it or cancels it.
    buildConfirmationShell(app);
    updateMessages();
    region(ui.main, "confirmation", confirmationView);
    return;
  }
  if (ui.confirmShell) {
    // The prompt is over: the page it interrupted comes back.
    ui.confirmShell = false;
    ui.tab = "";
    ui.shell = null;
    ui.parts = {};
    ui.main = null;
    ui.overlay = null;
    regions.clear();
    app.replaceChildren();
  }
  ensureSkeleton(app);
  for (const tab of ui.nav.children) {
    tab.setAttribute("aria-selected", String(state.tab === tab.id.slice(4)));
  }
  updateMessages();
  updateMain();
  region(ui.overlay, "dialog", () => state.confirmRemove ? removeDialog() : el("div"));
}

/* The prompt's own frame: a brand line, the messages, and the view. */
function buildConfirmationShell(app) {
  if (ui.confirmShell) return;
  ui.confirmShell = true;
  ui.tab = "";
  ui.shell = null;
  ui.parts = {};
  const header = el("header");
  header.append(el("span", "brand", "trayscripter"));
  ui.messages = el("div", "messages");
  ui.messages.id = "messages";
  ui.messageMark = "";
  ui.main = el("main", "pane");
  ui.overlay = el("div");
  const toastNode = el("div");
  toastNode.id = "toast";
  app.replaceChildren(header, ui.messages, ui.main, ui.overlay, toastNode);
}

/* The frame of the page: a tab bar, a line of messages, the tab itself, the
   dialog and the toast. Created once, so nothing here is rebuilt by a poll. */
function ensureSkeleton(app) {
  if (ui.main) return;
  const header = el("header");
  header.append(el("span", "brand", "trayscripter"));
  ui.nav = el("nav");
  for (const [name, label] of [["plugins", "Plugins"], ["environments", "Environments"], ["settings", "Settings"], ["logs", "Logs"]]) {
    const tab = el("button", null, label);
    tab.type = "button";
    tab.id = "tab-" + name;
    tab.onclick = () => {
      state.tab = name;
      if ((name === "settings" || name === "environments") && state.form === null && state.snapshot) {
        state.form = draftFrom(state.snapshot.config);
      }
      render(true);
    };
    ui.nav.append(tab);
  }
  header.append(ui.nav, el("div", "spacer"));
  header.append(button("Refresh all", async () => {
    const body = await send({ type: "refresh_all" });
    setStatus(body.message);
    await poll();
  }));
  ui.messages = el("div", "messages");
  ui.messages.id = "messages";
  ui.messageMark = "";
  ui.main = el("main");
  ui.overlay = el("div");
  const toastNode = el("div");
  toastNode.id = "toast";
  app.append(header, ui.messages, ui.main, ui.overlay, toastNode);
}

/* The status line is one line of text, so it is compared and rewritten in place
   rather than treated as a pane of its own. */
function updateMessages() {
  const lines = [];
  if (state.error) lines.push(["err", state.error]);
  if (state.status) lines.push(["ok", state.status]);
  const mark = lines.map(([kind, text]) => kind + ":" + text).join("\n");
  if (mark === ui.messageMark) return;
  ui.messageMark = mark;
  ui.messages.replaceChildren(...lines.map(([kind, text]) => el("div", kind, text)));
  replacements += 1;
}

/* The shell of the current tab, built when the reader switches to it; the panes
   inside it are refreshed on every poll. */
function updateMain() {
  if (state.tab !== ui.tab) {
    ui.tab = state.tab;
    ui.parts = {};
    ui.shell = state.tab === "plugins" ? pluginsView()
      : state.tab === "environments" ? environmentsView()
      : state.tab === "logs" ? logsView()
      : el("div");
    ui.main.replaceChildren(ui.shell);
    replacements += 1;
  }
  refreshTab();
}

function refreshTab() {
  if (state.tab === "plugins") return refreshPlugins();
  if (state.tab === "environments") return refreshEnvironments();
  if (state.tab === "logs") return refreshLogs();
  return region(ui.main, "settings", settingsView);
}

/* ---------- plugins tab ---------- */

/* A byte count a reader can judge: the prompt lists files, and "412 KiB" says
   more about what is being installed than a number of digits. */
function humanBytes(bytes) {
  const size = Number(bytes) || 0;
  if (size < 1024) return size + " B";
  if (size < 1024 * 1024) return Math.round(size / 1024) + " KiB";
  return (size / (1024 * 1024)).toFixed(1) + " MiB";
}

/* What adding a plugin did: a prompt to answer, or a sentence to show. */
async function afterAdd(reply) {
  if (reply && reply.type === "confirming") {
    // The prompt lives in the page, so the page asks for it rather than
    // waiting for its poll: the reader is already looking here.
    state.confirmInPage = true;
    state.confirmId = reply.id;
    state.confirmSummary = null;
    state.confirmBody = null;
    state.confirmDone = null;
    state.confirmError = null;
    loadConfirmation(reply.id);
    return;
  }
  setStatus(reply && reply.message);
  await poll();
}

function pluginsView() {
  const wrap = el("div");
  wrap.style.cssText = "display:flex;flex-direction:column;flex:1;min-height:0";

  const toolbar = el("div", "toolbar");
  toolbar.append(button("Add plugin…", async () => {
    const body = await send({ type: "pick_file" });
    if (!body.path) return;
    const added = await send({ type: "add_plugin", path: body.path });
    await afterAdd(added);
  }));
  toolbar.append(button("Add package…", async () => {
    const body = await send({ type: "pick_directory" });
    if (!body.path) return;
    const added = await send({ type: "add_plugin", path: body.path });
    await afterAdd(added);
  }));
  toolbar.append(button("Reload plugins", async () => {
    const body = await send({ type: "reload_plugins" });
    setStatus(body.message);
    await poll();
  }));
  toolbar.append(button("Refresh all", async () => {
    const body = await send({ type: "refresh_all" });
    setStatus(body.message);
    await poll();
  }));
  wrap.append(toolbar);

  const split = el("div", "split");
  const list = el("aside");
  list.id = "plugin-list";
  split.append(list);
  wrap.append(split);
  ui.parts.pluginList = list;
  ui.parts.pluginSplit = split;
  return wrap;
}

function refreshPlugins() {
  let changed = region(ui.parts.pluginList, "plugin-rows", pluginRows);
  changed = region(ui.parts.pluginSplit, "plugin-detail", detailView) || changed;
  return changed;
}

/* A plugin's state as the list shows it: an error glyph when the last run
   failed, a warning glyph when the parser reported diagnostics, a dot while it
   runs. */
function pluginStatus(plugin) {
  const diagnostics = (plugin.output && plugin.output.diagnostics) || [];
  if (plugin.error) return { glyph: "\u2715", className: "marker error", title: "the last run failed" };
  if (diagnostics.length) {
    return {
      glyph: "\u26a0",
      className: "marker warning",
      title: diagnostics.length + (diagnostics.length === 1 ? " diagnostic" : " diagnostics")
    };
  }
  if (plugin.running) return { glyph: "*", className: "marker", title: "running" };
  return { glyph: " ", className: "marker", title: "" };
}

function pluginRows() {
  const box = el("div");
  if (!state.snapshot) return box;
  const rows = state.snapshot.plugins.map((plugin) => {
    const status = pluginStatus(plugin);
    const row = el("button", "item");
    row.type = "button";
    row.id = "plugin-row-" + plugin.id;
    if (status.title) row.title = status.title;
    row.setAttribute("aria-selected", String(Boolean(state.selection
      && state.selection.kind === "enabled" && state.selection.id === plugin.id)));
    row.append(el("span", status.className, status.glyph));
    row.append(el("span", null, plugin.name()));
    if (plugin.interval_secs) row.append(el("span", "interval", " (" + formatInterval(plugin.interval_secs) + ")"));
    row.onclick = () => {
      state.selection = { kind: "enabled", id: plugin.id };
      state.detailTab = "status";
      state.preview = null;
      state.previewError = null;
      render(true);
    };
    return row;
  });
  if (!rows.length) box.append(el("div", "empty", "No plugins found."));
  box.append(...rows);
  const disabled = state.snapshot.disabled_plugins || [];
  if (disabled.length) {
    box.append(el("div", "group", "Disabled"));
    for (const plugin of disabled) {
      const row = el("button", "item", plugin.name());
      row.type = "button";
      row.id = "disabled-row-" + plugin.path;
      row.setAttribute("aria-selected", String(Boolean(state.selection
        && state.selection.kind === "disabled" && state.selection.path === plugin.path)));
      row.onclick = () => {
        state.selection = { kind: "disabled", path: plugin.path };
        state.preview = null;
        render(true);
      };
      box.append(row);
    }
  }
  return box;
}

function selectedPlugin() {
  if (!state.selection || !state.snapshot) return null;
  if (state.selection.kind === "enabled") {
    return state.snapshot.plugins.find((plugin) => plugin.id === state.selection.id) || null;
  }
  return state.snapshot.disabled_plugins.find((plugin) => plugin.path === state.selection.path) || null;
}

function detailView() {
  const selection = state.selection;
  if (!selection) {
    const empty = el("section", "detail");
    empty.append(el("div", "detail-body", "Select a plugin."));
    return empty;
  }
  const plugin = selectedPlugin();
  if (!plugin) {
    const gone = el("section", "detail");
    gone.append(el("div", "detail-body", "This plugin is no longer in the list. Select it again."));
    return gone;
  }

  const section = el("section", "detail");
  const head = el("div", "detail-head");
  head.append(el("h2", null, selection.kind === "disabled" ? plugin.name() : metadataTitle(plugin)));
  head.append(el("div", "path", selection.kind === "disabled" ? selection.path : plugin.display_path()));
  section.append(head);

  if (selection.kind === "disabled") {
    const actions = el("div", "detail-actions");
    actions.append(button("Enable", async () => {
      const body = await send({ type: "set_plugin_enabled", path: selection.path, enabled: true });
      state.selection = null;
      setStatus(body.message);
      await poll();
    }));
    actions.append(button("Remove", () => {
      state.confirmRemove = { path: selection.path, key: plugin.name_part };
      render(true);
    }));
    section.append(actions);
    return section;
  }

  const actions = el("div", "detail-actions");
  actions.append(button("Restart", async () => {
    const body = await send({ type: "restart", plugin: plugin.id });
    setStatus(body.message);
    await poll();
  }));
  actions.append(button("Remove", () => {
    state.confirmRemove = { path: plugin.display_path(), key: plugin.name_part };
    render(true);
  }));
  actions.append(button("Preview tray", async () => {
    try {
      const body = await send({ type: "preview", plugin: plugin.id });
      if (state.preview) URL.revokeObjectURL(state.preview.url);
      state.preview = {
        url: URL.createObjectURL(new Blob([new Uint8Array(body.png)], { type: "image/png" })),
        width: body.width,
        height: body.height
      };
      state.previewError = null;
    } catch (e) {
      if (state.preview) URL.revokeObjectURL(state.preview.url);
      state.preview = null;
      state.previewError = e.message;
    }
    render(true);
  }));
  section.append(actions);

  if (state.previewError) {
    const holder = el("div", "detail-head");
    holder.append(el("div", "err", state.previewError));
    section.append(holder);
  }
  if (state.preview) {
    const image = el("img", "preview");
    image.src = state.preview.url;
    image.alt = "tray icon preview";
    // Twice its pixel size, as the previous window drew it.
    image.width = state.preview.width * 2;
    image.height = state.preview.height * 2;
    image.style.width = state.preview.width * 2 + "px";
    image.style.height = state.preview.height * 2 + "px";
    const box = el("div", "preview-box");
    box.append(image);
    const holder = el("div", "detail-head");
    holder.append(box);
    section.append(holder);
  }

  const declared = (plugin.metadata.variables || []).length > 0;
  if (state.detailTab === "variables" && !declared) state.detailTab = "status";
  const tabs = el("div", "detail-tabs");
  for (const [key, label] of [["status", "Status"], ["output", "Output & logs"],
    ["source", "Source"], ["info", "Info"], ["variables", "Variables"]]) {
    if (key === "variables" && !declared) continue;
    const tab = el("button", "tab", label);
    tab.type = "button";
    tab.id = "detail-tab-" + key;
    tab.setAttribute("aria-selected", String(state.detailTab === key));
    tab.onclick = () => { state.detailTab = key; render(true); };
    tabs.append(tab);
  }
  section.append(tabs);

  const body = el("div", "detail-body");
  body.id = "detail-body";
  const pane = el("div", "pane");
  if (state.detailTab === "status") pane.append(statusView(plugin));
  if (state.detailTab === "output") pane.append(outputView(plugin));
  if (state.detailTab === "source") pane.append(sourceView(plugin));
  if (state.detailTab === "info") pane.append(infoView(plugin));
  if (state.detailTab === "variables") pane.append(variablesView(plugin));
  body.append(pane);
  section.append(body);
  return section;
}

function grid(rows) {
  const list = el("dl", "grid");
  for (const [label, value] of rows) {
    list.append(el("dt", null, label));
    list.append(el("dd", null, value === undefined || value === null ? "" : String(value)));
  }
  return list;
}

function statusView(plugin) {
  const box = el("div");
  box.append(environmentSelect(plugin));
  box.append(editForm(plugin));
  box.append(grid([
    ["title", metadataTitle(plugin)],
    ["version", plugin.metadata.version],
    ["author", plugin.metadata.author],
    ["entry", plugin.entry()],
    ["display path", plugin.display_path()],
    ["root", plugin.root()],
    ["running", plugin.running ? "yes" : "no"],
    ["next due", formatUntil(plugin.next_due_ms)],
    ["last updated", formatAge(plugin.last_updated_ms)],
    ["last run", plugin.last_run ? plugin.last_run.reason + " (status " + runStatus(plugin.last_run) + ")" : "never"],
    ["last error", plugin.error ? plugin.error.message : "none"]
  ]));
  if (plugin.schedule) {
    if ((plugin.schedule_errors || []).length) {
      box.append(el("div", "warn", "invalid schedule entries are ignored"));
      for (const error of plugin.schedule_errors) box.append(el("pre", null, error));
    } else {
      box.append(el("div", "hint", "cron schedule"));
    }
    box.append(el("pre", null, plugin.schedule));
  }
  const details = el("details");
  details.dataset.detail = "environment:" + plugin.id;
  details.append(el("summary", null, "Effective environment"));
  details.append(el("pre", "tall", Object.entries(plugin.environment || {})
    .map(([key, value]) => key + "=" + value).join("\n")));
  box.append(details);
  return box;
}

/// Where this plugin's script runs: the choice applies as soon as it is made,
/// like the enabled switch, and the page's draft follows it.
function environmentSelect(plugin) {
  const name = ((state.snapshot.config.plugin_environments) || {})[plugin.name_part] || "";
  const environment = (state.snapshot.config.environments || [])
    .find((entry) => entry.name.toLowerCase() === name.toLowerCase());
  const select = el("select");
  select.id = "plugin-environment";
  for (const [value, label] of [["", "Default"]].concat(
    (state.snapshot.config.environments || [])
      .filter((entry) => entry.name.toLowerCase() !== "default")
      .map((entry) => [entry.name, entry.name]))) {
    const option = el("option", null, label);
    option.value = value;
    if (value === (environment ? environment.name : "")) option.selected = true;
    select.append(option);
  }
  select.onchange = async () => {
    const body = await send({
      type: "set_plugin_environment",
      plugin: plugin.id,
      environment: select.value || null
    });
    if (state.form) {
      state.form.plugin_environments = state.form.plugin_environments || {};
      if (select.value) state.form.plugin_environments[plugin.name_part] = select.value;
      else delete state.form.plugin_environments[plugin.name_part];
    }
    // An unchanged choice changes nothing, so there is nothing to report.
    if (body.message) setStatus(body.message);
    await poll();
  };
  const row = el("div", "row");
  row.append(el("span", "label", "environment"), select);
  row.append(el("span", "hint", "where this plugin's script runs; its bash= actions follow it unless the environment gives them their own"));
  return row;
}

/// The rename draft of the selected plugin, kept across the one-second
/// rebuild so typing survives a poll.
function editDraft(plugin) {
  if (!state.edit || state.edit.id !== plugin.id) {
    state.edit = {
      id: plugin.id,
      name: plugin.name_part,
      interval: plugin.interval_part,
      enabled: plugin.enabled
    };
  }
  return state.edit;
}

/// The parts of a plugin file name the window edits. Saving renames the file,
/// which is what changes the interval, the name and the enabled state.
function editForm(plugin) {
  const box = el("div", "edit");
  const draft = editDraft(plugin);
  const row = (label, control) => {
    const line = el("div", "row");
    line.append(el("span", "label", label), control);
    return line;
  };
  const name = el("input", "text mid");
  name.id = "edit-name";
  name.value = draft.name;
  name.oninput = () => { draft.name = name.value; };
  box.append(row("name", name));

  const interval = el("input", "text mid");
  interval.id = "edit-interval";
  interval.placeholder = "1m, 30s, 1h or empty";
  interval.value = draft.interval;
  interval.oninput = () => { draft.interval = interval.value; };
  box.append(row("interval", interval));
  box.append(el("div", "hint", "The name and the interval are rewritten into the file name; the plugin keeps its extension."));

  const enabled = el("input");
  enabled.type = "checkbox";
  enabled.id = "edit-enabled";
  enabled.checked = draft.enabled;
  enabled.onchange = () => { draft.enabled = enabled.checked; };
  const toggle = el("label", "toggle");
  toggle.append(enabled, el("span", null, "enabled"));
  box.append(row("state", toggle));

  box.append(button("Save name and state", async () => {
    try {
      const body = await send({
        type: "edit_plugin",
        path: plugin.display_path(),
        name: draft.name,
        interval: draft.interval,
        enabled: draft.enabled
      });
      if (state.form && state.form.plugin_environments && body.name
        && body.name !== plugin.name_part) {
        const value = state.form.plugin_environments[plugin.name_part];
        delete state.form.plugin_environments[plugin.name_part];
        if (value) state.form.plugin_environments[body.name] = value;
      }
      state.detailTab = "status";
      state.edit = null;
      state.selection = null;
      setStatus(body.message);
      await poll();
    } catch (e) {
      state.error = e.message;
      render(true);
    }
  }));
  return box;
}

function outputView(plugin) {
  const box = el("div");
  const diagnostics = (plugin.output && plugin.output.diagnostics) || [];
  box.append(el("h3", null, "Script output"));
  const run = plugin.last_run;
  if (!run) {
    box.append(el("div", "hint", "No run yet"));
  } else {
    box.append(el("div", "hint", "status " + runStatus(run)));
    if (run.timed_out) box.append(el("div", "err", "timed out"));
    if (run.stdout_truncated) box.append(el("div", "warn", "stdout truncated"));
    box.append(el("div", "hint", "stdout"));
    box.append(numberedOutput(run.stdout || "", diagnostics));
    box.append(el("div", "hint", "stderr"));
    box.append(el("pre", null, run.stderr || ""));
  }
  // A diagnostic names a line of the output, so it belongs next to it.
  if (diagnostics.length) {
    box.append(el("h3", null, "Diagnostics"));
    box.append(diagnosticsTable(diagnostics));
  }
  box.append(el("h3", null, "Parsed output"));
  box.append(el("pre", "tall", outputTree(plugin.output)));

  box.append(el("h3", null, "Plugin logs"));
  const filter = el("input", "text mid");
  filter.id = "plugin-log-filter";
  filter.placeholder = "substring";
  filter.value = state.pluginLogFilter;
  filter.oninput = () => { state.pluginLogFilter = filter.value; };
  box.append(filter);
  const entries = plugin.logs || [];
  let text;
  if (!entries.length) text = "No plugin logs";
  else {
    const lines = entries.map(formatLog).filter((line) => matches(state.pluginLogFilter, line));
    text = lines.length ? lines.join("\n") : "No plugin logs match the filter";
  }
  box.append(el("pre", "tall", text));
  return box;
}

function numberedOutput(text, diagnostics) {
  const marked = new Set();
  for (const diagnostic of diagnostics || []) {
    if (diagnostic.line > 0) marked.add(diagnostic.line);
  }
  const pre = el("pre", "code");
  const lines = text.split("\n");
  if (lines.length && lines[lines.length - 1] === "") lines.pop();
  lines.forEach((line, index) => {
    const row = el("span", "src" + (marked.has(index + 1) ? " warn-line" : ""));
    row.append(el("span", "ln", String(index + 1)));
    row.append(el("span", "src-text", line === "" ? " " : line));
    pre.append(row);
  });
  if (!lines.length) pre.append(el("span", "hint", "(no output)"));
  return pre;
}

function diagnosticsTable(diagnostics) {
  const table = el("table");
  const head = el("tr");
  head.append(el("th", null, "line"), el("th", null, "severity"), el("th", null, "message"));
  table.append(head);
  for (const diagnostic of diagnostics) {
    const row = el("tr");
    row.append(el("td", null, String(diagnostic.line)),
      el("td", null, diagnostic.severity),
      el("td", null, diagnostic.message));
    table.append(row);
  }
  return table;
}

function sourceView(plugin) {
  const box = el("div");
  const cached = state.sources[plugin.id];
  if (!cached) {
    state.sources[plugin.id] = { state: "loading" };
    send({ type: "plugin_source", plugin: plugin.id }).then((body) => {
      state.sources[plugin.id] = { state: "ready", text: body.text, truncated: body.truncated };
      render(true);
    }).catch((error) => {
      state.sources[plugin.id] = { state: "error", error: error.message };
      render(true);
    });
    box.append(el("div", "hint", "Loading " + plugin.entry() + "…"));
    return box;
  }
  if (cached.state === "loading") {
    box.append(el("div", "hint", "Loading " + plugin.entry() + "…"));
    return box;
  }
  if (cached.state === "error") {
    box.append(el("div", "err", cached.error));
    return box;
  }
  box.append(el("div", "hint", plugin.entry() + (cached.truncated ? " (first 256 KiB)" : "")));
  box.append(el("pre", "tall", cached.text));
  box.append(button("Reload", () => {
    delete state.sources[plugin.id];
    render(true);
  }));
  return box;
}

function infoView(plugin) {
  const box = el("div");
  box.append(grid([
    ["id", plugin.id],
    ["name", plugin.name()],
    ["description", plugin.metadata.description],
    ["about url", plugin.metadata.about_url],
    ["dependencies", plugin.metadata.dependencies],
    ["plugin type", plugin.metadata.plugin_type],
    ["schedule", plugin.schedule],
    ["run in bash", String(plugin.metadata.run_in_bash)],
    ["refresh on open", String(plugin.metadata.refresh_on_open)],
    ["always visible", String(plugin.metadata.always_visible)],
    ["drop types", (plugin.metadata.droptypes || []).join(", ") || "—"],
    ["renderer", plugin.rendering
      ? plugin.rendering.renderer + " — " + plugin.rendering.reason
      : "not drawn yet"]
  ]));
  const variables = plugin.metadata.variables || [];
  if (variables.length) {
    box.append(el("h3", null, "Variables"));
    const table = el("table");
    const head = el("tr");
    head.append(el("th", null, "name"), el("th", null, "type"), el("th", null, "default"),
      el("th", null, "description"));
    table.append(head);
    for (const variable of variables) {
      const row = el("tr");
      row.append(el("td", null, variable.name), el("td", null, String(variable.kind)),
        el("td", null, variable.default), el("td", null, variable.description));
      table.append(row);
    }
    box.append(table);
  }
  return box;
}

/** Draft values of a plugin's variables. Kept while the page is open, so
    switching detail tabs does not discard an edit. */
function variableDraft(plugin) {
  if (!state.variableDrafts[plugin.id]) {
    const values = {};
    for (const variable of plugin.metadata.variables || []) {
      const saved = plugin.variables ? plugin.variables[variable.name] : undefined;
      values[variable.name] = saved === undefined ? variable.default || "" : String(saved);
    }
    state.variableDrafts[plugin.id] = values;
  }
  return state.variableDrafts[plugin.id];
}

function variablesView(plugin) {
  const box = el("div");
  box.append(el("div", "hint", "Values are written to the plugin's vars file."));
  const values = variableDraft(plugin);
  let invalid = [];
  for (const variable of plugin.metadata.variables || []) {
    const row = el("div", "row");
    const name = "variable-" + plugin.id + "-" + variable.name;
    const label = el("span", "label", variable.name);
    row.append(label);
    const kind = String(variable.kind).toLowerCase();
    const value = values[variable.name] === undefined ? "" : values[variable.name];
    let input;
    if (kind === "boolean") {
      input = el("input");
      input.type = "checkbox";
      input.id = name;
      input.checked = value.trim().toLowerCase() === "true";
      input.onchange = () => { values[variable.name] = input.checked ? "true" : "false"; };
    } else if (kind === "select" && (variable.options || []).length) {
      input = el("select");
      input.id = name;
      for (const option of variable.options) {
        const node = el("option", null, option);
        node.value = option;
        if (value === option) node.selected = true;
        input.append(node);
      }
      input.onchange = () => { values[variable.name] = input.value; };
    } else {
      input = el("input", "text mid");
      input.id = name;
      input.value = value;
      input.addEventListener("input", () => { values[variable.name] = input.value; });
    }
    if (kind === "number" && !(value.trim() !== "" && Number.isFinite(Number(value)))) {
      invalid.push(variable.name);
      input.classList.add("invalid");
    }
    row.append(input);
    if (variable.description) row.append(el("span", "hint", variable.description));
    box.append(row);
  }
  const actions = el("div", "row");
  actions.append(button("Save variables", async () => {
    const bad = invalid.length ? invalid : [];
    if (bad.length) throw new Error("not a number: " + bad.join(", "));
    for (const variable of plugin.metadata.variables || []) {
      if (String(variable.kind).toLowerCase() !== "number") continue;
      const value = String(values[variable.name] || "").trim();
      if (!(value !== "" && Number.isFinite(Number(value)))) throw new Error(variable.name + " is not a number");
    }
    const body = await send({ type: "save_variables", plugin: plugin.id, values });
    state.variableDrafts[plugin.id] = null;
    setStatus(body.message);
    await poll();
  }, { disabled: invalid.length > 0 }));
  actions.append(button("Revert", () => {
    state.variableDrafts[plugin.id] = null;
    render(true);
  }));
  box.append(actions);
  if (invalid.length) box.append(el("div", "err", "Fix the invalid values before saving"));
  return box;
}

function removeDialog() {
  const overlay = el("div", "modal");
  const box = el("div", "box");
  box.append(el("h2", null, "Remove plugin"));
  box.append(el("div", null, "This permanently deletes the file or bundle:"));
  box.append(el("div", "path", state.confirmRemove.path));
  const row = el("div", "row");
  row.append(button("Cancel", () => { state.confirmRemove = null; render(true); }));
  row.append(button("Remove and delete file", async () => {
    const { path, key } = state.confirmRemove;
    const body = await send({ type: "remove_plugin", path });
    if (state.form && state.form.plugin_environments) {
      delete state.form.plugin_environments[key];
    }
    state.confirmRemove = null;
    state.selection = null;
    setStatus(body.message);
    await poll();
  }));
  box.append(row);
  overlay.append(box);
  return overlay;
}

/* ---------- environments tab ---------- */

/* A mapping value as compared: trimmed, lowercased, "" for the default. */
function envNameOf(value) {
  const text = String(value || "").trim().toLowerCase();
  return text === "default" ? "" : text;
}

/* Every plugin the snapshot knows, with its mapping key and whether it is
   disabled. */
function pluginKeys() {
  return (state.snapshot.plugins || []).map((plugin) => ({
    name: plugin.name(), key: plugin.name_part, disabled: false
  })).concat((state.snapshot.disabled_plugins || []).map((plugin) => ({
    name: plugin.name(), key: plugin.name_part, disabled: true
  })));
}

/* A name no entry has yet, so a new environment is usable before it is named. */
function nextEnvironmentName(environments) {
  for (let number = environments.length + 1; ; number += 1) {
    const candidate = "environment " + number;
    if (!environments.some((entry) => entry.name.toLowerCase() === candidate)) return candidate;
  }
}

function environmentsView() {
  const wrap = el("div");
  wrap.style.cssText = "display:flex;flex-direction:column;flex:1;min-height:0";

  const toolbar = el("div", "toolbar");
  toolbar.append(button("Add environment", () => {
    const form = state.form;
    if (!form) return;
    form.environments = form.environments || [];
    const base = form.environments[0] || {};
    form.environments.push({
      name: nextEnvironmentName(form.environments),
      command: base.command,
      script: base.script,
      path: base.path,
      vars: (base.vars || []).slice(),
      action_uses_environment: base.action_uses_environment,
      action_command: base.action_command,
      action_script: base.action_script
    });
    state.envSelection = form.environments.length - 1;
    state.envNameDraft = null;
    render(true);
  }));
  wrap.append(toolbar);

  const split = el("div", "split");
  const list = el("aside");
  list.id = "environment-list";
  split.append(list);
  wrap.append(split);
  ui.parts.environmentList = list;
  ui.parts.environmentSplit = split;
  return wrap;
}

function refreshEnvironments() {
  let changed = region(ui.parts.environmentList, "environment-rows", environmentRows);
  changed = region(ui.parts.environmentSplit, "environment-detail", environmentDetail) || changed;
  return changed;
}

function environmentRows() {
  const box = el("div");
  const environments = (state.form && state.form.environments) || [];
  for (const [index, environment] of environments.entries()) {
    const row = el("button", "item");
    row.type = "button";
    row.id = "environment-row-" + index;
    row.setAttribute("aria-selected", String(state.envSelection === index));
    row.append(el("span", null, environment.name));
    // The default entry is the one every unmapped plugin runs in.
    if (index === 0) row.append(el("span", "interval", " (default)"));
    row.onclick = () => {
      state.envSelection = index;
      render(true);
    };
    box.append(row);
  }
  return box;
}

function environmentDetail() {
  const section = el("section", "detail");
  const body = el("div", "detail-body");
  body.id = "environment-body";
  section.append(body);
  const form = state.form;
  const environment = form && form.environments ? form.environments[state.envSelection] : null;
  if (!environment) {
    body.append(el("div", "hint", "Waiting for the application…"));
    return section;
  }
  const pane = el("div", "pane wide");
  pane.append(el("h2", null, environment.name));
  if (state.envSelection === 0) {
    pane.append(el("div", "hint",
      "The default environment. Every plugin runs here unless it chooses another, and it cannot be deleted."));
    const row = el("div", "row");
    row.append(el("span", "label", "name"), el("span", null, "Default"));
    pane.append(row);
  } else {
    // The name is typed into a draft of its own: a poll must not reset it, and
    // only a committed name reaches the configuration.
    if (!state.envNameDraft || state.envNameDraft.index !== state.envSelection) {
      state.envNameDraft = { index: state.envSelection, name: environment.name };
    }
    const draft = state.envNameDraft;
    const row = el("div", "row");
    const input = el("input", "text mid");
    input.id = "environment-name";
    input.value = draft.name;
    input.oninput = () => { draft.name = input.value; };
    // Every mapping that pointed at the old name follows the committed one.
    input.onchange = () => {
      const target = form.environments[state.envSelection];
      const next = draft.name.trim();
      if (!next || next === target.name) {
        draft.name = target.name;
        input.value = target.name;
        return;
      }
      const previous = target.name;
      target.name = next;
      draft.name = next;
      form.plugin_environments = form.plugin_environments || {};
      for (const key of Object.keys(form.plugin_environments)) {
        if (form.plugin_environments[key] === previous) form.plugin_environments[key] = next;
      }
      render(true);
    };
    row.append(el("span", "label", "name"), input);
    row.append(button("Delete", () => {
      const deleted = form.environments[state.envSelection].name;
      form.environments.splice(state.envSelection, 1);
      form.plugin_environments = form.plugin_environments || {};
      for (const key of Object.keys(form.plugin_environments)) {
        if (form.plugin_environments[key] === deleted) delete form.plugin_environments[key];
      }
      state.envSelection = 0;
      state.envNameDraft = null;
      render(true);
    }));
    pane.append(row);
  }
  pane.append(presetRow("Environment", visiblePresets(environmentPresets()), environment));
  environmentFields(pane, environment);
  pane.append(environmentVars(environment));
  pane.append(environmentUsers(environment));
  applySection(pane);
  body.append(pane);
  return section;
}

/* The six rows of one environment: the pair, the path, and the action pair. */
function environmentFields(pane, environment) {
  for (const [key, label, kind, description, options, platforms] of ENVIRONMENT_FIELDS) {
    if (!rowVisible(platforms, environment)) continue;
    settingRow(pane, environment, key, label, kind, description, options);
  }
}

/* The variables this environment exports, on top of the built-in set. */
function environmentVars(environment) {
  const box = el("div");
  box.append(el("h3", null, "Environment variables"));
  box.append(el("div", "hint",
    "Exported to every script this environment runs. Names use letters, digits and underscores; the value is used literally."));
  if (!environment.vars) environment.vars = [];
  const table = el("table", "vars");
  table.id = "environment-vars";
  const head = el("tr");
  head.append(el("th", null, "Name"), el("th", null, "Value"), el("th", null, ""));
  table.append(head);
  for (const [index, variable] of environment.vars.entries()) {
    const row = el("tr");
    const name = el("input", "text mid");
    name.value = variable.name || "";
    name.placeholder = "NAME";
    name.oninput = () => { variable.name = name.value; };
    const value = el("input", "text wide");
    value.value = variable.value || "";
    value.oninput = () => { variable.value = value.value; };
    row.append(el("td", null, name), el("td", null, value));
    row.append(el("td", null, button("Remove", () => {
      environment.vars.splice(index, 1);
      render(true);
    })));
    table.append(row);
  }
  box.append(table);
  box.append(button("Add variable", () => {
    environment.vars.push({ name: "", value: "" });
    render(true);
  }));
  return box;
}

/* Which plugins the draft maps here, and which mappings name a plugin that is
   not in the list any more. */
function environmentUsers(environment) {
  const box = el("div");
  box.append(el("h3", null, "Plugins using this environment"));
  const form = state.form;
  const mappings = (form && form.plugin_environments) || {};
  const wanted = envNameOf(environment.name);
  const known = new Set();
  const rows = [];
  for (const entry of pluginKeys()) {
    known.add(entry.key);
    if (envNameOf(mappings[entry.key]) !== wanted) continue;
    rows.push(el("div", null, entry.name + (entry.disabled ? " (disabled)" : "")));
  }
  for (const key of Object.keys(mappings)) {
    if (known.has(key) || envNameOf(mappings[key]) !== wanted) continue;
    rows.push(el("div", null, key + " (not found)"));
  }
  if (!rows.length) box.append(el("div", "hint", "No plugin uses this environment."));
  else box.append(...rows);
  return box;
}

/* ---------- settings tab ---------- */

/* One setting row: its name, its control, then what it does. `target` is the
   object it reads and writes — the draft configuration, or one environment of
   it — so the same rows serve the Settings and Environments tabs. */
function settingRow(wrap, target, key, label, kind, description, options) {
  const row = el("div", "setting");
  // A body or a runner is read and edited far more than a one-line value, so
  // its row gives the box the whole width.
  if (kind === "area" || kind === "code") row.classList.add("stacked");
  // The config key stays discoverable without being the visible name.
  row.title = key;
  const id = "setting-" + key;
  const name = el("label", "name", label);
  name.htmlFor = id;
  row.append(name);

  const control = el("span", "control");
  const value = target[key];
  let input;
  if (kind === "toggle") {
    // The checkbox carries its own text, so it reads as one sentence.
    const toggle = el("label", "toggle");
    input = el("input");
    input.type = "checkbox";
    input.id = id;
    input.checked = Boolean(value);
    input.onchange = () => {
      target[key] = input.checked;
      // The action fields appear and disappear with this switch.
      if (key === "action_uses_environment") render(true);
    };
    toggle.append(input, el("span", null, description || label));
    control.append(toggle);
  } else if (kind === "choice") {
    input = el("select");
    input.id = id;
    for (const choice of options) {
      const node = el("option", null, choice);
      node.value = choice;
      if (String(value).toLowerCase() === choice) node.selected = true;
      input.append(node);
    }
    input.onchange = () => {
      target[key] = input.value;
      render(true);
    };
    control.append(input);
  } else if (kind === "area" || kind === "code") {
    input = el("textarea", "text " + kind);
    input.id = id;
    input.rows = kind === "code" ? 12 : 6;
    input.spellcheck = false;
    input.value = value === undefined || value === null ? "" : value;
    input.oninput = () => { target[key] = input.value; };
    control.append(input);
  } else {
    input = el("input", "text " + kind);
    input.id = id;
    input.value = value === undefined || value === null ? "" : value;
    input.oninput = () => { target[key] = input.value; };
    control.append(input);
  }
  row.append(control);

  const help = el("span", "help");
  // A toggle already carries its sentence beside the box; the row tooltip
  // names the configuration key for everything.
  if (kind !== "toggle") help.textContent = description || "";
  row.append(help);
  wrap.append(row);
  return row;
}

function settingsView() {
  const wrap = el("div");
  wrap.className = "detached";
  wrap.id = "settings";
  wrap.style.cssText = "flex:1;min-height:0;overflow:auto;padding:12px 16px";
  const form = state.form;
  if (!form) {
    wrap.append(el("div", "hint", "Waiting for the application…"));
    return wrap;
  }

  if (state.overrideDirs.length) {
    wrap.append(el("div", "warn", "Command-line plugin directories are authoritative until restart."));
  }

  wrap.append(el("h3", null, "Plugin directories"));
  wrap.append(el("div", "hint", "The first directory is the managed plugin directory."));

  const dirs = form.plugin_dirs || [];
  dirs.forEach((dir, index) => {
    const row = el("div", "row");
    row.append(el("span", "index", index === 0 ? "Managed plugin directory" : "Directory " + (index + 1)));
    const input = el("input", "text wide");
    input.id = "dir-" + index;
    input.value = dir;
    input.oninput = () => { dirs[index] = input.value; };
    row.append(input);
    row.append(button("Browse…", async () => {
      const body = await send({ type: "pick_directory" });
      if (!body.path) return;
      dirs[index] = body.path;
      render(true);
    }));
    row.append(button("Move up", () => {
      if (index === 0) return;
      const [moved] = dirs.splice(index, 1);
      dirs.splice(index - 1, 0, moved);
      render(true);
    }, { disabled: index === 0 }));
    row.append(button("Move down", () => {
      if (index + 1 >= dirs.length) return;
      const [moved] = dirs.splice(index, 1);
      dirs.splice(index + 1, 0, moved);
      render(true);
    }, { disabled: index + 1 >= dirs.length }));
    row.append(button("Remove", () => {
      if (dirs.length <= 1) return;
      dirs.splice(index, 1);
      render(true);
    }, { disabled: dirs.length <= 1 }));
    wrap.append(row);
  });
  const dirActions = el("div", "row");
  dirActions.append(button("Add directory", () => {
    form.plugin_dirs = form.plugin_dirs || [];
    form.plugin_dirs.push("");
    render(true);
  }));
  dirActions.append(button("Open plugin folder", async () => { await send({ type: "open_plugin_folder" }); }));
  wrap.append(dirActions);

  wrap.append(el("h3", null, "Settings"));
  for (const [key, label, kind, description, options, platforms] of SETTINGS_FIELDS) {
    if (!rowVisible(platforms, form)) continue;
    settingRow(wrap, form, key, label, kind, description, options);
  }

  wrap.append(el("h3", null, "Presentation"));
  wrap.append(el("div", "hint",
    "The presentation decides which window shows a terminal action, wrapping whatever environment the plugin runs in. "
    + "A preset fills the pair — editing any field afterwards shows Custom."));
  wrap.append(presetRow("Presentation", visiblePresets(presentationPresets()), form));
  for (const [key, label, kind, description, options, platforms] of PRESENTATION_FIELDS) {
    if (!rowVisible(platforms, form)) continue;
    settingRow(wrap, form, key, label, kind, description, options);
  }

  if (state.snapshot && state.snapshot.rich_unavailable) {
    // Choosing rich must not leave the page silent when the session cannot do
    // it: the menus would arrive native with nothing explaining why.
    wrap.append(el("div", "warn",
      "Rich menus are unavailable in this session: " + state.snapshot.rich_unavailable
      + ". Menus are drawn natively."));
  }
  wrap.append(el("h3", null, "Scale"));
  wrap.append(el("div", "hint", "The tray icons and the rich menu can be scaled to suit the display. Sliders cover 0.25 to 4; the field beside each takes any number."));
  if (state.snapshot && state.snapshot.platform === "linux") {
    // The StatusNotifier host scales every icon into its own slot, so this
    // setting can only decide the resolution behind it.
    wrap.append(el("div", "hint", "On Linux the tray host picks the size it draws: Tray icons sets the resolution the icon is rendered at, so it sharpens the icon rather than making it larger."));
  }
  wrap.append(
    scaleRow(form, "tray_scale", "Tray icons", (v) => {
      form.tray_scale = v;
    }),
    scaleRow(form, "menu_scale", "Rich menu", (v) => {
      form.menu_scale = v;
    }),
    scaleRow(form, "settings_scale", "This page", (v) => {
      form.settings_scale = v;
    }),
  );

  wrap.append(el("h3", null, "Overrides"));
  form.overrides = form.overrides || [];
  form.overrides.forEach((over, index) => {
    const row = el("div", "row override");
    const path = el("input", "text wide");
    path.id = "override-" + index;
    path.placeholder = "**/*.off.sh";
    path.value = over.path;
    path.oninput = () => { over.path = path.value; };
    row.append(path);
    const select = el("select");
    for (const [value, label] of [["inherit", "inherit"], ["enabled", "enabled"], ["disabled", "disabled"]]) {
      const option = el("option", null, label);
      option.value = value;
      select.append(option);
    }
    select.value = over.enabled === null || over.enabled === undefined
      ? "inherit" : over.enabled ? "enabled" : "disabled";
    select.onchange = () => { over.enabled = select.value === "inherit" ? null : select.value === "enabled"; };
    row.append(select);
    row.append(button("Remove", () => {
      const at = form.overrides.indexOf(over);
      if (at >= 0) form.overrides.splice(at, 1);
      render(true);
    }));
    wrap.append(row);
  });
  const overrideActions = el("div", "row");
  overrideActions.append(button("Add override", () => {
    form.overrides.push({ path: "", enabled: null });
    render(true);
  }));
  wrap.append(overrideActions);

  wrap.append(el("h3", null, "URL variables"));
  wrap.append(el("div", "hint", "These plugins may be refreshed with variables from a link without asking again."));
  form.refresh_env_allowed = form.refresh_env_allowed || [];
  if (!form.refresh_env_allowed.length) {
    wrap.append(el("div", "hint", "No plugin is allowed."));
  }
  for (const allowed of form.refresh_env_allowed.slice()) {
    const row = el("div", "row");
    row.append(el("span", "label", allowed));
    row.append(button("Revoke", () => {
      const at = form.refresh_env_allowed.indexOf(allowed);
      if (at >= 0) form.refresh_env_allowed.splice(at, 1);
      render(true);
    }));
    wrap.append(row);
  }

  applySection(wrap);
  return wrap;
}

/* The controls of the draft, at the bottom of the form on both tabs that edit
   it. */
function applySection(wrap) {
  wrap.append(el("h3", null, "Apply"));
  const actions = el("div", "row");
  actions.append(button("Save and reload", saveDraft));
  actions.append(button("Revert from snapshot", revertDraft));
  actions.append(button("Open config folder", async () => { await send({ type: "open_config_folder" }); }));
  wrap.append(actions);
  if (state.formError) wrap.append(el("div", "err", state.formError));
  if (state.snapshot) wrap.append(el("div", "hint", state.snapshot.config_path));
}

/* Save the draft, and put the page back to the snapshot it came from. Both tabs
   that edit the configuration use them. */
async function saveDraft() {
  if (!state.form) return;
  let config;
  try {
    config = configFrom(state.form);
  } catch (e) {
    state.formError = e.message;
    render(true);
    return;
  }
  state.formError = null;
  const body = await send({ type: "save_config", config });
  state.form = null;
  state.envNameDraft = null;
  setStatus(body.message);
  await poll();
}

function revertDraft() {
  state.form = state.snapshot ? draftFrom(state.snapshot.config) : null;
  state.formError = null;
  state.envNameDraft = null;
  render(true);
}

/// A scale setting: a slider over 0.25..4 in 0.05 steps and a field that takes
/// any positive number, kept in step with each other.
function scaleRow(form, key, label, apply, initial) {
  const value = initial !== undefined
    ? initial
    : (form && form[key] !== undefined ? Number(form[key]) : 1);
  const row = el("div", "row scale-row");
  row.append(el("span", "index", label));
  const slider = el("input");
  slider.type = "range";
  slider.min = "0.25";
  slider.max = "4";
  slider.step = "0.05";
  slider.value = String(value);
  slider.id = "scale-" + key;
  const field = el("input", "scale-field");
  field.type = "number";
  field.step = "0.05";
  field.min = "0.01";
  field.value = String(value);
  slider.oninput = () => {
    // Live value in the field; the scale itself waits for the release, or the
    // control would move under the pointer.
    field.value = slider.value;
  };
  slider.onchange = () => {
    field.value = slider.value;
    apply(Number(slider.value));
    render(true);
  };
  field.onchange = () => {
    const next = Number(field.value);
    if (!isFinite(next) || next <= 0) return;
    slider.value = String(Math.min(4, Math.max(0.25, next)));
    apply(next);
    render(true);
  };
  row.append(slider, field);
  return row;
}

/** Strict conversion, as the previous window's form did: a value that is not
    a whole number is refused, not truncated. */
function configFrom(form) {
  const config = JSON.parse(JSON.stringify(form));
  const raw = String(config.timeout_secs).trim();
  if (!/^\d+$/.test(raw)) throw new Error("timeout_secs is not a whole number: " + raw);
  config.timeout_secs = Number(raw);
  const scale = String(config.tray_scale).trim();
  if (!/^\d+(\.\d+)?$/.test(scale) || Number(scale) <= 0) {
    throw new Error("tray_scale must be a positive number: " + scale);
  }
  config.tray_scale = Number(scale);
  config.plugin_dirs = (config.plugin_dirs || []).map((dir) => String(dir).trim()).filter(Boolean);
  if (!config.plugin_dirs.length) {
    const fallback = state.snapshot ? state.snapshot.config.plugin_dirs[0] : "";
    if (!fallback) throw new Error("at least one plugin directory is required");
    config.plugin_dirs = [fallback];
  }
  config.overrides = (config.overrides || []).filter((over) => String(over.path).trim() !== "");
  // The allowance list is part of the draft: the settings tab revokes entries
  // from it, and an older snapshot does not carry it.
  config.refresh_env_allowed = (config.refresh_env_allowed || [])
    .map((name) => String(name).trim())
    .filter(Boolean);
  // A mapping is a name, so it follows the trimmed one and never says
  // "default": an absent entry already means the default.
  config.plugin_environments = config.plugin_environments || {};
  for (const key of Object.keys(config.plugin_environments)) {
    const value = String(config.plugin_environments[key] || "").trim();
    if (!value || value.toLowerCase() === "default") delete config.plugin_environments[key];
    else config.plugin_environments[key] = value;
  }
  config.environments = (config.environments || []).map((env) => ({
    ...env,
    name: String(env.name || "").trim(),
    // A row whose name was never typed is not a variable; the rest reach the
    // file as the strings the model expects.
    vars: (env.vars || [])
      .map((variable) => ({
        name: String(variable.name || "").trim(),
        value: String(variable.value || "")
      }))
      .filter((variable) => variable.name !== "")
  }));
  const seen = new Set();
  config.environments.forEach((env, index) => {
    const key = env.name.toLowerCase();
    // The first entry is the default and is named `Default` by construction;
    // the page never renames it.
    if (index === 0) {
      if (key !== "default") throw new Error("the first environment must be named \"Default\"");
      seen.add(key);
      return;
    }
    if (!env.name) throw new Error("an environment needs a name");
    if (env.name.length > 64) throw new Error("an environment name is too long: " + env.name);
    if (/\p{Cc}/u.test(env.name)) throw new Error("an environment name must not contain control characters: " + env.name);
    if (key === "default") throw new Error("\"Default\" is a reserved environment name");
    if (seen.has(key)) throw new Error("environment names must be unique: " + env.name);
    seen.add(key);
  });
  return config;
}

/* ---------- logs tab ---------- */

function logText() {
  if (!state.snapshot) return "waiting for the application…";
  const lines = [];
  if (state.history && state.history.text) {
    for (const line of state.history.text.split("\n")) {
      if (line && matches(state.globalLogFilter, line)) lines.push(line);
    }
  }
  // `snapshot.logs` is newest first; this run's records follow the earlier
  // runs in time order.
  const entries = (state.snapshot.logs || []).slice().reverse();
  lines.push(...entries.map(formatLog).filter((line) => matches(state.globalLogFilter, line)));
  if (lines.length) return lines.join("\n");
  if (state.history && state.history.lines === 0) return "No log entries yet.";
  if (state.history) return "No log entries match the filter.";
  return "No log entries in this session.";
}

function logsView() {
  const wrap = el("div", "logs-view");
  wrap.append(el("div", "hint", scaleReport()));

  const bar = el("div", "row");
  const filter = el("input", "text mid");
  filter.id = "log-filter";
  filter.placeholder = "substring";
  filter.value = state.globalLogFilter;
  // The pane follows the keystroke in place, so the filter never loses its
  // caret; the region is told what is on screen now.
  filter.oninput = () => {
    state.globalLogFilter = filter.value;
    const pane = $("#log-pane");
    if (!pane) return;
    pane.textContent = logText();
    syncRegion("log-pane");
  };
  bar.append(el("span", "label", "Filter"), filter);
  bar.append(button("Reload earlier runs", async () => {
    state.historyLoaded = false;
    await loadHistory();
    render(true);
  }));
  bar.append(button("Open log file", async () => { await send({ type: "open_log_file" }); }));
  bar.append(button("Open log folder", async () => { await send({ type: "open_log_folder" }); }));
  wrap.append(bar);
  if (state.snapshot) wrap.append(el("div", "hint", "Log file: " + state.snapshot.log_path));
  ui.parts.logs = wrap;
  return wrap;
}

function refreshLogs() {
  // The earlier runs are read once, and again on demand.
  if (!state.historyLoaded) loadHistory().then(() => render(true));
  let changed = region(ui.parts.logs, "log-status", logStatus);
  changed = region(ui.parts.logs, "log-pane", logPane) || changed;
  return changed;
}

function logStatus() {
  const box = el("div");
  if (state.history && state.history.truncated) {
    box.append(el("div", "warn", "earlier runs truncated: showing the most recent lines"));
  }
  if (state.history && state.history.error) box.append(el("div", "err", state.history.error));
  // An empty box still takes a gap in the column.
  if (!box.children.length) box.style.cssText = "display:none";
  return box;
}

function logPane() {
  const pane = el("pre", "logs");
  pane.id = "log-pane";
  pane.textContent = logText();
  // Follow the tail unless the reader scrolled up.
  const pinned = state.logPinned;
  requestAnimationFrame(() => {
    if (pinned) pane.scrollTop = pane.scrollHeight;
  });
  pane.addEventListener("scroll", () => {
    state.logPinned = pane.scrollTop + pane.clientHeight >= pane.scrollHeight - 24;
  });
  return pane;
}

/* ---------- scale ---------- */

let scaleFactor = 1;

/* The page unit is 0.1vw (1000 design units are the viewport width); this
   multiplies it, because some WebKitGTK builds draw at a scale the page cannot
   discover. The value is the reader's, kept per browser. */
function loadScale() {
  const saved = Number(localStorage.getItem("trayscripter.pageScale"));
  return isFinite(saved) && saved > 0 ? saved : 1;
}

function setScale(value) {
  localStorage.setItem("trayscripter.pageScale", String(value));
  document.body.style.zoom = String(value);
  scaleFactor = value;
  render(true);
}

/* The layout is expressed in viewport units: 1000 design units are the viewport
   width, so the page keeps its proportions whatever viewport the engine reports,
   and no correction factor is needed. */
function applyScaleCorrection() {
  // A page zoom moves the whole interface, including the parts that are a
  // percentage of the window; multiplying the unit alone leaves those behind.
  // Only the saved configuration zooms the page: the slider drafts a value and
  // Save applies it, like every other setting.
  const source = state.snapshot ? state.snapshot.config : null;
  const wanted = source && isFinite(source.settings_scale) && source.settings_scale > 0
    ? source.settings_scale
    : 1;
  if (Math.abs(wanted - scaleFactor) > 0.0001) {
    setScale(wanted);
  }
}

/* The measured text size is the number that decides whether the page is drawn
   at a readable size, so it is reported rather than estimated. */
function textSize() {
  const probe = el("span");
  probe.style.cssText = "position:absolute;visibility:hidden;font-size:calc(13 * var(--u))";
  probe.textContent = "M";
  document.body.append(probe);
  const size = parseFloat(getComputedStyle(probe).fontSize) || 0;
  probe.remove();
  return size;
}

function scaleReport() {
  const dpr = window.devicePixelRatio || 1;
  const screen = window.screen ? window.screen.width + "x" + window.screen.height : "?";
  const css = textSize();
  return "viewport " + window.innerWidth + "x" + window.innerHeight
    + " \u00b7 device scale " + dpr
    + " \u00b7 text " + Math.round(css * 100) / 100 + "px"
    + " \u00b7 unit x" + Math.round(scaleFactor * 100) / 100
    + " \u00b7 screen " + screen + " (logical)";
}

/* ---------- boot ---------- */

/* A script error must not leave a blank page: show it, with the stack. */
window.addEventListener("error", (event) => {
  const app = document.getElementById("app");
  if (!app) return;
  const line = document.createElement("div");
  line.className = "err";
  line.style.padding = "12px 16px";
  line.textContent = "page error: " + (event.message || event.error)
    + (event.filename ? " (" + event.filename + ":" + event.lineno + ")" : "");
  app.prepend(line);
});

/* `?ruler=1` draws three bars that should each be the same physical size: one
   in CSS pixels, one in viewport units, one in a box scaled by the measured
   factor. Whichever comes out right on the screen is the formulation that
   engine draws correctly, and that is the one the page must use. */
function drawRuler() {
  const factor = Math.max(1, Math.round((1000 / (window.innerWidth || 1000)) * 1000) / 1000);
  const bar = (color, style) => {
    const node = el("div");
    node.style.cssText = style;
    node.style.background = color;
    return node;
  };
  const scaled = el("div");
  scaled.style.cssText = "transform-origin:top left;transform:scale(" + factor + ")";
  scaled.append(bar("#c00", "width:100px;height:20px"));
  const text = el("pre");
  text.textContent =
    "viewport " + window.innerWidth + "x" + window.innerHeight +
    "\n device scale " + window.devicePixelRatio +
    "\n correction factor " + factor +
    "\n design 1000x700";
  const body = document.body;
  body.replaceChildren(
    el("div", null, "A: 100 CSS pixels"),
    bar("#00c", "width:100px;height:20px"),
    el("div", null, "B: 10vw x 2.86vh"),
    bar("#0a0", "width:10vw;height:2.86vh"),
    el("div", null, "C: 100px in a box scaled x" + factor),
    scaled,
    text,
  );
}

document.addEventListener("DOMContentLoaded", () => {
  if (new URLSearchParams(location.search).get("ruler") === "1") {
    drawRuler();
    return;
  }
  const app = $("#app");
  if (app) {
    const loading = el("div", "hint", "loading…");
    loading.id = "loading";
    app.append(loading);
  }
  applyScaleCorrection();
  window.addEventListener("resize", () => {
    render(true);
  });
  if (state.confirmId) {
    // A browser tab for one prompt: there is no snapshot to poll, and its
    // token can answer nothing else.
    pollConfirm();
    setInterval(pollConfirm, 500);
    return;
  }
  poll();
  setInterval(poll, POLL_MS);
});
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_loads_its_own_assets() {
        let page = page();
        assert!(page.contains("settings.css"), "{page}");
        assert!(page.contains("settings.js"), "{page}");
        assert!(page.contains("id=\"app\""));
    }

    /// The prompt an external URL command must answer: the whole source, the
    /// name check, the answer, and the allowance list it can record.
    #[test]
    fn the_page_shows_an_external_command_before_it_runs() {
        for needle in [
            "confirmationView",
            "confirm-source",
            "resolve_confirmation",
            "plugin_name",
            "confirm-always",
            "refresh_env_allowed",
            "state.confirmId",
        ] {
            assert!(JS.contains(needle), "{needle} is missing");
        }
        assert!(
            CSS.contains(".confirm-source"),
            "the source block has no rule"
        );
        // The page scrolls. A height cap on the source would put a box inside
        // it and leave the buttons below an inner scrollbar.
        let rule = CSS
            .split(".confirm-source{")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .expect("the source rule");
        assert!(!rule.contains("max-height"), "{rule}");
    }

    /// A status line is the app's own log sentence, carried back with the
    /// answer that caused it, and it clears itself: a sentence that stays on
    /// screen stops being news. The first frame's placeholder goes with the
    /// first snapshot.
    #[test]
    fn the_status_line_is_the_log_sentence_and_expires() {
        assert!(JS.contains("const STATUS_MS = 10000"));
        assert!(JS.contains("function setStatus("));
        assert!(JS.contains("clearTimeout(statusTimer)"));
        assert!(
            JS.contains("setTimeout(() => {"),
            "the status clears itself"
        );
        assert!(JS.contains("setStatus(body.message)"));
        assert!(
            JS.contains("getElementById(\"loading\")"),
            "the placeholder is removed"
        );
        assert!(JS.contains("loading.id = \"loading\""));
        for stale in [
            "state.status = \"added \"",
            "state.status = \"plugin list reloaded\"",
            "state.status = \"refreshing every plugin\"",
            "state.status = \"configuration saved\"",
            "state.status = \"removed \"",
            "state.status = accept ?",
        ] {
            assert!(!JS.contains(stale), "{stale} bypasses the timer");
        }
        // The prompt's answer reports what happened, not "done".
        assert!(JS.contains("state.confirmDone = { accept, message }"));
        assert!(JS.contains("const message = body.message"));
    }

    /// The plugin list and the detail pane are the layout the application had
    /// before the port: a fixed-width list on the left, the selection on the
    /// right.
    #[test]
    fn the_script_builds_the_split_layout() {
        assert!(JS.contains("pluginsView"));
        assert!(JS.contains("aside"));
        assert!(JS.contains("detailView"));
        assert!(
            CSS.contains("aside{"),
            "the plugin list is a fixed share of the viewport"
        );
    }

    /// A poll patches: every pane is a region, replaced only when what it shows
    /// changed and never while it holds the reader's caret or selection, so an
    /// idle poll costs nothing and a busy one leaves the view alone where it
    /// matters. What does get replaced is put back: focus, caret, scroll and
    /// open disclosures.
    #[test]
    fn polling_patches_a_pane_only_when_it_changed() {
        assert!(JS.contains("function region("));
        assert!(
            JS.contains("kept.mark === mark"),
            "an unchanged pane is kept"
        );
        assert!(
            JS.contains("Array.from(item.attributes"),
            "the signature reads attribute nodes, which is how aria-selected counts"
        );
        assert!(
            JS.contains("parent.replaceChild(node, kept.node)"),
            "a changed pane replaces its own node, not the page"
        );
        assert!(
            JS.contains("function holdsReaderInput("),
            "a pane holding the caret or a selection must not be replaced"
        );
        assert!(
            JS.contains("function ensureSkeleton("),
            "the frame of the page is built once"
        );
        assert!(JS.contains("function captureView()"));
        assert!(JS.contains("function restoreView("));
        assert!(JS.contains("setSelectionRange"));
        assert!(JS.contains("focus({ preventScroll: true })"));
        assert!(JS.contains("node.scrollTop = saved.scroll[id]"));
        // The disclosures are opened before the scroll is put back: a collapsed
        // one clamps the value it would be restored to.
        let opens = JS.find("if (state.openDetails[node.dataset.detail]) node.open = true;");
        let scroll = JS.find(
            "if (sameTab && saved.scroll[id] !== undefined) node.scrollTop = saved.scroll[id];",
        );
        assert!(
            opens.is_some() && scroll.is_some() && opens < scroll,
            "the open disclosures must be restored before the scroll position"
        );
    }

    /// The page holds the form, the variable drafts, the name being typed and the
    /// open disclosures, so a rebuild cannot discard an edit.
    #[test]
    fn editable_state_lives_outside_the_dom() {
        assert!(JS.contains("variableDrafts"));
        assert!(JS.contains("openDetails"));
        assert!(JS.contains("envNameDraft"));
    }

    /// The token reaches the page and nothing else changes: it is in no URL, no
    /// cookie and no command line.
    #[test]
    fn the_token_is_served_inside_the_page_only() {
        let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let plain = page();
        let served = page_with_token(token);
        let injected = format!("<meta name=\"trayscripter-token\" content=\"{token}\">");
        assert!(served.contains(&injected), "served: {served}");
        // Everything else is the same document: the token tag is the only
        // addition.
        assert_eq!(served.replace(&injected, ""), plain);
        assert!(!plain.contains("trayscripter-token"), "{plain}");

        // Only a hex token is a token: anything else cannot break out of the
        // attribute, and the page is served without it.
        let hostile = page_with_token("\"><script>alert(1)</script>");
        assert!(!hostile.contains("trayscripter-token"), "{hostile}");
        assert_eq!(hostile, plain);
    }

    /// The script never builds markup from plugin data.
    #[test]
    fn the_script_uses_text_content() {
        assert!(!JS.contains("innerHTML"), "script builds markup from data");
        assert!(JS.contains("textContent"));
    }

    /// A setting that means nothing on the machine it runs on must not be
    /// offered there: the rows name the platforms they apply to, and the
    /// builder skips the rest. The screenshot backdrop is the one exception —
    /// every platform can ask for it, and says so when the screen cannot be read.
    #[test]
    fn settings_rows_are_offered_only_where_they_apply() {
        assert!(JS.contains("platformName()"));
        assert!(JS.contains("function rowVisible"));
        // (needle, what it proves)
        let rows = [
            (
                r#"["auto", "layer-shell", "fullscreen", "x11"]"#,
                "the menu surface row",
            ),
            (
                r#""set it on plugin files that lack it", null, ["linux", "macos"]"#,
                "the executable bit row is gated to Unix",
            ),
            (
                r#"["auto", "screenshot", "transparent"], null]"#,
                "the menu backdrop row is not gated",
            ),
        ];
        for (needle, what) in rows {
            assert!(JS.contains(needle), "{what} is missing: {needle}");
        }
        // The platform lists themselves: the compositor surfaces belong to
        // Linux, the MSYS2 preset to Windows.
        assert!(
            JS.contains(r#""x11"], ["linux"]"#),
            "the menu surface row is not gated to Linux"
        );
        assert!(
            JS.contains(r#"fields: fill("C:/msys64/usr/bin/bash.exe {launcher}""#),
            "the MSYS2 preset is missing"
        );
        // The launch rows: the templates are text areas, and the action pair is
        // a condition on the environment being edited rather than a platform.
        assert!(JS.contains(r#""Environment body", "code""#));
        assert!(JS.contains(r#""presentation_script", "Presentation body", "code""#));
        assert!(JS.contains(r#"["@actions"]"#));
        // Named environments: a tab of their own, and the plugin's choice on
        // its Status page.
        assert!(JS.contains(r#"["environments", "Environments"]"#));
        assert!(JS.contains("set_plugin_environment"));
        // Compact items are a macOS choice: only a menu bar has a title to drop.
        assert!(
            JS.contains(r#""tray_compact", "Compact items to one icon", "toggle""#),
            "the compact-items row is missing"
        );
        assert!(JS.contains(r#"null, ["macos"]]"#), "it is gated to macOS");
    }

    /// The two OS integrations are ordinary rows: a toggle and a named choice,
    /// so a save is what applies them.
    #[test]
    fn the_page_offers_startup_and_url_access() {
        for needle in ["run_at_startup", "url_access"] {
            assert!(JS.contains(needle), "the {needle} row is missing");
        }
        assert!(
            JS.contains(r#"["all", "cli", "internal", "off"]"#),
            "the four access levels are missing"
        );
    }

    /// The Environments form is edited the way the rest of the page is: the
    /// one-second poll must not reset a name being typed, a body or a runner
    /// gets the whole width, and the draft's controls sit at the end of it.
    #[test]
    fn the_environments_form_keeps_edits_and_applies_at_the_end() {
        assert!(
            JS.contains("envNameDraft"),
            "a typed environment name has to survive a rebuild"
        );
        assert!(
            JS.contains(r#"active.tagName === "TEXTAREA""#),
            "a pane holding a body being edited must not be replaced"
        );
        assert!(
            JS.contains("focus({ preventScroll: true })"),
            "restoring focus must not scroll the form"
        );
        assert!(
            JS.contains("saved.focus.scrollTop"),
            "the box a body is scrolled to has to be put back"
        );
        assert!(
            JS.contains(r#"row.classList.add("stacked")"#),
            "a body or runner row spans the form"
        );
        assert!(CSS.contains(".setting.stacked .control>textarea{width:100%}"));
        assert!(CSS.contains(".detail-body .pane.wide{max-width:none}"));
        // The controls of a draft are at its end on both tabs that have one.
        assert!(JS.contains("function applySection("));
        assert!(JS.contains("applySection(pane)"));
        assert!(JS.contains("applySection(wrap)"));
    }
}
