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
//! a second and *patches* what it shows: the DOM is rebuilt only when the shape
//! changes (tab, selection, detail tab), so typing, scroll position and open
//! disclosures survive a poll.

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
overflow:auto;max-height:calc(220 * var(--u));font-family:ui-monospace,monospace;font-size:calc(12 * var(--u));margin:0 0 calc(8 * var(--u))}
pre.tall{max-height:calc(340 * var(--u))}
pre.fill{flex:1;max-height:none;min-height:calc(120 * var(--u))}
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

/* Everything mutable lives here. The DOM is a pure function of this state: a
   poll that changes anything rebuilds the DOM and puts focus, carets, scroll
   and open disclosures back, so a rebuild is invisible to the reader. */
const state = {
  snapshot: null,
  digest: "",
  shape: "",
  tab: "plugins",
  selection: null,          // {kind:"enabled", id} | {kind:"disabled", path}
  detailTab: "status",
  form: null,               // draft configuration while editing
  formEpoch: 0,
  overrideDirs: [],         // command-line plugin directories
  formError: null,
  variableDrafts: {},       // plugin id -> {name: value}
  openDetails: {},          // key -> open
  pluginLogFilter: "",
  globalLogFilter: "",
  history: null,            // {text, lines, truncated} | {error}
  historyLoaded: false,
  preview: null,            // {url, width, height}
  previewError: null,
  previewEpoch: 0,
  status: "",
  error: "",
  confirmRemove: null,
  logPinned: true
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
  ["always_show_app_tray", "App tray icon", "toggle", "always show the gear icon", null, null],
  ["menu_renderer", "Menu renderer", "choice", "rich draws styled menus in the app's own window; native uses the desktop's menu; auto picks per menu",
    ["auto", "native", "rich"], null],
  ["menu_backdrop", "Menu backdrop", "choice", "what a rich menu shows behind its panels; auto is transparent wherever the desktop can show through and takes a screenshot on an X11 session, screenshot always grabs, transparent never does",
    ["auto", "screenshot", "transparent"], null],
  ["menu_surface", "Menu surface", "choice", "auto prefers the compositor's layer shell, then a fullscreen window, then X11",
    ["auto", "layer-shell", "fullscreen", "x11"], ["linux"]],
  ["webview_devtools", "Developer tools", "toggle", "open the web engine's inspector", null, null],
  ["shell", "Shell", "wide", "command used for bash= actions; empty uses $SHELL", null, ["linux", "macos"]],
  ["windows_bash", "Windows bash", "wide", "for plugins without a runnable shebang", null, ["windows"]],
  ["terminal", "Terminal command", "wide", "must contain {script}; {cwd} is optional", null, null]
];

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
  state.status = "";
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
  return plugin.metadata.title || plugin.name;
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

/* ---------- state ---------- */

function shapeKey() {
  const selection = state.selection
    ? state.selection.kind + ":" + (state.selection.id || state.selection.path)
    : "none";
  return [
    state.tab,
    selection,
    state.detailTab,
    state.form === null ? "snapshot" : "draft",
    state.formEpoch,
    state.confirmRemove ? "dialog" : "",
    state.previewEpoch,
    state.historyLoaded ? "history" : "nohistory"
  ].join("|");
}

function applySnapshot(snapshot) {
  state.snapshot = snapshot;
  state.overrideDirs = snapshot.plugin_dir_override || [];
  if (state.selection) {
    const found = state.selection.kind === "enabled"
      ? snapshot.plugins.some((plugin) => plugin.id === state.selection.id)
      : snapshot.disabled_plugins.some((plugin) => plugin.path === state.selection.path);
    if (!found) state.selection = null;
  }
  if (state.form === null && state.tab === "settings") state.form = draftFrom(snapshot.config);
  document.title = state.tab + " | trayscripter " + snapshot.version;
}

async function loadHistory() {
  try {
    const body = await send({ type: "log_history" });
    state.history = { text: body.text, lines: body.lines, truncated: body.truncated };
  } catch (e) {
    state.history = { error: e.message };
  }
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

/* ---------- render ---------- */

const SCROLL_IDS = ["plugin-list", "detail-body", "settings", "log-pane"];

function captureView() {
  const focus = document.activeElement;
  const saved = { focus: null, scroll: {}, details: {}, tab: state.tab };
  if (focus && focus.id && (focus.tagName === "INPUT" || focus.tagName === "SELECT"
    || focus.tagName === "TEXTAREA" || focus.tagName === "BUTTON")) {
    saved.focus = {
      id: focus.id,
      start: focus.selectionStart === undefined ? null : focus.selectionStart,
      end: focus.selectionEnd === undefined ? null : focus.selectionEnd
    };
    saved.focusTag = focus.tagName;
  }
  for (const id of SCROLL_IDS) {
    const node = document.getElementById(id);
    if (node) saved.scroll[id] = node.scrollTop;
  }
  for (const node of $$("details[data-detail]")) {
    state.openDetails[node.dataset.detail] = node.open;
  }
  return saved;
}

function restoreView(saved) {
  // A tab switch starts at the top; only a rebuild of the same tab keeps the
  // reader where they were.
  const sameTab = saved.tab === state.tab;
  for (const id of SCROLL_IDS) {
    const node = document.getElementById(id);
    if (!node) continue;
    if (sameTab && saved.scroll[id] !== undefined) node.scrollTop = saved.scroll[id];
    if (id === "log-pane" && state.logPinned) node.scrollTop = node.scrollHeight;
  }
  for (const node of $$("details[data-detail]")) {
    if (state.openDetails[node.dataset.detail]) node.open = true;
  }
  if (!saved.focus) return;
  const again = document.getElementById(saved.focus.id);
  if (!again) return;
  again.focus();
  if (saved.focus.start !== null && again.setSelectionRange) {
    try { again.setSelectionRange(saved.focus.start, saved.focus.end); } catch (e) { /* select */ }
  }
}

function render(force) {
  applyScaleCorrection();
  const shape = shapeKey();
  const digest = state.snapshot ? JSON.stringify(state.snapshot) : "";
  // A rebuild while a dropdown is open would close it; the poll waits.
  const active = document.activeElement;
  if (!force && active && active.tagName === "SELECT") return;
  if (!force && shape === state.shape && digest === state.digest) return;
  state.shape = shape;
  state.digest = digest;
  build();
}

function build() {
  const saved = captureView();
  const app = $("#app");
  app.replaceChildren();

  const header = el("header");
  header.append(el("span", "brand", "trayscripter"));
  const nav = el("nav");
  for (const [name, label] of [["plugins", "Plugins"], ["settings", "Settings"], ["logs", "Logs"]]) {
    const tab = el("button", null, label);
    tab.type = "button";
    tab.id = "tab-" + name;
    tab.setAttribute("aria-selected", String(state.tab === name));
    tab.onclick = () => {
      state.tab = name;
      if (name === "settings" && state.form === null && state.snapshot) {
        state.form = draftFrom(state.snapshot.config);
      }
      render(true);
    };
    nav.append(tab);
  }
  header.append(nav, el("div", "spacer"));
  header.append(button("Refresh all", async () => {
    await send({ type: "refresh_all" });
    toast("refreshed every plugin");
    await poll();
  }));
  app.append(header);

  const messages = el("div", "messages");
  messages.id = "messages";
  const lines = [el("div", "hint", scaleReport())];
  if (state.error) lines.push(el("div", "err", state.error));
  if (state.status) lines.push(el("div", "ok", state.status));
  messages.append(...lines);
  app.append(messages);

  const main = el("main");
  if (state.tab === "plugins") main.append(pluginsView());
  if (state.tab === "settings") main.append(settingsView());
  if (state.tab === "logs") main.append(logsView());
  app.append(main);

  if (state.confirmRemove) app.append(removeDialog());

  const toastNode = el("div");
  toastNode.id = "toast";
  app.append(toastNode);

  restoreView(saved);
}

/* ---------- plugins tab ---------- */

function pluginsView() {
  const wrap = el("div");
  wrap.style.cssText = "display:flex;flex-direction:column;flex:1;min-height:0";

  const toolbar = el("div", "toolbar");
  toolbar.append(button("Add plugin…", async () => {
    const body = await send({ type: "pick_file" });
    if (!body.path) return;
    await send({ type: "add_plugin", path: body.path });
    state.status = "added " + body.path;
    await poll();
  }));
  toolbar.append(button("Reload plugins", async () => {
    await send({ type: "reload_plugins" });
    state.status = "plugin list reloaded";
    await poll();
  }));
  toolbar.append(button("Refresh all", async () => {
    await send({ type: "refresh_all" });
    state.status = "refreshing every plugin";
    await poll();
  }));
  wrap.append(toolbar);

  const split = el("div", "split");
  split.append(pluginList(), detailView());
  wrap.append(split);
  return wrap;
}

function pluginList() {
  const aside = el("aside");
  aside.id = "plugin-list";
  if (!state.snapshot) return aside;
  const rows = state.snapshot.plugins.map((plugin) => {
    const marker = plugin.error ? "!" : plugin.running ? "*" : " ";
    const row = el("button", "item");
    row.type = "button";
    row.id = "plugin-row-" + plugin.id;
    row.setAttribute("aria-selected", String(Boolean(state.selection
      && state.selection.kind === "enabled" && state.selection.id === plugin.id)));
    row.append(el("span", "marker", marker));
    row.append(el("span", null, plugin.name));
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
  if (!rows.length) aside.append(el("div", "empty", "No plugins found."));
  aside.append(...rows);
  const disabled = state.snapshot.disabled_plugins || [];
  if (disabled.length) {
    aside.append(el("div", "group", "Disabled"));
    for (const plugin of disabled) {
      const row = el("button", "item", plugin.name);
      row.type = "button";
      row.id = "disabled-row-" + plugin.path;
      row.setAttribute("aria-selected", String(Boolean(state.selection
        && state.selection.kind === "disabled" && state.selection.path === plugin.path)));
      row.onclick = () => {
        state.selection = { kind: "disabled", path: plugin.path };
        state.preview = null;
        render(true);
      };
      aside.append(row);
    }
  }
  return aside;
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
  head.append(el("h2", null, selection.kind === "disabled" ? plugin.name : metadataTitle(plugin)));
  head.append(el("div", "path", selection.kind === "disabled" ? selection.path : plugin.display_path));
  section.append(head);

  if (selection.kind === "disabled") {
    const actions = el("div", "detail-actions");
    actions.append(button("Enable", async () => {
      await send({ type: "set_plugin_enabled", path: selection.path, enabled: true });
      state.selection = null;
      state.status = "enabled " + plugin.name;
      await poll();
    }));
    actions.append(button("Remove", () => { state.confirmRemove = selection.path; render(true); }));
    section.append(actions);
    return section;
  }

  const actions = el("div", "detail-actions");
  actions.append(button("Restart", async () => {
    await send({ type: "restart", plugin: plugin.id });
    state.status = "restarting " + plugin.name;
    await poll();
  }));
  actions.append(button("Disable", async () => {
    await send({ type: "set_plugin_enabled", path: plugin.display_path, enabled: false });
    state.selection = null;
    state.status = "disabled " + plugin.name;
    await poll();
  }));
  actions.append(button("Remove", () => { state.confirmRemove = plugin.display_path; render(true); }));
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
    state.previewEpoch += 1;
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
    ["diagnostics", "Diagnostics"], ["info", "Info"], ["variables", "Variables"]]) {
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
  if (state.detailTab === "diagnostics") pane.append(diagnosticsView(plugin));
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
  box.append(grid([
    ["title", metadataTitle(plugin)],
    ["version", plugin.metadata.version],
    ["author", plugin.metadata.author],
    ["entry", plugin.entry],
    ["display path", plugin.display_path],
    ["root", plugin.root],
    ["interval", plugin.interval_secs ? formatInterval(plugin.interval_secs) : "none (filename has no interval)"],
    ["enabled", plugin.enabled ? "yes" : "no"],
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

function outputView(plugin) {
  const box = el("div");
  box.append(el("h3", null, "Script output"));
  const run = plugin.last_run;
  if (!run) {
    box.append(el("div", "hint", "No run yet"));
  } else {
    box.append(el("div", "hint", "status " + runStatus(run)));
    if (run.timed_out) box.append(el("div", "err", "timed out"));
    if (run.stdout_truncated) box.append(el("div", "warn", "stdout truncated"));
    box.append(el("div", "hint", "stdout"));
    box.append(el("pre", null, run.stdout || ""));
    box.append(el("div", "hint", "stderr"));
    box.append(el("pre", null, run.stderr || ""));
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

function diagnosticsView(plugin) {
  const box = el("div");
  const diagnostics = (plugin.output && plugin.output.diagnostics) || [];
  if (!diagnostics.length) {
    box.append(el("div", "hint", "No diagnostics"));
    return box;
  }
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
  box.append(table);
  return box;
}

function infoView(plugin) {
  const box = el("div");
  box.append(grid([
    ["id", plugin.id],
    ["name", plugin.name],
    ["description", plugin.metadata.description],
    ["about url", plugin.metadata.about_url],
    ["dependencies", plugin.metadata.dependencies],
    ["plugin type", plugin.metadata.plugin_type],
    ["schedule", plugin.schedule],
    ["run in bash", String(plugin.metadata.run_in_bash)],
    ["refresh on open", String(plugin.metadata.refresh_on_open)],
    ["always visible", String(plugin.metadata.always_visible)],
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
    await send({ type: "save_variables", plugin: plugin.id, values });
    state.variableDrafts[plugin.id] = null;
    state.status = "variables saved for " + plugin.name;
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
  box.append(el("div", "path", state.confirmRemove));
  const row = el("div", "row");
  row.append(button("Cancel", () => { state.confirmRemove = null; render(true); }));
  row.append(button("Remove and delete file", async () => {
    const path = state.confirmRemove;
    await send({ type: "remove_plugin", path });
    state.confirmRemove = null;
    state.selection = null;
    state.status = "removed " + path;
    await poll();
  }));
  box.append(row);
  overlay.append(box);
  return overlay;
}

/* ---------- settings tab ---------- */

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
  const setting = (key, label, kind, description, options) => {
    const row = el("div", "setting");
    // The config key stays discoverable without being the visible name.
    row.title = key;
    const id = "setting-" + key;
    const name = el("label", "name", label);
    name.htmlFor = id;
    row.append(name);

    const control = el("span", "control");
    const value = form[key];
    let input;
    if (kind === "toggle") {
      // The checkbox carries its own text, so it reads as one sentence.
      const toggle = el("label", "toggle");
      input = el("input");
      input.type = "checkbox";
      input.id = id;
      input.checked = Boolean(value);
      input.onchange = () => { form[key] = input.checked; };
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
        form[key] = input.value;
        render(true);
      };
      control.append(input);
    } else {
      input = el("input", "text " + kind);
      input.id = id;
      input.value = value === undefined || value === null ? "" : value;
      if (key === "terminal" && state.snapshot) input.placeholder = state.snapshot.terminal_default;
      input.oninput = () => { form[key] = input.value; };
      control.append(input);
    }
    row.append(control);

    const help = el("span", "help");
    // A toggle already carries its sentence beside the box; the row tooltip
    // names the configuration key for everything.
    if (kind !== "toggle") help.textContent = description || "";
    if (key === "terminal") {
      help.append(button("Reset to platform default", () => {
        form.terminal = state.snapshot ? state.snapshot.terminal_default : "";
        render(true);
      }));
    }
    row.append(help);
    wrap.append(row);
  };
  const platform = (state.snapshot && state.snapshot.platform) || "";
  for (const [key, label, kind, description, options, platforms] of SETTINGS_FIELDS) {
    if (platforms && !platforms.includes(platform)) continue;
    setting(key, label, kind, description, options);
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

  wrap.append(el("h3", null, "Apply"));
  const actions = el("div", "row");
  actions.append(button("Save and reload", async () => {
    let config;
    try {
      config = configFrom(form);
    } catch (e) {
      state.formError = e.message;
      render(true);
      return;
    }
    state.formError = null;
    await send({ type: "save_config", config });
    state.form = null;
    state.formEpoch += 1;
    state.status = "configuration saved";
    await poll();
  }));
  actions.append(button("Revert from snapshot", () => {
    state.form = state.snapshot ? draftFrom(state.snapshot.config) : null;
    state.formError = null;
    state.formEpoch += 1;
    render(true);
  }));
  actions.append(button("Open config folder", async () => { await send({ type: "open_config_folder" }); }));
  wrap.append(actions);
  if (state.formError) wrap.append(el("div", "err", state.formError));
  if (state.snapshot) wrap.append(el("div", "hint", state.snapshot.config_path));
  return wrap;
}

/** Strict conversion, as the previous window's form did: a value that is not
    a whole number is refused, not truncated. */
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

  const bar = el("div", "row");
  const filter = el("input", "text mid");
  filter.id = "log-filter";
  filter.placeholder = "substring";
  filter.value = state.globalLogFilter;
  filter.oninput = () => {
    state.globalLogFilter = filter.value;
    const pane = $("#log-pane");
    if (pane) pane.textContent = logText();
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
  if (state.history && state.history.truncated) {
    wrap.append(el("div", "warn", "earlier runs truncated: showing the most recent lines"));
  }
  if (state.history && state.history.error) {
    wrap.append(el("div", "err", state.history.error));
  }

  const pane = el("pre", "logs");
  pane.id = "log-pane";
  pane.textContent = logText();
  wrap.append(pane);

  // Follow the tail unless the reader scrolled up.
  const pinned = state.logPinned;
  requestAnimationFrame(() => {
    if (pinned) pane.scrollTop = pane.scrollHeight;
  });
  pane.addEventListener("scroll", () => {
    state.logPinned = pane.scrollTop + pane.clientHeight >= pane.scrollHeight - 24;
  });

  if (!state.historyLoaded) loadHistory().then(() => render(true));
  return wrap;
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
  if (app) app.append(el("div", "hint", "loading…"));
  applyScaleCorrection();
  window.addEventListener("resize", () => {
    render(true);
  });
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

    /// A poll rebuilds only when something changed, and the rebuild puts focus,
    /// carets and scroll back, so an idle poll costs nothing and a busy one is
    /// invisible.
    #[test]
    fn polling_rebuilds_only_on_change_and_restores_the_view() {
        assert!(JS.contains("digest === state.digest"));
        assert!(JS.contains("function captureView()"));
        assert!(JS.contains("function restoreView("));
        assert!(JS.contains("setSelectionRange"));
        assert!(JS.contains("node.scrollTop = saved.scroll[id]"));
    }

    /// The page holds the form, the variable drafts and the open disclosures,
    /// so a rebuild cannot discard an edit.
    #[test]
    fn editable_state_lives_outside_the_dom() {
        assert!(JS.contains("variableDrafts"));
        assert!(JS.contains("openDetails"));
        assert!(JS.contains("formEpoch"));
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
        assert!(JS.contains("state.snapshot.platform"));
        assert!(JS.contains("platforms.includes(platform)"));
        // (needle, what it proves)
        let rows = [
            (
                r#"["auto", "layer-shell", "fullscreen", "x11"]"#,
                "the menu surface row",
            ),
            (
                r#"for plugins without a runnable shebang"#,
                "the Windows bash row",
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
        // Linux, the bash path to Windows.
        assert!(
            JS.contains(r#""x11"], ["linux"]"#),
            "the menu surface row is not gated to Linux"
        );
        assert!(
            JS.contains(r#"shebang", null, ["windows"]"#),
            "the Windows bash row is not gated to Windows"
        );
    }
}
