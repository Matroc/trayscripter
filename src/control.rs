//! Loopback JSON control protocol between the tray process and the
//! configuration UI process.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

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
        plugin: String,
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
    SaveConfig {
        config: Config,
    },
    SaveVariables {
        plugin: String,
        values: BTreeMap<String, String>,
    },
    Preview {
        plugin: String,
    },
    /// Open the webview menu popup for a plugin, for inspection.
    PopupMenu {
        plugin: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlResponse {
    Snapshot { snapshot: Box<Snapshot> },
    Preview { png: Vec<u8> },
    Ok,
    Error { message: String },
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
    pub logs: Vec<LogEntry>,
    pub plugins: Vec<PluginSnapshot>,
    pub disabled_plugins: Vec<DisabledPlugin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSnapshot {
    pub id: String,
    pub name: String,
    pub entry: PathBuf,
    pub display_path: PathBuf,
    pub root: PathBuf,
    pub enabled: bool,
    pub running: bool,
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
    pub environment: BTreeMap<String, String>,
    /// Effective value of every declared variable, unclipped: the
    /// configuration window writes these back to the vars file.
    pub variables: BTreeMap<String, String>,
    pub logs: Vec<LogEntry>,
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

/// Location of the registration file of the running configuration window.
pub fn window_path() -> PathBuf {
    crate::platform::data_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("ui-window.json")
}

/// What the tray process asks a running configuration window to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSignal {
    Focus,
    Close,
}

impl WindowSignal {
    fn as_str(self) -> &'static str {
        match self {
            WindowSignal::Focus => "focus",
            WindowSignal::Close => "close",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WindowRegistration {
    addr: String,
    token: String,
}

/// Why the window could not register itself.
#[derive(Debug)]
pub enum ServeError {
    /// Another window already owns the registration.
    AlreadyRunning,
    Failed(anyhow::Error),
}

impl std::fmt::Display for ServeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ServeError::AlreadyRunning => write!(f, "another configuration window is running"),
            ServeError::Failed(e) => write!(f, "{e:#}"),
        }
    }
}

/// Registration of the configuration window: it accepts focus and close
/// requests here, so `Settings` raises the open window instead of opening a
/// second one and `Quit` can close it.
pub struct WindowServer {
    path: PathBuf,
    addr: String,
    stop: Arc<AtomicBool>,
}

impl WindowServer {
    /// Bind the focus socket and advertise it. `focus` receives one message per
    /// bring-to-front request.
    pub fn serve(signals: mpsc::Sender<WindowSignal>) -> Result<Self, ServeError> {
        let listener =
            TcpListener::bind("127.0.0.1:0").map_err(|e| ServeError::Failed(e.into()))?;
        let addr = listener
            .local_addr()
            .map_err(|e| ServeError::Failed(e.into()))?
            .to_string();
        let token = new_token().map_err(ServeError::Failed)?;
        let path = window_path();
        if let Some(parent) = path.parent() {
            crate::fsutil::create_private_dir(parent).map_err(|e| ServeError::Failed(e.into()))?;
        }
        let body = serde_json::to_vec_pretty(&WindowRegistration {
            addr: addr.clone(),
            token: token.clone(),
        })
        .map_err(|e| ServeError::Failed(e.into()))?;
        match crate::fsutil::create_private(&path, &body) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                return Err(ServeError::AlreadyRunning)
            }
            Err(e) => return Err(ServeError::Failed(e.into())),
        }
        let stop = Arc::new(AtomicBool::new(false));
        let server = Self {
            path,
            addr,
            stop: Arc::clone(&stop),
        };
        accept_connections(listener, stop, "window", move |stream| {
            if let Err(e) = handle_window_request(stream, &token, signals.clone()) {
                log::debug!("window connection closed: {e}");
            }
        });
        Ok(server)
    }
}

impl Drop for WindowServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(addr) = self.addr.parse::<std::net::SocketAddr>() {
            let _ = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT);
        }
        // Remove the registration only if it is still ours: a later window may
        // have taken it over.
        let ours = std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|raw| serde_json::from_str::<WindowRegistration>(&raw).ok())
            .is_some_and(|registration| registration.addr == self.addr);
        if ours {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn handle_window_request(
    mut stream: TcpStream,
    token: &str,
    signals: mpsc::Sender<WindowSignal>,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(CONNECT_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CONNECT_TIMEOUT));
    let line = read_line_within(&stream, 1024, CONNECT_TIMEOUT).map_err(std::io::Error::other)?;
    let request = serde_json::from_str::<serde_json::Value>(&line).ok();
    let authorised = request
        .as_ref()
        .and_then(|value| value.get("token")?.as_str().map(str::to_string))
        .is_some_and(|provided| tokens_match(token, &provided));
    let signal = match request
        .as_ref()
        .and_then(|value| value.get("signal")?.as_str())
    {
        Some("close") => WindowSignal::Close,
        _ => WindowSignal::Focus,
    };
    let reply = if authorised && signals.send(signal).is_ok() {
        "{\"ok\":true}\n".to_string()
    } else {
        "{\"ok\":false}\n".to_string()
    };
    stream.write_all(reply.as_bytes())?;
    stream.flush()
}

/// Bring the running configuration window to the front. Fails when no window
/// answers, in which case the stale registration is removed.
pub fn raise_window() -> Result<(), String> {
    signal_window(WindowSignal::Focus)
}

/// Close the running configuration window, if there is one: the window also
/// tears down its registration, so quitting the tray app leaves nothing behind.
pub fn close_window() {
    if let Err(e) = signal_window(WindowSignal::Close) {
        log::debug!("no configuration window to close: {e}");
        return;
    }
    // The window removes its registration as it exits, so its disappearance is
    // the portable "it is gone" signal.
    let started = std::time::Instant::now();
    while started.elapsed() < std::time::Duration::from_secs(2) {
        if !window_path().exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    log::warn!("the configuration window did not close in time");
}

fn signal_window(signal: WindowSignal) -> Result<(), String> {
    let path = window_path();
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let registration: WindowRegistration =
        serde_json::from_str(&raw).map_err(|e| format!("invalid {}: {e}", path.display()))?;
    let addr = registration
        .addr
        .parse()
        .map_err(|e| format!("invalid window address {:?}: {e}", registration.addr))?;
    let attempt = (|| -> Result<(), String> {
        let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
            .map_err(|e| format!("cannot reach the window: {e}"))?;
        let _ = stream.set_read_timeout(Some(CONNECT_TIMEOUT));
        let _ = stream.set_write_timeout(Some(CONNECT_TIMEOUT));
        let mut body = serde_json::to_vec(&serde_json::json!({
            "token": registration.token,
            "signal": signal.as_str(),
        }))
        .map_err(|e| format!("cannot encode request: {e}"))?;
        body.push(b'\n');
        stream
            .write_all(&body)
            .map_err(|e| format!("cannot send request: {e}"))?;
        let mut line = String::new();
        BufReader::new(stream)
            .take(1024)
            .read_line(&mut line)
            .map_err(|e| format!("cannot read reply: {e}"))?;
        if line.contains("true") {
            Ok(())
        } else {
            Err("the window refused the request".to_string())
        }
    })();
    if attempt.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    attempt
}

/// Location of the endpoint file handed to the UI process.
pub fn endpoint_path() -> PathBuf {
    crate::platform::data_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("ui-endpoint.json")
}

pub fn read_endpoint(path: &Path) -> Result<UiEndpoint, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("invalid {}: {e}", path.display()))
}

/// Server handle. The endpoint file is removed on drop.
pub struct ControlServer {
    endpoint: PathBuf,
    addr: String,
    token: String,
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
        let server = Self {
            endpoint,
            addr,
            token: token.clone(),
            stop: Arc::clone(&stop),
        };
        accept_connections(listener, stop, "control", move |stream| {
            if let Err(e) = handle_connection(stream, &token, proxy.clone()) {
                log::debug!("control connection closed: {e}");
            }
        });
        Ok(server)
    }

    pub fn endpoint_path(&self) -> &Path {
        &self.endpoint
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

fn new_token() -> anyhow::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("cannot read random bytes: {e}"))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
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
    token: &str,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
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
    let response = if read > MAX_REQUEST_BYTES {
        ControlResponse::Error {
            message: format!("request larger than {MAX_REQUEST_BYTES} bytes"),
        }
    } else {
        match serde_json::from_str::<WireRequest>(&line) {
            Ok(wire) if tokens_match(token, &wire.token) => dispatch(&proxy, wire.request),
            Ok(_) => ControlResponse::Error {
                message: "invalid token".to_string(),
            },
            Err(e) => ControlResponse::Error {
                message: format!("invalid request: {e}"),
            },
        }
    };
    let response = bounded_response(response);
    let mut body = serde_json::to_vec(&response).unwrap_or_else(|e| {
        format!("{{\"type\":\"error\",\"message\":\"cannot encode response: {e}\"}}").into_bytes()
    });
    body.push(b'\n');
    stream.write_all(&body)?;
    stream.flush()
}

/// Last line of defence: a response that would not fit the client's read limit
/// becomes a plain error instead of unparseable, truncated JSON.
fn bounded_response(response: ControlResponse) -> ControlResponse {
    if !matches!(response, ControlResponse::Snapshot { .. }) {
        return response;
    }
    let Ok(encoded) = serde_json::to_vec(&response) else {
        return response;
    };
    if encoded.len() as u64 + 1024 < MAX_RESPONSE_BYTES {
        return response;
    }
    ControlResponse::Error {
        message: format!(
            "snapshot is {} bytes, more than the {MAX_RESPONSE_BYTES}-byte limit; reduce plugin output",
            encoded.len()
        ),
    }
}

fn dispatch(
    proxy: &tao::event_loop::EventLoopProxy<UserEvent>,
    request: ControlRequest,
) -> ControlResponse {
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
    match receiver.recv_timeout(REPLY_TIMEOUT) {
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

/// Lines of the UI process's stderr kept for a failure report.
const UI_DIAGNOSTIC_LINES: usize = 40;

/// Start the UI process for `endpoint`, opening the given tab.
///
/// A windowed child has nowhere to print, so its stderr is captured and kept
/// for a failure report: a UI that cannot open a window must say why in the
/// tray's log instead of disappearing without a trace.
pub fn launch_ui(endpoint: &Path, tab: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate the executable: {e}"))?;
    let mut command = std::process::Command::new(exe);
    command
        .arg("--ui")
        .arg("--endpoint")
        .arg(endpoint)
        .arg("--ui-tab")
        .arg(tab)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    crate::platform::hide_console(&mut command);
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start the configuration UI: {e}"))?;
    let stderr = child.stderr.take();
    // The window outlives this call; reap it so a closed window cannot stay a
    // zombie in the tray process, and report a failure it exited with.
    std::thread::spawn(move || {
        let (status, lines) = wait_with_stderr(child, stderr);
        match status {
            Some(status) if status.success() => log::debug!("configuration UI closed"),
            Some(status) => {
                log::warn!("the configuration UI exited with {status}");
                for line in lines {
                    log::warn!("configuration UI: {line}");
                }
            }
            None => log::warn!("cannot wait for the configuration UI"),
        }
    });
    Ok(())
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
                    log::debug!("configuration UI: {line}");
                    kept.push(line);
                    if kept.len() > UI_DIAGNOSTIC_LINES {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(request: &ControlRequest) -> serde_json::Value {
        let json = serde_json::to_value(request).unwrap();
        let wire = serde_json::json!({"token": "t", "request": json});
        let parsed: WireRequest = serde_json::from_value(wire).unwrap();
        serde_json::to_value(parsed.request).unwrap()
    }

    // Regression: the UI process used to be spawned with its stderr sent to
    // /dev/null and no exit status watched, so a UI that could not open a
    // window vanished with no log anywhere.
    #[test]
    fn a_failing_ui_child_reports_its_stderr_and_status() {
        let mut command = std::process::Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("echo 'cannot connect to display' >&2; echo second >&2; exit 3")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped());
        let mut child = command.spawn().unwrap();
        let stderr = child.stderr.take();
        let (status, lines) = wait_with_stderr(child, stderr);
        let status = status.expect("the child must be reaped");
        assert_eq!(status.code(), Some(3));
        assert_eq!(lines, vec!["cannot connect to display", "second"]);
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
            config: config.clone(),
        });
        assert_eq!(json["type"], "save_config");
        let parsed: ControlRequest = serde_json::from_value(json).unwrap();
        let ControlRequest::SaveConfig { config: parsed } = parsed else {
            panic!("expected SaveConfig");
        };
        assert_eq!(parsed.terminal, config.terminal);
        assert_eq!(parsed.plugin_dirs, config.plugin_dirs);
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
        let preview = serde_json::to_value(ControlResponse::Preview { png: vec![1, 2] }).unwrap();
        assert_eq!(
            preview,
            serde_json::json!({"type": "preview", "png": [1, 2]})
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
                entry: PathBuf::from("/p/a.1m.sh"),
                display_path: PathBuf::from("/p/a.1m.sh"),
                root: PathBuf::from("/p"),
                enabled: true,
                running: false,
                interval_secs: Some(60.0),
                schedule: "*/15 * * * * | nope".into(),
                schedule_errors: vec!["nope: expected 5 fields, got 1".into()],
                last_updated_ms: Some(1),
                next_due_ms: Some(2),
                error: None,
                output: Some(crate::parse::parse_output("H | x=1\n---\nA")),
                last_run: None,
                metadata: Metadata::default(),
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
                path: PathBuf::from("/p/b.1m.sh.disabled"),
            }],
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
}
