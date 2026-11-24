//! Loopback JSON control protocol between the tray process and the
//! configuration UI process.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::app::UserEvent;
use crate::config::Config;
use crate::logging::LogEntry;
use crate::metadata::Metadata;
use crate::model::Output;
use crate::plugin::DisabledPlugin;
use crate::scheduler::{LastRun, RunError};

/// Largest accepted request line.
const MAX_REQUEST_BYTES: u64 = 4 * 1024 * 1024;
/// Concurrent handled connections per server. Each handler can hold a 4 MiB
/// buffer, so an unauthenticated peer must not be able to spawn threads
/// without limit.
const MAX_CONNECTIONS: usize = 32;
/// Largest accepted response line. Snapshots are far bigger than requests and
/// must not be truncated: a cut JSON object cannot be parsed at all.
const MAX_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;
/// Raw stdout/stderr text carried per plugin in a snapshot. The full text can
/// be a megabyte per stream, which no window can show.
pub const SNAPSHOT_TEXT_LIMIT: usize = 32 * 1024;
/// How long a connection waits for the event loop to answer.
const REPLY_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// Wall-clock budget for the whole request line, before authentication.
const REQUEST_BUDGET: Duration = Duration::from_secs(2);
/// A file or directory chooser is answered by a person.
const PICKER_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Largest HTTP request accepted, headers and body together.
const MAX_HTTP_BYTES: usize = 8 * 1024 * 1024;

/// Largest header block accepted, and the most header lines in it.
///
/// The body budget alone is not enough: every header line becomes two `String`s
/// before any authentication, so an 8 MiB block of `a:b` lines would be tens of
/// megabytes of allocation per connection. A page or the tooling sends a dozen
/// short headers.
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_HEADER_LINES: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiEndpoint {
    pub addr: String,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlRequest {
    Snapshot,
    Restart {
        plugin: crate::plugin::PluginId,
    },
    RefreshAll,
    ReloadPlugins,
    AddPlugin {
        path: PathBuf,
    },
    RemovePlugin {
        path: PathBuf,
    },
    SetPluginEnabled {
        path: PathBuf,
        enabled: bool,
    },
    /// Which environment a plugin runs in; `None` restores the default.
    SetPluginEnvironment {
        plugin: crate::plugin::PluginId,
        environment: Option<String>,
    },
    SaveConfig {
        // Boxed: `Config` is the largest payload in this enum by far, and the
        // event loop carries a request it may queue.
        config: Box<Config>,
    },
    /// Check a draft the page is about to save, without writing it: the errors
    /// that block a save, and the repairs a save would apply.
    ValidateDraft {
        config: Box<Config>,
    },
    SaveVariables {
        plugin: crate::plugin::PluginId,
        values: BTreeMap<String, String>,
    },
    Preview {
        plugin: crate::plugin::PluginId,
    },
    /// Open the rich menu popup for a plugin, for inspection.
    PopupMenu {
        plugin: crate::plugin::PluginId,
    },
    /// The menu document for a plugin, for the menu process to load. `opaque`
    /// says whether the surface can show the desktop behind the page.
    MenuDocument {
        plugin: crate::plugin::PluginId,
        opaque: bool,
        /// Whether this surface lays the page out in device pixels (an X11
        /// screen that is 1:1 with the monitor) instead of logical ones.
        #[serde(default)]
        device_pixels: bool,
        /// Whether the page must damage its whole viewport on hover: only an
        /// X11 window needs it, the Wayland surfaces composite correctly.
        #[serde(default)]
        damage: bool,
    },
    /// The menu's rows and theme, for the menu process to apply while it is
    /// open.
    ///
    /// `applied` is the signature of the rows the process already shows, so the
    /// tray can answer "unchanged" without rebuilding the menu at all: an idle
    /// menu costs one small request per poll instead of a model rebuild, a
    /// picture decode and a page render.
    MenuRows {
        plugin: crate::plugin::PluginId,
        #[serde(default)]
        applied: u64,
    },
    /// The screen behind a monitor, for a menu that was asked to paint it.
    ///
    /// Only the tray can take it: a Wayland session is read through the desktop
    /// portal, whose permission belongs to the application, not to a menu
    /// process that comes and goes.
    MenuBackdrop {
        monitor: (f64, f64, f64, f64),
    },
    /// A message from the menu page: an activation or a dismissal.
    MenuEvent {
        plugin: crate::plugin::PluginId,
        message: String,
    },
    /// Open the configuration window, or raise it when it is already open.
    OpenSettings,
    /// A one-use URL for the configuration page, for the window process: it
    /// reads the endpoint file (0600) to reach this server, so no credential
    /// ever has to travel through a command line.
    ///
    /// `plugin` and `tab` are a deep link: the page opens on that plugin's
    /// detail tab, which is how a menu row can lead to its diagnostics.
    SettingsPage {
        #[serde(default)]
        plugin: Option<String>,
        #[serde(default)]
        tab: Option<String>,
    },
    /// Show a native file picker and return the chosen plugin file.
    PickFile,
    /// Show a native directory picker and return the chosen directory.
    PickDirectory,
    /// The part of the log file this run did not write.
    LogHistory,
    /// Open one of the application's own paths, chosen by the app, never by
    /// the caller.
    OpenConfigFolder,
    OpenLogFile,
    OpenLogFolder,
    OpenPluginFolder,
    /// Rename a plugin and change its enabled state: its file name carries the
    /// name, the interval and the `.disabled` suffix, so one rename expresses
    /// all three.
    EditPlugin {
        path: PathBuf,
        /// The name part of the file name.
        name: String,
        /// The interval component (`1m`, `30s`, …), empty for none.
        interval: String,
        enabled: bool,
    },
    /// The plugin's own source text, for the Source tab.
    PluginSource {
        plugin: crate::plugin::PluginId,
    },
    /// Run a menu action by name, the way a key binding in a compositor does:
    /// either an action id, or `<plugin>:<row title>`.
    Trigger {
        action: String,
    },
    /// Run a `trayscripter://` URL in the running tray. This is what the
    /// registered handler starts, and what a menu row names when its `href`
    /// carries the scheme.
    Url {
        url: String,
    },
    /// The code and warnings of the prompt an external URL command waits on.
    Confirmation {
        id: u64,
    },
    /// The answer to that prompt. `name` is what the reader typed, and
    /// `always_allow` records the plugin as allowed to take variables from a
    /// link.
    ResolveConfirmation {
        id: u64,
        accept: bool,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        always_allow: bool,
    },
    /// Whether a name being typed in a prompt is a valid, free plugin name.
    PluginName {
        name: String,
        #[serde(default)]
        ephemeral: bool,
        /// The name is a package directory, so the installer's rule decides.
        #[serde(default)]
        package: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlResponse {
    Snapshot {
        snapshot: Box<Snapshot>,
    },
    /// One rendered tray icon, with its pixel size so the page can draw it at
    /// a known scale without waiting for the image to load.
    Preview {
        png: Vec<u8>,
        width: u32,
        height: u32,
    },
    /// A path chosen in a native dialog; `None` when the dialog was cancelled.
    Path {
        path: Option<PathBuf>,
    },
    /// A whole rich menu document, ready to load.
    MenuHtml {
        html: String,
    },
    /// The menu's rows, whether the theme is dark, and the signature the rows
    /// carry so the next poll can skip them.
    Rows {
        rows: String,
        dark: bool,
        #[serde(default)]
        signature: u64,
    },
    /// The rows the process already shows are the current ones.
    RowsUnchanged,
    /// A one-use page URL, which the window process loads and nobody else sees.
    SettingsUrl {
        url: String,
    },
    /// A monitor's screen as a PNG data URI, or `None` where there is no grab
    /// yet — the menu then stays transparent, unless `direct` lets it take an
    /// X11 grab of its own.
    ///
    /// `direct` says whether the asking process may take an X11 grab itself.
    /// A menu process on an X11 surface inside a Wayland session may not: its
    /// XWayland root shows only X11 clients, so it would paint black over the
    /// desktop.
    Backdrop {
        uri: Option<String>,
        direct: bool,
    },
    /// The plugin's source text, and whether it was cut at the read cap.
    Source {
        text: String,
        truncated: bool,
    },
    /// Log records written before this run, as the log file holds them.
    History {
        text: String,
        lines: usize,
        truncated: bool,
    },
    Ok,
    /// The plugin's name part after an edit: the page moves the plugin's
    /// environment mapping in its own draft with it. `message` is the same
    /// sentence the app logged, so the status line and the log agree.
    Renamed {
        name: String,
        message: String,
    },
    /// A mutation the page reports to the reader: the same sentence the app
    /// put in its log, cleared from the status line after a few seconds.
    Notice {
        message: String,
    },
    /// What a draft is wrong about, from `Config::audit`.
    Problems {
        errors: Vec<crate::config::Problem>,
        repairs: Vec<crate::config::Problem>,
    },
    /// The prompt an external URL command waits on, with its code. `None` while
    /// the source is still being fetched.
    Confirmation {
        confirmation: Option<Box<crate::confirm::Confirmation>>,
    },
    /// An external URL command is waiting for its answer; the command line
    /// reports this instead of blocking on it.
    Confirming {
        id: u64,
    },
    /// A typed plugin name: whether the writer would take it, and whether one
    /// already sits there.
    PluginName {
        valid: bool,
        taken: bool,
    },
    Error {
        message: String,
    },
}

/// The platform's own launch templates, so the page can offer a real `Default`
/// preset even when the configuration holds custom text.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchDefaults {
    pub environment_command: String,
    pub environment_script: String,
    /// The `PATH` addition the platform's default environment carries, so the
    /// page's `Default` preset restores it too.
    #[serde(default)]
    pub environment_path: String,
    pub presentation_command: String,
    pub presentation_script: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: String,
    pub config_path: PathBuf,
    pub config: Config,
    pub plugin_dir_override: Vec<PathBuf>,
    pub log_path: PathBuf,
    /// File length when the tray process started logging: earlier runs come
    /// before it.
    pub log_start: u64,
    pub theme: String,
    pub scale: f32,
    /// The platform's own launch templates, so the page can offer a real
    /// `Default` preset even when the configuration holds custom text.
    pub launch_defaults: LaunchDefaults,
    /// What the page needs to know about limits the platform imposes: a Linux
    /// tray host chooses the icon size itself.
    #[serde(default)]
    pub platform: String,
    /// Why the rich renderer cannot run here, so the page can say it next to
    /// the setting instead of quietly drawing native menus.
    #[serde(default)]
    pub rich_unavailable: Option<String>,
    pub logs: Vec<LogEntry>,
    pub plugins: Vec<PluginSnapshot>,
    pub disabled_plugins: Vec<DisabledPlugin>,
    /// The prompt an external URL command waits on, so the window can show it
    /// without asking first.
    #[serde(default)]
    pub confirmation: Option<crate::confirm::ConfirmationSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSnapshot {
    pub id: crate::plugin::PluginId,
    pub name: String,
    pub entry: PathBuf,
    pub display_path: PathBuf,
    pub root: PathBuf,
    pub enabled: bool,
    pub running: bool,
    /// Why the plugin cannot run — its environment's first error — so the
    /// Status tab can say the same sentence its menu does.
    #[serde(default)]
    pub blocked: Option<String>,
    pub interval_secs: Option<f64>,
    pub schedule: String,
    /// `<swiftbar.schedule>` entries that failed to parse.
    pub schedule_errors: Vec<String>,
    pub last_updated_ms: Option<i64>,
    pub next_due_ms: Option<i64>,
    pub error: Option<RunError>,
    pub output: Option<Output>,
    pub last_run: Option<LastRun>,
    pub metadata: Metadata,
    /// The name part of the plugin's file name: the name without its interval
    /// components or extension, as the rename form shows it.
    pub name_part: String,
    /// The interval component the schedule reads, e.g. `1m`; empty for none.
    pub interval_part: String,
    /// Which renderer draws this plugin's menu, and what decided it.
    #[serde(default)]
    pub rendering: Option<Rendering>,
    pub environment: BTreeMap<String, String>,
    /// Effective value of every declared variable, unclipped: the
    /// configuration window writes these back to the vars file.
    pub variables: BTreeMap<String, String>,
    pub logs: Vec<LogEntry>,
}

/// The renderer chosen for one plugin's menu, with the reason in words the
/// page can show: `auto` depends on the menu and on this session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rendering {
    /// `rich` or `native`.
    pub renderer: String,
    pub reason: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct WireRequest {
    token: String,
    request: ControlRequest,
}

/// Run the slot-accounted accept loop of a loopback server on its own thread.
/// `handle` runs on a fresh thread per connection and must return when the
/// connection is done; its slot is released afterwards.
fn accept_connections<H>(
    listener: TcpListener,
    stop: Arc<AtomicBool>,
    name: &'static str,
    handle: H,
) where
    H: Fn(TcpStream) + Clone + Send + 'static,
{
    let slots = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else { continue };
            if slots.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                slots.fetch_sub(1, Ordering::SeqCst);
                log::debug!("{name} connection refused: {MAX_CONNECTIONS} already open");
                continue;
            }
            let handle = handle.clone();
            let handler_slots = Arc::clone(&slots);
            if let Err(e) = std::thread::Builder::new()
                .name(format!("trayscripter-{name}"))
                .spawn(move || {
                    handle(stream);
                    handler_slots.fetch_sub(1, Ordering::SeqCst);
                })
            {
                log::warn!("cannot handle {name} connection: {e}");
                slots.fetch_sub(1, Ordering::SeqCst);
            }
        }
    });
}

/// Location of the endpoint file handed to the UI process.
/// The address and token of a running instance, from the file it published.
pub fn read_endpoint() -> Result<UiEndpoint, String> {
    let path = endpoint_path();
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("no endpoint at {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid {}: {e}", path.display()))
}

pub fn endpoint_path() -> PathBuf {
    crate::platform::data_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("ui-endpoint.json")
}

fn new_token() -> anyhow::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("cannot read random bytes: {e}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Percent-encode a query value. A plugin id is an absolute path, so every
/// byte outside the unreserved set is escaped.
fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn tokens_match(expected: &str, provided: &str) -> bool {
    if expected.len() != provided.len() {
        return false;
    }
    let mut difference = 0u8;
    for (a, b) in expected.bytes().zip(provided.bytes()) {
        difference |= a ^ b;
    }
    difference == 0
}

/// A URL that opens the configuration page once, carrying a ticket rather than
/// the token.
///
/// `None` when a ticket cannot be minted, which is the only safe answer: the
/// caller reports that the page cannot be opened rather than handing out a
/// predictable value.
fn ticket_url(
    addr: &str,
    tickets: &Mutex<BTreeMap<String, (Instant, Ticket)>>,
    ticket: Ticket,
) -> Option<String> {
    let value = new_ticket()?;
    if let Ok(mut tickets) = tickets.lock() {
        let now = Instant::now();
        tickets.retain(|_, (issued, _)| now.duration_since(*issued) < TICKET_TTL);
        // The oldest ticket goes, not the first by string: a ticket minted now
        // and not yet fetched must survive.
        while tickets.len() >= MAX_TICKETS {
            let oldest = tickets
                .iter()
                .min_by_key(|(_, (issued, _))| *issued)
                .map(|(ticket, _)| ticket.clone());
            match oldest {
                Some(ticket) => {
                    tickets.remove(&ticket);
                }
                None => break,
            }
        }
        tickets.insert(value.clone(), (now, ticket));
    }
    Some(match ticket {
        Ticket::Settings => format!("http://{addr}/settings?ticket={value}"),
        Ticket::Confirm(id) => format!("http://{addr}/confirm?ticket={value}&confirm={id}"),
    })
}

/// What a single-use page ticket opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ticket {
    /// The whole configuration page.
    Settings,
    /// One prompt's page, for the browser fallback.
    Confirm(u64),
}

/// Which route is redeeming a ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TicketRoute {
    Settings,
    Confirm,
}

/// A fresh page ticket: 16 random bytes as hex, so it cannot be guessed and
/// does not repeat within a session.
///
/// `None` when no randomness is available: a predictable ticket would be worse
/// than none, and an empty one would be accepted by `redeem_ticket`.
fn new_ticket() -> Option<String> {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        return None;
    }
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Spend a ticket: one redemption, within its lifetime, and only on the route
/// it was minted for. A ticket for the other route is left unspent, so a
/// mistyped path cannot destroy the reader's page.
fn redeem_ticket(
    tickets: &Mutex<BTreeMap<String, (Instant, Ticket)>>,
    ticket: &str,
    route: TicketRoute,
) -> Option<Ticket> {
    let Ok(mut tickets) = tickets.lock() else {
        return None;
    };
    let (issued, kind) = *tickets.get(ticket)?;
    if issued.elapsed() >= TICKET_TTL {
        tickets.remove(ticket);
        return None;
    }
    let served = matches!(
        (route, kind),
        (TicketRoute::Settings, Ticket::Settings) | (TicketRoute::Confirm, Ticket::Confirm(_))
    );
    if !served {
        return None;
    }
    tickets.remove(ticket);
    Some(kind)
}

/// What a request's credential allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// The token the page was served with: every request.
    Full,
    /// A token minted for one prompt's page: the prompt and its name check.
    Confirmation(u64),
}

/// The scope a token carries: the full token first, then a scoped one.
fn scope_of(token: &str, scoped: &Mutex<BTreeMap<String, u64>>, provided: &str) -> Option<Scope> {
    if tokens_match(token, provided) {
        return Some(Scope::Full);
    }
    let scoped = scoped.lock().ok()?;
    scoped.get(provided).copied().map(Scope::Confirmation)
}

/// What a scoped token may send. The page it was served to shows one prompt, so
/// it gets the requests that prompt needs and nothing else.
fn scope_allows(scope: Scope, request: &ControlRequest) -> bool {
    match scope {
        Scope::Full => true,
        Scope::Confirmation(id) => match request {
            ControlRequest::Confirmation { id: asked }
            | ControlRequest::ResolveConfirmation { id: asked, .. } => *asked == id,
            ControlRequest::PluginName { .. } => true,
            _ => false,
        },
    }
}

/// Read one newline-terminated line, giving up after `budget` of wall clock.
///
/// A per-read socket timeout does not bound a peer that drips one byte at a
/// time; a separate reader thread with a receive timeout does, and the request
/// size stays capped by `max`.
fn read_line_within(stream: &TcpStream, max: u64, budget: Duration) -> Result<String, String> {
    use std::io::Read as _;
    let reader = stream
        .try_clone()
        .map_err(|e| format!("cannot read request: {e}"))?;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = BufReader::new(reader)
            .take(max)
            .read_line(&mut line)
            .map(|_| line);
        let _ = sender.send(result);
    });
    match receiver.recv_timeout(budget) {
        Ok(Ok(line)) => Ok(line),
        Ok(Err(e)) => Err(format!("cannot read request: {e}")),
        Err(_) => {
            // Shut the read half down so the detached reader cannot stay
            // blocked (holding its clone and its stack) after this handler has
            // given up. Without this a peer can exceed the connection cap by
            // dripping slowly.
            let _ = stream.shutdown(std::net::Shutdown::Read);
            Err(format!("request not received within {budget:?}"))
        }
    }
}

fn handle_connection(
    mut stream: TcpStream,
    bound: &str,
    token: &str,
    tickets: &Arc<Mutex<BTreeMap<String, (Instant, Ticket)>>>,
    scoped: &Arc<Mutex<BTreeMap<String, u64>>>,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) -> std::io::Result<()> {
    // The first read is the one an idle or stalling peer controls: it gets the
    // request budget, not the per-read socket timeout, so a socket that says
    // nothing gives its slot back quickly.
    let _ = stream.set_read_timeout(Some(REQUEST_BUDGET));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    // A browser (or a webview loading the configuration page) speaks HTTP; the
    // tooling and the tests speak one JSON line. The first bytes decide which.
    let mut peek = [0u8; 4];
    let read = stream.peek(&mut peek)?;
    if read >= 3 && (&peek[..3] == b"GET" || (&peek[..4] == b"POST")) {
        return handle_http(stream, bound, token, tickets, scoped, proxy);
    }
    let line = match read_line_within(&stream, MAX_REQUEST_BYTES + 1, REQUEST_BUDGET) {
        Ok(line) => line,
        Err(message) => {
            let mut body = serde_json::to_vec(&ControlResponse::Error { message })
                .unwrap_or_else(|_| b"{\"type\":\"error\",\"message\":\"bad request\"}".to_vec());
            body.push(b'\n');
            stream.write_all(&body)?;
            stream.flush()?;
            return Ok(());
        }
    };
    let read = line.len() as u64;
    let wire_request = serde_json::from_str::<WireRequest>(&line);
    if matches!(
        &wire_request,
        Ok(wire) if matches!(wire.request, ControlRequest::PickFile | ControlRequest::PickDirectory)
    ) {
        let _ = stream.set_read_timeout(None);
        let _ = stream.set_write_timeout(Some(PICKER_TIMEOUT));
    }
    let response = if read > MAX_REQUEST_BYTES {
        ControlResponse::Error {
            message: format!("request larger than {MAX_REQUEST_BYTES} bytes"),
        }
    } else {
        match wire_request {
            Ok(wire) if tokens_match(token, &wire.token) => dispatch(&proxy, wire.request),
            Ok(_) => ControlResponse::Error {
                message: "invalid token".to_string(),
            },
            Err(e) => ControlResponse::Error {
                message: format!("invalid request: {e}"),
            },
        }
    };
    let mut body = encoded_response(response);
    body.push(b'\n');
    stream.write_all(&body)?;
    stream.flush()
}

/// How long a page ticket may be redeemed, and how many may be outstanding.
///
/// The ticket is what a URL may carry: the token itself must never appear in a
/// process's arguments, because `/proc/<pid>/cmdline` is readable by every local
/// user. A ticket is single-use and dies within a minute, so reading one from
/// `ps` after the window opened buys nothing.
const TICKET_TTL: Duration = Duration::from_secs(60);
const MAX_TICKETS: usize = 8;

/// Encode a response once, and let a snapshot that would not fit the client's
/// read limit become a plain error instead of unparseable, truncated JSON.
///
/// The measurement is the encoding: a snapshot is tens of megabytes, and
/// serialising it twice cost that twice on every settings-page poll.
fn encoded_response(response: ControlResponse) -> Vec<u8> {
    let encoded = match serde_json::to_vec(&response) {
        Ok(encoded) => encoded,
        Err(e) => {
            return format!("{{\"type\":\"error\",\"message\":\"cannot encode response: {e}\"}}")
                .into_bytes()
        }
    };
    if matches!(response, ControlResponse::Snapshot { .. })
        && encoded.len() as u64 + 1024 >= MAX_RESPONSE_BYTES
    {
        let message = format!(
            "snapshot is {} bytes, more than the {MAX_RESPONSE_BYTES}-byte limit; reduce plugin output",
            encoded.len()
        );
        return serde_json::to_vec(&ControlResponse::Error { message }).unwrap_or_default();
    }
    encoded
}

fn dispatch(
    proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    request: ControlRequest,
) -> ControlResponse {
    // A chooser is answered by a person, so it gets a person's budget; the rest
    // are answered by the application loop within a few milliseconds.
    let budget = if matches!(
        request,
        ControlRequest::PickFile | ControlRequest::PickDirectory
    ) {
        PICKER_TIMEOUT
    } else {
        REPLY_TIMEOUT
    };
    let (sender, receiver) = mpsc::channel();
    if proxy
        .send_event(UserEvent::Control {
            request,
            reply: sender,
        })
        .is_err()
    {
        return ControlResponse::Error {
            message: "application event loop is gone".to_string(),
        };
    }
    match receiver.recv_timeout(budget) {
        Ok(response) => response,
        Err(e) => ControlResponse::Error {
            message: format!("no response from the application: {e}"),
        },
    }
}

/// Send one request to the running application over a fresh connection.
pub fn send(endpoint: &UiEndpoint, request: &ControlRequest) -> Result<ControlResponse, String> {
    let addr = endpoint
        .addr
        .parse()
        .map_err(|e| format!("invalid endpoint address {:?}: {e}", endpoint.addr))?;
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|e| format!("cannot connect to {}: {e}", endpoint.addr))?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let wire = WireRequest {
        token: endpoint.token.clone(),
        request: request.clone(),
    };
    let mut body = serde_json::to_vec(&wire).map_err(|e| format!("cannot encode request: {e}"))?;
    body.push(b'\n');
    stream
        .write_all(&body)
        .map_err(|e| format!("cannot send request: {e}"))?;
    stream
        .flush()
        .map_err(|e| format!("cannot send request: {e}"))?;
    let mut line = String::new();
    BufReader::new(stream)
        .take(MAX_RESPONSE_BYTES + 1)
        .read_line(&mut line)
        .map_err(|e| format!("cannot read response: {e}"))?;
    serde_json::from_str(&line).map_err(|e| format!("invalid response: {e}"))
}

/// Wait for a child to exit and return its status together with the tail of
/// what it wrote to stderr.
fn wait_with_stderr(
    mut child: std::process::Child,
    mut stderr: Option<std::process::ChildStderr>,
) -> (Option<std::process::ExitStatus>, Vec<String>) {
    let capture = std::thread::scope(|scope| {
        let reader = stderr.take().map(|stderr| {
            scope.spawn(move || {
                let mut kept = Vec::new();
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    kept.push(line);
                    if kept.len() > CHILD_DIAGNOSTIC_LINES {
                        kept.remove(0);
                    }
                }
                kept
            })
        });
        let status = child.wait().ok();
        let lines = reader
            .and_then(|reader| reader.join().ok())
            .unwrap_or_default();
        (status, lines)
    });
    capture
}

/// Serve the configuration page and its protocol over HTTP.
///
/// The page is the document a `wry` window embeds; nothing else loads it
/// opens it, so it is served here rather than injected into a webview: one
/// carrier, one set of requests.
fn handle_http(
    mut stream: TcpStream,
    bound: &str,
    token: &str,
    tickets: &Arc<Mutex<BTreeMap<String, (Instant, Ticket)>>>,
    scoped: &Arc<Mutex<BTreeMap<String, u64>>>,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) -> std::io::Result<()> {
    let request = match read_http_request(&mut stream) {
        Ok(request) => request,
        Err(message) => return write_http(&mut stream, 400, "text/plain", message.as_bytes()),
    };
    // A page served on loopback can be reached by any local process and by a
    // rebinding DNS name: both the Host header and the token are checked.
    if !host_allowed(&request.host, bound) {
        return write_http(&mut stream, 403, "text/plain", b"host not allowed");
    }
    let (path, query) = request
        .path
        .split_once('?')
        .map_or((request.path.as_str(), ""), |(path, query)| (path, query));
    let parameter = |wanted: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(key, value)| (key == wanted).then(|| crate::webview::percent_decode(value)))
    };
    let ticket = parameter("ticket");
    let header_token = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-trayscripter-token"))
        .map(|(_, value)| value.clone());
    match (request.method.as_str(), path) {
        ("GET", "/settings" | "/settings/" | "/") => {
            // One ticket, one page. The token goes into that document and
            // nowhere else: no cookie to be sent by another origin, and no
            // secret in a URL that a process or a browser history can keep.
            let Some(ticket) = ticket else {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            };
            if redeem_ticket(tickets, &ticket, TicketRoute::Settings).is_none() {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            }
            let page = crate::settings::page_with_token(token);
            write_http(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                page.as_bytes(),
            )
        }
        // The browser fallback for a prompt: the page carries a token that can
        // answer this one confirmation and ask about a name, and nothing else.
        // The route does not consult the application, so a prompt that has
        // since gone serves a page whose first request says so.
        ("GET", "/confirm" | "/confirm/") => {
            let Some(ticket) = ticket else {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            };
            let Some(Ticket::Confirm(id)) = redeem_ticket(tickets, &ticket, TicketRoute::Confirm)
            else {
                return write_http(&mut stream, 401, "text/plain", b"invalid or used ticket");
            };
            let Ok(value) = new_token() else {
                return write_http(
                    &mut stream,
                    500,
                    "text/plain",
                    b"cannot mint a page token: no randomness available",
                );
            };
            if let Ok(mut scoped) = scoped.lock() {
                scoped.insert(value.clone(), id);
            }
            let page = crate::settings::page_with_token(&value);
            write_http(
                &mut stream,
                200,
                "text/html; charset=utf-8",
                page.as_bytes(),
            )
        }
        ("GET", "/settings.css") => write_http(
            &mut stream,
            200,
            "text/css; charset=utf-8",
            crate::settings::CSS.as_bytes(),
        ),
        ("GET", "/settings.js") => write_http(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            crate::settings::JS.as_bytes(),
        ),
        ("GET", "/page/format.mjs") => write_http(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            crate::settings::PAGE_FORMAT.as_bytes(),
        ),
        ("GET", "/page/draft.mjs") => write_http(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            crate::settings::PAGE_DRAFT.as_bytes(),
        ),
        ("GET", "/page/presets.mjs") => write_http(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            crate::settings::PAGE_PRESETS.as_bytes(),
        ),
        ("GET", "/page/diff.mjs") => write_http(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            crate::settings::PAGE_DIFF.as_bytes(),
        ),
        ("GET", "/page/fields.mjs") => write_http(
            &mut stream,
            200,
            "text/javascript; charset=utf-8",
            crate::settings::PAGE_FIELDS.as_bytes(),
        ),
        ("POST", "/rpc") => {
            // The credential is checked before the body is parsed: an
            // unauthenticated peer must not be able to spend the tray's CPU on
            // JSON, nor learn from a 400 whether the body was acceptable.
            let Some(provided) = header_token else {
                return write_http(
                    &mut stream,
                    401,
                    "application/json",
                    b"{\"type\":\"error\",\"message\":\"invalid token\"}",
                );
            };
            let Some(scope) = scope_of(token, scoped, &provided) else {
                return write_http(
                    &mut stream,
                    401,
                    "application/json",
                    b"{\"type\":\"error\",\"message\":\"invalid token\"}",
                );
            };
            let request: ControlRequest = match serde_json::from_slice(&request.body) {
                Ok(request) => request,
                Err(e) => {
                    let body =
                        format!("{{\"type\":\"error\",\"message\":\"invalid request: {e}\"}}");
                    return write_http(&mut stream, 400, "application/json", body.as_bytes());
                }
            };
            if !scope_allows(scope, &request) {
                return write_http(
                    &mut stream,
                    401,
                    "application/json",
                    b"{\"type\":\"error\",\"message\":\"invalid token\"}",
                );
            }
            // A chooser waits on the reader, and so does its reply.
            if matches!(
                request,
                ControlRequest::PickFile | ControlRequest::PickDirectory
            ) {
                let _ = stream.set_write_timeout(Some(PICKER_TIMEOUT));
            }
            let body = encoded_response(dispatch(&proxy, request));
            write_http(&mut stream, 200, "application/json", &body)
        }
        _ => write_http(&mut stream, 404, "text/plain", b"not found"),
    }
}

/// One parsed HTTP request, limited to what the page sends.
struct HttpRequest {
    method: String,
    path: String,
    host: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, String> {
    // One budget for the whole request, not per `read`: a peer that drips a byte
    // every few seconds would otherwise hold a connection slot forever. The
    // socket's own timeout only bounds each syscall.
    let deadline = Instant::now() + REQUEST_BUDGET;
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut end = None;
    while raw.len() < MAX_HTTP_BYTES {
        if Instant::now() >= deadline {
            return Err("request took too long".to_string());
        }
        let read = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        let searched = raw.len().saturating_sub(3);
        raw.extend_from_slice(&chunk[..read]);
        // Only the new bytes are searched (minus the three that could straddle
        // the boundary): rescanning everything after each read was quadratic.
        if let Some(position) = find_blank_line(&raw[searched..]) {
            end = Some(searched + position);
            break;
        }
    }
    let head_end = end.ok_or_else(|| "incomplete request".to_string())?;
    if head_end > MAX_HEADER_BYTES {
        return Err(format!(
            "request headers of {head_end} bytes are larger than the {MAX_HEADER_BYTES}-byte budget"
        ));
    }
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut start = lines
        .next()
        .ok_or_else(|| "no request line".to_string())?
        .split(' ');
    let method = start.next().unwrap_or_default().to_string();
    let path = start.next().unwrap_or_default().to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut length = 0usize;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if headers.len() >= MAX_HEADER_LINES {
            return Err(format!(
                "more than {MAX_HEADER_LINES} request headers; refused"
            ));
        }
        let name = name.trim().to_string();
        let value = value.trim().to_string();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().unwrap_or(0);
        }
        headers.push((name, value));
    }
    let host = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    // The body is bounded before a byte of it is read: `length` is whatever the
    // peer claimed, and this runs before the Host and token checks, so an
    // unauthenticated peer must not be able to make the tray allocate.
    let budget = MAX_HTTP_BYTES.saturating_sub(head_end);
    if length > budget {
        return Err(format!(
            "request body of {length} bytes is larger than the {budget}-byte budget"
        ));
    }
    let mut body = raw[head_end..].to_vec();
    while body.len() < length {
        if Instant::now() >= deadline {
            return Err("request body took too long".to_string());
        }
        let read = stream.read(&mut chunk).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        let room = budget.saturating_sub(body.len());
        body.extend_from_slice(&chunk[..read.min(room)]);
        if room == 0 {
            break;
        }
    }
    body.truncate(length);
    Ok(HttpRequest {
        method,
        path,
        host,
        headers,
        body,
    })
}

/// Offset just past the blank line that ends the headers.
fn find_blank_line(raw: &[u8]) -> Option<usize> {
    raw.windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|position| position + 4)
}

/// True for the loopback names the server can legitimately be reached under.
fn host_allowed(host: &str, bound: &str) -> bool {
    host == bound || host == format!("localhost:{}", bound.rsplit(':').next().unwrap_or_default())
}

fn write_http(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'self'; script-src 'self'; \
         img-src 'self' data: blob:; connect-src 'self'; form-action 'none'; \
         base-uri 'none'\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

/// The part of the log file written before this run.
///
/// `start` is the file length when the tray process opened the log, so the
/// result holds exactly the earlier runs. A partial trailing line is dropped
/// and the last [`MAX_LOG_FILE_BYTES`] are kept when the file is larger.
pub fn read_log_history(path: &Path, start: u64) -> Result<(String, usize, bool), String> {
    use std::io::{Read, Seek, SeekFrom};

    if start == 0 {
        return Ok((String::new(), 0, false));
    }
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let len = file
        .metadata()
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?
        .len();
    let end = len.min(start);
    let truncated = end > MAX_LOG_FILE_BYTES;
    let from = end.saturating_sub(MAX_LOG_FILE_BYTES);
    file.seek(SeekFrom::Start(from))
        .map_err(|e| format!("cannot seek {}: {e}", path.display()))?;
    let mut buffer = Vec::new();
    file.take(end - from)
        .read_to_end(&mut buffer)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut text = String::from_utf8_lossy(&buffer).to_string();
    if from > 0 {
        // Drop the partial first line produced by seeking into the middle.
        if let Some(index) = text.find('\n') {
            text.drain(..=index);
        }
    }
    // Drop the partial last line: the run that wrote it is still appending.
    if !text.ends_with('\n') {
        if let Some(index) = text.rfind('\n') {
            text.truncate(index + 1);
        } else {
            text.clear();
        }
    }
    let (text, trimmed) = crate::logging::tail_lines(&text, HISTORY_VIEW_LINES);
    let lines = text.lines().count();
    Ok((text, lines, truncated || trimmed))
}

/// Largest portion of the log file the history view loads.
const MAX_LOG_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Lines of earlier runs the history view lays out.
const HISTORY_VIEW_LINES: usize = 2_000;

/// Server handle. The endpoint file is removed on drop.
pub struct ControlServer {
    endpoint: PathBuf,
    addr: String,
    token: String,
    /// Tickets handed out for the configuration page, each usable once.
    tickets: Arc<Mutex<BTreeMap<String, (Instant, Ticket)>>>,
    /// Tokens minted for one prompt's page, against the confirmation they may
    /// answer.
    scoped: Arc<Mutex<BTreeMap<String, u64>>>,
    /// Where the next configuration window should open: (plugin id, tab).
    ///
    /// The window runs as its own process on Linux and asks for its page URL
    /// itself, so the place it should show has to wait here until it does.
    page_hint: Arc<Mutex<Option<(String, String)>>>,
    stop: Arc<AtomicBool>,
}

impl ControlServer {
    pub fn start(proxy: tao::event_loop::EventLoopProxy<UserEvent>) -> anyhow::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let token = new_token()?;
        let endpoint = endpoint_path();
        if let Some(parent) = endpoint.parent() {
            crate::fsutil::create_private_dir(parent)?;
        }
        let body = serde_json::to_vec_pretty(&UiEndpoint {
            addr: addr.clone(),
            token: token.clone(),
        })?;
        crate::fsutil::write_private(&endpoint, &body)?;
        let stop = Arc::new(AtomicBool::new(false));
        let tickets: Arc<Mutex<BTreeMap<String, (Instant, Ticket)>>> =
            Arc::new(Mutex::new(BTreeMap::new()));
        let scoped: Arc<Mutex<BTreeMap<String, u64>>> = Arc::new(Mutex::new(BTreeMap::new()));
        let server = Self {
            page_hint: Arc::new(Mutex::new(None)),
            endpoint,
            addr,
            token: token.clone(),
            tickets: Arc::clone(&tickets),
            scoped: Arc::clone(&scoped),
            stop: Arc::clone(&stop),
        };
        let bound = server.addr.clone();
        accept_connections(listener, stop, "control", move |stream| {
            if let Err(e) =
                handle_connection(stream, &bound, &token, &tickets, &scoped, proxy.clone())
            {
                log::debug!("control connection closed: {e}");
            }
        });
        Ok(server)
    }

    pub fn endpoint_path(&self) -> &Path {
        &self.endpoint
    }

    /// The address and token a separate process needs to talk to the control
    /// server, as the menu process does.
    pub fn endpoint(&self) -> UiEndpoint {
        UiEndpoint {
            addr: self.addr.clone(),
            token: self.token.clone(),
        }
    }

    /// The configuration page URL, as the window that shows it loads it.
    ///
    /// The URL carries a **ticket**, never the token: a URL can end up in a
    /// process's arguments (a command line is readable by every local user) or
    /// in a browser's history. Redeeming the ticket answers with the page, and
    /// the token reaches the page inside that document only.
    ///
    /// `None` when no ticket can be minted (no randomness): a predictable
    /// ticket is worse than a page that refuses to open.
    pub fn page_url(&self) -> Option<String> {
        self.page_url_at(None, None)
    }

    /// A page URL that opens on a plugin's detail tab.
    ///
    /// The values travel as query parameters on the one-use page URL, so the
    /// page needs no second channel and no credential is involved.
    pub fn page_url_at(&self, plugin: Option<&str>, tab: Option<&str>) -> Option<String> {
        let mut url = ticket_url(&self.addr, &self.tickets, Ticket::Settings)?;
        if let Some(plugin) = plugin {
            url.push_str(&format!("&plugin={}", percent_encode(plugin)));
        }
        if let Some(tab) = tab {
            url.push_str(&format!("&tab={}", percent_encode(tab)));
        }
        if std::env::var("TRAYSCRIPTER_RULER").is_ok() {
            url.push_str("&ruler=1");
        }
        Some(url)
    }

    /// Remember where the next window should open.
    pub fn set_page_hint(&self, plugin: &str, tab: &str) {
        if let Ok(mut hint) = self.page_hint.lock() {
            *hint = Some((plugin.to_string(), tab.to_string()));
        }
    }

    /// Take the pending hint, if any: a hint describes one window.
    pub fn take_page_hint(&self) -> Option<(String, String)> {
        self.page_hint.lock().ok().and_then(|mut hint| hint.take())
    }

    /// Drop a pending hint nobody is going to use.
    pub fn clear_page_hint(&self) {
        if let Ok(mut hint) = self.page_hint.lock() {
            *hint = None;
        }
    }

    /// A page URL for a process that can reach this server, used by the
    /// configuration window and by anything that asks over the control protocol.
    pub fn settings_url(&self) -> Result<String, String> {
        self.settings_url_at(None, None)
    }

    /// The same URL, opening on `plugin`'s `tab`.
    pub fn settings_url_at(
        &self,
        plugin: Option<&str>,
        tab: Option<&str>,
    ) -> Result<String, String> {
        self.page_url_at(plugin, tab)
            .ok_or_else(|| "cannot mint a page ticket: no randomness available".to_string())
    }

    /// A one-use URL for the browser fallback: the page of one prompt, which
    /// is the only thing its token can answer.
    pub fn confirm_url(&self, id: u64) -> Result<String, String> {
        ticket_url(&self.addr, &self.tickets, Ticket::Confirm(id))
            .ok_or_else(|| "cannot mint a confirmation ticket: no randomness available".to_string())
    }

    /// Forget every token minted for a confirmation's page, so a tab left open
    /// cannot answer a prompt that is no longer waiting.
    pub fn drop_scoped(&self, id: u64) {
        if let Ok(mut scoped) = self.scoped.lock() {
            scoped.retain(|_, token_id| *token_id != id);
        }
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop so the listener is released.
        if let Ok(addr) = self.addr.parse::<std::net::SocketAddr>() {
            let _ = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT);
        }
        // Only remove the endpoint if it still describes this instance: a
        // second tray process may have taken it over.
        let ours = std::fs::read_to_string(&self.endpoint)
            .ok()
            .and_then(|raw| serde_json::from_str::<UiEndpoint>(&raw).ok())
            .is_some_and(|endpoint| endpoint.addr == self.addr && endpoint.token == self.token);
        if ours {
            let _ = std::fs::remove_file(&self.endpoint);
        }
    }
}

/// Path of the registration file of a separate configuration window.
pub fn settings_window_path() -> PathBuf {
    crate::platform::data_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("settings-window.json")
}

/// Registration of a separate configuration window: its process and address.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SettingsWindowRegistration {
    pub pid: u32,
    pub addr: String,
    /// The token the window requires on its control socket. The file is 0600, so
    /// this is owner-only; without it any local process could scan the port and
    /// close or raise the window.
    pub token: String,
}

/// Publish where this settings window listens, replacing a stale file, and
/// return the token its control socket now requires.
pub fn publish_settings_window(addr: &str) -> std::io::Result<String> {
    let path = settings_window_path();
    if let Some(parent) = path.parent() {
        crate::fsutil::create_private_dir(parent)?;
    }
    let token =
        new_token().map_err(|e| std::io::Error::other(format!("cannot read random bytes: {e}")))?;
    let registration = SettingsWindowRegistration {
        pid: std::process::id(),
        addr: addr.to_string(),
        token: token.clone(),
    };
    let body = serde_json::to_vec_pretty(&registration)
        .map_err(|e| std::io::Error::other(format!("cannot encode registration: {e}")))?;
    crate::fsutil::write_private(&path, &body)?;
    Ok(token)
}

/// Remove the registration if it is still ours.
pub fn unpublish_settings_window() {
    let path = settings_window_path();
    let ours = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<SettingsWindowRegistration>(&raw).ok())
        .is_some_and(|registration| registration.pid == std::process::id());
    if ours {
        let _ = std::fs::remove_file(&path);
    }
}

/// Why a signal did not reach the configuration window.
#[derive(Debug)]
pub enum SignalError {
    /// There is no window: no registration, or nothing listening on it. The
    /// registration is removed, because the window is really gone.
    NoWindow(String),
    /// The window is registered and accepted the connection, but did not answer
    /// in time — a stranger holding its connection slots, or a busy process. The
    /// registration stays: deleting it would orphan a window that is still on
    /// screen, and the tray would open a duplicate next time.
    NoAnswer(String),
}

impl std::fmt::Display for SignalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SignalError::NoWindow(message) | SignalError::NoAnswer(message) => f.write_str(message),
        }
    }
}

/// Ask the separate configuration window to raise itself, to close, or to pick
/// a file.
pub fn signal_settings_window(signal: &str) -> Result<String, SignalError> {
    signal_settings_window_inner(signal).map_err(|error| match error {
        SignalError::NoWindow(message) => {
            // Only a window that is really gone loses its registration.
            let _ = std::fs::remove_file(settings_window_path());
            SignalError::NoWindow(message)
        }
        other => other,
    })
}

fn signal_settings_window_inner(signal: &str) -> Result<String, SignalError> {
    let path = settings_window_path();
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| SignalError::NoWindow(format!("no configuration window: {e}")))?;
    let registration: SettingsWindowRegistration = serde_json::from_str(&raw)
        .map_err(|e| SignalError::NoWindow(format!("invalid {}: {e}", path.display())))?;
    let addr = registration.addr.parse().map_err(|e| {
        SignalError::NoWindow(format!("invalid address {}: {e}", registration.addr))
    })?;
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(|e| {
        SignalError::NoWindow(format!("cannot reach the configuration window: {e}"))
    })?;
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    stream
        .write_all(format!("{} {signal}\n", registration.token).as_bytes())
        .map_err(|e| {
            SignalError::NoAnswer(format!("cannot signal the configuration window: {e}"))
        })?;
    let mut reply = String::new();
    if BufReader::new(stream).read_line(&mut reply).is_err() || reply.trim().is_empty() {
        return Err(SignalError::NoAnswer(
            "the configuration window did not answer; another process may be holding its connection"
                .to_string(),
        ));
    }
    Ok(reply.trim().to_string())
}

/// Lines of a child's stderr kept for a failure report.
const CHILD_DIAGNOSTIC_LINES: usize = 40;

/// Start the configuration window as its own process, or raise the open one.
///
/// No page URL is passed: the window reads the endpoint file (0600) to reach the
/// control protocol and asks for a one-use page URL itself, so no credential ever
/// travels through a command line.
/// Open the configuration window, or raise it when one is already running.
///
/// `Ok(true)` says an existing window was raised: it will not ask for a page
/// URL, so a pending deep link has not been used.
pub fn launch_settings_window() -> Result<bool, String> {
    launch_settings_window_with(None)
}

/// What a menu process needs before it can open a menu.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MenuWindowSpec {
    pub endpoint: UiEndpoint,
    pub plugin: crate::plugin::PluginId,
    /// `auto`, `layer-shell`, `fullscreen` or `x11`.
    pub surface: String,
    /// The monitor the menu belongs to, in physical pixels.
    pub monitor: (f64, f64, f64, f64),
    pub factor: f64,
    pub devtools: bool,
    /// The level the tray logs at, so the menu process says as much as it does.
    #[serde(default)]
    pub log_level: String,
    /// `auto`, `screenshot` or `transparent`: what the menu puts behind its
    /// panels. `auto` and `transparent` leave the window transparent wherever
    /// the surface composites, so the compositor decides what shows there; an
    /// X11 surface with no compositor behind it carries a grab instead.
    #[serde(default)]
    pub backdrop: String,
    /// Whether the desktop behind the menu is a compositing one: a Wayland
    /// session always is, so an X11 window there is transparent instead of
    /// carrying a screen grab (XWayland cannot see Wayland-native windows, so a
    /// grab there is black). An X11 session answers with its compositing
    /// manager's state, which the toolkit reports.
    #[serde(default)]
    pub composited: bool,
    /// Pin the toolkit's DPI to a neutral value before the engine starts. A
    /// retry sets this: a session that publishes no DPI makes the engine's
    /// device pixel ratio nonsense, and the value has to be right *before* the
    /// page is created — it is read once, at realise time.
    #[serde(default)]
    pub fix_resolution: bool,
}

/// The file a menu process is started with, in the private data directory.
pub fn menu_spec_path(seed: u64) -> PathBuf {
    crate::platform::data_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join(format!("menu-{seed}.json"))
}

/// A running menu process.
///
/// The menu process outlives the call that starts it, and it can die two ways:
/// the tray closing the menu, or the WebKitGTK Wayland abort. The supervisor
/// thread tells those apart, retries once with the dmabuf renderer disabled
/// (the mitigation the configuration window already uses), and reports a
/// failure to the tray so it can fall back to the native menu instead of
/// leaving the person with no menu at all.
#[cfg(all(feature = "webview", target_os = "linux"))]
pub struct MenuProcess {
    child: std::sync::Arc<std::sync::Mutex<Option<std::process::Child>>>,
    closing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The running process, so the menu can be ended even while the supervisor
    /// holds the `Child` in `wait()` — which is almost always.
    pid: std::sync::Arc<std::sync::atomic::AtomicU32>,
    /// True while the supervisor is between spawn and reap. The `Child` slot is
    /// empty for most of the process's life, so this is what "running" means.
    running: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Which surface a retry asks for.
#[cfg(all(feature = "webview", target_os = "linux"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RetrySurface {
    /// Whatever the spec asked for.
    AsAsked,
    /// The compositor's own surfaces.
    Wayland,
    /// An X11 window through XWayland.
    X11,
}

/// Which renderer a retry asks for.
#[cfg(all(feature = "webview", target_os = "linux"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RetryRenderer {
    /// WebKit's own choice, accelerated where it works.
    Accelerated,
    /// The software fallback, which also turns off accelerated compositing.
    Software,
}

#[cfg(all(feature = "webview", target_os = "linux"))]
impl MenuProcess {
    pub fn start(
        spec: &std::path::Path,
        x11_only: bool,
        proxy: tao::event_loop::EventLoopProxy<crate::app::UserEvent>,
        plugin: crate::plugin::PluginId,
    ) -> Result<Self, String> {
        let child = spawn_menu_process(spec, x11_only, false)?;
        // A retry must keep the surface the caller asked for; only the renderer
        // and the DPI are what it changes.
        let mut asked_x11 = x11_only;
        let pid = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(child.id()));
        let slot = std::sync::Arc::new(std::sync::Mutex::new(Some(child)));
        let closing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let watched = std::sync::Arc::clone(&slot);
        let closed_by_us = std::sync::Arc::clone(&closing);
        let pid_for_retries = std::sync::Arc::clone(&pid);
        let alive = std::sync::Arc::clone(&running);
        let spec_path = spec.to_path_buf();
        std::thread::spawn(move || {
            let spec = spec_path;
            let mut attempts = 0u8;
            // The renderer choice is sticky: once the accelerated path has
            // failed, a DPI or surface retry must not turn it back on.
            let dmabuf_disabled = std::cell::Cell::new(false);
            // One respawn, four ways to ask for it: the surface, the DPI and the
            // renderer are the axes, and passing them as positional booleans at
            // five call sites invited a swapped pair.
            let mut restart = |surface: RetrySurface, renderer: RetryRenderer| -> bool {
                // `AsAsked` must keep the surface the spec asked for: a
                // renderer retry that dropped `GDK_BACKEND=x11` silently moved
                // an `x11` menu onto the Wayland surfaces.
                // `AsAsked` keeps the surface the spec names (an `x11` menu
                // stays X11 across a renderer or DPI retry); an explicit
                // `Wayland` retry is the one case that leaves it, because the
                // X surface was what failed.
                let x11_only = match surface {
                    RetrySurface::X11 => true,
                    RetrySurface::Wayland => false,
                    RetrySurface::AsAsked => asked_x11,
                };
                let disable_dmabuf = renderer == RetryRenderer::Software || dmabuf_disabled.get();
                match spawn_menu_process(&spec, x11_only, disable_dmabuf) {
                    Ok(child) => {
                        // The spec may have been rewritten by the caller: what
                        // was spawned is the surface "as asked" from now on.
                        asked_x11 = x11_only;
                        adopt_menu_child(&watched, &pid_for_retries, child);
                        alive.store(true, std::sync::atomic::Ordering::SeqCst);
                        true
                    }
                    Err(e) => {
                        log::warn!("cannot restart the menu process: {e}");
                        false
                    }
                }
            };
            loop {
                let (status, lines, renderer_failed) = {
                    let taken = watched.lock().ok().and_then(|mut slot| slot.take());
                    match taken {
                        Some(mut child) => {
                            let pid = child.id();
                            let failed =
                                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                            let stderr = child.stderr.take();
                            // The child reports its surface, the page's own
                            // state and any failure; those lines are worth
                            // having as they happen, not only after it exits.
                            let flag = std::sync::Arc::clone(&failed);
                            let reader = std::thread::spawn(move || {
                                let mut kept: Vec<String> = Vec::new();
                                if let Some(stderr) = stderr {
                                    for line in std::io::BufReader::new(stderr)
                                        .lines()
                                        .map_while(Result::ok)
                                    {
                                        if !line.trim().is_empty() {
                                            log::info!("menu process: {line}");
                                        }
                                        // A page that is laid out but never
                                        // painted is invisible, so the engine's
                                        // own complaint is the signal: end it
                                        // and let the supervisor retry with the
                                        // shared-memory renderer.
                                        if crate::webview::is_renderer_error(std::slice::from_ref(
                                            &line,
                                        )) {
                                            flag.store(true, std::sync::atomic::Ordering::SeqCst);
                                            unsafe {
                                                libc::kill(pid as libc::pid_t, libc::SIGKILL);
                                            }
                                        }
                                        kept.push(line);
                                        if kept.len() > CHILD_DIAGNOSTIC_LINES {
                                            kept.remove(0);
                                        }
                                    }
                                }
                                kept
                            });
                            let status = child.wait().ok();
                            // Reaped, so neither the number nor "running" may
                            // outlive it. This happens before the reader is
                            // joined: a descendant can hold the stderr pipe for
                            // as long as it likes, and the queue must not report
                            // a dead menu as running while that lasts.
                            pid_for_retries.store(0, std::sync::atomic::Ordering::SeqCst);
                            alive.store(false, std::sync::atomic::Ordering::SeqCst);
                            let lines = reader.join().unwrap_or_default();
                            let failed = failed.load(std::sync::atomic::Ordering::SeqCst);
                            (status, lines, failed)
                        }
                        None => {
                            alive.store(false, std::sync::atomic::Ordering::SeqCst);
                            return;
                        }
                    }
                };
                if closed_by_us.load(std::sync::atomic::Ordering::SeqCst) {
                    alive.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                log::debug!("menu process exited: {status:?}");
                if renderer_failed && !dmabuf_disabled.get() {
                    dmabuf_disabled.set(true);
                    log::warn!(
                        "the engine could not allocate its rendering buffer; retrying with the dmabuf renderer disabled"
                    );
                    if restart(RetrySurface::AsAsked, RetryRenderer::Software) {
                        continue;
                    }
                }
                let wayland_died = crate::webview::is_wayland_display_error(&lines);
                if matches!(status, Some(status) if status.success()) && !wayland_died {
                    // The menu page closed itself, or its window was destroyed:
                    // that is a dismissal, and the app has to hear it, or it
                    // keeps a menu it can never show again.
                    let _ = proxy.send_event(crate::app::UserEvent::MenuProcessEnded {
                        plugin: plugin.clone(),
                    });
                    alive.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                let failed = !matches!(status, Some(status) if status.success());
                // A page that could not be laid out: first respawn on the same
                // surface with the DPI pinned, because the engine reads its
                // device ratio once, when it is created; then on X11, where the
                // ratio comes from the session's Xft DPI.
                let unusable = status.and_then(|status| status.code())
                    == Some(crate::webview::EXIT_UNUSABLE_VIEWPORT);
                if unusable && attempts == 0 {
                    attempts += 1;
                    if retry_flag(&spec, "fix_resolution") {
                        log::warn!(
                            "the menu could not be laid out; retrying with the DPI pinned before the engine starts"
                        );
                        if restart(RetrySurface::AsAsked, RetryRenderer::Accelerated) {
                            continue;
                        }
                    } else {
                        log::warn!("cannot rewrite the menu spec for a DPI-pinned retry");
                    }
                }
                if unusable && attempts <= 1 {
                    attempts = 2;
                    if retry_surface(&spec, "x11") {
                        log::warn!("the menu still cannot be laid out; retrying on X11");
                        if restart(RetrySurface::X11, RetryRenderer::Accelerated) {
                            continue;
                        }
                    }
                }

                let was_x11 = {
                    let spec = std::fs::read_to_string(&spec).ok();
                    spec.and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
                        .and_then(|value| value.get("surface")?.as_str().map(str::to_string))
                        .as_deref()
                        == Some("x11")
                };
                if attempts == 0 && was_x11 && failed {
                    attempts += 1;
                    log::warn!(
                        "the menu process could not use X11 ({status:?}); retrying on the Wayland surfaces"
                    );
                    if retry_surface(&spec, "auto")
                        && restart(RetrySurface::Wayland, RetryRenderer::Accelerated)
                    {
                        continue;
                    }
                }
                if attempts == 0 && (wayland_died || failed) {
                    attempts += 1;
                    log::warn!(
                        "the menu process exited with {status:?}; retrying with the dmabuf renderer disabled"
                    );
                    if restart(RetrySurface::AsAsked, RetryRenderer::Software) {
                        continue;
                    }
                }
                if closed_by_us.load(std::sync::atomic::Ordering::SeqCst) {
                    alive.store(false, std::sync::atomic::Ordering::SeqCst);
                    return;
                }
                let _ = proxy.send_event(crate::app::UserEvent::MenuProcessFailed {
                    plugin: plugin.clone(),
                });
                alive.store(false, std::sync::atomic::Ordering::SeqCst);
                return;
            }
        });
        Ok(Self {
            child: slot,
            closing,
            pid,
            running,
        })
    }

    pub fn is_running(&self) -> bool {
        self.running.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn kill(&self) {
        self.closing
            .store(true, std::sync::atomic::Ordering::SeqCst);
        // The supervisor takes the `Child` out of the slot to wait on it, so the
        // slot is empty for most of the process's life and the signal has to go
        // by pid. When the slot *does* hold it, `wait` reaps it and the number
        // is free again — signalling it then could reach a stranger, so the pid
        // path is only taken when nothing was reaped here.
        let reaped = match self.child.lock() {
            Ok(mut slot) => match slot.take() {
                Some(mut child) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    true
                }
                None => false,
            },
            Err(_) => false,
        };
        let pid = self.pid.load(std::sync::atomic::Ordering::SeqCst);
        if !reaped && pid > 0 {
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
        }
        self.pid.store(0, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(all(feature = "webview", target_os = "linux"))]
fn spawn_menu_process(
    spec: &std::path::Path,
    x11_only: bool,
    disable_dmabuf: bool,
) -> Result<std::process::Child, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate the executable: {e}"))?;
    let mut command = std::process::Command::new(exe);
    command
        .arg("--menu-window")
        .arg(spec)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    crate::platform::hide_console(&mut command);
    command.envs(crate::platform::display_env());
    if x11_only {
        // A tray started over ssh inherits no DISPLAY, but the session it was
        // started in usually runs XWayland. The socket names the display.
        let display_set = std::env::var("DISPLAY")
            .map(|display| !display.trim().is_empty())
            .unwrap_or(false);
        if !display_set {
            if let Some(display) = find_x_display() {
                log::info!("menu process: no DISPLAY in the environment; using {display}");
                command.env("DISPLAY", &display);
                // The display number alone is not enough: without the session's
                // cookie X refuses the connection with "Authorization
                // required".
                match std::env::var("XAUTHORITY") {
                    Ok(authority) if !authority.trim().is_empty() => {}
                    _ => {
                        if let Some(authority) = find_x_authority() {
                            log::info!("menu process: using X authority {authority}");
                            command.env("XAUTHORITY", authority);
                        }
                    }
                }
            }
        }
        // A menu asked to place itself like an X11 window needs GDK to use X11,
        // even when the session is Wayland: XWayland gives it the placement the
        // compositor refuses.
        log::debug!("menu process: asking the toolkit for an X11 surface");
        command.env("GDK_BACKEND", "x11");
    }
    if disable_dmabuf {
        // The acceleration path is the default; this is the retry after it has
        // proven it cannot allocate its buffer on this driver. Disabling the
        // DMA-BUF renderer alone still leaves WebKit's accelerated compositing
        // in place, whose partial updates do not survive on an X11 surface: the
        // page then repaints only the rows that change. The retry is the
        // software renderer, so both are turned off together.
        command.env("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        command.env("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }
    // The menu belongs to the tray by intent: a tray that goes away must not
    // leave a menu covering the screen.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
    }
    command
        .spawn()
        .map_err(|e| format!("cannot start the menu process: {e}"))
}

/// Take ownership of a (re)started menu process: the slot for the supervisor's
/// bookkeeping, and the pid the tray ends the menu by. Both have to move
/// together — a retry that updated only the slot left the menu unclosable.
#[cfg(all(feature = "webview", target_os = "linux"))]
fn adopt_menu_child(
    slot: &std::sync::Arc<std::sync::Mutex<Option<std::process::Child>>>,
    pid: &std::sync::Arc<std::sync::atomic::AtomicU32>,
    child: std::process::Child,
) {
    pid.store(child.id(), std::sync::atomic::Ordering::SeqCst);
    if let Ok(mut slot) = slot.lock() {
        *slot = Some(child);
    }
}

/// Set a boolean flag in a menu spec, for a retry with different handling.
#[cfg(all(feature = "webview", target_os = "linux"))]
fn retry_flag(spec: &std::path::Path, flag: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(spec) else {
        return false;
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    value[flag] = serde_json::Value::Bool(true);
    match serde_json::to_vec(&value) {
        Ok(body) => crate::fsutil::write_private(spec, &body).is_ok(),
        Err(_) => false,
    }
}

/// An X authority file belonging to this session, if one can be found.
///
/// A Wayland session's XWayland keeps its cookie in the session runtime
/// directory (`$XDG_RUNTIME_DIR/xauth_*`, which is `/run/user/<uid>` for the
/// logged-in session, not the runtime directory an ssh login inherits).
#[cfg(all(feature = "webview", target_os = "linux"))]
fn find_x_authority() -> Option<String> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dirs) = std::env::var_os("XDG_RUNTIME_DIR") {
        candidates.extend(authority_files(std::path::Path::new(&dirs)));
    }
    candidates.extend(authority_files(std::path::Path::new(&format!(
        "/run/user/{}",
        unsafe { libc::getuid() }
    ))));
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".Xauthority"));
    }
    let found = candidates.into_iter().find(|path| path.is_file());
    found.map(|path| path.to_string_lossy().into_owned())
}

/// Every `xauth_*` file in a directory, newest first.
#[cfg(all(feature = "webview", target_os = "linux"))]
fn authority_files(directory: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("xauth_"))
        .filter_map(|entry| {
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, entry.path()))
        })
        .collect();
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    files.into_iter().map(|(_, path)| path).collect()
}

/// Rewrite the surface in a menu spec, for a retry on another kind of surface.
#[cfg(all(feature = "webview", target_os = "linux"))]
fn retry_surface(spec: &std::path::Path, surface: &str) -> bool {
    let Ok(raw) = std::fs::read_to_string(spec) else {
        return false;
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    value["surface"] = serde_json::Value::String(surface.to_string());
    match serde_json::to_vec(&value) {
        Ok(body) => crate::fsutil::write_private(spec, &body).is_ok(),
        Err(_) => false,
    }
}

/// The first X display with a socket in `/tmp/.X11-unix`, as `:0`.
#[cfg(all(feature = "webview", target_os = "linux"))]
fn find_x_display() -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir("/tmp/.X11-unix")
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_prefix('X').map(str::to_string)
        })
        .collect();
    names.sort();
    names.into_iter().next().map(|number| format!(":{number}"))
}

/// Start the window; if it dies on the Wayland display error the first time,
/// try once more with the accelerated renderer switched off, which is the
/// mitigation that survives every WebKitGTK version we can meet.
fn launch_settings_window_with(fallback: Option<&'static str>) -> Result<bool, String> {
    match signal_settings_window("focus") {
        Ok(_) => {
            log::info!("raised the open configuration window");
            // No new window process was started, so nothing will ask for the
            // page URL and a pending place would leak into a later window.
            return Ok(true);
        }
        // A window that is registered but silent is still there: opening a
        // second one would leave an unregistered window on screen.
        Err(error @ SignalError::NoAnswer(_)) => return Err(error.to_string()),
        Err(SignalError::NoWindow(_)) => {}
    }
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate the executable: {e}"))?;
    let mut command = std::process::Command::new(exe);
    command
        .arg("--settings-window")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    crate::platform::hide_console(&mut command);
    #[cfg(all(unix, not(target_os = "macos")))]
    command.envs(crate::platform::display_env());
    if let Some(level) = fallback {
        command.env("WEBKIT_DISABLE_DMABUF_RENDERER", level);
    }
    // The window is a child of the tray by intent: if the tray goes away,
    // however it goes away, the window must not outlive it.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start the configuration window: {e}"))?;
    let stderr = child.stderr.take();
    // The window outlives this call; report a failure it exited with, and fall
    // back once to the slower renderer if the Wayland connection is what died.
    std::thread::spawn(move || {
        let (status, lines) = wait_with_stderr(child, stderr);
        match status {
            Some(status) if status.success() => log::debug!("configuration window closed"),
            Some(status) => {
                log::warn!("the configuration window exited with {status}");
                for line in &lines {
                    log::warn!("configuration window: {line}");
                }
                if fallback.is_none() && crate::webview::is_wayland_display_error(&lines) {
                    log::warn!("configuration window: Wayland display error; retrying with the dmabuf renderer disabled");
                    if let Err(e) = launch_settings_window_with(Some("1")) {
                        log::warn!("{e}");
                    }
                }
            }
            None => log::warn!("cannot wait for the configuration window"),
        }
    });
    // A new window process is running and will ask for its page URL.
    Ok(false)
}

/// Close the separate configuration window, if one is open.
pub fn close_settings_window() {
    if let Err(e) = signal_settings_window("close") {
        log::debug!("the configuration window was not closed: {e}");
    }
}

/// Ask the window to run a chooser and wait for its answer.
#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(request: &ControlRequest) -> serde_json::Value {
        let json = serde_json::to_value(request).unwrap();
        let wire = serde_json::json!({"token": "t", "request": json});
        let parsed: WireRequest = serde_json::from_value(wire).unwrap();
        serde_json::to_value(parsed.request).unwrap()
    }

    // Regression: the header-count check ran before the field split, so the
    // blank lines that terminate the block were counted as headers and a
    // request with exactly 64 fields was refused as "more than 64".
    #[test]
    fn a_request_with_exactly_the_header_cap_is_accepted() {
        for (count, allowed) in [(64usize, true), (65, false)] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback listener");
            let addr = listener.local_addr().expect("an address");
            let client = std::thread::spawn(move || {
                use std::io::Write;
                let mut client = std::net::TcpStream::connect(addr).expect("a connection");
                let mut request = String::from("GET /settings HTTP/1.1\r\n");
                for index in 0..count {
                    request.push_str(&format!("x{index}: y\r\n"));
                }
                request.push_str("\r\n");
                client
                    .write_all(request.as_bytes())
                    .expect("a written request");
                client
            });
            let (mut stream, _) = listener.accept().expect("an accepted client");
            let parsed = read_http_request(&mut stream);
            match allowed {
                true => match parsed {
                    Ok(request) => assert_eq!(request.headers.len(), count),
                    Err(error) => panic!("the cap includes this many fields: {error}"),
                },
                false => match parsed {
                    Ok(request) => panic!("refused, got {} headers", request.headers.len()),
                    Err(error) => assert!(error.contains("more than 64"), "{error}"),
                },
            }
            // Kept alive until the request is parsed: a closed socket would read
            // as a truncated request instead.
            drop(client.join().expect("the writer thread"));
        }
    }

    // Regression: the menu process used to survive its own close, because the
    // supervisor holds the `Child` in `wait()` and the tray then had nothing to
    // kill. The process is ended by pid, which does not depend on who holds the
    // handle.
    #[cfg(all(feature = "webview", target_os = "linux"))]
    #[test]
    fn killing_a_menu_process_ends_it_by_pid() {
        // The supervisor holds the `Child` in `wait()` for almost all of the
        // process's life, so the slot is empty and the signal can only go by pid.
        // The test builds the same shape and calls the same method the app does;
        // it keeps the handle only to reap what it started.
        let mut child = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg("sleep 30")
            .spawn()
            .expect("a shell must be started");
        let pid = child.id();
        let process = MenuProcess {
            child: std::sync::Arc::new(std::sync::Mutex::new(None)),
            closing: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            pid: std::sync::Arc::new(std::sync::atomic::AtomicU32::new(pid)),
            running: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)),
        };
        process.kill();
        assert!(
            process.closing.load(std::sync::atomic::Ordering::SeqCst),
            "a killed menu is marked as closed, so its supervisor stays quiet"
        );
        let status = child.wait().expect("the child must be reaped");
        assert!(
            !status.success(),
            "a killed process does not exit successfully"
        );
    }

    // Regression: the UI process used to be spawned with its stderr sent to
    // /dev/null and no exit status watched, so a UI that could not open a
    // window vanished with no log anywhere.
    #[test]
    fn a_failing_ui_child_reports_its_stderr_and_status() {
        let mut command = failing_child_command();
        command
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        let mut child = command.spawn().unwrap();
        let stderr = child.stderr.take();
        let (status, lines) = wait_with_stderr(child, stderr);
        let status = status.expect("the child must be reaped");
        assert_eq!(status.code(), Some(3));
        // Both shells can leave incidental whitespace before a separator (`cmd`
        // keeps the space that preceded `&`), which says nothing about what this
        // measures: the lines, in their order, and the child's status.
        let lines: Vec<&str> = lines.iter().map(|line| line.trim_end()).collect();
        assert_eq!(lines, vec!["cannot connect to display", "second"]);
    }

    /// A child that writes two diagnostics to stderr and exits 3, in the shell
    /// the platform has.
    #[cfg(unix)]
    fn failing_child_command() -> std::process::Command {
        let mut command = std::process::Command::new("/bin/sh");
        // The shell's own locale warning would be a third stderr line on a host
        // without the caller's locale, which is nothing to do with what this test
        // measures.
        command
            .env("LC_ALL", "C")
            .arg("-c")
            .arg("echo 'cannot connect to display' >&2; echo second >&2; exit 3");
        command
    }

    /// Windows has no `/bin/sh`: the command interpreter writes the same two
    /// lines and sets the same exit code.
    ///
    /// No space precedes a redirection or a separator, because `cmd` keeps that
    /// space in what `echo` prints: `echo x 1>&2` writes `x ` and
    /// `echo x & echo y` writes `x `. Glued, it writes exactly the text.
    #[cfg(windows)]
    fn failing_child_command() -> std::process::Command {
        let mut command = std::process::Command::new("cmd");
        command
            .arg("/C")
            .arg("1>&2 echo cannot connect to display&1>&2 echo second&exit 3");
        command
    }

    #[test]
    fn requests_use_tagged_json() {
        assert_eq!(
            roundtrip(&ControlRequest::Snapshot),
            serde_json::json!({"type": "snapshot"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::RefreshAll),
            serde_json::json!({"type": "refresh_all"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::SetPluginEnabled {
                path: PathBuf::from("/p/a.1m.sh"),
                enabled: false,
            }),
            serde_json::json!({"type": "set_plugin_enabled", "path": "/p/a.1m.sh", "enabled": false})
        );
        assert_eq!(
            roundtrip(&ControlRequest::RemovePlugin {
                path: PathBuf::from("/p/a.1m.sh"),
            }),
            serde_json::json!({"type": "remove_plugin", "path": "/p/a.1m.sh"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::Preview {
                plugin: "id".into()
            }),
            serde_json::json!({"type": "preview", "plugin": "id"})
        );
    }

    #[test]
    fn confirmation_requests_use_tagged_json() {
        assert_eq!(
            roundtrip(&ControlRequest::Confirmation { id: 7 }),
            serde_json::json!({"type": "confirmation", "id": 7})
        );
        assert_eq!(
            roundtrip(&ControlRequest::ResolveConfirmation {
                id: 7,
                accept: true,
                name: Some("x.1m.sh".into()),
                always_allow: false,
            }),
            serde_json::json!({
                "type": "resolve_confirmation",
                "id": 7,
                "accept": true,
                "name": "x.1m.sh",
                "always_allow": false,
            })
        );
        // The page always sends both, but a hand-written request may leave them
        // out: the defaults are "the name the prompt suggested" and "ask again".
        let bare: ControlRequest = serde_json::from_value(serde_json::json!({
            "type": "resolve_confirmation",
            "id": 7,
            "accept": false,
        }))
        .unwrap();
        match bare {
            ControlRequest::ResolveConfirmation {
                name, always_allow, ..
            } => {
                assert!(name.is_none());
                assert!(!always_allow);
            }
            other => panic!("unexpected request: {other:?}"),
        }
        assert_eq!(
            roundtrip(&ControlRequest::PluginName {
                name: "x.1m.sh".into(),
                ephemeral: false,
                package: false,
            }),
            serde_json::json!({
                "type": "plugin_name",
                "name": "x.1m.sh",
                "ephemeral": false,
                "package": false
            })
        );
    }

    #[test]
    fn confirmation_responses_use_tagged_json() {
        let summary = crate::confirm::ConfirmationSummary {
            id: 3,
            kind: crate::confirm::ConfirmationKind::Install,
            name: "x.1m.sh".into(),
            plugin: None,
            source: Some("https://example.com/x.1m.sh".into()),
            overwrite: false,
            preparing: false,
            warnings: vec!["read it".into()],
            variables: BTreeMap::new(),
            files: Vec::new(),
            danger: false,
        };
        let response = ControlResponse::Confirmation {
            confirmation: Some(Box::new(crate::confirm::Confirmation {
                summary,
                body: "#!/bin/sh\necho hi\n".into(),
                files: Vec::new(),
            })),
        };
        let json = serde_json::to_value(&response).unwrap();
        assert_eq!(json["type"], "confirmation");
        assert_eq!(
            json["confirmation"]["summary"]["kind"],
            serde_json::json!("install")
        );
        assert_eq!(json["confirmation"]["body"], "#!/bin/sh\necho hi\n");
        assert_eq!(
            serde_json::to_value(ControlResponse::Confirming { id: 3 }).unwrap(),
            serde_json::json!({"type": "confirming", "id": 3})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::PluginName {
                valid: true,
                taken: false,
            })
            .unwrap(),
            serde_json::json!({"type": "plugin_name", "valid": true, "taken": false})
        );
        // A mutation answers with the sentence both the log and the status line
        // carry, so neither has to guess at wording.
        assert_eq!(
            serde_json::to_value(ControlResponse::Notice {
                message: "removed plugin /p/a.1m.sh".into(),
            })
            .unwrap(),
            serde_json::json!({"type": "notice", "message": "removed plugin /p/a.1m.sh"})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::Renamed {
                name: "b".into(),
                message: "renamed plugin /p/a.1m.sh to /p/b.1m.sh".into(),
            })
            .unwrap(),
            serde_json::json!({
                "type": "renamed",
                "name": "b",
                "message": "renamed plugin /p/a.1m.sh to /p/b.1m.sh",
            })
        );
        // While the source is still being fetched there is nothing to show,
        // and the page waits.
        assert_eq!(
            serde_json::to_value(ControlResponse::Confirmation { confirmation: None }).unwrap(),
            serde_json::json!({"type": "confirmation", "confirmation": null})
        );
    }

    #[test]
    fn save_variables_uses_the_tagged_wire_format() {
        let json = roundtrip(&ControlRequest::SaveVariables {
            plugin: "/p/a.1m.sh".into(),
            values: BTreeMap::from([("COUNT".to_string(), "42".to_string())]),
        });
        assert_eq!(
            json,
            serde_json::json!({
                "type": "save_variables",
                "plugin": "/p/a.1m.sh",
                "values": {"COUNT": "42"},
            })
        );
        let parsed: ControlRequest = serde_json::from_value(json).unwrap();
        let ControlRequest::SaveVariables { plugin, values } = parsed else {
            panic!("expected SaveVariables");
        };
        assert_eq!(plugin, "/p/a.1m.sh");
        assert_eq!(values.get("COUNT").map(String::as_str), Some("42"));
    }

    #[test]
    fn save_config_roundtrips_a_whole_config() {
        let config = Config::default();
        let json = roundtrip(&ControlRequest::SaveConfig {
            config: Box::new(config.clone()),
        });
        assert_eq!(json["type"], "save_config");
        let parsed: ControlRequest = serde_json::from_value(json).unwrap();
        let ControlRequest::SaveConfig { config: parsed } = parsed else {
            panic!("expected SaveConfig");
        };
        assert_eq!(parsed.presentation_command, config.presentation_command);
        assert_eq!(parsed.environments, config.environments);
        assert_eq!(parsed.plugin_dirs, config.plugin_dirs);
    }

    /// A menu process sends the signature of the rows it shows, and the tray
    /// answers either the rows or "unchanged": that is what keeps the 700 ms
    /// poll from rebuilding an idle menu.
    #[test]
    fn the_rows_handshake_carries_a_signature() {
        assert_eq!(
            roundtrip(&ControlRequest::MenuRows {
                plugin: crate::plugin::PluginId::ephemeral("a"),
                applied: 7,
            }),
            serde_json::json!({
                "type": "menu_rows",
                "plugin": "ephemeral:a",
                "applied": 7
            })
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::RowsUnchanged).unwrap(),
            serde_json::json!({"type": "rows_unchanged"})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::Rows {
                rows: "<div>".into(),
                dark: true,
                signature: 9,
            })
            .unwrap(),
            serde_json::json!({"type": "rows", "rows": "<div>", "dark": true, "signature": 9})
        );
        // An older peer that sends no signature is read as "nothing applied",
        // which asks for the rows rather than skipping them.
        let request: ControlRequest =
            serde_json::from_value(serde_json::json!({"type": "menu_rows", "plugin": "x"}))
                .expect("an older request still parses");
        assert!(matches!(
            request,
            ControlRequest::MenuRows { applied: 0, .. }
        ));
    }

    #[test]
    fn responses_are_tagged_and_errors_carry_a_message() {
        assert_eq!(
            serde_json::to_value(ControlResponse::Ok).unwrap(),
            serde_json::json!({"type": "ok"})
        );
        assert_eq!(
            serde_json::to_value(ControlResponse::Error {
                message: "nope".into()
            })
            .unwrap(),
            serde_json::json!({"type": "error", "message": "nope"})
        );
        let preview = serde_json::to_value(ControlResponse::Preview {
            png: vec![1, 2],
            width: 54,
            height: 22,
        })
        .unwrap();
        assert_eq!(
            preview,
            serde_json::json!({"type": "preview", "png": [1, 2], "width": 54, "height": 22})
        );
    }

    #[test]
    fn snapshots_round_trip_with_plugin_logs() {
        let snapshot = Snapshot {
            version: "0.1.0".into(),
            config_path: PathBuf::from("/c/config.toml"),
            config: Config::default(),
            plugin_dir_override: vec![PathBuf::from("/p")],
            log_path: PathBuf::from("/l/trayscripter.log"),
            log_start: 0,
            theme: "dark".into(),
            scale: 2.0,
            launch_defaults: LaunchDefaults {
                environment_command: "sh {script}".into(),
                environment_script: "#!/bin/sh\nexec {shebang} {plugin}\n".into(),
                environment_path: String::new(),
                presentation_command: "xterm -e {script}".into(),
                presentation_script: "#!/bin/sh\nexec {run:raw}\n".into(),
            },
            platform: "linux".into(),
            rich_unavailable: None,
            logs: vec![LogEntry {
                time: "t".into(),
                level: "INFO".into(),
                target: "trayscripter::app".into(),
                message: "started".into(),
                plugin: None,
            }],
            plugins: vec![PluginSnapshot {
                id: "/p/a.1m.sh".into(),
                name: "a".into(),
                name_part: "a".into(),
                interval_part: "1m".into(),
                entry: PathBuf::from("/p/a.1m.sh"),
                display_path: PathBuf::from("/p/a.1m.sh"),
                root: PathBuf::from("/p"),
                enabled: true,
                running: false,
                blocked: None,
                interval_secs: Some(60.0),
                schedule: "*/15 * * * * | nope".into(),
                schedule_errors: vec!["nope: expected 5 fields, got 1".into()],
                last_updated_ms: Some(1),
                next_due_ms: Some(2),
                error: None,
                output: Some(crate::parse::parse_output("H | x=1\n---\nA")),
                last_run: None,
                metadata: Metadata::default(),
                rendering: None,
                environment: BTreeMap::new(),
                variables: BTreeMap::new(),
                logs: vec![LogEntry {
                    time: "t".into(),
                    level: "DEBUG".into(),
                    target: "plugin:/p/a.1m.sh".into(),
                    message: "finished".into(),
                    plugin: Some("/p/a.1m.sh".into()),
                }],
            }],
            disabled_plugins: vec![DisabledPlugin {
                name: "b".into(),
                name_part: "b".into(),
                path: PathBuf::from("/p/b.1m.sh.disabled"),
            }],
            confirmation: None,
        };
        let json = serde_json::to_value(ControlResponse::Snapshot {
            snapshot: Box::new(snapshot),
        })
        .unwrap();
        assert_eq!(json["type"], "snapshot");
        let parsed: ControlResponse = serde_json::from_value(json).unwrap();
        let ControlResponse::Snapshot { snapshot } = parsed else {
            panic!("expected a snapshot");
        };
        assert_eq!(snapshot.plugins.len(), 1);
        assert_eq!(snapshot.plugins[0].logs.len(), 1);
        assert_eq!(
            snapshot.plugins[0].logs[0].plugin.as_deref(),
            Some("/p/a.1m.sh")
        );
        assert_eq!(snapshot.disabled_plugins[0].name, "b");
        assert_eq!(
            snapshot.plugins[0].schedule_errors,
            vec!["nope: expected 5 fields, got 1".to_string()]
        );
        assert_eq!(snapshot.plugins[0].schedule, "*/15 * * * * | nope");
        assert_eq!(
            snapshot.plugins[0].output.as_ref().unwrap().header[0].title,
            "H"
        );
    }

    #[test]
    fn tokens_must_match_exactly() {
        assert!(tokens_match("abc", "abc"));
        assert!(!tokens_match("abc", "abd"));
        assert!(!tokens_match("abc", "ab"));
    }

    /// The query value a ticket URL carries: what a browser or the window
    /// would send back.
    fn ticket_of(url: &str) -> String {
        url.split("ticket=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .expect("a ticket in the URL")
            .to_string()
    }

    #[test]
    fn a_ticket_opens_only_the_route_it_was_minted_for() {
        let tickets = Mutex::new(BTreeMap::new());
        let settings = ticket_url("127.0.0.1:9", &tickets, Ticket::Settings).unwrap();
        assert!(settings.contains("/settings?ticket="));
        let settings_ticket = ticket_of(&settings);
        // Asking the other route neither serves it nor spends it.
        assert!(redeem_ticket(&tickets, &settings_ticket, TicketRoute::Confirm).is_none());
        assert_eq!(
            redeem_ticket(&tickets, &settings_ticket, TicketRoute::Settings),
            Some(Ticket::Settings)
        );
        assert!(redeem_ticket(&tickets, &settings_ticket, TicketRoute::Settings).is_none());

        let confirm = ticket_url("127.0.0.1:9", &tickets, Ticket::Confirm(9)).unwrap();
        assert!(confirm.contains("/confirm?ticket="));
        assert!(confirm.contains("&confirm=9"));
        let confirm_ticket = ticket_of(&confirm);
        assert!(redeem_ticket(&tickets, &confirm_ticket, TicketRoute::Settings).is_none());
        assert_eq!(
            redeem_ticket(&tickets, &confirm_ticket, TicketRoute::Confirm),
            Some(Ticket::Confirm(9))
        );
    }

    /// A token minted for a prompt's page answers that prompt and asks about a
    /// name; everything else is the full token's business.
    #[test]
    fn a_scoped_token_may_only_answer_its_own_confirmation() {
        let scoped = Mutex::new(BTreeMap::from([("scoped".to_string(), 4u64)]));
        assert_eq!(scope_of("full", &scoped, "full"), Some(Scope::Full));
        assert_eq!(
            scope_of("full", &scoped, "scoped"),
            Some(Scope::Confirmation(4))
        );
        assert_eq!(scope_of("full", &scoped, "other"), None);

        let scope = Scope::Confirmation(4);
        assert!(scope_allows(scope, &ControlRequest::Confirmation { id: 4 }));
        assert!(scope_allows(
            scope,
            &ControlRequest::ResolveConfirmation {
                id: 4,
                accept: true,
                name: None,
                always_allow: false,
            }
        ));
        assert!(scope_allows(
            scope,
            &ControlRequest::PluginName {
                name: "x".into(),
                ephemeral: false,
                package: false,
            }
        ));
        assert!(!scope_allows(scope, &ControlRequest::Snapshot));
        assert!(!scope_allows(
            scope,
            &ControlRequest::Confirmation { id: 5 }
        ));
        assert!(!scope_allows(
            scope,
            &ControlRequest::ResolveConfirmation {
                id: 5,
                accept: true,
                name: None,
                always_allow: false,
            }
        ));
        assert!(!scope_allows(scope, &ControlRequest::ReloadPlugins));
        assert!(scope_allows(Scope::Full, &ControlRequest::Snapshot));

        // A token forgotten with its prompt is as good as none.
        scoped.lock().unwrap().remove("scoped");
        assert_eq!(scope_of("full", &scoped, "scoped"), None);
    }

    #[test]
    fn a_wayland_display_error_is_recognised() {
        assert!(crate::webview::is_wayland_display_error(&[
            "Gdk-Message: 12:00:00.000: Error 71 (Protocol error) dispatching to Wayland display."
                .into()
        ]));
        assert!(!crate::webview::is_wayland_display_error(&[
            "no display: :0".into()
        ]));
        assert!(!crate::webview::is_wayland_display_error(&[]));
    }

    #[test]
    fn hosts_outside_loopback_are_refused() {
        let bound = "127.0.0.1:41234";
        assert!(host_allowed("127.0.0.1:41234", bound));
        assert!(host_allowed("localhost:41234", bound));
        assert!(!host_allowed("evil.example:41234", bound));
        assert!(!host_allowed("127.0.0.1:9", bound));
        assert!(!host_allowed("", bound));
    }

    #[test]
    fn a_blank_line_ends_the_headers() {
        // The `\r\n\r\n` that ends the headers begins inside the last header
        // line, so the body starts at 27 of this request.
        assert_eq!(
            find_blank_line(b"GET / HTTP/1.1\r\nHost: a\r\n\r\nbody"),
            Some(27)
        );
        assert_eq!(find_blank_line(b"GET / HTTP/1.1\r\n"), None);
    }

    #[test]
    fn new_requests_use_the_tagged_wire_format() {
        assert_eq!(
            roundtrip(&ControlRequest::OpenSettings),
            serde_json::json!({"type": "open_settings"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::PickFile),
            serde_json::json!({"type": "pick_file"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::LogHistory),
            serde_json::json!({"type": "log_history"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::OpenLogFile),
            serde_json::json!({"type": "open_log_file"})
        );
        assert_eq!(
            roundtrip(&ControlRequest::Url {
                url: "trayscripter://refreshallplugins".to_string()
            }),
            serde_json::json!({"type": "url", "url": "trayscripter://refreshallplugins"})
        );
    }

    /// The URL handed to another process must not carry the token: a command
    /// line is readable by every local user.
    #[test]
    fn the_page_url_carries_a_ticket_not_the_token() {
        let tickets: Mutex<BTreeMap<String, (Instant, Ticket)>> = Mutex::new(BTreeMap::new());
        let url = ticket_url("127.0.0.1:4242", &tickets, Ticket::Settings).expect("a ticket");
        assert!(
            url.starts_with("http://127.0.0.1:4242/settings?ticket="),
            "{url}"
        );
        let ticket = ticket_of(&url);
        assert_eq!(ticket.len(), 32, "a ticket is 16 random bytes in hex");
        assert!(tickets.lock().expect("tickets").contains_key(&ticket));
    }

    /// A ticket buys exactly one page load, and only for a while.
    #[test]
    fn a_ticket_is_spent_once_and_expires() {
        let tickets: Mutex<BTreeMap<String, (Instant, Ticket)>> = Mutex::new(BTreeMap::new());
        let url = ticket_url("127.0.0.1:4242", &tickets, Ticket::Settings).expect("a ticket");
        let ticket = ticket_of(&url);
        assert!(redeem_ticket(&tickets, &ticket, TicketRoute::Settings).is_some());
        assert!(
            redeem_ticket(&tickets, &ticket, TicketRoute::Settings).is_none(),
            "a second use must fail"
        );

        let stale: Mutex<BTreeMap<String, (Instant, Ticket)>> = Mutex::new(BTreeMap::new());
        stale.lock().expect("tickets").insert(
            "expired".to_string(),
            (Instant::now() - TICKET_TTL * 2, Ticket::Settings),
        );
        assert!(redeem_ticket(&stale, "expired", TicketRoute::Settings).is_none());
    }
}
