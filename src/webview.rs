//! Embedded webviews: the `webview=true` document window and the HTML menu
//! popup.
//!
//! The parsers and placement arithmetic in this module are plain data and run
//! on every build; the window and webview types only exist behind the
//! `webview` feature (wry plus GTK on Linux).

use std::sync::Arc;

use crate::model::Params;

/// Default logical size of a `webview=true` window.
const DEFAULT_WIDTH: f64 = 500.0;
const DEFAULT_HEIGHT: f64 = 400.0;
/// Zoom factors are clamped into this range after parsing.
const ZOOM_RANGE: std::ops::RangeInclusive<f64> = 0.1..=5.0;

/// What a `webview=true` line asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentRequest {
    pub url: String,
    pub width: f64,
    pub height: f64,
    pub zoom: f64,
}

impl DocumentRequest {
    /// `None` when the line has no usable `href` or `webview` is not true.
    pub fn from_params(params: &Params) -> Option<Self> {
        if !params.bool("webview", false) {
            return None;
        }
        let url = params.get("href")?.trim();
        if !webview_url(url) {
            return None;
        }
        let width = positive(params.int("webvieww")).unwrap_or(DEFAULT_WIDTH);
        let height = positive(params.int("webviewh")).unwrap_or(DEFAULT_HEIGHT);
        Some(Self {
            url: url.to_string(),
            width,
            height,
            zoom: parse_zoom(params.get("zoom").unwrap_or("1")),
        })
    }
}

fn positive(value: Option<i64>) -> Option<f64> {
    value.filter(|value| *value > 0).map(|value| value as f64)
}

/// True for the schemes an embedded webview can load.
fn webview_url(url: &str) -> bool {
    if url.is_empty() || url == "." {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    ["http://", "https://", "data:", "file:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// `"50%"` -> 0.5, `"1.25"` -> 1.25; unparsable or `<= 0.0` -> 1.0; a parsed
/// value outside `0.1..=5.0` is clamped into it.
pub fn parse_zoom(value: &str) -> f64 {
    let text = value.trim();
    let parsed = match text.strip_suffix('%') {
        Some(percent) => percent.trim().parse::<f64>().map(|value| value / 100.0),
        None => text.parse::<f64>(),
    };
    match parsed {
        Ok(zoom) if zoom.is_finite() && zoom > 0.0 => {
            zoom.clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end())
        }
        _ => 1.0,
    }
}

/// Where a document request goes: either into the app's window manager or, in
/// `--dump`-style contexts, nowhere.
pub type Sink = Arc<dyn Fn(DocumentRequest) + Send + Sync>;

/// A message the menu page sends to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum IpcMessage {
    Activate(String),
    Close,
}

/// `{"activate":"<id>"}` or `{"close":true}`; anything else is `None`.
pub fn parse_ipc(message: &str) -> Option<IpcMessage> {
    #[derive(serde::Deserialize)]
    struct RawIpc {
        activate: Option<String>,
        close: Option<bool>,
    }
    let raw: RawIpc = serde_json::from_str(message).ok()?;
    if raw.close == Some(true) {
        return Some(IpcMessage::Close);
    }
    raw.activate.map(IpcMessage::Activate)
}

/// Private scheme a popup navigates to in order to send a message:
/// `trayscripter://message/<percent-encoded JSON>`.
///
/// The popup's navigation handler sees the request and never lets it through,
/// so nothing leaves the process. WebKitGTK's script-message bridge is the
/// alternative and does not deliver to the host here.
#[cfg(feature = "webview")]
const MESSAGE_SCHEME: &str = "trayscripter://message/";

/// The JSON message carried by a `MESSAGE_SCHEME` URL.
///
/// A malformed escape means the navigation is not ours to honour: it is logged
/// and dropped rather than decoded into something the page did not write.
#[cfg(feature = "webview")]
pub(crate) fn message_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix(MESSAGE_SCHEME)?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    match percent_decode(rest) {
        Ok(message) => Some(message),
        Err(e) => {
            log::debug!("ignored a malformed page message: {e}");
            None
        }
    }
}

/// Decode `%XX` escapes, or name the first one that is not an escape.
///
/// Strict on purpose: the callers are a URL parser and a request parser, and a
/// value carrying `%` followed by anything but two hex digits is not a value
/// either of them can act on. Decoding it literally made `plugin=%2` name a
/// plugin called `%2` instead of failing where the reader could see why.
pub fn percent_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            out.push(bytes[index]);
            index += 1;
            continue;
        }
        let (Some(high), Some(low)) = (
            bytes.get(index + 1).copied().and_then(hex_value),
            bytes.get(index + 2).copied().and_then(hex_value),
        ) else {
            return Err(format!(
                "invalid %-escape at byte {index} of {input:?}: expected %XX with two hex digits"
            ));
        };
        out.push(high * 16 + low);
        index += 3;
    }
    String::from_utf8(out).map_err(|_| format!("the escapes in {input:?} do not decode to UTF-8"))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// True where a rich menu can be drawn in our own popup: the `webview` feature
/// is enabled and the platform can place a window (`macOS`/`Windows`, or a Linux
/// session with `DISPLAY` set and `WAYLAND_DISPLAY` unset).
pub fn rich_supported() -> bool {
    rich_unavailable_reason().is_none()
}

/// Why the rich renderer cannot run in this session, or `None` when it can.
///
/// The reason is carried into the log and the configuration page: a rich menu
/// that silently arrives as a native one is a defect the user cannot diagnose.
pub fn rich_unavailable_reason() -> Option<&'static str> {
    if !cfg!(feature = "webview") {
        return Some("this build has no webview feature");
    }
    // Everything else is decided by trying: on Linux a menu process draws the
    // menu on whatever display the toolkit actually connected to, whether the
    // session arrived over ssh, Wayland, X11 or XWayland. The environment is a
    // poor oracle here — a configuration window opens in sessions whose
    // variables suggest no display at all — so a failure falls back to the
    // native menu and says why, instead of being predicted up front.
    None
}

/// True where the configuration window must run in its own process.
///
/// A WebKitGTK view attached to a `tao` window on a native Wayland session has
/// taken the whole process down with `Error 71 (Protocol error) dispatching to
/// Wayland display`. The page needs no `tao`: a plain GTK window in a separate
/// process is the configuration every WebKitGTK application runs on Wayland, and
/// a failure there cannot take the tray down with it.
pub fn settings_window_is_separate() -> bool {
    // Every Linux session, not only the ones that look like Wayland: a
    // WebKitGTK view inside the tray's own process has taken the tray down with
    // a Wayland protocol error, and no environment test predicts that reliably
    // (a launch over ssh can carry the connection as an fd, a login shell can
    // disagree with the session). The window costs one process; a dead tray
    // costs everything. Without the feature there is no window at all, and the
    // in-process path is what reports that, so the claim stays honest.
    cfg!(all(target_os = "linux", feature = "webview"))
}

/// Keep a WebKitGTK view from killing the Wayland connection.
///
/// On Wayland, WebKitGTK's accelerated renderer creates its GL context in the
/// middle of a frame; with the NVIDIA EGL stack that enables explicit sync on the
/// surface, and the same frame is then committed from shared memory without an
/// acquire point, so the compositor disconnects the client. GDK turns that into
/// `Error 71 (Protocol error)` and `_exit(1)`. Upstream: WebKit 280210 and 324551
/// (fixed in WebKitGTK 2.54.2; not in the ranges most distributions ship).
///
/// The recommended mitigation is `__NV_DISABLE_EXPLICIT_SYNC=1`, which keeps
/// hardware acceleration. It must be set before the first webview exists.
pub(crate) fn apply_webview_quirks() {
    if !cfg!(target_os = "linux") {
        return;
    }
    if std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none() && nvidia_egl_present() {
        std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
        log::info!("webkit quirk: NVIDIA EGL found, explicit sync disabled");
    }
}

/// True when the NVIDIA EGL stack is installed, wherever this system keeps it.
fn nvidia_egl_present() -> bool {
    if std::path::Path::new("/proc/driver/nvidia/version").exists() {
        return true;
    }
    const DIRS: [&str; 6] = [
        "/usr/lib",
        "/usr/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/run/opengl-driver/lib",
        "/run/opengl-driver-32/lib",
        "/run/current-system/sw/lib",
    ];
    DIRS.iter().any(|dir| {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries.filter_map(|entry| entry.ok()).any(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("libEGL_nvidia")
                })
            })
            .unwrap_or(false)
    })
}

/// True when the engine could not allocate its accelerated buffer: the page
/// lays out, but nothing is ever painted, so a menu window stays empty.
pub fn is_renderer_error(lines: &[String]) -> bool {
    // Only the allocation failure counts: the engine prints `libEGL warning:
    // egl: failed to create dri2 screen` routinely and still renders, and
    // ending the process for it would restart a working menu.
    lines.iter().any(|line| {
        line.to_ascii_lowercase()
            .contains("failed to create gbm buffer")
    })
}

pub fn is_wayland_display_error(lines: &[String]) -> bool {
    lines.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.contains("error 71") || lower.contains("protocol error") && lower.contains("wayland")
    })
}

/// How the window shows what is behind the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backdrop {
    /// The window is transparent and the desktop shows through live.
    Transparent,
    /// The screen is grabbed once when the menu opens and painted behind the
    /// panels: what is behind stops moving, but no compositor is needed.
    Screenshot,
}

/// A menu window: one surface covering a monitor.
// A build without the engine keeps the type so the call sites stay typed; the
// fields are then never read, which is what the feature flag means.
#[cfg_attr(not(feature = "webview"), allow(dead_code))]
pub(crate) struct PopupSpec<'a> {
    pub plugin: &'a crate::plugin::Plugin,
    pub html: String,
    /// The monitor it covers, in physical pixels: x, y, width, height.
    pub monitor: (f64, f64, f64, f64),
    /// That monitor's scale factor, which turns its physical size into the
    /// logical size the window is created with.
    pub factor: f64,
    /// The backdrop, resolved for this monitor: the window mode and the picture
    /// behind the panels were decided together, before the window existed.
    pub plan: BackdropPlan,
    pub devtools: bool,
}

/// A `webview=true` document window.
#[cfg(feature = "webview")]
pub struct Document {
    pub window: tao::window::Window,
    pub webview: wry::WebView,
    pub url: String,
    pub zoom: f64,
}

/// The borderless popup a rich menu is drawn in.
#[cfg(feature = "webview")]
pub struct MenuPopup {
    pub window: tao::window::Window,
    pub webview: wry::WebView,
    pub plugin: String,
    /// How this menu shows the desktop behind it, so presenting it again
    /// reflects the screen as it is now.
    pub backdrop: Backdrop,
    /// True when the window itself is transparent: the desktop shows through it
    /// and the page has nothing to paint behind the panels.
    pub transparent: bool,
    pub monitor: (f64, f64, f64, f64),
    /// That monitor's scale factor, so a backdrop taken again later is taken
    /// in the same units as the first.
    pub factor: f64,
    /// The rows last pushed, so an update that changes nothing does not rebuild
    /// the DOM (which would close an open submenu).
    last_rows: String,
    /// The theme the rows were pushed with; a theme change alone still repaints.
    last_dark: Option<bool>,
}

/// Where a menu belongs: only its monitor and the in-page anchor matter now,
/// because the window is a whole transparent monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// The tray icon's rect, in physical screen pixels.
    Tray(crate::tray::Rect),
    /// A click position in physical screen pixels.
    Click((f64, f64)),
}

impl Anchor {
    /// The point inside the anchor, in physical screen pixels.
    pub fn point(self) -> (f64, f64) {
        match self {
            Anchor::Tray(rect) => (rect.x, rect.y),
            Anchor::Click((x, y)) => (x, y),
        }
    }
}

/// A script that applies an engine zoom, keeping the page's own units.
#[cfg(feature = "webview")]
fn zoom_js(zoom: f64) -> String {
    format!(
        "document.body.style.transformOrigin='top left';document.body.style.transform='scale({zoom})';document.body.style.width='{}%';document.documentElement.style.overflow='auto';",
        100.0 / zoom
    )
}

#[cfg(feature = "webview")]
pub(crate) use window::{apply_zoom, create_document, run_standalone, show_popup};

#[cfg(feature = "webview")]
thread_local! {
    /// One WebKit context for every webview this process creates: views that
    /// share a context share its web process, so a menu with two submenus open
    /// does not start three of them. Every webview is created on the event-loop
    /// thread, which is the thread this slot belongs to.
    static SHARED_CONTEXT: std::cell::RefCell<Option<wry::WebContext>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(feature = "webview")]
pub(crate) mod window {
    use tao::dpi::{LogicalSize, PhysicalPosition};
    use tao::event_loop::EventLoopWindowTarget;

    use tao::window::{Window, WindowBuilder};

    use super::{
        message_from_url, zoom_js, Backdrop, Document, DocumentRequest, MenuPopup, PopupSpec,
        SHARED_CONTEXT,
    };
    use crate::app::UserEvent;
    use crate::plugin::Plugin;

    pub(super) fn build_window(
        target: &EventLoopWindowTarget<UserEvent>,
        title: &str,
        size: (f64, f64),
        popup: bool,
        transparent: bool,
    ) -> Result<Window, String> {
        let mut builder = WindowBuilder::new()
            .with_title(title)
            .with_inner_size(LogicalSize::new(size.0, size.1))
            .with_visible(false);
        builder = if popup {
            // GTK ignores `gtk_window_resize` on a non-resizable window and
            // keeps the content's natural size instead, so a popup is resizable
            // at the toolkit level on Linux. It is still borderless and always
            // on top, so nothing looks or behaves differently.
            let builder = builder
                .with_decorations(false)
                .with_always_on_top(true)
                .with_transparent(transparent);
            #[cfg(target_os = "linux")]
            let builder = builder.with_resizable(true);
            #[cfg(not(target_os = "linux"))]
            let builder = builder.with_resizable(false);
            // The menu takes focus so Escape and a click outside work; the app
            // treats a focus loss right after showing it as its own.
            builder.with_focused(true)
        } else {
            // A window of its own carries the app's icon: the taskbar on
            // Windows and the window list on Linux show it, and macOS ignores
            // it. The menu popup stays iconless because it is a popup.
            builder
                .with_resizable(true)
                .with_window_icon(crate::appicon::window_icon(crate::theme::current()))
        };
        let window = builder.build(target).map_err(|e| format!("window: {e}"))?;
        #[cfg(target_os = "linux")]
        if popup && transparent {
            // Only the page's panels are painted; everything else must let the
            // desktop behind the window show through. GTK needs an RGBA visual,
            // a paintable window and no background of its own: the CSS class is
            // scoped, so document windows keep their normal background.
            use gtk::prelude::{CssProviderExt, StyleContextExt, WidgetExt};
            use tao::platform::unix::WindowExtUnix;
            static PROVIDER: std::sync::Once = std::sync::Once::new();
            PROVIDER.call_once(|| {
                let provider = gtk::CssProvider::new();
                if let Err(e) =
                    provider.load_from_data(b".trayscripter-menu{background-color:transparent;}")
                {
                    log::warn!("cannot install the transparent window style: {e}");
                }
                if let Some(screen) = gtk::gdk::Screen::default() {
                    gtk::StyleContext::add_provider_for_screen(
                        &screen,
                        &provider,
                        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                    );
                }
            });
            let gtk_window = window.gtk_window();
            gtk_window.set_app_paintable(true);
            gtk_window.style_context().add_class("trayscripter-menu");
            if let Some(visual) =
                gtk::gdk::Screen::default().and_then(|screen| screen.rgba_visual())
            {
                gtk_window.set_visual(Some(&visual));
            }
        }
        Ok(window)
    }

    /// What a webview is asked to load.
    pub(super) enum Page {
        /// A document fetched from a URL.
        Url(String),
        /// A document written for this window.
        Html(String),
    }

    /// Create the webview for `window`.
    ///
    /// A document window navigates freely. A menu popup loads its document once
    /// and then navigates nowhere: a click or Escape is a
    /// `trayscripter://message/…` navigation that `ipc` receives and the policy
    /// handler cancels. `page_load` reports finished document pages, so the app
    /// can re-apply scaling.
    pub(super) fn build_webview(
        window: &Window,
        page: Page,
        devtools: bool,
        ipc: Option<Box<dyn Fn(String) + Send>>,
        page_load: Option<Box<dyn Fn() + Send>>,
        init_script: Option<String>,
        transparent: bool,
    ) -> Result<wry::WebView, String> {
        SHARED_CONTEXT.with(|slot| {
            let mut slot = slot.borrow_mut();
            let context = slot.get_or_insert_with(wry::WebContext::default);
            let builder = wry::WebViewBuilder::new_with_web_context(context)
                .with_devtools(devtools)
                .with_transparent(transparent);
            // The document is handed to the engine, not fetched: the menu
            // process loads its page the same way, so both paths exercise one
            // loader.
            let mut builder = match page {
                Page::Url(url) => builder.with_url(url),
                Page::Html(html) => builder.with_html(html),
            };
            if let Some(script) = init_script {
                // Runs at document start, so a backdrop or a zoom is in place
                // before the first paint on every engine.
                builder = builder.with_initialization_script(script);
            }
            builder = match ipc {
                Some(handler) => {
                    let loaded = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    builder.with_navigation_handler(move |url| {
                        if let Some(message) = message_from_url(&url) {
                            handler(message);
                            return false;
                        }
                        // The first navigation is the document itself.
                        !loaded.swap(true, std::sync::atomic::Ordering::SeqCst)
                    })
                }
                None => builder.with_navigation_handler(|_| true),
            };
            if let Some(loaded) = page_load {
                builder = builder.with_on_page_load_handler(move |event, _url| {
                    if matches!(event, wry::PageLoadEvent::Finished) {
                        loaded();
                    }
                });
            }

            #[cfg(target_os = "linux")]
            {
                use gtk::prelude::{BoxExt, WidgetExt};
                use tao::platform::unix::WindowExtUnix;
                use wry::WebViewBuilderExtUnix;
                // `build_gtk` requires `gtk::init` on this thread; tao
                // initialised GTK already, in which case the call reports that
                // and is harmless.
                if gtk::init().is_err() {
                    log::debug!("GTK was already initialised for this thread");
                }
                let vbox = window
                    .default_vbox()
                    .ok_or_else(|| "window has no default vbox".to_string())?;
                let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
                // Every widget between the window and the webview must paint
                // nothing of its own, or the transparent page composites over
                // an opaque buffer.
                container.set_app_paintable(true);
                // `add` gives the container its minimum size, which a webview
                // reports as nothing; packing it as the expanding child fills
                // the window instead.
                container.set_vexpand(true);
                container.set_hexpand(true);
                vbox.pack_start(&container, true, true, 0);
                let built = builder
                    .build_gtk(&container)
                    .map_err(|e| format!("webview: {e}"))?;
                if transparent {
                    // The webview paints nothing of its own either, so the
                    // page's transparent areas reach the window buffer.
                    use gtk::prelude::{ContainerExt, WidgetExt};
                    for child in container.children() {
                        child.set_app_paintable(true);
                    }
                }
                Ok(built)
            }
            #[cfg(not(target_os = "linux"))]
            {
                builder.build(window).map_err(|e| format!("webview: {e}"))
            }
        })
    }

    /// Create a document window and its webview.
    pub fn create_document(
        target: &EventLoopWindowTarget<UserEvent>,
        sink: crate::events::Shared,
        plugin: &Plugin,
        request: DocumentRequest,
        devtools: bool,
    ) -> Result<Document, String> {
        // The engine reads the session's DPI once, when it is created, so it
        // must be repaired before this window exists — in the tray too, not
        // only in the menu and settings processes.
        #[cfg(target_os = "linux")]
        crate::present::linux_window::fix_screen_resolution();
        let title = format!("{} — trayscripter", plugin.name());
        let window = build_window(
            target,
            &title,
            (request.width, request.height),
            false,
            false,
        )?;
        let document_id = plugin.id.clone();
        let loaded = Box::new(move || {
            let _ = sink.send_event(UserEvent::WebviewZoom {
                plugin: document_id.clone(),
            });
        });
        let webview = build_webview(
            &window,
            Page::Url(request.url.clone()),
            devtools,
            None,
            Some(loaded),
            None,
            false,
        )?;
        if request.zoom != 1.0 {
            webview
                .evaluate_script(&zoom_js(request.zoom))
                .map_err(|e| format!("zoom: {e}"))?;
        }
        window.set_visible(true);
        window.set_focus();
        Ok(Document {
            window,
            webview,
            url: request.url,
            zoom: request.zoom,
        })
    }

    /// Create the popup window and its webview, place it and show it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn show_popup(
        target: &EventLoopWindowTarget<UserEvent>,
        sink: crate::events::Shared,
        spec: PopupSpec<'_>,
    ) -> Result<MenuPopup, String> {
        #[cfg(target_os = "linux")]
        crate::present::linux_window::fix_screen_resolution();
        let factor = spec.factor.max(0.1);
        let (monitor_x, monitor_y, monitor_width, monitor_height) = spec.monitor;
        let size = (monitor_width / factor, monitor_height / factor);
        // The backdrop was resolved before this window existed, so the grab
        // cannot include the menu and the page, the window mode and the picture
        // behind the panels agree.
        let transparent = spec.plan.transparent;
        let init_script = spec.plan.script.clone();
        let backdrop = spec.plan.backdrop;
        let window = build_window(target, spec.plugin.name(), size, true, transparent)?;
        let id = spec.plugin.id.clone();
        let messages = sink.clone();
        let handler: Box<dyn Fn(String) + Send> = Box::new(move |message| {
            let _ = messages.send_event(UserEvent::WebviewIpc {
                plugin: id.clone(),
                message,
            });
        });
        let webview = build_webview(
            &window,
            Page::Html(spec.html.clone()),
            spec.devtools,
            Some(handler),
            None,
            init_script,
            transparent,
        )?;
        window.set_outer_position(PhysicalPosition::new(monitor_x, monitor_y));
        window.set_visible(true);
        window.set_focus();
        Ok(MenuPopup {
            window,
            webview,
            plugin: spec.plugin.id.to_string(),
            backdrop,
            transparent,
            monitor: spec.monitor,
            factor: spec.factor,
            last_rows: String::new(),
            last_dark: None,
        })
    }

    /// A script that paints a picture of the screen behind the panels.
    ///
    /// The window is opaque where this is used (no compositor to make it
    /// transparent), so this is what makes the panels sit on the desktop
    /// instead of on black. It runs at document start and again on
    /// `DOMContentLoaded`, because the body may not exist yet.
    pub(crate) fn backdrop_script(monitor: (f64, f64, f64, f64), factor: f64) -> Option<String> {
        let uri = grab_monitor(monitor, factor)?;
        log::debug!("menu backdrop painted: {} byte image", uri.len());
        Some(paint_script(&uri))
    }

    /// The script that paints a picture of the screen behind the panels.
    ///
    /// It runs at document start and again on `DOMContentLoaded`, because the
    /// body may not exist yet.
    pub(crate) fn paint_script(uri: &str) -> String {
        // Idempotent on purpose: a menu that is reused for a later open runs
        // this again to paint the screen as it is now.
        format!(
            "window.trayscripterPaint=()=>{{if(!document.body)return;\
             document.body.style.backgroundImage=\"url('{uri}')\";\
             document.body.style.backgroundSize='100% 100%';\
             document.body.style.backgroundRepeat='no-repeat';}};\
             document.addEventListener('DOMContentLoaded',()=>window.trayscripterPaint());\
             window.trayscripterPaint();"
        )
    }

    /// Where a window can be transparent because the platform composites it
    /// itself: a failed screen grab costs the live desktop there rather than a
    /// flat colour.
    pub(super) const NATIVE_TRANSPARENCY: bool = cfg!(any(target_os = "macos", windows));

    /// A backdrop for a surface that can be neither grabbed nor blended: a flat
    /// dark sheet, so the panels are still legible on it. It is not the theme's
    /// own `--bg`, because this script runs before the page knows the theme.
    pub(crate) fn flat_backdrop_script() -> String {
        "document.addEventListener('DOMContentLoaded',()=>{\
            document.body.style.background='rgba(32,32,32,.85)';});"
            .to_string()
    }

    /// True when every pixel of a grab is the same: a monitor of one colour is a
    /// refusal, not a desktop. The scan stops at the first difference, so a real
    /// screen costs a few rows of it; only a genuinely flat one is read to the end.
    pub(super) fn uniform(image: &image::RgbaImage) -> bool {
        let mut pixels = image.pixels();
        let Some(first) = pixels.next() else {
            return true;
        };
        let first = *first;
        !pixels.any(|pixel| *pixel != first)
    }

    /// The monitor as a PNG data URI, or `None` where it cannot be read.
    ///
    /// The grab is in-process on every platform: GDK reads the X11 screen, and
    /// Windows is grabbed with `BitBlt` and macOS with the `screencapture` the
    /// system ships, so no dependency and no extra tool is needed.
    fn grab_monitor(monitor: (f64, f64, f64, f64), factor: f64) -> Option<String> {
        let Some(image) = capture_monitor(monitor, factor) else {
            // A failed grab is visible as a flat or live backdrop, but the
            // reason is not: say what the user can do about it.
            log::warn!(
                "cannot read the screen for the menu backdrop{}; the menu shows the live desktop where that is possible, and a flat colour where it is not",
                if cfg!(target_os = "macos") {
                    " (macOS grants it under System Settings > Privacy & Security > Screen Recording)"
                } else {
                    ""
                }
            );
            return None;
        };
        // On the platforms where a refusal is answered with an image instead of
        // an error, one flat colour across a whole monitor is not a desktop:
        // treating it as one would paint the menu with nothing and say why in no
        // log line. An X11 screen is not checked this way — it can honestly be
        // one colour, and there a grab that works returns the pixels.
        if !cfg!(target_os = "linux") && uniform(&image) {
            log::warn!(
                "the screen came back as one flat colour, so it was not really read{}; the menu shows the live desktop instead",
                if cfg!(target_os = "macos") {
                    " (macOS grants it under System Settings > Privacy & Security > Screen Recording)"
                } else {
                    ""
                }
            );
            return None;
        }
        // The backdrop is static, so it is downscaled: that keeps the script
        // carrying it small, and CSS stretches it over the monitor again.
        const MAX_WIDTH: u32 = 640;
        let image = if image.width() > MAX_WIDTH {
            let height = (f64::from(image.height()) * f64::from(MAX_WIDTH)
                / f64::from(image.width()))
            .round()
            .max(1.0) as u32;
            image::imageops::resize(
                &image,
                MAX_WIDTH,
                height,
                image::imageops::FilterType::Triangle,
            )
        } else {
            image
        };
        let uri = crate::icons::cache::PictureCache::shared()
            .get_uri(&crate::icons::Image::Raster(image));
        (!uri.is_empty()).then_some(uri)
    }

    /// One monitor's pixels.
    #[cfg(target_os = "linux")]
    fn capture_monitor(monitor: (f64, f64, f64, f64), _factor: f64) -> Option<image::RgbaImage> {
        use gtk::gdk::prelude::WindowExtManual;
        if !gtk::is_initialized() {
            return None;
        }
        let screen = gtk::gdk::Screen::default()?;
        let root = screen.root_window()?;
        let (_, _, root_width, root_height) = root.geometry();
        let (x, y, width, height) = monitor;
        // The virtual screen can start at a negative coordinate (a monitor left
        // of or above the primary), which GDK cannot read from; the request is
        // clipped to what exists.
        let left = x.max(0.0);
        let top = y.max(0.0);
        let right = (x + width).min(f64::from(root_width)).max(left + 1.0);
        let bottom = (y + height).min(f64::from(root_height)).max(top + 1.0);
        let pixbuf = root.pixbuf(
            left as i32,
            top as i32,
            (right - left) as i32,
            (bottom - top) as i32,
        )?;
        let bytes = pixbuf.read_pixel_bytes();
        let stride = pixbuf.rowstride() as usize;
        let channels = pixbuf.n_channels() as usize;
        let width = pixbuf.width() as usize;
        let height = pixbuf.height() as usize;
        let data = bytes.as_ref();
        let mut image = image::RgbaImage::new(width as u32, height as u32);
        for row in 0..height {
            for column in 0..width {
                let offset = row * stride + column * channels;
                let pixel = &data[offset..(offset + channels).min(data.len())];
                let (r, g, b, a) = match channels {
                    4 => (pixel[0], pixel[1], pixel[2], pixel[3]),
                    3 => (pixel[0], pixel[1], pixel[2], 255),
                    _ => (pixel[0], pixel[0], pixel[0], 255),
                };
                image.put_pixel(column as u32, row as u32, image::Rgba([r, g, b, a]));
            }
        }
        Some(image)
    }

    /// One monitor's pixels: `BitBlt` on Windows, `screencapture` on macOS.
    ///
    /// Both are part of the platform rather than a dependency: GDI is two
    /// hundred lines of `windows-sys` calls with the handles released on every
    /// path, and macOS ships `screencapture`, which writes a PNG this process
    /// already knows how to read. macOS requires the Screen Recording
    /// permission for either.
    #[cfg(windows)]
    fn capture_monitor(monitor: (f64, f64, f64, f64), _factor: f64) -> Option<image::RgbaImage> {
        use windows_sys::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
            GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            DIB_RGB_COLORS, SRCCOPY,
        };
        let (x, y, width, height) = monitor;
        let (x, y) = (x.round() as i32, y.round() as i32);
        let width = width.round().max(1.0) as i32;
        let height = height.round().max(1.0) as i32;
        // SAFETY: every handle is checked before use and released on every
        // path; the pixel buffer is sized from the dimensions the bitmap was
        // created with, and `GetDIBits` is told to write exactly those.
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            if screen.is_null() {
                return None;
            }
            let memory = CreateCompatibleDC(screen);
            if memory.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen);
                return None;
            }
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            if bitmap.is_null() {
                DeleteDC(memory);
                ReleaseDC(std::ptr::null_mut(), screen);
                return None;
            }
            let previous = SelectObject(memory, bitmap);
            let copied = BitBlt(memory, 0, 0, width, height, screen, x, y, SRCCOPY);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            // A negative height asks for rows from the top down, which is the
            // order an image buffer wants.
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
            let rows = GetDIBits(
                memory,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(memory, previous);
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), screen);
            if copied == 0 || rows == 0 {
                return None;
            }
            // GDI hands back BGRA; the buffer is exactly four bytes per pixel.
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            image::RgbaImage::from_raw(width as u32, height as u32, pixels)
        }
    }

    /// macOS: `screencapture` in a rectangle, which takes points, so the
    /// physical rect is divided by the monitor's factor.
    #[cfg(target_os = "macos")]
    fn capture_monitor(monitor: (f64, f64, f64, f64), factor: f64) -> Option<image::RgbaImage> {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let (x, y, width, height) = monitor;
        let factor = if factor > 0.0 { factor } else { 1.0 };
        let rect = format!(
            "{},{},{},{}",
            (x / factor).round(),
            (y / factor).round(),
            (width / factor).round().max(1.0),
            (height / factor).round().max(1.0)
        );
        let path = backdrop_path(COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
        let parent = path.parent()?.to_path_buf();
        // Created private and fresh per grab: another process in the shared
        // temporary directory cannot plant a file at a name this one opens.
        crate::fsutil::create_private_dir(&parent).ok()?;
        let image = screencapture(&rect, &path);
        let _ = std::fs::remove_dir_all(&parent);
        image
    }

    /// Where one grab writes its picture: a directory named for this process
    /// and the grab, never a fixed path in the shared temporary directory.
    #[cfg(any(target_os = "macos", test))]
    pub(super) fn backdrop_path(counter: u64) -> std::path::PathBuf {
        std::env::temp_dir()
            .join(format!(
                "trayscripter-backdrop-{}-{counter}",
                std::process::id()
            ))
            .join("grab.png")
    }

    /// Run `screencapture` for `rect` into `path`, bounded.
    #[cfg(target_os = "macos")]
    fn screencapture(rect: &str, path: &std::path::Path) -> Option<image::RgbaImage> {
        // Bounded: `screencapture` waits for a session that a build sandbox or
        // a headless login does not have, and a menu must not wait with it.
        let mut child = std::process::Command::new("/usr/sbin/screencapture")
            .args(["-x", "-t", "png", "-R", rect])
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let captured = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) if std::time::Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    log::debug!("screencapture did not answer within 3 s; no backdrop");
                    break false;
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
                Err(_) => break false,
            }
        };
        captured
            .then(|| image::open(path).ok().map(|image| image.to_rgba8()))
            .flatten()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    fn capture_monitor(_monitor: (f64, f64, f64, f64), _factor: f64) -> Option<image::RgbaImage> {
        None
    }

    impl MenuPopup {
        /// Replace the root panel's rows, with the theme they were built for.
        ///
        /// This never shows the window: a menu that was dismissed must stay
        /// dismissed even though its content keeps arriving from the plugin.
        pub fn set_rows(&mut self, body_html: &str, dark: bool) -> Result<(), String> {
            let class = if dark {
                "trayscripter-dark"
            } else {
                "trayscripter-light"
            };
            // Identical rows would rebuild the DOM for nothing, which closes an
            // open submenu; only a real change goes through the page.
            if body_html == self.last_rows {
                if self.last_dark != Some(dark) {
                    let _ = self
                        .webview
                        .evaluate_script(&format!("document.body.className = '{class}';"));
                    self.last_dark = Some(dark);
                    self.redraw();
                }
                return Ok(());
            }
            self.last_rows = body_html.to_string();
            self.last_dark = Some(dark);
            let rows = serde_json::to_string(body_html).map_err(|e| e.to_string())?;
            self.webview
                .evaluate_script(&format!(
                    // The page reopens a submenu the reader had open: only a
                    // dismissal or a different row closes one.
                    "if (typeof trayscripterSetRows === 'function') {{\
                       trayscripterSetRows({rows});\
                     }} else {{\
                       document.getElementById('menu').innerHTML = {rows};\
                     }}\
                     document.body.className = '{class}';\
                     if (typeof placeRoot === 'function') placeRoot();\
                     if (typeof trayscripterDamage === 'function') trayscripterDamage();"
                ))
                .map_err(|e| format!("webview: {e}"))?;
            // New rows are new pixels: an X11 window under a compositor shows
            // only what it is told to damage.
            self.redraw();
            Ok(())
        }

        /// Show the menu again, on the monitor and anchor it belongs to now.
        ///
        /// The popup is cached between presentations, so the monitor, size and
        /// page anchor are refreshed here: a display rearrangement or a tray
        /// icon that moved would otherwise leave it on the old monitor.
        /// Paint the screen as it is now into a menu that is being reused.
        ///
        /// The picture is taken when a menu opens, not when it was created: the
        /// desktop behind it has moved on since.
        pub fn refresh_backdrop(&self, script: &str) {
            if let Err(e) = self.webview.evaluate_script(script) {
                log::debug!("cannot repaint the menu backdrop: {e}");
            }
        }

        pub fn present(
            &mut self,
            monitor: (f64, f64, f64, f64),
            factor: f64,
            anchor: crate::menu::html::MenuAnchor,
        ) {
            if self.monitor != monitor {
                self.monitor = monitor;
                let size = (monitor.2 / factor, monitor.3 / factor);
                self.window
                    .set_outer_position(PhysicalPosition::new(monitor.0, monitor.1));
                self.window.set_inner_size(LogicalSize::new(size.0, size.1));
            }
            let script = format!(
                "const r=document.getElementById('menu');\
                 r.dataset.anchor='{}';\
                 r.dataset.x='{}';r.dataset.y='{}';\
                 r.dataset.w='{}';r.dataset.h='{}';\
                 if(typeof placeRoot==='function')placeRoot();",
                match anchor {
                    crate::menu::html::MenuAnchor::Tray { .. } => "tray",
                    crate::menu::html::MenuAnchor::Click { .. } => "click",
                },
                anchor.x(),
                anchor.y(),
                anchor.width(),
                anchor.height(),
            );
            if let Err(e) = self.evaluate(&script) {
                log::debug!("cannot re-place the menu: {e}");
            }
            if self.backdrop == Backdrop::Screenshot && !self.window.is_visible() {
                // A screenshot backdrop is re-taken for the monitor as it is
                // now; the panels are not on screen, so they cannot appear in it.
                // A transparent window needs no painting: the desktop already
                // shows through it.
                if let Some(paint) = backdrop_script(self.monitor, self.factor) {
                    if let Err(e) = self.evaluate(&paint) {
                        log::debug!("cannot repaint the menu backdrop: {e}");
                    }
                } else if !self.transparent {
                    if let Err(e) = self.evaluate(&flat_backdrop_script()) {
                        log::debug!("cannot repaint the menu backdrop: {e}");
                    }
                }
            }
            self.window.set_visible(true);
            self.window.set_focus();
        }

        /// Redraw the whole engine surface: an X11 window under a compositor
        /// shows only what it was told to damage, so a row update or a hover
        /// that repaints two rows can leave the rest of the menu missing.
        #[cfg(target_os = "linux")]
        pub fn redraw(&mut self) {
            use gtk::prelude::WidgetExt;
            use wry::WebViewExtUnix;
            self.webview.webview().queue_draw();
        }

        /// The page is drawn correctly wherever the compositor retains it, so
        /// there is nothing to ask of the toolkit.
        #[cfg(not(target_os = "linux"))]
        pub fn redraw(&mut self) {}

        /// True while the menu is on screen.
        pub fn is_visible(&self) -> bool {
            self.window.is_visible()
        }

        pub fn hide(&self) {
            self.window.set_visible(false);
        }

        /// Run JavaScript in the menu's page.
        pub fn evaluate(&self, script: &str) -> Result<(), String> {
            self.webview
                .evaluate_script(script)
                .map_err(|e| format!("webview: {e}"))
        }
    }

    /// Re-apply a document's stored zoom after its page (re)loaded.
    pub fn apply_zoom(document: &Document) {
        if document.zoom == 1.0 {
            return;
        }
        if let Err(e) = document.webview.evaluate_script(&zoom_js(document.zoom)) {
            log::warn!("cannot apply webview zoom: {e}");
        }
    }

    /// One-shot inspection window used by `--webview`: own `tao` event loop,
    /// exits when the window is closed.
    pub fn run_standalone(
        url: &str,
        size: (f64, f64),
        zoom: f64,
        devtools: bool,
    ) -> anyhow::Result<()> {
        use tao::event::{Event, StartCause, WindowEvent};
        use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopWindowTarget};

        fn build_standalone_window(
            target: &EventLoopWindowTarget<()>,
            size: (f64, f64),
        ) -> Result<Window, String> {
            let builder = WindowBuilder::new()
                .with_title("trayscripter webview")
                .with_inner_size(LogicalSize::new(size.0, size.1))
                .with_visible(false)
                .with_window_icon(crate::appicon::window_icon(crate::theme::current()));
            builder.build(target).map_err(|e| format!("window: {e}"))
        }

        let url = url.to_string();
        // The zoom is applied by an initialisation script, so it survives the
        // first navigation instead of racing it.
        let zoom_script = (zoom != 1.0).then(|| {
            format!(
                "document.addEventListener('DOMContentLoaded',()=>{{{}}});",
                zoom_js(zoom)
            )
        });
        let event_loop = EventLoopBuilder::<()>::with_user_event().build();
        // The window and its page must outlive every event: dropping either
        // closes what the user sees.
        let mut pages: Vec<(Window, wry::WebView)> = Vec::new();
        event_loop.run(move |event, target, control_flow| {
            *control_flow = ControlFlow::Wait;
            match event {
                Event::NewEvents(StartCause::Init) => match build_standalone_window(target, size) {
                    Ok(window) => match build_webview(
                        &window,
                        Page::Url(url.clone()),
                        devtools,
                        None,
                        None,
                        zoom_script.clone(),
                        false,
                    ) {
                        Ok(view) => {
                            window.set_visible(true);
                            window.set_focus();
                            pages.push((window, view));
                        }
                        Err(e) => {
                            log::error!("{e}");
                            *control_flow = ControlFlow::ExitWithCode(1);
                        }
                    },
                    Err(e) => {
                        log::error!("{e}");
                        *control_flow = ControlFlow::ExitWithCode(1);
                    }
                },
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                } => *control_flow = ControlFlow::Exit,
                _ => {}
            }
        })
    }
}

/// A build without the `webview` feature keeps the app's types and fallback
/// paths intact; every window creation reports the missing support.
#[cfg(feature = "webview")]
/// The configuration window: the settings page, embedded.
pub struct SettingsWindow {
    pub window: tao::window::Window,
    #[allow(dead_code)]
    webview: wry::WebView,
}

/// Window and page of the configuration UI, without a display server of its
/// own: it is a window of this process, like a menu popup.
#[cfg(feature = "webview")]
pub fn open_settings(
    target: &tao::event_loop::EventLoopWindowTarget<crate::app::UserEvent>,
    url: &str,
    devtools: bool,
) -> Result<SettingsWindow, String> {
    let window = window::build_window(target, "trayscripter", (1000.0, 700.0), false, false)?;
    let webview = window::build_webview(
        &window,
        window::Page::Url(url.to_string()),
        devtools,
        None,
        None,
        None,
        false,
    )?;
    window.set_visible(true);
    window.set_focus();
    Ok(SettingsWindow { window, webview })
}

#[cfg(feature = "webview")]
impl SettingsWindow {
    pub fn focus(&self) {
        self.window.set_visible(true);
        self.window.set_focus();
    }

    /// Load another page URL in this window, which is how a deep link reaches
    /// a window that is already open.
    pub fn load(&self, url: &str) -> Result<(), String> {
        self.webview
            .load_url(url)
            .map_err(|e| format!("cannot load the configuration page: {e}"))
    }

    pub fn id(&self) -> Option<tao::window::WindowId> {
        Some(self.window.id())
    }
}

#[cfg(not(feature = "webview"))]
pub struct Document {
    pub window: tao::window::Window,
    pub url: String,
    pub zoom: f64,
}

#[cfg(not(feature = "webview"))]
pub struct MenuPopup {
    pub window: tao::window::Window,
    pub plugin: String,
    /// Which surface this build would have drawn; the tray compares it to
    /// decide whether a reused menu repaints its backdrop.
    pub backdrop: Backdrop,
}

#[cfg(not(feature = "webview"))]
impl MenuPopup {
    pub fn set_rows(&mut self, _body_html: &str, _dark: bool) -> Result<(), String> {
        Err(NOT_COMPILED.to_string())
    }

    pub fn refresh_backdrop(&self, _script: &str) {}

    pub fn present(
        &mut self,
        _monitor: (f64, f64, f64, f64),
        _factor: f64,
        _anchor: crate::menu::html::MenuAnchor,
    ) {
    }

    pub fn is_visible(&self) -> bool {
        false
    }

    pub fn hide(&self) {}

    pub fn evaluate(&self, _script: &str) -> Result<(), String> {
        Err(NOT_COMPILED.to_string())
    }
}

#[cfg(not(feature = "webview"))]
const NOT_COMPILED: &str = "webview support is not compiled in";

#[cfg(not(feature = "webview"))]
pub fn create_document(
    _target: &tao::event_loop::EventLoopWindowTarget<crate::app::UserEvent>,
    _sink: crate::events::Shared,
    _plugin: &crate::plugin::Plugin,
    _request: DocumentRequest,
    _devtools: bool,
) -> Result<Document, String> {
    Err(NOT_COMPILED.to_string())
}

#[cfg(not(feature = "webview"))]
pub fn open_settings(
    _target: &tao::event_loop::EventLoopWindowTarget<crate::app::UserEvent>,
    _url: &str,
    _devtools: bool,
) -> Result<SettingsWindow, String> {
    Err(NOT_COMPILED.to_string())
}

#[cfg(not(feature = "webview"))]
pub struct SettingsWindow;

#[cfg(not(feature = "webview"))]
impl SettingsWindow {
    pub fn focus(&self) {}

    /// The window never exists in this build; the call sites stay typed.
    pub fn load(&self, _url: &str) -> Result<(), String> {
        Err(NOT_COMPILED.to_string())
    }

    /// A build without the feature never creates a configuration window, so no
    /// window event can match it.
    pub fn id(&self) -> Option<tao::window::WindowId> {
        None
    }
}

#[cfg(not(feature = "webview"))]
pub(crate) fn show_popup(
    _target: &tao::event_loop::EventLoopWindowTarget<crate::app::UserEvent>,
    _sink: crate::events::Shared,
    _spec: PopupSpec<'_>,
) -> Result<MenuPopup, String> {
    Err(NOT_COMPILED.to_string())
}

/// A menu process is a Linux surface: elsewhere the tray draws the menu itself.
#[cfg(all(feature = "webview", target_os = "linux"))]
pub fn run_menu_window(spec: &crate::control::MenuWindowSpec) -> anyhow::Result<()> {
    crate::present::linux_window::run_menu_window(spec)
}

#[cfg(not(all(feature = "webview", target_os = "linux")))]
pub fn run_menu_window(_spec: &crate::control::MenuWindowSpec) -> anyhow::Result<()> {
    anyhow::bail!("menu windows are a Linux feature")
}

/// The window process exists on Linux only: elsewhere the tray draws the
/// configuration window itself, so the flag has nothing to start.
#[cfg(all(feature = "webview", target_os = "linux"))]
pub fn run_settings_window() -> anyhow::Result<()> {
    crate::present::linux_window::run_settings_window()
}

#[cfg(not(all(feature = "webview", target_os = "linux")))]
pub fn run_settings_window() -> anyhow::Result<()> {
    let reason = if cfg!(feature = "webview") {
        "this platform draws the configuration window in the tray's own process; --settings-window is Linux-only"
    } else {
        "the configuration window needs the webview feature"
    };
    anyhow::bail!("{reason}")
}

#[cfg(not(feature = "webview"))]
pub fn apply_zoom(_document: &Document) {}

#[cfg(not(feature = "webview"))]
pub fn run_standalone(
    _url: &str,
    _size: (f64, f64),
    _zoom: f64,
    _devtools: bool,
) -> anyhow::Result<()> {
    anyhow::bail!(NOT_COMPILED)
}

/// What the tray can ask the configuration window to do.
/// The window process exists on Linux only: elsewhere the tray draws the
/// configuration window itself, so the flag has nothing to start.
/// The menu process could not lay out a page: its surface gives a nonsense
/// device pixel ratio, and the tray should retry on another kind of surface.
pub const EXIT_UNUSABLE_VIEWPORT: i32 = 3;

/// The desktop's UI font size in CSS pixels, as GTK sees it.
///
/// A hardcoded size ignores every user who changed theirs: KDE, GNOME and X11
/// sessions each publish a font name with a point size and a DPI, and GTK
/// resolves both. The value is clamped, because a bad session setting must not
/// produce an unreadable menu.
pub fn system_font_px() -> f32 {
    #[cfg(all(feature = "webview", target_os = "linux"))]
    {
        use gtk::prelude::GtkSettingsExt;
        // The CLI (`--render-menu`, `--render-settings`) renders a document
        // without a toolkit: `gtk::Settings::default` panics until GTK is up, so
        // the neutral size is the answer there rather than a crash.
        if !gtk::is_initialized() {
            return 13.0;
        }
        if let Some(settings) = gtk::Settings::default() {
            // `gtk-font-name` is "Family 10" or "Family Medium Italic 10".
            let points = settings
                .gtk_font_name()
                .and_then(|name| name.rsplit(' ').next().map(str::to_string))
                .and_then(|size| size.parse::<f32>().ok());
            // `gtk-xft-dpi` is in 1024ths of a point per inch, -1 when unknown.
            // It describes X11's own scaling; on Wayland the compositor scales
            // the finished surface, so applying it there would double it.
            use gtk::glib::object::ObjectExt;
            let display = gtk::gdk::Display::default();
            let on_wayland = display
                .as_ref()
                .map(|display| display.type_().name() == "GdkWaylandDisplay")
                .unwrap_or(false);
            log::debug!(
                "font: display {:?} wayland {on_wayland} xft-dpi {}",
                display.as_ref().map(|display| display.type_().name()),
                settings.gtk_xft_dpi()
            );
            if let Some(points) = points {
                return font_px(points, settings.gtk_xft_dpi(), on_wayland);
            }
        }
        13.0
    }
    #[cfg(not(all(feature = "webview", target_os = "linux")))]
    {
        13.0
    }
}

/// A font size in points, X11's DPI and the session's display type, as the CSS
/// pixels a page should use.
///
/// `gtk-xft-dpi` is in 1024ths of a point per inch, and a value of -1 means
/// unknown. It describes X11's own scaling; on Wayland the compositor scales the
/// finished surface, so applying it there would double it. The answer is
/// clamped, because a bad session setting must not produce an unreadable menu.
#[cfg_attr(not(all(feature = "webview", target_os = "linux")), allow(dead_code))]
fn font_px(points: f32, xft_dpi: i32, on_wayland: bool) -> f32 {
    let scale = if xft_dpi > 0 && !on_wayland {
        f64::from(xft_dpi) / 1024.0 / 96.0
    } else {
        1.0
    };
    let px = points * 96.0 / 72.0 * scale as f32;
    if px.is_finite() {
        px.clamp(9.0, 40.0)
    } else {
        13.0
    }
}

/// What a menu shows behind its panels, resolved for one screen.
///
/// The window mode, the page's own background and the picture painted into it
/// have to agree, so they are decided together — before the window exists,
/// which also keeps the menu itself out of the grab.
// Same as `PopupSpec`: the plan exists for the typed call in every build, and
// only the engine build reads its fields.
#[cfg_attr(not(feature = "webview"), allow(dead_code))]
pub(crate) struct BackdropPlan {
    pub backdrop: Backdrop,
    /// True when the window and its page are transparent: the desktop shows
    /// through live and the page has nothing to paint behind the panels.
    pub transparent: bool,
    /// The script that paints the screen behind the panels, where there is one.
    pub script: Option<String>,
}

/// Resolves a backdrop for `monitor`.
///
/// A screenshot is only a backdrop where the screen can actually be read. Where
/// it cannot and the desktop composites the window, the menu shows the desktop
/// live; where neither is possible, it carries the flat dark sheet.
/// A script that paints the screen behind the panels, grabbed now.
///
/// A menu that is reused for a later open runs it again, so each open shows the
/// desktop as it is.
#[cfg(feature = "webview")]
pub(crate) fn fresh_backdrop_script(monitor: (f64, f64, f64, f64), factor: f64) -> Option<String> {
    window::backdrop_script(monitor, factor)
}

#[cfg(not(feature = "webview"))]
pub(crate) fn fresh_backdrop_script(
    _monitor: (f64, f64, f64, f64),
    _factor: f64,
) -> Option<String> {
    None
}

pub(crate) fn plan_backdrop(
    backdrop: Backdrop,
    monitor: (f64, f64, f64, f64),
    factor: f64,
) -> BackdropPlan {
    #[cfg(feature = "webview")]
    {
        if backdrop == Backdrop::Transparent {
            return BackdropPlan {
                backdrop,
                transparent: true,
                script: None,
            };
        }
        // The rect is in physical pixels and the page lays out in logical ones:
        // the grab has to know the ratio, or a HiDPI screenshot lands as a
        // corner of the screen.
        plan_with(backdrop, window::backdrop_script(monitor, factor))
    }
    #[cfg(not(feature = "webview"))]
    {
        let _ = (monitor, factor);
        BackdropPlan {
            backdrop,
            transparent: backdrop == Backdrop::Transparent,
            script: None,
        }
    }
}

/// The plan for a grab that either produced a picture or did not.
///
/// Separate from [`plan_backdrop`] so the decision can be checked without a
/// screen: taking a picture runs a platform command that blocks where there is
/// no session to take it from (a build sandbox), and the decision is what a
/// menu open depends on.
#[cfg(feature = "webview")]
pub(crate) fn plan_with(backdrop: Backdrop, grab: Option<String>) -> BackdropPlan {
    match grab {
        Some(script) => BackdropPlan {
            backdrop,
            transparent: false,
            script: Some(script),
        },
        // A grab that could not be taken costs the live desktop where the
        // desktop composites the window, and a flat sheet only where
        // transparency would paint the buffer's leftovers.
        None if window::NATIVE_TRANSPARENCY || screen_composited() => BackdropPlan {
            backdrop,
            transparent: true,
            script: None,
        },
        None => BackdropPlan {
            backdrop,
            transparent: false,
            script: Some(window::flat_backdrop_script()),
        },
    }
}

/// True where the page must damage its whole viewport on hover.
///
/// An X11 window only repaints what it is told to damage, whether or not a
/// compositor sits above it, so this follows the window the toolkit will make —
/// not the session. An X11 window inside a Wayland session (XWayland) needs the
/// workaround just as much as one on an X server, while a Wayland surface
/// composites correctly and must not be damaged.
pub fn x11_damage_needed() -> bool {
    cfg!(target_os = "linux") && !session_is_wayland()
}

/// True where the desktop composites the window, so a transparent one shows
/// what is behind it.
///
/// A Wayland session always composites. An X11 session does only with a
/// compositing manager, which GDK can answer.
#[cfg(not(target_os = "linux"))]
pub fn screen_composited() -> bool {
    true
}

#[cfg(target_os = "linux")]
pub fn screen_composited() -> bool {
    if session_is_wayland() {
        return true;
    }
    #[cfg(feature = "webview")]
    {
        if !gtk::is_initialized() {
            return false;
        }
        gtk::gdk::Screen::default().is_some_and(|screen| screen.is_composited())
    }
    // Without the engine there is no toolkit to ask, and no menu either.
    #[cfg(not(feature = "webview"))]
    {
        false
    }
}

/// True where the screen can be read for a screenshot backdrop.
///
/// Wayland forbids it by design — a client sees only its own windows — and an
/// X11 window inside a Wayland session can only read XWayland's root, which
/// shows no Wayland-native window at all. Neither can produce the desktop, so
/// the surface stays transparent there (unless a portal picture is painted
/// into it) and the compositor shows what it draws behind the window. macOS and
/// Windows can grab; macOS only once the user has granted Screen Recording,
/// which is discovered by trying.
pub fn screen_grab_possible() -> bool {
    !(cfg!(target_os = "linux") && session_is_wayland())
}

/// Whether the toolkit this process drew with talks to a Wayland compositor.
///
/// This is the window's own answer: the display the toolkit drew with. It is
/// also what [`session_is_wayland`] answers whenever a toolkit exists, because
/// the session's other marks (`WAYLAND_DISPLAY`, `WAYLAND_SOCKET`) can be absent
/// while the window is still a Wayland one. The damage workaround and whether a
/// screen grab can work ([`screen_grab_possible`]) follow it; without a toolkit
/// both fall back to the environment.
#[cfg(not(target_os = "linux"))]
pub fn toolkit_is_wayland() -> bool {
    false
}

#[cfg(target_os = "linux")]
pub fn toolkit_is_wayland() -> bool {
    #[cfg(feature = "webview")]
    {
        use gtk::glib::object::ObjectExt;
        // Without a toolkit there is no window to ask; the session decides.
        if !gtk::is_initialized() {
            return session_is_wayland();
        }
        gtk::gdk::Display::default()
            .is_some_and(|display| display.type_().name() == "GdkWaylandDisplay")
    }
    // Without the engine the window is whatever the session offers.
    #[cfg(not(feature = "webview"))]
    {
        session_is_wayland()
    }
}

/// Whether this process talks to a Wayland compositor.
pub fn session_is_wayland() -> bool {
    // The toolkit answers where there is one: a session can hand a client a
    // `WAYLAND_SOCKET` instead of a display name, and the compositor that owns
    // the keyboard is the one the process actually drew with. Without a toolkit
    // (a `--no-default-features` build, the CLI paths) the environment is all
    // there is — a build that grabbed through X11 on a Wayland session could
    // never see a shortcut fire.
    #[cfg(all(feature = "webview", target_os = "linux"))]
    if gtk::is_initialized() {
        return toolkit_is_wayland();
    }
    ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// True where the tray may draw a rich menu itself.
///
/// A Wayland client cannot place its own window, and a WebKitGTK view in the
/// tray's process has taken the application down there, so on Wayland the menu
/// runs as its own process. Which session this is comes from the toolkit that
/// will draw it, not from environment variables: the configuration window opens
/// in sessions those variables describe wrongly, and the menu must not disagree
/// with the process it shares an engine with.
#[cfg(all(feature = "webview", target_os = "linux"))]
pub fn rich_menu_in_process() -> bool {
    // No toolkit display to ask: the process cannot place windows at all.
    if !gtk::is_initialized() {
        return true;
    }
    let in_process = !toolkit_is_wayland();
    log::debug!("rich menu: drawn in this process: {in_process}");
    in_process
}

/// A decoder that refuses what it cannot decode, and says where.
#[cfg(test)]
mod percent_tests {
    use super::percent_decode;

    #[test]
    fn valid_escapes_decode() {
        assert_eq!(percent_decode("a%20b").as_deref(), Ok("a b"));
        assert_eq!(
            percent_decode("%7B%22close%22%3Atrue%7D").as_deref(),
            Ok("{\"close\":true}")
        );
        assert_eq!(percent_decode("no-escapes").as_deref(), Ok("no-escapes"));
        assert_eq!(percent_decode("").as_deref(), Ok(""));
    }

    /// `%` followed by less than two hex digits is an error naming the byte,
    /// not a literal `%`: the URL and request parsers rely on the difference.
    #[test]
    fn a_malformed_escape_is_refused_with_its_position() {
        let error = percent_decode("a%2").expect_err("a short escape");
        assert!(error.contains("byte 1"), "{error}");
        assert!(error.contains("%XX"), "{error}");
        let error = percent_decode("a%zz").expect_err("a non-hex escape");
        assert!(error.contains("byte 1"), "{error}");
        let error = percent_decode("%").expect_err("a lone percent");
        assert!(error.contains("byte 0"), "{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(input: &str) -> Params {
        crate::parse::parse_params(input)
    }

    #[test]
    fn webview_options_parse() {
        let request = DocumentRequest::from_params(&params(
            "href=https://a webview=true webvieww=640 webviewh=200 zoom=50%",
        ))
        .unwrap();
        assert_eq!(request.url, "https://a");
        assert_eq!(request.width, 640.0);
        assert_eq!(request.height, 200.0);
        assert_eq!(request.zoom, 0.5);

        let request = DocumentRequest::from_params(&params("href=https://a webview=true")).unwrap();
        assert_eq!((request.width, request.height), (500.0, 400.0));
        assert_eq!(request.zoom, 1.0);

        let request =
            DocumentRequest::from_params(&params("href=https://a webview=true zoom=abc")).unwrap();
        assert_eq!(request.zoom, 1.0);
    }

    // Regression: `auto` on a fullscreen surface painted the theme background
    // over a desktop the compositor was still drawing, so the menu arrived as a
    // dark rectangle instead of panels over the desktop.
    #[cfg(all(feature = "webview", target_os = "linux"))]
    #[test]
    fn auto_keeps_the_desktop_visible_on_every_compositing_surface() {
        use crate::present::linux_window::menu_process::{backdrop_is_transparent, Surface};
        // auto: transparent wherever the surface composites.
        assert!(backdrop_is_transparent(
            "auto",
            Surface::LayerShell,
            false,
            false,
            false,
            false
        ));
        assert!(backdrop_is_transparent(
            "auto",
            Surface::Fullscreen,
            true,
            false,
            false,
            false
        ));
        assert!(backdrop_is_transparent(
            "auto",
            Surface::X11,
            false,
            true,
            false,
            true
        ));
        // auto: opaque where nothing is behind the window.
        assert!(!backdrop_is_transparent(
            "auto",
            Surface::Fullscreen,
            false,
            false,
            false,
            false
        ));
        assert!(!backdrop_is_transparent(
            "auto",
            Surface::X11,
            false,
            false,
            false,
            true
        ));
        // screenshot: opaque once a picture or a grab exists, transparent before.
        assert!(!backdrop_is_transparent(
            "screenshot",
            Surface::Fullscreen,
            true,
            true,
            true,
            false
        ));
        assert!(backdrop_is_transparent(
            "screenshot",
            Surface::Fullscreen,
            true,
            true,
            false,
            false
        ));
        // An X11 surface inside a Wayland session takes its own grab, so it is
        // painted rather than left transparent.
        assert!(!backdrop_is_transparent(
            "screenshot",
            Surface::X11,
            false,
            true,
            false,
            true
        ));
        assert!(backdrop_is_transparent(
            "transparent",
            Surface::X11,
            false,
            false,
            false,
            true
        ));
    }

    #[test]
    fn webview_requires_a_loadable_href() {
        assert!(DocumentRequest::from_params(&params("href=https://a")).is_none());
        assert!(DocumentRequest::from_params(&params("href=. webview=true")).is_none());
        assert!(DocumentRequest::from_params(&params("webview=true")).is_none());
        assert!(DocumentRequest::from_params(&params("href=mailto:x webview=true")).is_none());
        for url in [
            "http://a",
            "HTTPS://a",
            "data:text/html,x",
            "file:///tmp/x.html",
        ] {
            assert!(
                DocumentRequest::from_params(&params(&format!("href={url} webview=true")))
                    .is_some(),
                "{url}"
            );
        }
    }

    #[test]
    fn zoom_parses_and_clamps() {
        assert_eq!(parse_zoom("1"), 1.0);
        assert_eq!(parse_zoom("1.25"), 1.25);
        assert_eq!(parse_zoom(" 75% "), 0.75);
        assert_eq!(parse_zoom("abc"), 1.0);
        assert_eq!(parse_zoom("0"), 1.0);
        assert_eq!(parse_zoom("-2"), 1.0);
        assert_eq!(parse_zoom("0.01"), 0.1);
        assert_eq!(parse_zoom("40"), 5.0);
    }

    #[test]
    #[cfg(feature = "webview")]
    fn message_urls_decode() {
        let message = r#"{"activate":"a:1/2"}"#;
        let encoded: String = message.bytes().map(|byte| format!("%{byte:02X}")).collect();
        assert_eq!(
            message_from_url(&format!("trayscripter://message/{encoded}")).as_deref(),
            Some(message)
        );
        assert_eq!(
            message_from_url("trayscripter://message/%7B%22close%22%3Atrue%7D").as_deref(),
            Some(r#"{"close":true}"#)
        );
        assert_eq!(
            parse_ipc(
                &message_from_url("trayscripter://message/%7B%22close%22%3Atrue%7D").unwrap()
            ),
            Some(IpcMessage::Close)
        );
        assert_eq!(message_from_url("https://example.com/?a=b"), None);
        assert_eq!(message_from_url("trayscripter://other/x"), None);
        // A malformed escape is refused: the page built this URL, and a
        // half-decoded message would run something it never wrote.
        assert_eq!(message_from_url("trayscripter://message/a%2"), None);
    }

    #[test]
    fn ipc_messages_parse() {
        assert_eq!(
            parse_ipc(r#"{"activate":"a:1"}"#),
            Some(IpcMessage::Activate("a:1".to_string()))
        );
        assert_eq!(parse_ipc(r#"{"close":true}"#), Some(IpcMessage::Close));
        assert_eq!(
            parse_ipc(r#"{"activate":"a:1","close":true}"#),
            Some(IpcMessage::Close)
        );
        assert_eq!(parse_ipc(r#"{"close":false}"#), None);
        assert_eq!(parse_ipc("nonsense"), None);
    }

    #[test]
    fn an_anchor_reports_the_point_it_hangs_off() {
        let tray = Anchor::Tray(crate::tray::Rect {
            x: 700.0,
            y: 20.0,
            width: 20.0,
            height: 22.0,
        });
        assert_eq!(tray.point(), (700.0, 20.0));
        assert_eq!(Anchor::Click((5.0, 7.0)).point(), (5.0, 7.0));
    }

    #[test]
    fn a_renderer_failure_is_recognised() {
        // The exact line WebKitGTK prints when its accelerated path cannot
        // allocate a buffer over XWayland on an NVIDIA driver.
        assert!(is_renderer_error(&[
            "Failed to create GBM buffer of size 1920x1080: Invalid argument".to_string()
        ]));
        // A warning the engine prints while it renders perfectly well.
        assert!(!is_renderer_error(&[
            "libEGL warning: egl: failed to create dri2 screen".to_string()
        ]));
        assert!(!is_renderer_error(&[
            "menu process: surface X11".to_string()
        ]));
    }

    #[test]
    fn support_follows_the_feature() {
        if !cfg!(feature = "webview") {
            assert!(!rich_supported());
            assert!(rich_unavailable_reason().is_some());
        }
    }

    /// The desktop's font size is arithmetic on what the session reports, so it
    /// is tested as arithmetic: a unit test opens no toolkit, which would read
    /// GSettings and wait on the session bus (tens of seconds where dconf is not
    /// running) for a number the page only clamps.
    #[test]
    fn the_desktop_font_size_is_clamped_and_scaled() {
        // A normal 10-point font at 96 dpi is 13⅓ CSS pixels.
        let normal = font_px(10.0, 96 * 1024, false);
        assert!((normal - 13.33).abs() < 0.01, "{normal}");
        // Wayland scales the finished surface itself, so the DPI is not applied
        // twice.
        assert!((font_px(10.0, 96 * 1024, true) - 13.33).abs() < 0.01);
        // An X11 session with 192 dpi doubles it.
        assert!((font_px(10.0, 192 * 1024, false) - 26.67).abs() < 0.01);
        // Unknown DPI (-1, which `gtk_xft_dpi` reports) means "no scaling".
        assert!((font_px(10.0, -1, false) - 13.33).abs() < 0.01);
        // A session setting that is absurd or unreadable is clamped.
        assert_eq!(font_px(1.0, 96 * 1024, false), 9.0);
        assert_eq!(font_px(300.0, 96 * 1024, false), 40.0);
        assert_eq!(font_px(f32::NAN, 96 * 1024, false), 13.0);
    }

    /// A transparent backdrop asks nothing of the screen: the window blends the
    /// desktop itself, so no picture is taken and the page paints no sheet.
    #[cfg(feature = "webview")]
    #[test]
    fn a_transparent_backdrop_takes_no_picture() {
        let plan = plan_backdrop(Backdrop::Transparent, (0.0, 0.0, 1920.0, 1080.0), 2.0);
        assert!(plan.transparent);
        assert!(plan.script.is_none());
        assert_eq!(plan.backdrop, Backdrop::Transparent);
    }

    /// Where a screenshot is asked for and the screen cannot be read, the
    /// backdrop has to land somewhere a user can read: either the live desktop
    /// (a platform that blends transparent windows) or the flat dark sheet.
    /// A grab that works paints the picture and needs neither.
    #[cfg(feature = "webview")]
    #[test]
    fn a_screenshot_backdrop_always_paints_something() {
        // The decision, not the grab: taking a picture runs a platform command
        // (`screencapture` on macOS, GDK on Linux) that blocks where there is
        // no session to take one from — a build sandbox. A test that called it
        // would hang there.
        let plan = plan_with(Backdrop::Screenshot, None);
        assert!(
            plan.transparent || plan.script.is_some(),
            "an unreadable screen on a platform that cannot blend leaves the menu with no backdrop"
        );
        let painted = plan_with(Backdrop::Screenshot, Some("paint()".to_string()));
        assert!(!painted.transparent && painted.script.is_some());
    }

    /// A monitor of one colour is a refusal, not a desktop; one pixel of real
    /// content — an icon, a bar, a pointer — says the screen was read.
    #[cfg(feature = "webview")]
    #[test]
    fn a_flat_grab_is_not_a_desktop() {
        let flat = image::RgbaImage::from_pixel(640, 360, image::Rgba([0, 0, 0, 255]));
        assert!(window::uniform(&flat));
        let mut with_a_bar = flat.clone();
        for column in 0..640 {
            with_a_bar.put_pixel(column, 340, image::Rgba([40, 40, 44, 255]));
        }
        assert!(
            !window::uniform(&with_a_bar),
            "a taskbar should count as content"
        );
        let mut with_a_pointer = flat;
        with_a_pointer.put_pixel(500, 200, image::Rgba([255, 255, 255, 255]));
        assert!(
            !window::uniform(&with_a_pointer),
            "one pixel of content should count"
        );
        // Nothing to judge: a grab this small cannot be a desktop.
        assert!(window::uniform(&image::RgbaImage::from_pixel(
            1,
            1,
            image::Rgba([9, 9, 9, 255])
        )));
    }

    /// Two grabs never share a path, and the path is not the fixed name a
    /// stranger in the shared temporary directory can predict and plant.
    #[cfg(feature = "webview")]
    #[test]
    fn each_backdrop_grab_gets_its_own_private_directory() {
        let first = window::backdrop_path(0);
        let second = window::backdrop_path(1);
        assert_ne!(first, second);
        assert_eq!(first.file_name().unwrap(), "grab.png");
        let directory = first.parent().unwrap();
        let name = directory.file_name().unwrap().to_string_lossy();
        assert!(
            !name.ends_with(&format!("-{}.png", std::process::id())),
            "{name}"
        );
        assert!(name.contains(&std::process::id().to_string()), "{name}");
        assert!(name.ends_with("-0"), "{name}");
        // `create_private_dir` is what the grab uses, so the mode it leaves is
        // the mode the cast writes into.
        crate::fsutil::create_private_dir(directory).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(directory).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "a private directory, or the grab is not");
        }
        std::fs::remove_dir_all(directory).unwrap();
    }
}
