//! The listener, its connection budget, and the endpoint file that names it.

use super::*;

/// Concurrent handled connections per server. Each handler can hold a 4 MiB
/// buffer, so an unauthenticated peer must not be able to spawn threads
/// without limit.
pub const MAX_CONNECTIONS: usize = 32;

/// Run the slot-accounted accept loop of a loopback server on its own thread.
/// `handle` runs on a fresh thread per connection and must return when the
/// connection is done; its slot is released afterwards.
pub fn accept_connections<H>(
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

pub fn new_token() -> anyhow::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow::anyhow!("cannot read random bytes: {e}"))?;
    Ok(crate::hex::hex(&bytes))
}

/// Percent-encode a query value. A plugin id is an absolute path, so every
/// byte outside the unreserved set is escaped.
pub fn percent_encode(value: &str) -> String {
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
    pub fn start(proxy: crate::events::Shared) -> anyhow::Result<Self> {
        Self::start_in(&endpoint_path(), proxy)
    }

    /// Start the server and write its endpoint to `endpoint`.
    ///
    /// Split out so a test can give the server a directory of its own instead
    /// of replacing the user's live endpoint file, which a running instance
    /// reads to find its own address.
    pub fn start_in(endpoint: &Path, proxy: crate::events::Shared) -> anyhow::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let token = new_token()?;
        let endpoint = endpoint.to_path_buf();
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
