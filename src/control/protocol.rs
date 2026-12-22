//! The wire: request and response DTOs, the endpoint file’s contents, and the
//! token, ticket and scope rules a request is admitted under.

use super::*;

/// Largest accepted request line.
pub const MAX_REQUEST_BYTES: u64 = 4 * 1024 * 1024;

/// Largest accepted response line. Snapshots are far bigger than requests and
/// must not be truncated: a cut JSON object cannot be parsed at all.
pub const MAX_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;

/// Raw stdout/stderr text carried per plugin in a snapshot. The full text can
/// be a megabyte per stream, which no window can show.
pub const SNAPSHOT_TEXT_LIMIT: usize = 32 * 1024;

/// How long a connection waits for the event loop to answer.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

pub const IO_TIMEOUT: Duration = Duration::from_secs(10);

/// Wall-clock budget for the whole request line, before authentication.
pub const REQUEST_BUDGET: Duration = Duration::from_secs(2);

/// A file or directory chooser is answered by a person.
pub const PICKER_TIMEOUT: Duration = Duration::from_secs(30 * 60);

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
    /// `remember` — `allow` or `deny` — writes a rule for this plugin and kind
    /// so the question is not asked again. `None` answers this one only.
    ResolveConfirmation {
        id: u64,
        accept: bool,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        remember: Option<String>,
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
    pub last_frame_ms: Option<i64>,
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
pub struct WireRequest {
    pub token: String,
    pub request: ControlRequest,
}

pub fn tokens_match(expected: &str, provided: &str) -> bool {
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
pub fn ticket_url(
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
pub enum Ticket {
    /// The whole configuration page.
    Settings,
    /// One prompt's page, for the browser fallback.
    Confirm(u64),
}

/// Which route is redeeming a ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketRoute {
    Settings,
    Confirm,
}

/// A fresh page ticket: 16 random bytes as hex, so it cannot be guessed and
/// does not repeat within a session.
///
/// `None` when no randomness is available: a predictable ticket would be worse
/// than none, and an empty one would be accepted by `redeem_ticket`.
pub fn new_ticket() -> Option<String> {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        return None;
    }
    Some(crate::hex::hex(&bytes))
}

/// Spend a ticket: one redemption, within its lifetime, and only on the route
/// it was minted for. A ticket for the other route is left unspent, so a
/// mistyped path cannot destroy the reader's page.
pub fn redeem_ticket(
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
pub enum Scope {
    /// The token the page was served with: every request.
    Full,
    /// A token minted for one prompt's page: the prompt and its name check.
    Confirmation(u64),
}

/// The scope a token carries: the full token first, then a scoped one.
pub fn scope_of(
    token: &str,
    scoped: &Mutex<BTreeMap<String, u64>>,
    provided: &str,
) -> Option<Scope> {
    if tokens_match(token, provided) {
        return Some(Scope::Full);
    }
    let scoped = scoped.lock().ok()?;
    scoped.get(provided).copied().map(Scope::Confirmation)
}

/// What a scoped token may send. The page it was served to shows one prompt, so
/// it gets the requests that prompt needs and nothing else.
pub fn scope_allows(scope: Scope, request: &ControlRequest) -> bool {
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

/// How long a page ticket may be redeemed, and how many may be outstanding.
///
/// The ticket is what a URL may carry: the token itself must never appear in a
/// process's arguments, because `/proc/<pid>/cmdline` is readable by every local
/// user. A ticket is single-use and dies within a minute, so reading one from
/// `ps` after the window opened buys nothing.
pub const TICKET_TTL: Duration = Duration::from_secs(60);

pub const MAX_TICKETS: usize = 8;

pub fn dispatch(proxy: &crate::events::Shared, request: ControlRequest) -> ControlResponse {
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
    if !proxy.send_event(UserEvent::Control {
        request,
        reply: sender,
    }) {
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
pub fn wait_with_stderr(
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

/// The admission rules a request is judged by: which token answers what, and
/// which ticket may be spent once. Both are security boundaries — a mistake here
/// hands a page more than its prompt allowed.
#[cfg(test)]
mod tests {
    use super::*;

    fn plugin_id() -> crate::plugin::PluginId {
        crate::plugin::PluginId::from("/p/a.1m.sh")
    }

    /// A prompt's token answers that prompt and the name check it needs, and
    /// nothing else: a scoped token must not be able to run or remove code.
    #[test]
    fn a_confirmation_scope_answers_only_its_own_prompt() {
        let scope = Scope::Confirmation(7);
        assert!(scope_allows(scope, &ControlRequest::Confirmation { id: 7 }));
        assert!(scope_allows(
            scope,
            &ControlRequest::ResolveConfirmation {
                id: 7,
                accept: true,
                name: None,
                remember: None,
            }
        ));
        assert!(scope_allows(
            scope,
            &ControlRequest::PluginName {
                name: "x".to_string(),
                ephemeral: false,
                package: false,
            }
        ));
        assert!(!scope_allows(
            scope,
            &ControlRequest::Confirmation { id: 8 }
        ));
        assert!(!scope_allows(
            scope,
            &ControlRequest::ResolveConfirmation {
                id: 8,
                accept: true,
                name: None,
                remember: None,
            }
        ));
        for refused in [
            ControlRequest::Snapshot,
            ControlRequest::RefreshAll,
            ControlRequest::RemovePlugin {
                path: std::path::PathBuf::from("/p/a.1m.sh"),
            },
            ControlRequest::PickFile,
            ControlRequest::OpenSettings,
            ControlRequest::Restart {
                plugin: plugin_id(),
            },
        ] {
            assert!(
                !scope_allows(scope, &refused),
                "a scoped token answered {refused:?}"
            );
        }
        assert!(scope_allows(Scope::Full, &ControlRequest::Snapshot));
    }

    /// A ticket is single-use and belongs to one route: spending it on the other
    /// route leaves it for the one it was minted for.
    #[test]
    fn a_ticket_is_spent_once_and_on_one_route() {
        let tickets: Mutex<BTreeMap<String, (Instant, Ticket)>> = Mutex::new(BTreeMap::new());
        let page = new_ticket().expect("a ticket");
        tickets
            .lock()
            .unwrap()
            .insert(page.clone(), (Instant::now(), Ticket::Settings));
        // The other route leaves it unspent.
        assert!(redeem_ticket(&tickets, &page, TicketRoute::Confirm).is_none());
        assert!(tickets.lock().unwrap().contains_key(&page));
        // The right route spends it.
        assert_eq!(
            redeem_ticket(&tickets, &page, TicketRoute::Settings),
            Some(Ticket::Settings)
        );
        assert!(!tickets.lock().unwrap().contains_key(&page));
        // And a spent ticket buys nothing.
        assert!(redeem_ticket(&tickets, &page, TicketRoute::Settings).is_none());
        // A prompt's ticket opens only the confirm route, and names its prompt.
        let confirm = new_ticket().expect("a ticket");
        tickets
            .lock()
            .unwrap()
            .insert(confirm.clone(), (Instant::now(), Ticket::Confirm(7)));
        assert!(redeem_ticket(&tickets, &confirm, TicketRoute::Settings).is_none());
        assert_eq!(
            redeem_ticket(&tickets, &confirm, TicketRoute::Confirm),
            Some(Ticket::Confirm(7))
        );
        // An expired ticket is refused and dropped.
        let stale = new_ticket().expect("a ticket");
        tickets.lock().unwrap().insert(
            stale.clone(),
            (
                Instant::now() - TICKET_TTL - Duration::from_secs(1),
                Ticket::Settings,
            ),
        );
        assert!(redeem_ticket(&tickets, &stale, TicketRoute::Settings).is_none());
        assert!(!tickets.lock().unwrap().contains_key(&stale));
    }

    /// Tokens compare in constant time over their whole length: a prefix must
    /// not pass, and a longer string must not either.
    #[test]
    fn tokens_must_match_exactly() {
        assert!(tokens_match("abcdef", "abcdef"));
        assert!(!tokens_match("abcdef", "abcde"));
        assert!(!tokens_match("abcdef", "abcdeF"));
        assert!(!tokens_match("abcdef", "abcdef0"));
        assert!(!tokens_match("", "0"));
        assert!(tokens_match("", ""));
    }
}
