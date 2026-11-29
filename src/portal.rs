//! The screen as a picture, through the desktop portal.
//!
//! A Wayland client cannot read the screen — that is the point of the session
//! model — but the portal can: it asks the compositor on the session bus and
//! answers with a file. Consent belongs to the compositor. GNOME and KDE ask
//! once per application and remember the answer (revisitable in their own
//! settings), and a wlroots portal does not ask at all.
//!
//! The call is asynchronous — the answer arrives as a `Response` signal, after
//! whatever the compositor wanted to ask the user — so a grab is never done on
//! the thread that owns the window: it would freeze the tray for as long as a
//! permission dialog stays up.
//!
//! Two details are worth knowing before touching this:
//!
//! * `parent_window` must be `""` or a *valid* window identifier. A malformed
//!   `"wayland:"` (a prefix with no handle) makes the portal reject the request
//!   instantly, without a dialog, which reads as "screenshots are broken here".
//! * The request path is derived from a `handle_token` we choose, so the match
//!   for the answer is registered *before* the call. Registering it afterwards
//!   loses the race on a fast compositor — the signal has already gone out.

/// A rectangle in physical pixels: x, y, width, height.
pub type Rect = (f64, f64, f64, f64);

/// One grab of the whole desktop: what it covers and what it looks like.
pub struct Screen {
    pub image: image::RgbaImage,
    pub desktop: Rect,
}

/// True where a grab has to go through the portal.
///
/// An X11 session is read directly through GDK, so only a Wayland session needs
/// this; a Wayland session that also has `DISPLAY` set may be read through X11
/// (XWayland's root window shows only X11 clients, which is not the desktop).
pub fn needed() -> bool {
    cfg!(all(target_os = "linux", feature = "webview")) && crate::webview::session_is_wayland()
}

/// One monitor of a grab, as a PNG data URI, downscaled to `max_width`.
///
/// `None` when the monitor lies outside the grab — a display rearrangement
/// between the grab and the menu opening.
pub fn monitor_uri(screen: &Screen, monitor: Rect, max_width: u32) -> Option<String> {
    let (grab_x, grab_y, grab_width, grab_height) = screen.desktop;
    if grab_width <= 0.0 || grab_height <= 0.0 || monitor.2 <= 0.0 || monitor.3 <= 0.0 {
        return None;
    }
    // The grab is the whole desktop; the portal's own scale is whatever the
    // compositor rendered, so the crop is mapped by the ratio of the two.
    let scale_x = f64::from(screen.image.width()) / grab_width;
    let scale_y = f64::from(screen.image.height()) / grab_height;
    let x = ((monitor.0 - grab_x) * scale_x).round().max(0.0);
    let y = ((monitor.1 - grab_y) * scale_y).round().max(0.0);
    let width = (monitor.2 * scale_x).round().max(1.0);
    let height = (monitor.3 * scale_y).round().max(1.0);
    let image_width = f64::from(screen.image.width());
    let image_height = f64::from(screen.image.height());
    if x >= image_width || y >= image_height {
        return None;
    }
    let width = width.min(image_width - x);
    let height = height.min(image_height - y);
    let cropped = image::imageops::crop_imm(
        &screen.image,
        x as u32,
        y as u32,
        width as u32,
        height as u32,
    )
    .to_image();
    let cropped = if cropped.width() > max_width {
        let height = (f64::from(cropped.height()) * f64::from(max_width)
            / f64::from(cropped.width()))
        .round()
        .max(1.0) as u32;
        image::imageops::resize(
            &cropped,
            max_width,
            height,
            image::imageops::FilterType::Triangle,
        )
    } else {
        cropped
    };
    // The page encoding is content-keyed and bounded, like every other picture
    // the page draws: a backdrop re-taken for each menu is the same bytes when
    // the screen has not changed.
    let uri =
        crate::icons::cache::PictureCache::shared().get_uri(&crate::icons::Image::Raster(cropped));
    (!uri.is_empty()).then_some(uri)
}

/// The request path the portal will answer on, from the token we chose.
///
/// The portal names its request object after our unique bus name (without the
/// colon, dots as underscores) and that token, so the match for the answer can
/// be registered before the call is made.
pub fn request_path(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

/// The runtime the portal calls run on.
///
/// `zbus` is built with the tokio backend here — `ksni` brings that feature in,
/// and features are unified — so its internals spawn tokio tasks and need a
/// runtime around them. One quiet runtime for the portal's rare calls is
/// cheaper than pulling a runtime through the whole tray.
#[cfg(target_os = "linux")]
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::LazyLock<tokio::runtime::Runtime> = std::sync::LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("trayscripter-portal")
            .enable_all()
            .build()
            .expect("a runtime for the portal calls")
    });
    &RUNTIME
}

/// The token a request is answered under: the portal names its request object
/// after our unique bus name and this token.
#[cfg(target_os = "linux")]
fn random_token() -> String {
    let mut bytes = [0u8; 4];
    if getrandom::fill(&mut bytes).is_err() {
        return format!("{}", std::process::id());
    }
    crate::hex::hex(&bytes)
}

#[cfg(all(target_os = "linux", feature = "webview"))]
mod exchange {
    use super::{Rect, Screen};
    use std::collections::HashMap;
    use std::time::Duration;
    use zbus::match_rule::MatchRule;
    use zbus::zvariant::{OwnedValue, Value};

    /// How long the compositor may sit on the request before it is abandoned.
    /// A permission dialog is waiting for a person, so this is generous.
    const ANSWER_TIMEOUT: Duration = Duration::from_secs(300);

    /// One grab of the whole desktop, or the reason there is none.
    pub fn grab(desktop: Rect) -> Result<Screen, String> {
        super::runtime().block_on(exchange(desktop))
    }

    /// The portal round trip: register the answer, ask, wait, read the file.
    async fn exchange(desktop: Rect) -> Result<Screen, String> {
        let token = format!("trayscripter{}", super::random_token());
        let connection = zbus::Connection::session()
            .await
            .map_err(|e| format!("no session bus for the portal: {e}"))?;
        let unique = connection
            .unique_name()
            .ok_or_else(|| "the session bus gave no unique name".to_string())?
            .to_string();
        let path = super::request_path(&unique, &token);
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(path.as_str())
            .map_err(|e| e.to_string())?
            .build();
        // Registered before the call: a compositor that answers at once would
        // otherwise answer before anyone listens.
        let mut answers = zbus::MessageStream::for_match_rule(rule, &connection, Some(8))
            .await
            .map_err(|e| format!("cannot watch for the portal's answer: {e}"))?;
        let proxy = zbus::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Screenshot",
        )
        .await
        .map_err(|e| format!("no screenshot portal: {e}"))?;
        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        options.insert("interactive", Value::from(false));
        options.insert("modal", Value::from(false));
        // An empty parent window is valid; a malformed "wayland:" prefix is not
        // and makes the portal refuse without asking anyone.
        proxy
            .call_method("Screenshot", &("", options))
            .await
            .map_err(|e| format!("the portal refused the request: {e}"))?;

        let answered: Result<String, String> = tokio::time::timeout(ANSWER_TIMEOUT, async {
            use futures_util::StreamExt;
            while let Some(message) = answers.next().await {
                let message =
                    message.map_err(|e| format!("the portal's answer is unreadable: {e}"))?;
                if message.message_type() != zbus::message::Type::Signal {
                    continue;
                }
                let (code, results) = message
                    .body()
                    .deserialize::<(u32, HashMap<String, OwnedValue>)>()
                    .map_err(|e| format!("the portal's answer has the wrong shape: {e}"))?;
                if code != 0 {
                    return Err(match code {
                        1 => "the screen was not shared".to_string(),
                        2 => "the portal refused the screenshot".to_string(),
                        other => format!("the portal answered {other}"),
                    });
                }
                let uri = results
                    .get("uri")
                    .ok_or_else(|| "the portal returned no picture".to_string())?;
                let uri: String = uri
                    .try_clone()
                    .map_err(|e| e.to_string())?
                    .try_into()
                    .map_err(|_| "the portal's uri is not a string".to_string())?;
                return Ok(uri);
            }
            Err("the portal closed the request without an answer".to_string())
        })
        .await
        .map_err(|_| "the portal did not answer".to_string())?;
        let answer = answered?;

        let path = super::file_url_to_path(&answer)
            .ok_or_else(|| format!("the portal returned an unusable uri: {answer}"))?;
        let image = image::open(&path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?
            .into_rgba8();
        // The file is the portal's temporary copy; the pixels are what lasts.
        if let Err(e) = std::fs::remove_file(&path) {
            log::debug!(
                "cannot remove the portal's screenshot {}: {e}",
                path.display()
            );
        }
        Ok(Screen { image, desktop })
    }
}

/// Convert a `file://` URI into a path.
///
/// Only what the portal produces is handled: a `file://` URL whose path may be
/// percent-encoded (a space becomes `%20`, and a picture in a directory with a
/// space in its name is ordinary).
#[cfg(all(target_os = "linux", feature = "webview"))]
pub(crate) fn file_url_to_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    // An authority (`file://host/path`) is not produced by the portal; an empty
    // one means the path starts right away.
    let rest = match rest.find('/') {
        Some(0) => rest,
        Some(index) => &rest[index..],
        None => return None,
    };
    let mut bytes = Vec::with_capacity(rest.len());
    let mut chars = rest.bytes();
    while let Some(byte) = chars.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let value = nibble(chars.next()?)? * 16 + nibble(chars.next()?)?;
        bytes.push(value);
    }
    Some(std::path::PathBuf::from(
        String::from_utf8_lossy(&bytes).into_owned(),
    ))
}

/// One hexadecimal digit, or `None` where the escape is malformed.
#[cfg(all(target_os = "linux", feature = "webview"))]
fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(all(target_os = "linux", feature = "webview"))]
pub use exchange::grab;

#[cfg(not(all(target_os = "linux", feature = "webview")))]
pub fn grab(_desktop: Rect) -> Result<Screen, String> {
    Err("the desktop portal is only used on Linux".to_string())
}

/// The last grab of the screen, kept for the menus that ask for it.
///
/// Taking one is asynchronous and may wait for the compositor's permission
/// dialog, so nothing here blocks the caller: [`Cache::refresh`] starts a grab
/// in the background and [`Cache::uri`] answers from whatever the last one was.
/// A menu therefore never waits on the portal, and never appears in its own
/// picture: grabs happen while no menu is open.
#[derive(Clone, Default)]
pub struct Cache {
    screen: std::sync::Arc<std::sync::Mutex<Option<Screen>>>,
    in_flight: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// When the grab that holds `in_flight` started. A grab that dies without
    /// clearing the flag (a panic in the bus layer) would otherwise stop every
    /// later grab for the life of the process, silently.
    started: std::sync::Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    /// Set once a grab has failed: the reason is worth saying once, not after
    /// every menu that closes.
    reported: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// How long one grab may hold the flag before another is allowed to take over.
const GRAB_STALL: std::time::Duration = std::time::Duration::from_secs(15);

impl Cache {
    pub fn new() -> Self {
        Self::default()
    }

    /// One monitor's picture from the last grab, as a data URI.
    pub fn uri(&self, monitor: Rect, max_width: u32) -> Option<String> {
        let screen = self.screen.lock().ok()?;
        let screen = screen.as_ref()?;
        let uri = monitor_uri(screen, monitor, max_width);
        if uri.is_none() {
            // A grab that covers the monitor is one thing; a monitor the grab
            // does not cover is a display rearrangement, and the difference is
            // otherwise invisible (the menu simply shows no picture).
            log::warn!(
                "the menu backdrop does not cover monitor {monitor:?} of a {:?} desktop; no picture for it",
                screen.desktop
            );
        }
        uri
    }

    /// Wait until a grab has landed, or `timeout` passes.
    ///
    /// Only for a menu that is about to open in `screenshot` mode: the grab is
    /// started in the background, and answering before it lands is what makes
    /// the first menu of a run transparent where every later one has a picture.
    pub fn wait_ready(&self, timeout: std::time::Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            if self.ready() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.ready()
    }

    /// Drop the last grab, for a mode that no longer paints the screen.
    pub fn forget(&self) {
        if let Ok(mut screen) = self.screen.lock() {
            *screen = None;
        }
    }

    /// True once a grab has landed, so a caller can tell "not yet" from "this
    /// screen cannot be read".
    pub fn ready(&self) -> bool {
        self.screen
            .lock()
            .map(|screen| screen.is_some())
            .unwrap_or(false)
    }

    /// Start a grab in the background, unless one is running already.
    ///
    /// The short pause lets a menu that was just closed leave the frame: a
    /// backdrop containing the menu would be worse than a stale one.
    pub fn refresh(&self, desktop: Rect) {
        use std::sync::atomic::Ordering;
        // Only a session that forbids a direct grab needs this; `needed` is
        // also what keeps the portal call away from an X11 session, which is
        // read through GDK instead.
        if !needed() {
            log::debug!("menu backdrop: this session needs no portal grab");
            return;
        }
        if self.in_flight.swap(true, Ordering::SeqCst) {
            let stalled = self
                .started
                .lock()
                .ok()
                .and_then(|started| *started)
                .is_some_and(|started| started.elapsed() > GRAB_STALL);
            if !stalled {
                return;
            }
            log::warn!(
                "a menu backdrop grab has been running for more than {} s; asking again",
                GRAB_STALL.as_secs()
            );
        }
        if let Ok(mut started) = self.started.lock() {
            *started = Some(std::time::Instant::now());
        }
        log::debug!("menu backdrop: asking the portal for a grab");
        let screen = std::sync::Arc::clone(&self.screen);
        let in_flight = std::sync::Arc::clone(&self.in_flight);
        let started = std::sync::Arc::clone(&self.started);
        let reported = std::sync::Arc::clone(&self.reported);
        let spawned = std::thread::Builder::new()
            .name("trayscripter-backdrop".to_string())
            .spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(250));
                // A panic in the bus layer must not leave `in_flight` set: that
                // would turn every later grab into a silent no-op.
                let outcome = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    grab(desktop)
                })) {
                    Ok(outcome) => outcome,
                    Err(_) => {
                        log::warn!("the menu backdrop grab panicked; it will be retried");
                        if let Ok(mut started) = started.lock() {
                            *started = None;
                        }
                        in_flight.store(false, Ordering::SeqCst);
                        return;
                    }
                };
                match outcome {
                    Ok(grab) => {
                        log::debug!(
                            "menu backdrop grabbed: {}x{} of a {}x{} desktop",
                            grab.image.width(),
                            grab.image.height(),
                            grab.desktop.2,
                            grab.desktop.3
                        );
                        if let Ok(mut slot) = screen.lock() {
                            *slot = Some(grab);
                        }
                    }
                    Err(e) => {
                        // Once is enough: the failure is the same every time and
                        // this runs after each menu.
                        if !reported.swap(true, Ordering::SeqCst) {
                            log::warn!(
                                "cannot grab the screen for the menu backdrop: {e}; menus keep the live desktop"
                            );
                        } else {
                            log::debug!("menu backdrop still unavailable: {e}");
                        }
                    }
                }
                if let Ok(mut started) = started.lock() {
                    *started = None;
                }
                in_flight.store(false, Ordering::SeqCst);
            });
        if let Err(e) = spawned {
            log::warn!("cannot start the backdrop grab: {e}");
            self.in_flight.store(false, Ordering::SeqCst);
        }
    }
}
/// Global shortcuts, through the desktop portal.
///
/// A Wayland client cannot grab a key: the compositor owns the keyboard and
/// routes keys only to the focused surface. The portal is the way out — the
/// application asks for shortcuts, the compositor asks the person which keys to
/// give it, and activations come back as a signal. The chords are therefore a
/// *request*: the binding belongs to the user, who can change or revoke it in
/// their own settings.
#[cfg(target_os = "linux")]
pub mod shortcuts {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Arc, Mutex};

    use zbus::match_rule::MatchRule;
    use zbus::zvariant::{OwnedValue, Value};

    /// One shortcut to ask for.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Wanted {
        /// The canonical chord, used as the shortcut id so an activation names
        /// itself.
        pub chord: String,
        pub description: String,
    }

    /// The bind in flight and the newest set waiting behind it.
    #[derive(Default)]
    struct Queue {
        pending: bool,
        queued: Option<Vec<Wanted>>,
    }

    /// The session this application holds its shortcuts under.
    ///
    /// A session binds once; a different set of shortcuts means a new session,
    /// which is why the old one is closed first — a session that nobody closes
    /// keeps its bindings alive and would deliver the same key twice.
    pub struct Bindings {
        /// The session in use, shared with the task that binds it: a session
        /// that nobody closes keeps its bindings alive and would deliver the
        /// same key twice.
        session: Arc<Mutex<Option<String>>>,
        /// What the compositor actually bound: committed only after a bind
        /// succeeds, so a failed bind is retried by the next `sync`.
        requested: Arc<Mutex<BTreeSet<String>>>,
        /// The bind in flight, and the newest set asked for beside it. Guarding
        /// both answers "is the task about to exit?" in one place: a set that
        /// arrives while the task is finishing is queued under the same lock
        /// that clears the flag, so it cannot be dropped.
        queue: Arc<Mutex<Queue>>,
        /// Where an activation goes: an event loop, in practice.
        notify: Arc<dyn Fn(&str) + Send + Sync>,
    }

    impl Bindings {
        pub fn new(notify: impl Fn(&str) + Send + Sync + 'static) -> Self {
            Self {
                session: Arc::new(Mutex::new(None)),
                requested: Arc::new(Mutex::new(BTreeSet::new())),
                queue: Arc::new(Mutex::new(Queue::default())),
                notify: Arc::new(notify),
            }
        }

        /// Ask for `wanted`, off the caller's thread: the compositor may show a
        /// binding dialog, and this runs on the tray's event loop.
        ///
        /// A set that arrives while another bind is in flight replaces the
        /// queued one; the task binds it when the first finishes, so a shortcut
        /// edited during the dialog is not lost for the session.
        pub fn sync(&self, wanted: &[Wanted]) {
            let chords: BTreeSet<String> = wanted.iter().map(|w| w.chord.clone()).collect();
            let mut queue = match self.queue.lock() {
                Ok(queue) => queue,
                Err(_) => return,
            };
            if queue.pending {
                queue.queued = Some(wanted.to_vec());
                return;
            }
            // An unchanged set stays as it is: rebinding would ask again.
            if self.requested.lock().map(|c| *c == chords).unwrap_or(false) {
                return;
            }
            queue.pending = true;
            drop(queue);
            let wanted: Vec<Wanted> = wanted.to_vec();
            let notify = Arc::clone(&self.notify);
            let session = Arc::clone(&self.session);
            let queue = Arc::clone(&self.queue);
            let requested = Arc::clone(&self.requested);
            super::runtime().spawn(async move {
                let mut batch = wanted;
                loop {
                    // A session binds once, so a different set means a new
                    // session — and the old one has to go, or its bindings stay
                    // live.
                    let previous = session.lock().ok().and_then(|mut slot| slot.take());
                    if let Some(previous) = previous {
                        close_session(&previous).await;
                    }
                    match bind(&batch, Arc::clone(&notify)).await {
                        Ok(handle) => {
                            if let Ok(mut slot) = session.lock() {
                                *slot = Some(handle);
                            }
                            // Committed only now: a failed bind leaves the old
                            // set in place, so the next `sync` tries again.
                            if let Ok(mut bound) = requested.lock() {
                                *bound = batch.iter().map(|w| w.chord.clone()).collect();
                            }
                            // The chords are a request: the compositor decides,
                            // and the person can rebind or refuse any of them.
                            log::info!(
                                "asked the portal for {} global shortcut(s): {}",
                                batch.len(),
                                batch
                                    .iter()
                                    .map(|wanted| wanted.chord.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            );
                        }
                        Err(e) => log::warn!("cannot register global shortcuts: {e}"),
                    }
                    let next = match queue.lock() {
                        Ok(mut queue) => {
                            let next = queue.queued.take();
                            if next.is_none() {
                                queue.pending = false;
                            }
                            next
                        }
                        Err(_) => None,
                    };
                    match next {
                        Some(next) => batch = next,
                        None => break,
                    }
                }
            });
        }
    }

    /// Create a session, bind `wanted`, and forward every activation.
    async fn bind(
        wanted: &[Wanted],
        notify: Arc<dyn Fn(&str) + Send + Sync>,
    ) -> Result<String, String> {
        let connection = zbus::Connection::session()
            .await
            .map_err(|e| format!("no session bus: {e}"))?;
        let unique = connection
            .unique_name()
            .ok_or_else(|| "the session bus gave no unique name".to_string())?
            .to_string();
        let proxy = zbus::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.GlobalShortcuts",
        )
        .await
        .map_err(|e| format!("this desktop has no global shortcuts portal: {e}"))?;

        // The session is created under a token we choose, so its Request can be
        // watched before it is sent.
        let token = format!("trayscripter{}", super::random_token());
        let request = super::request_path(&unique, &token);
        let answers = watch(&connection, &request).await?;
        let mut options: BTreeMap<&str, Value<'_>> = BTreeMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        let session_token = format!("trayscripter{}", super::random_token());
        options.insert("session_handle_token", Value::from(session_token.as_str()));
        proxy
            .call_method("CreateSession", &(options,))
            .await
            .map_err(|e| format!("cannot create a shortcuts session: {e}"))?;
        let results = answer(answers, "the session was not created").await?;
        let session: String = results
            .get("session_handle")
            .ok_or_else(|| "the portal created no session".to_string())?
            .try_clone()
            .map_err(|e| e.to_string())?
            .try_into()
            .map_err(|_| "the session handle is not a string".to_string())?;

        // Activations are watched for the whole session, not just the bind.
        let activations = watch_activations(&connection).await?;
        forward_activations(activations, session.clone(), notify);

        let entries: Vec<(String, BTreeMap<String, Value<'_>>)> = wanted
            .iter()
            .map(|shortcut| {
                let mut details: BTreeMap<String, Value<'_>> = BTreeMap::new();
                details.insert(
                    "description".to_string(),
                    Value::from(shortcut.description.clone()),
                );
                if let Some(trigger) = super::xdg_trigger(&shortcut.chord) {
                    details.insert("preferred_trigger".to_string(), Value::from(trigger));
                }
                (shortcut.chord.clone(), details)
            })
            .collect();
        if entries.is_empty() {
            return Ok(session);
        }
        let token = format!("trayscripter{}", super::random_token());
        let request = super::request_path(&unique, &token);
        let answers = watch(&connection, &request).await?;
        let mut options: BTreeMap<&str, Value<'_>> = BTreeMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        // The user binds what they want; a shortcut they leave unbound simply
        // does not come back in the answer.
        let handle = zbus::zvariant::ObjectPath::try_from(session.as_str())
            .map_err(|e| format!("bad session handle: {e}"))?;
        proxy
            .call_method("BindShortcuts", &(handle.clone(), entries, "", options))
            .await
            .map_err(|e| format!("cannot ask for global shortcuts: {e}"))?;
        answer(answers, "the shortcuts were not bound").await?;
        Ok(session)
    }

    /// Watch one request's answer, so it cannot arrive before anyone listens.
    ///
    /// Awaitable rather than blocking: this runs on the portal's runtime, and
    /// blocking on that runtime from inside it would stop the very tasks that
    /// deliver the answer.
    async fn watch(
        connection: &zbus::Connection,
        path: &str,
    ) -> Result<zbus::MessageStream, String> {
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.Request")
            .map_err(|e| e.to_string())?
            .member("Response")
            .map_err(|e| e.to_string())?
            .path(path)
            .map_err(|e| e.to_string())?
            .build();
        zbus::MessageStream::for_match_rule(rule, connection, Some(8))
            .await
            .map_err(|e| format!("cannot watch the portal's answer: {e}"))
    }

    /// The results of one request, or what went wrong instead.
    async fn answer(
        mut answers: zbus::MessageStream,
        failure: &str,
    ) -> Result<BTreeMap<String, OwnedValue>, String> {
        use futures_util::StreamExt;
        while let Some(message) = answers.next().await {
            let message = message.map_err(|e| format!("the portal's answer is unreadable: {e}"))?;
            if message.message_type() != zbus::message::Type::Signal {
                continue;
            }
            let (code, results) = message
                .body()
                .deserialize::<(u32, BTreeMap<String, OwnedValue>)>()
                .map_err(|e| format!("the portal's answer has the wrong shape: {e}"))?;
            if code != 0 {
                return Err(format!("{failure}: the portal answered {code}"));
            }
            return Ok(results);
        }
        Err(failure.to_string())
    }

    /// Every activation, for the lifetime of the session.
    async fn watch_activations(
        connection: &zbus::Connection,
    ) -> Result<zbus::MessageStream, String> {
        let rule = MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface("org.freedesktop.portal.GlobalShortcuts")
            .map_err(|e| e.to_string())?
            .member("Activated")
            .map_err(|e| e.to_string())?
            .build();
        zbus::MessageStream::for_match_rule(rule, connection, Some(64))
            .await
            .map_err(|e| format!("cannot watch for shortcut activations: {e}"))
    }

    fn forward_activations(
        mut activations: zbus::MessageStream,
        session: String,
        notify: Arc<dyn Fn(&str) + Send + Sync>,
    ) {
        super::runtime().spawn(async move {
            use futures_util::StreamExt;
            while let Some(message) = activations.next().await {
                let Ok(message) = message else { continue };
                let body = message.body();
                let Ok((handle, shortcut_id, _time, _options)) = body.deserialize::<(
                    zbus::zvariant::ObjectPath<'_>,
                    String,
                    u64,
                    BTreeMap<String, OwnedValue>,
                )>() else {
                    continue;
                };
                if handle.as_str() != session {
                    continue;
                }
                notify(&shortcut_id);
            }
        });
    }

    async fn close_session(session: &str) {
        let Ok(connection) = zbus::Connection::session().await else {
            return;
        };
        let Ok(proxy) = zbus::Proxy::new(
            &connection,
            "org.freedesktop.portal.Desktop",
            session,
            "org.freedesktop.portal.Session",
        )
        .await
        else {
            return;
        };
        if let Err(e) = proxy.call_method("Close", &()).await {
            log::debug!("cannot close the previous shortcuts session: {e}");
        }
    }
}

/// A canonical chord as the shortcuts specification writes it: `CTRL+ALT+t`.
///
/// `None` for a key the specification has no name for, so the portal can offer
/// the user a free choice instead of guessing a wrong chord.
pub fn xdg_trigger(chord: &str) -> Option<String> {
    use global_hotkey::hotkey::Modifiers;
    let hotkey = crate::hotkey::parse(chord).ok()?;
    let mut parts = Vec::new();
    for (flag, name) in [
        (Modifiers::CONTROL, "CTRL"),
        (Modifiers::ALT, "ALT"),
        (Modifiers::SHIFT, "SHIFT"),
        (Modifiers::META, "LOGO"),
    ] {
        if hotkey.mods.contains(flag) {
            parts.push(name.to_string());
        }
    }
    parts.push(crate::hotkey::xdg_key_name(hotkey.key)?);
    Some(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_path_follows_the_token() {
        assert_eq!(
            request_path(":1.42", "abc123"),
            "/org/freedesktop/portal/desktop/request/1_42/abc123"
        );
    }

    #[test]
    #[cfg(all(target_os = "linux", feature = "webview"))]
    fn file_urls_become_paths() {
        assert_eq!(
            file_url_to_path("file:///run/user/1000/screenshot.png").as_deref(),
            Some(std::path::Path::new("/run/user/1000/screenshot.png"))
        );
        assert_eq!(
            file_url_to_path("file:///tmp/a%20b/c%2Fd.png").as_deref(),
            Some(std::path::Path::new("/tmp/a b/c/d.png"))
        );
        assert!(file_url_to_path("https://example.org/x.png").is_none());
    }

    #[test]
    fn a_monitor_is_cut_out_of_the_desktop() {
        // A 3840 x 1080 desktop holding two 1920-wide monitors at 1x.
        let desktop = (0.0, 0.0, 3840.0, 1080.0);
        let image = image::RgbaImage::from_fn(3840, 1080, |x, _| {
            if x < 1920 {
                image::Rgba([10, 20, 30, 255])
            } else {
                image::Rgba([200, 210, 220, 255])
            }
        });
        let screen = Screen { image, desktop };
        let right = monitor_uri(&screen, (1920.0, 0.0, 1920.0, 1080.0), 640).unwrap();
        assert!(right.starts_with("data:image/png;base64,"));
        // The second monitor's colour, not the first one's.
        let encoded = right.trim_start_matches("data:image/png;base64,");
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap();
        let cropped = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(cropped.width(), 640);
        let pixel = cropped.get_pixel(0, 0);
        assert!(pixel[0] > 180, "expected the right monitor, got {pixel:?}");
    }

    #[test]
    fn a_monitor_outside_the_grab_has_no_picture() {
        let screen = Screen {
            image: image::RgbaImage::from_pixel(1920, 1080, image::Rgba([0, 0, 0, 255])),
            desktop: (0.0, 0.0, 1920.0, 1080.0),
        };
        assert!(monitor_uri(&screen, (1920.0, 0.0, 1920.0, 1080.0), 640).is_none());
    }
}
