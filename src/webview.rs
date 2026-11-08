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
const MESSAGE_SCHEME: &str = "trayscripter://message/";

/// The popup document as a loadable URL.
///
/// `WebViewBuilder::with_html` renders an empty page on this WebKitGTK stack;
/// a percent-encoded `data:` URL loads the same document and renders it.
#[cfg(feature = "webview")]
fn html_url(html: &str) -> String {
    let mut url = String::from("data:text/html;charset=utf-8,");
    for byte in html.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            url.push(byte as char);
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// The JSON message carried by a `MESSAGE_SCHEME` URL.
pub fn message_from_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix(MESSAGE_SCHEME)?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    Some(percent_decode(rest))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) =
                (hex_value(bytes[index + 1]), hex_value(bytes[index + 2]))
            {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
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
pub fn menu_supported() -> bool {
    if !cfg!(feature = "webview") {
        return false;
    }
    // macOS and Windows give a borderless window per-pixel transparency, so the
    // desktop shows through live. A Linux X11 session needs no compositor at
    // all: the menu paints a grab of the screen instead, so it only needs a
    // display to position a window on.
    if cfg!(any(target_os = "macos", windows)) {
        return true;
    }
    if cfg!(target_os = "linux") {
        return non_empty_env("DISPLAY") && !non_empty_env("WAYLAND_DISPLAY");
    }
    false
}

fn non_empty_env(key: &str) -> bool {
    std::env::var_os(key).is_some_and(|value| !value.is_empty())
}

/// True where an embedded document window can be created (`webview` feature).
pub fn document_supported() -> bool {
    cfg!(feature = "webview")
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
pub struct PopupSpec<'a> {
    pub plugin: &'a crate::plugin::Plugin,
    pub html: String,
    /// The monitor it covers, in physical pixels: x, y, width, height.
    pub monitor: (f64, f64, f64, f64),
    /// That monitor's scale factor, which turns its physical size into the
    /// logical size the window is created with.
    pub factor: f64,
    pub backdrop: Backdrop,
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
    pub monitor: (f64, f64, f64, f64),
}

/// Where a menu belongs: only its monitor and the in-page anchor matter now,
/// because the window is a whole transparent monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// The tray icon's rect, in physical screen pixels.
    Tray(tray_icon::Rect),
    /// A click position in physical screen pixels.
    Click((f64, f64)),
}

impl Anchor {
    /// The point inside the anchor, in physical screen pixels.
    pub fn point(self) -> (f64, f64) {
        match self {
            Anchor::Tray(rect) => (rect.position.x, rect.position.y),
            Anchor::Click((x, y)) => (x, y),
        }
    }
}

/// The popup document as a loadable URL.
///
/// `WebViewBuilder::with_html` renders an empty page on this WebKitGTK stack;
/// a percent-encoded `data:` URL loads the same document and renders it.
#[cfg(feature = "webview")]
fn zoom_js(zoom: f64) -> String {
    format!(
        "document.body.style.transformOrigin='top left';document.body.style.transform='scale({zoom})';document.body.style.width='{}%';document.documentElement.style.overflow='auto';",
        100.0 / zoom
    )
}

#[cfg(feature = "webview")]
pub use window::{apply_zoom, create_document, run_standalone, show_popup};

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
mod window {
    use tao::dpi::{LogicalSize, PhysicalPosition};
    use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
    use tao::window::{Window, WindowBuilder};

    use super::{
        html_url, message_from_url, zoom_js, Backdrop, Document, DocumentRequest, MenuPopup,
        PopupSpec, SHARED_CONTEXT,
    };
    use crate::app::UserEvent;
    use crate::plugin::Plugin;

    fn build_window(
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
            builder.with_resizable(true)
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

    /// Create the webview for `window`.
    ///
    /// A document window navigates freely. A menu popup loads its document once
    /// and then navigates nowhere: a click or Escape is a
    /// `trayscripter://message/…` navigation that `ipc` receives and the policy
    /// handler cancels. `page_load` reports finished document pages, so the app
    /// can re-apply scaling.
    fn build_webview(
        window: &Window,
        url: &str,
        devtools: bool,
        ipc: Option<Box<dyn Fn(String) + Send>>,
        page_load: Option<Box<dyn Fn() + Send>>,
        init_script: Option<String>,
        transparent: bool,
    ) -> Result<wry::WebView, String> {
        SHARED_CONTEXT.with(|slot| {
            let mut slot = slot.borrow_mut();
            let context = slot.get_or_insert_with(wry::WebContext::default);
            let mut builder = wry::WebViewBuilder::new_with_web_context(context)
                .with_devtools(devtools)
                .with_transparent(transparent)
                .with_url(url);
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
        proxy: EventLoopProxy<UserEvent>,
        plugin: &Plugin,
        request: DocumentRequest,
        devtools: bool,
    ) -> Result<Document, String> {
        let title = format!("{} — trayscripter", plugin.name);
        let window = build_window(
            target,
            &title,
            (request.width, request.height),
            false,
            false,
        )?;
        let document_id = plugin.id.clone();
        let loaded = Box::new(move || {
            let _ = proxy.send_event(UserEvent::WebviewZoom {
                plugin: document_id.clone(),
            });
        });
        let webview = build_webview(
            &window,
            &request.url,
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
    pub fn show_popup(
        target: &EventLoopWindowTarget<UserEvent>,
        proxy: EventLoopProxy<UserEvent>,
        spec: PopupSpec<'_>,
    ) -> Result<MenuPopup, String> {
        let factor = spec.factor.max(0.1);
        let (monitor_x, monitor_y, monitor_width, monitor_height) = spec.monitor;
        let size = (monitor_width / factor, monitor_height / factor);
        let transparent = spec.backdrop == Backdrop::Transparent;
        let window = build_window(target, &spec.plugin.name, size, true, transparent)?;
        let id = spec.plugin.id.clone();
        let messages = proxy.clone();
        let handler: Box<dyn Fn(String) + Send> = Box::new(move |message| {
            let _ = messages.send_event(UserEvent::WebviewIpc {
                plugin: id.clone(),
                message,
            });
        });
        let url = html_url(&spec.html);
        // Without a compositor the window cannot be transparent, so it carries
        // a picture of the screen instead, taken before the window is mapped so
        // it cannot include the menu itself. It is installed by an initialisation
        // script, which runs before the first paint.
        let init_script = if transparent {
            None
        } else {
            Some(backdrop_script(spec.monitor))
        };
        let webview = build_webview(
            &window,
            &url,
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
            plugin: spec.plugin.id.clone(),
            backdrop: spec.backdrop,
            monitor: spec.monitor,
        })
    }

    /// A script that paints a picture of the screen behind the panels.
    ///
    /// The window is opaque where this is used (no compositor to make it
    /// transparent), so this is what makes the panels sit on the desktop
    /// instead of on black. It runs at document start and again on
    /// `DOMContentLoaded`, because the body may not exist yet.
    fn backdrop_script(monitor: (f64, f64, f64, f64)) -> String {
        let Some(uri) = grab_monitor(monitor) else {
            log::debug!("cannot grab the screen for the menu backdrop");
            return "document.addEventListener('DOMContentLoaded',()=>{\
                    document.body.style.background='rgba(32,32,32,.85)';});"
                .to_string();
        };
        log::debug!("menu backdrop painted: {} byte image", uri.len());
        format!(
            "const paint=()=>{{document.body.style.backgroundImage=\"url('{uri}')\";\
             document.body.style.backgroundSize='100% 100%';\
             document.body.style.backgroundRepeat='no-repeat';}};\
             document.addEventListener('DOMContentLoaded',paint);"
        )
    }

    /// The monitor as a PNG data URI, or `None` where it cannot be read.
    ///
    /// The grab is in-process on every platform: GDK reads the X11 screen, and
    /// `xcap` covers macOS and Windows, so no external screenshot tool has to
    /// be installed.
    fn grab_monitor(monitor: (f64, f64, f64, f64)) -> Option<String> {
        use base64::Engine;
        let image = capture_monitor(monitor)?;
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
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .ok()?;
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }

    /// One monitor's pixels.
    #[cfg(target_os = "linux")]
    fn capture_monitor(monitor: (f64, f64, f64, f64)) -> Option<image::RgbaImage> {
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

    /// One monitor's pixels, through `xcap` (CoreGraphics on macOS, GDI on
    /// Windows). macOS requires the Screen Recording permission for this.
    #[cfg(any(target_os = "macos", windows))]
    fn capture_monitor(monitor: (f64, f64, f64, f64)) -> Option<image::RgbaImage> {
        let (x, y, width, height) = monitor;
        let monitors = xcap::Monitor::all().ok()?;
        // xcap reports points on macOS and pixels on Windows, so the rect we
        // have (physical) is converted with the monitor's own scale factor
        // before comparing.
        let covers = |candidate: &xcap::Monitor| {
            let (Ok(cx), Ok(cy), Ok(cw), Ok(ch), Ok(scale)) = (
                candidate.x(),
                candidate.y(),
                candidate.width(),
                candidate.height(),
                candidate.scale_factor(),
            ) else {
                return false;
            };
            let scale = f64::from(scale);
            let left = f64::from(cx) * scale;
            let top = f64::from(cy) * scale;
            let right = left + f64::from(cw) * scale;
            let bottom = top + f64::from(ch) * scale;
            left <= x && top <= y && right >= x + width && bottom >= y + height
        };
        let index = match monitors.iter().position(covers) {
            Some(index) => index,
            None => {
                log::debug!("no monitor matches the menu rect; grabbing the first one");
                0
            }
        };
        monitors.get(index)?.capture_image().ok()
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    fn capture_monitor(_monitor: (f64, f64, f64, f64)) -> Option<image::RgbaImage> {
        None
    }

    impl MenuPopup {
        /// Replace the root panel's rows, with the theme they were built for.
        ///
        /// This never shows the window: a menu that was dismissed must stay
        /// dismissed even though its content keeps arriving from the plugin.
        pub fn set_rows(&mut self, body_html: &str, dark: bool) -> Result<(), String> {
            let rows = serde_json::to_string(body_html).map_err(|e| e.to_string())?;
            let class = if dark {
                "trayscripter-dark"
            } else {
                "trayscripter-light"
            };
            self.webview
                .evaluate_script(&format!(
                    "document.getElementById('menu').innerHTML = {rows};\
                     document.body.className = '{class}';\
                     if (typeof placeRoot === 'function') placeRoot();"
                ))
                .map_err(|e| format!("webview: {e}"))
        }

        /// Show the menu again, on the monitor and anchor it belongs to now.
        ///
        /// The popup is cached between presentations, so the monitor, size and
        /// page anchor are refreshed here: a display rearrangement or a tray
        /// icon that moved would otherwise leave it on the old monitor.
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
                let uri = grab_monitor(self.monitor);
                let paint = match uri {
                    Some(uri) => format!(
                        "document.body.style.backgroundImage=\"url('{uri}')\";\
                         document.body.style.backgroundSize='100% 100%';"
                    ),
                    None => "document.body.style.background='rgba(32,32,32,.85)';".to_string(),
                };
                if let Err(e) = self.evaluate(&paint) {
                    log::debug!("cannot repaint the menu backdrop: {e}");
                }
            }
            self.window.set_visible(true);
            self.window.set_focus();
        }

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
                .with_visible(false);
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
                        &url,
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
}

#[cfg(not(feature = "webview"))]
impl MenuPopup {
    pub fn set_rows(&mut self, _body_html: &str, _dark: bool) -> Result<(), String> {
        Err(NOT_COMPILED.to_string())
    }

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
    _proxy: tao::event_loop::EventLoopProxy<crate::app::UserEvent>,
    _plugin: &crate::plugin::Plugin,
    _request: DocumentRequest,
    _devtools: bool,
) -> Result<Document, String> {
    Err(NOT_COMPILED.to_string())
}

#[cfg(not(feature = "webview"))]
pub fn show_popup(
    _target: &tao::event_loop::EventLoopWindowTarget<crate::app::UserEvent>,
    _proxy: tao::event_loop::EventLoopProxy<crate::app::UserEvent>,
    _spec: PopupSpec<'_>,
) -> Result<MenuPopup, String> {
    Err(NOT_COMPILED.to_string())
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
        // An invalid escape stays literal instead of losing the payload.
        assert_eq!(
            message_from_url("trayscripter://message/a%2").as_deref(),
            Some("a%2")
        );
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
        let tray = Anchor::Tray(tray_icon::Rect {
            position: tray_icon::dpi::PhysicalPosition::new(700.0, 20.0),
            size: tray_icon::dpi::PhysicalSize::new(20, 22),
        });
        assert_eq!(tray.point(), (700.0, 20.0));
        assert_eq!(Anchor::Click((5.0, 7.0)).point(), (5.0, 7.0));
    }

    #[test]
    fn support_follows_the_feature_and_the_session() {
        assert_eq!(document_supported(), cfg!(feature = "webview"));
        if !cfg!(feature = "webview") {
            assert!(!menu_supported());
        }
    }
}
