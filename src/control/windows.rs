//! The configuration window’s process and the menu process: launching them,
//! publishing what the tray serves them, signalling them, and the X display and
//! authority they need.

use super::*;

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

pub fn signal_settings_window_inner(signal: &str) -> Result<String, SignalError> {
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
pub const CHILD_DIAGNOSTIC_LINES: usize = 40;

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
    pub child: std::sync::Arc<std::sync::Mutex<Option<std::process::Child>>>,
    pub closing: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The running process, so the menu can be ended even while the supervisor
    /// holds the `Child` in `wait()` — which is almost always.
    pub pid: std::sync::Arc<std::sync::atomic::AtomicU32>,
    /// True while the supervisor is between spawn and reap. The `Child` slot is
    /// empty for most of the process's life, so this is what "running" means.
    pub running: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Which surface a retry asks for.
#[cfg(all(feature = "webview", target_os = "linux"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetrySurface {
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
pub enum RetryRenderer {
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
        proxy: crate::events::Shared,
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
pub fn spawn_menu_process(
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
pub fn adopt_menu_child(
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
pub fn retry_flag(spec: &std::path::Path, flag: &str) -> bool {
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
pub fn find_x_authority() -> Option<String> {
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
pub fn authority_files(directory: &std::path::Path) -> Vec<std::path::PathBuf> {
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
pub fn retry_surface(spec: &std::path::Path, surface: &str) -> bool {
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

/// The display sockets in numeric order, as `:N`.
///
/// `:9` comes before `:10`; a lexical sort would prefer the tenth display.
#[cfg(all(feature = "webview", target_os = "linux"))]
pub fn display_order(mut names: Vec<String>) -> Vec<String> {
    names.sort_by_key(|name| name.parse::<u32>().unwrap_or(u32::MAX));
    names
        .into_iter()
        .map(|number| format!(":{number}"))
        .collect()
}

/// The first X display with a socket in `/tmp/.X11-unix`, as `:0`.
#[cfg(all(feature = "webview", target_os = "linux"))]
pub fn find_x_display() -> Option<String> {
    let names: Vec<String> = std::fs::read_dir("/tmp/.X11-unix")
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_prefix('X').map(str::to_string)
        })
        .collect();
    display_order(names).into_iter().next()
}

#[cfg(all(test, feature = "webview", target_os = "linux"))]
mod tests {
    use super::display_order;

    /// `:9` comes before `:10`, which a lexical sort gets backwards.
    #[test]
    fn displays_are_ordered_numerically() {
        assert_eq!(
            display_order(vec!["10".to_string(), "9".to_string()]),
            [":9".to_string(), ":10".to_string()]
        );
    }
}

/// Start the window; if it dies on the Wayland display error the first time,
/// try once more with the accelerated renderer switched off, which is the
/// mitigation that survives every WebKitGTK version we can meet.
pub fn launch_settings_window_with(fallback: Option<&'static str>) -> Result<bool, String> {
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
