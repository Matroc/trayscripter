//! The Linux window processes: the menu process and the configuration window.
//!
//! Both are plain GTK windows with a WebKitGTK view and no `tao` involved, which
//! is what lets them run beside the tray instead of inside its event loop. They
//! share the process plumbing in `menu_process`, and nothing here is compiled
//! on a platform that draws these windows in the tray's own process.

use crate::webview::{
    apply_webview_quirks, message_from_url, parse_ipc, system_font_px, window, IpcMessage,
    EXIT_UNUSABLE_VIEWPORT,
};

enum Signal {
    /// Focus, close, or a measured scale to apply.
    Simple(String),
}

/// The surface a menu process draws on.
///
/// A Wayland client cannot place its own window, so a menu there needs a
/// surface the compositor positions: the layer shell, which also composites the
/// desktop behind it. Fullscreen is the fallback where the compositor has no
/// layer shell, and X11 keeps the placement a window manager gives.
pub(crate) mod menu_process {
    use super::*;
    use wry::WebViewBuilderExtUnix;

    /// The layer-shell entry points, loaded at run time.
    ///
    /// Linking them would make the binary refuse to start wherever the library
    /// is absent; a menu that falls back to fullscreen is better than a tray
    /// that cannot run.
    struct LayerShell {
        _handle: *mut libc::c_void,
        is_supported: unsafe extern "C" fn() -> i32,
        init_for_window: unsafe extern "C" fn(*mut libc::c_void),
        set_layer: unsafe extern "C" fn(*mut libc::c_void, i32),
        set_anchor: unsafe extern "C" fn(*mut libc::c_void, i32, i32),
        set_exclusive_zone: unsafe extern "C" fn(*mut libc::c_void, i32),
        set_keyboard_mode: unsafe extern "C" fn(*mut libc::c_void, i32),
        set_monitor: unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_void),
    }

    impl LayerShell {
        fn load() -> Option<Self> {
            use std::ffi::{c_char, c_void, CString};
            let name = CString::new("libgtk-layer-shell.so.0").ok()?;
            let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW) };
            if handle.is_null() {
                log::debug!("libgtk-layer-shell.so.0 is not available");
                return None;
            }
            unsafe fn symbol(handle: *mut c_void, name: &str) -> Option<*mut c_void> {
                let name = std::ffi::CString::new(name).ok()?;
                let found = libc::dlsym(handle, name.as_ptr().cast::<c_char>());
                (!found.is_null()).then_some(found)
            }
            unsafe {
                let entry = |name: &str| symbol(handle, name);
                Some(Self {
                    _handle: handle,
                    is_supported: std::mem::transmute::<
                        *mut libc::c_void,
                        unsafe extern "C" fn() -> i32,
                    >(entry("gtk_layer_is_supported")?),
                    init_for_window: std::mem::transmute::<
                        *mut libc::c_void,
                        unsafe extern "C" fn(*mut libc::c_void),
                    >(entry("gtk_layer_init_for_window")?),
                    set_layer: std::mem::transmute::<
                        *mut libc::c_void,
                        unsafe extern "C" fn(*mut libc::c_void, i32),
                    >(entry("gtk_layer_set_layer")?),
                    set_anchor: std::mem::transmute::<
                        *mut libc::c_void,
                        unsafe extern "C" fn(*mut libc::c_void, i32, i32),
                    >(entry("gtk_layer_set_anchor")?),
                    set_exclusive_zone: std::mem::transmute::<
                        *mut libc::c_void,
                        unsafe extern "C" fn(*mut libc::c_void, i32),
                    >(entry(
                        "gtk_layer_set_exclusive_zone",
                    )?),
                    // The mode-taking call replaced the boolean one; a library
                    // that only has the boolean refuses mode values with a
                    // warning.
                    set_keyboard_mode: std::mem::transmute::<
                        *mut libc::c_void,
                        unsafe extern "C" fn(*mut libc::c_void, i32),
                    >(entry("gtk_layer_set_keyboard_mode")?),
                    set_monitor: std::mem::transmute::<
                        *mut libc::c_void,
                        unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_void),
                    >(entry("gtk_layer_set_monitor")?),
                })
            }
        }
    }

    // gtk-layer-shell's own enum values.
    const LAYER_OVERLAY: i32 = 3;
    const EDGE_LEFT: i32 = 0;
    const EDGE_RIGHT: i32 = 1;
    const EDGE_TOP: i32 = 2;
    const EDGE_BOTTOM: i32 = 3;
    const KEYBOARD_ON_DEMAND: i32 = 2;

    /// Which surface a menu process ends up drawing on.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Surface {
        LayerShell,
        Fullscreen,
        X11,
    }

    pub(super) fn wayland_display() -> bool {
        // The window runs on Wayland only if GDK says so; a Wayland variable in
        // the environment of an X11 backend would pick the wrong surface.
        use gtk::glib::object::ObjectExt;
        gtk::gdk::Display::default()
            .map(|display| display.type_().name() == "GdkWaylandDisplay")
            .unwrap_or(false)
    }

    /// Whether the page stays transparent, letting the compositor show the
    /// desktop behind it.
    ///
    /// `auto` is transparent on every surface that composites: a layer surface,
    /// a fullscreen window whose toolkit talks to Wayland, and an X11 window
    /// under a compositing desktop. A fullscreen window with an X11 toolkit, and
    /// an X11 window with no compositor behind it, carry a grab of the screen
    /// instead. `screenshot` is opaque once there is a picture to paint (the
    /// tray's portal grab, or this process's own X11 grab) and transparent until
    /// one exists, because an opaque window with nothing painted on it shows the
    /// engine's grey.
    pub(crate) fn backdrop_is_transparent(
        backdrop: &str,
        surface: Surface,
        toolkit_on_wayland: bool,
        composited: bool,
        has_picture: bool,
        direct: bool,
    ) -> bool {
        match backdrop {
            "transparent" => true,
            "screenshot" => !(has_picture || direct),
            _ => {
                surface == Surface::LayerShell
                    || (surface == Surface::Fullscreen && toolkit_on_wayland)
                    || (surface == Surface::X11 && composited)
            }
        }
    }

    fn pick_surface(requested: &str, layer_shell: Option<&LayerShell>) -> Surface {
        let layer_supported = layer_shell
            .map(|api| unsafe { (api.is_supported)() != 0 })
            .unwrap_or(false);
        match requested {
            "layer-shell" if layer_supported => Surface::LayerShell,
            "fullscreen" => Surface::Fullscreen,
            "x11" => Surface::X11,
            "layer-shell" => {
                log::warn!("this compositor has no layer shell; the menu uses a fullscreen window");
                Surface::Fullscreen
            }
            _ => {
                if !wayland_display() {
                    Surface::X11
                } else if layer_supported {
                    Surface::LayerShell
                } else {
                    log::warn!(
                        "this compositor has no layer shell; the menu uses a fullscreen window"
                    );
                    Surface::Fullscreen
                }
            }
        }
    }

    /// Run one menu: a menu process shows a plugin's rich menu and reports what
    /// the person chose, then exits.
    pub fn run(spec: &crate::control::MenuWindowSpec) -> anyhow::Result<()> {
        use gtk::prelude::{ContainerExt, GtkWindowExt, MonitorExt, WidgetExt};

        // The same renderer mitigations the configuration window applies: they
        // must land before the toolkit and the engine start. Error 71 is what
        // their absence costs on a Wayland session with the NVIDIA EGL stack.
        apply_webview_quirks();
        gtk::init().map_err(|e| anyhow::anyhow!("gtk: {e}"))?;
        // The session's DPI decides the engine's device pixel ratio, and the
        // engine reads it once, when it is created: correct it before anything
        // else exists, or the page lays out in a negative viewport.
        fix_screen_resolution();
        if spec.fix_resolution {
            use gtk::prelude::GtkSettingsExt;
            if let Some(settings) = gtk::Settings::default() {
                settings.set_gtk_xft_dpi(96 * 1024);
            }
            if let Some(screen) = gtk::gdk::Screen::default() {
                screen.set_resolution(96.0);
            }
            log::warn!("menu process: pinning the DPI to 96 before the engine starts");
        }
        log::info!(
            "menu process: base font {}px from the desktop settings",
            system_font_px()
        );
        let layer_shell = LayerShell::load();
        let mut surface = pick_surface(&spec.surface, layer_shell.as_ref());
        if surface == Surface::X11 && wayland_display() {
            // The request said X11 and the toolkit answered Wayland (no usable
            // X display, or GDK preferred the session). Calling that surface X11
            // would apply X11 workarounds to a window the compositor already
            // retains, so ask for what the session can actually do.
            log::warn!(
                "menu_surface asked for X11 but this process is on Wayland; using the Wayland surface"
            );
            surface = pick_surface("auto", layer_shell.as_ref());
        }
        log::info!(
            "menu process: surface {surface:?}, backdrop {:?}",
            spec.backdrop
        );

        let (monitor_x, monitor_y, monitor_width, monitor_height) = spec.monitor;
        let factor = spec.factor.max(0.1);
        // An X11 window is drawn in device pixels whatever the desktop scale is
        // ("scaled by the system" makes the compositor upscale the whole window),
        // so it covers the monitor's physical size; a Wayland surface is laid
        // out in logical pixels and the compositor scales it.
        let x_screen = if surface == Surface::X11 {
            gtk::gdk::Screen::default()
                .and_then(|screen| screen.root_window())
                .map(|root| {
                    let (_, _, width, height) = root.geometry();
                    (f64::from(width), f64::from(height))
                })
        } else {
            None
        };
        // An X11 client draws into the X server's own pixels, which are the
        // monitor's physical size on one setup and its logical size on another
        // ("scaled by the system" leaves the server logical and upscales the
        // window). The document has to be laid out in whichever it is.
        let device_pixels = x_screen.is_some_and(|(width, _)| width >= monitor_width - 1.0);
        let size = match x_screen {
            Some(size) => size,
            None => (monitor_width / factor, monitor_height / factor),
        };

        // An X11 menu is override-redirect: the desktop must neither move,
        // decorate, list nor stack it — a managed window stayed beneath a
        // playing video, which is exactly what a menu must never do.
        let window = gtk::Window::new(match surface {
            Surface::X11 => gtk::WindowType::Popup,
            _ => gtk::WindowType::Toplevel,
        });
        window.set_decorated(false);
        window.set_app_paintable(true);
        window.set_default_size(size.0 as i32, size.1 as i32);
        if let Some(visual) = GtkWindowExt::screen(&window).and_then(|screen| screen.rgba_visual())
        {
            window.set_visual(Some(&visual));
        }
        window.connect_destroy(|_| gtk::main_quit());
        // A menu belongs above every other window, must not appear in the task
        // switcher, and is nobody's document: a plain window let the desktop
        // keep drawing over it, so the menu was mapped but invisible.
        if surface == Surface::X11 {
            window.set_skip_taskbar_hint(true);
            window.set_skip_pager_hint(true);
            window.set_keep_above(true);
            // A menu, not a document: a popup-menu window has no decorations
            // and no place in the task switcher.
            window.set_type_hint(gtk::gdk::WindowTypeHint::PopupMenu);
            window.set_decorated(false);
        }

        let display = gtk::gdk::Display::default();
        let monitor = display.as_ref().and_then(|display| {
            (0..display.n_monitors()).find_map(|index| {
                let monitor = display.monitor(index)?;
                let geometry = monitor.geometry();
                let matches = (f64::from(geometry.x()) - monitor_x).abs() < 2.0
                    && (f64::from(geometry.y()) - monitor_y).abs() < 2.0;
                matches.then_some(monitor)
            })
        });
        match surface {
            Surface::LayerShell => {
                let api = layer_shell.as_ref().expect("layer shell chose itself");
                // GObject's own pointer is the GtkWindow pointer.
                use gtk::glib::object::ObjectType;
                let raw = window.as_ptr().cast::<libc::c_void>();
                unsafe {
                    (api.init_for_window)(raw);
                    (api.set_layer)(raw, LAYER_OVERLAY);
                    for edge in [EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, EDGE_BOTTOM] {
                        (api.set_anchor)(raw, edge, 1);
                    }
                    (api.set_exclusive_zone)(raw, 0);
                    // Keys belong to the menu only while it has the focus, so a
                    // menu process that dies cannot hold the keyboard.
                    (api.set_keyboard_mode)(raw, KEYBOARD_ON_DEMAND);
                    if let Some(monitor) = &monitor {
                        let pointer = monitor.as_ptr().cast::<libc::c_void>();
                        (api.set_monitor)(raw, pointer);
                    }
                }
            }
            // Fullscreen and X11 placement happen once the window is mapped:
            // asked for before that, the toolkit maps a window with no
            // allocation and the page paints nothing at all.
            Surface::Fullscreen | Surface::X11 => {}
        }

        let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
        container.set_app_paintable(true);
        container.set_vexpand(true);
        container.set_hexpand(true);
        window.add(&container);

        let endpoint = spec.endpoint.clone();
        let plugin = spec.plugin.clone();
        let transport = {
            let endpoint = endpoint.clone();
            let plugin = plugin.clone();
            move |message: String| {
                let close = matches!(parse_ipc(&message), Some(IpcMessage::Close));
                match crate::control::send(
                    &endpoint,
                    &crate::control::ControlRequest::MenuEvent {
                        plugin: plugin.clone(),
                        message,
                    },
                ) {
                    Ok(crate::control::ControlResponse::Error { message }) => {
                        log::warn!("menu action refused: {message}")
                    }
                    Ok(_) => {}
                    Err(e) => log::warn!("cannot report the menu action: {e}"),
                }
                if close {
                    gtk::glib::idle_add_local_once(gtk::main_quit);
                }
            }
        };
        let handler: Box<dyn Fn(String) + Send> = Box::new(transport);
        // A surface that cannot show the desktop behind it needs a page with a
        // background of its own; that must be part of the document, because
        // touching the DOM while the parser runs discards the document.
        //
        // What each surface gives:
        // * a layer surface composites, so the page stays transparent and the
        //   desktop shows live behind it;
        // * a fullscreen surface is only as good as the compositor behind it:
        //   Mutter keeps drawing the desktop below it, so the page stays
        //   transparent there too, while a compositor that stops drawing what a
        //   fullscreen window covers (sway) leaves the panels over black — still
        //   better than painting the theme over a desktop that does show;
        // * an X11 window composites only under a compositing desktop (which a
        //   Wayland session always has), so it is transparent there and carries
        //   a grab of the screen otherwise — XWayland's root window shows only
        //   X11 clients, so that grab is useless under Wayland.
        //
        // A Wayland screen is read through the desktop portal, which only the
        // tray may ask: the permission belongs to the application, and this
        // process comes and goes. The question is asked whatever surface this
        // menu is drawn on — an X11 surface inside a Wayland session cannot
        // grab either, and the tray is what knows the difference.
        let (picture, direct) = match spec.backdrop.as_str() {
            "screenshot" => match crate::control::send(
                &endpoint,
                &crate::control::ControlRequest::MenuBackdrop {
                    monitor: spec.monitor,
                },
            ) {
                Ok(crate::control::ControlResponse::Backdrop { uri, direct }) => (uri, direct),
                Ok(other) => {
                    log::debug!("the tray answered the backdrop request with {other:?}");
                    // Without the tray there is no answer about this session:
                    // painting XWayland's root would put black over a desktop
                    // that shows through the window anyway.
                    (None, false)
                }
                Err(e) => {
                    log::warn!("cannot ask the tray for the menu backdrop: {e}");
                    (None, false)
                }
            },
            _ => (None, !wayland_display()),
        };
        let transparent_backdrop = backdrop_is_transparent(
            spec.backdrop.as_str(),
            surface,
            wayland_display(),
            spec.composited,
            picture.is_some(),
            direct,
        );
        if spec.backdrop == "screenshot" && transparent_backdrop {
            log::warn!(
                "menu_backdrop = screenshot has no picture of this screen yet; the menu is transparent"
            );
        }
        let opaque = !transparent_backdrop;
        let html = match crate::control::send(
            &endpoint,
            &crate::control::ControlRequest::MenuDocument {
                plugin: plugin.clone(),
                opaque,
                device_pixels,
                damage: surface == Surface::X11,
            },
        ) {
            Ok(crate::control::ControlResponse::MenuHtml { html }) => html,
            Ok(crate::control::ControlResponse::Error { message }) => {
                anyhow::bail!("cannot build the menu: {message}")
            }
            Ok(other) => anyhow::bail!("unexpected menu document response: {other:?}"),
            Err(e) => anyhow::bail!("cannot ask the tray for the menu: {e}"),
        };
        let transparent = !opaque;
        // The same grab the in-process popup paints behind its panels: the
        // screen as it was before this window appeared. Wayland cannot be
        // grabbed, so there it is left to the compositor instead.
        let backdrop = match &picture {
            // The portal's picture, cropped for this monitor by the tray.
            Some(uri) => {
                log::info!("menu backdrop painted from the tray: {} bytes", uri.len());
                Some(window::paint_script(uri))
            }
            None if opaque && direct => {
                // The grab can still fail (no readable screen). A composited
                // desktop shows through instead; only a window that cannot be
                // transparent keeps the flat sheet.
                window::backdrop_script(spec.monitor, spec.factor)
                    .or_else(|| (!spec.composited).then(window::flat_backdrop_script))
            }
            None => None,
        };

        let mut builder = wry::WebViewBuilder::new()
            .with_devtools(spec.devtools)
            .with_transparent(transparent);
        if let Some(script) = backdrop {
            builder = builder.with_initialization_script(&script);
        }
        let webview = builder
            .with_html(&html)
            .with_navigation_handler(move |url| {
                if let Some(message) = message_from_url(&url) {
                    handler(message);
                    return false;
                }
                true
            })
            .build_gtk(&container)
            .map_err(|e| anyhow::anyhow!("webview: {e}"))?;

        let engine_widget = {
            use wry::WebViewExtUnix;
            webview.webview()
        };
        let page = std::rc::Rc::new(webview);
        // The page judges itself: a viewport or ratio that is not a sane
        // positive number means the session's DPI broke the engine's ratio. A
        // wrong ratio cannot be worked around inside a page, so the process
        // leaves with `EXIT_UNUSABLE_VIEWPORT` and the tray's supervisor
        // respawns it with the DPI pinned, then on another surface.
        {
            let (reports, received) = std::sync::mpsc::channel::<Option<String>>();
            let done = std::rc::Rc::new(std::cell::Cell::new(false));
            {
                let webview = std::rc::Rc::clone(&page);
                let reports = reports.clone();
                let done = std::rc::Rc::clone(&done);
                gtk::glib::timeout_add_local(std::time::Duration::from_millis(1200), move || {
                    if done.get() {
                        return gtk::glib::ControlFlow::Break;
                    }
                    let reports = reports.clone();
                    let _ = webview.evaluate_script_with_callback(
                        "(function(){var m=document.getElementById('menu');var r=m?m.getBoundingClientRect():null;var cs=m?getComputedStyle(m):null;return JSON.stringify({dpr:devicePixelRatio,sw:screen.width,w:innerWidth,h:innerHeight,zoom:getComputedStyle(document.body).zoom,body:document.body?document.body.innerHTML.length:-1,nodes:m?m.children.length:-1,anchor:m?m.getAttribute('data-anchor'):null,rect:r?[Math.round(r.left),Math.round(r.top),Math.round(r.width),Math.round(r.height)]:null,bg:cs?cs.backgroundColor:null,fg:cs?cs.color:null});})()",
                        move |value| {
                            log::info!("menu page state: {value}");
                            // The engine hands back a JSON string holding the
                            // report, so it is decoded twice.
                            let state = serde_json::from_str::<serde_json::Value>(&value)
                                .ok()
                                .and_then(|outer| match outer {
                                    serde_json::Value::String(inner) => {
                                        serde_json::from_str::<serde_json::Value>(&inner).ok()
                                    }
                                    other => Some(other),
                                });
                            let width = state
                                .as_ref()
                                .and_then(|state| state.get("w")?.as_f64());
                            let ratio = state
                                .as_ref()
                                .and_then(|state| state.get("dpr")?.as_f64());
                            let broken = width.is_none_or(|width| width <= 0.0)
                                || !ratio.is_some_and(|ratio| ratio > 0.0);
                            let _ = reports.send(broken.then(|| {
                                format!("viewport {width:?} at engine ratio {ratio:?}")
                            }));
                        },
                    );
                    gtk::glib::ControlFlow::Continue
                });
            }
            let done_for_actor = std::rc::Rc::clone(&done);
            gtk::glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
                let Ok(report) = received.try_recv() else {
                    return gtk::glib::ControlFlow::Continue;
                };
                let Some(report) = report else {
                    done_for_actor.set(true);
                    return gtk::glib::ControlFlow::Break;
                };
                log::warn!(
                    "menu process: {report}; the DPI must be right before the engine starts, asking for a respawn"
                );
                std::process::exit(EXIT_UNUSABLE_VIEWPORT);
            });
        }
        // Later runs of the plugin change the rows: the menu follows them.
        let endpoint = endpoint.clone();
        let plugin = plugin.clone();
        let webview = std::rc::Rc::clone(&page);
        let engine_for_rows = engine_widget.clone();
        // The signature of the rows on screen: 0 before the first update.
        let mut applied: u64 = 0;
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(700), move || {
            let rows = crate::control::send(
                &endpoint,
                &crate::control::ControlRequest::MenuRows {
                    plugin: plugin.clone(),
                    applied,
                },
            );
            match rows {
                Ok(crate::control::ControlResponse::Rows {
                    rows,
                    dark,
                    signature,
                }) => {
                    let quoted = serde_json::to_string(&rows).unwrap_or_default();
                    let class = if dark {
                        "trayscripter-dark"
                    } else {
                        "trayscripter-light"
                    };
                    match webview.evaluate_script(&format!(
                        "const wasFocused=document.activeElement&&document.activeElement.closest?\
                             document.activeElement.closest('.row'):null;\
                             const keepId=wasFocused?(wasFocused.dataset.id||wasFocused.dataset.panel||''):'';\
                             document.getElementById('menu').innerHTML = {quoted};\
                             document.body.className = '{class}';\
                             if(keepId){{const back=document.querySelector('[data-id=\"'+keepId+'\"]')\
                             ||document.querySelector('[data-panel=\"'+keepId+'\"]');\
                             if(back){{back.tabIndex=0;back.focus({{preventScroll:true}});}}}}\
                             if (typeof placeRoot === 'function') placeRoot();\
                             if (typeof trayscripterDamage === 'function') trayscripterDamage();"
                    )) {
                        Ok(()) => {
                            // The rows are on screen; the next poll may skip
                            // them. New rows are new pixels, and an X11 surface
                            // under a compositor shows only what it is told to
                            // damage.
                            applied = signature;
                            use gtk::prelude::WidgetExt;
                            engine_for_rows.queue_draw();
                        }
                        // Not applied, so `applied` stays behind and the next
                        // poll tries again instead of leaving stale rows.
                        Err(e) => log::warn!("menu process: cannot update the rows: {e}"),
                    }
                }
                // The tray answered with the signature it was given: the rows
                // on screen are current, and nothing is rebuilt or evaluated.
                Ok(crate::control::ControlResponse::RowsUnchanged) => {}
                Ok(crate::control::ControlResponse::Error { message }) => {
                    log::warn!("menu process: the tray refused the rows: {message}");
                }
                Ok(_) => {}
                Err(e) => log::warn!("menu process: cannot ask the tray for the rows: {e}"),
            }
            gtk::glib::ControlFlow::Continue
        });

        window.show_all();
        match surface {
            Surface::Fullscreen => {
                // No layer shell: fill the output the menu belongs to. The
                // page decides whether it is transparent (see
                // `backdrop_is_transparent`): a compositor may keep drawing the
                // desktop beneath a fullscreen window or stop doing so.
                let screen = GtkWindowExt::screen(&window);
                let index =
                    display
                        .as_ref()
                        .zip(monitor.as_ref())
                        .and_then(|(display, monitor)| {
                            (0..display.n_monitors())
                                .find(|index| display.monitor(*index).as_ref() == Some(monitor))
                        });
                match (screen, index) {
                    (Some(screen), Some(index)) => window.fullscreen_on_monitor(&screen, index),
                    _ => window.fullscreen(),
                }
            }
            Surface::X11 => {
                window.move_(monitor_x as i32, monitor_y as i32);
                // Mapped is not the same as visible: raise it over whatever the
                // desktop was showing.
                window.present();
                if let Some(gdk_window) = window.window() {
                    gdk_window.raise();
                    // Override-redirect takes no input focus by itself, so the
                    // menu grabs the pointer and keyboard: Escape and a click
                    // outside both belong to it until it closes.
                    if let Some(display) = gtk::gdk::Display::default() {
                        if let Some(seat) = display.default_seat() {
                            use gtk::gdk::prelude::SeatExt;
                            seat.grab(
                                &gdk_window,
                                gtk::gdk::SeatCapabilities::ALL,
                                // Event owners: our own children (the webview)
                                // must keep receiving motion and clicks; only
                                // events for other windows come here.
                                true,
                                None,
                                None,
                                None,
                            );
                        }
                    }
                }
            }
            Surface::LayerShell => {}
        }
        // A surface that claims an opaque region tells the compositor it need
        // not blend anything beneath it, which would hide the desktop behind
        // the menu. Neither the window nor the webview may claim it.
        {
            use gtk::prelude::WidgetExt as _;
            let mut windows = Vec::new();
            if let Some(gdk_window) = window.window() {
                windows.push(gdk_window);
            }
            for child in container.children() {
                if let Some(gdk_window) = child.window() {
                    windows.push(gdk_window);
                }
            }
            for gdk_window in windows {
                gdk_window.set_opaque_region(Some(&gtk::cairo::Region::create()));
            }
        }
        {
            use gtk::prelude::{GtkSettingsExt, WidgetExt};
            let scale = window.scale_factor();
            let resolution = gtk::gdk::Screen::default().map(|screen| screen.resolution());
            let xft = gtk::Settings::default().map(|settings| settings.gtk_xft_dpi());
            log::info!(
                "menu process: {surface:?} window shown, webview loaded (scale {scale}, screen resolution {resolution:?}, gtk-xft-dpi {xft:?})"
            );
        }
        // The page placed itself before the surface had its final size; place
        // it again now that the window is where it belongs.
        {
            let webview = std::rc::Rc::clone(&page);
            let window = window.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                let _ =
                    webview.evaluate_script("if (typeof placeRoot === 'function') placeRoot();");
                if let Some(gdk_window) = window.window() {
                    gdk_window.invalidate_rect(None, true);
                }
            });
        }
        gtk::main();
        Ok(())
    }
}

/// The configuration window process: ask the tray for a one-use page URL and
/// show it.
///
/// The URL is fetched over the control protocol through the endpoint file
/// (0600), so this process's command line carries no credential — and the URL it
/// receives is spent the moment this window loads it.
pub(crate) fn run_settings_window() -> anyhow::Result<()> {
    let endpoint = crate::control::read_endpoint()
        .map_err(|e| anyhow::anyhow!("no running tray to ask for a page: {e}"))?;
    let url = match crate::control::send(
        &endpoint,
        &crate::control::ControlRequest::SettingsPage {
            plugin: None,
            tab: None,
        },
    )
    .map_err(|e| anyhow::anyhow!("cannot reach the tray: {e}"))?
    {
        crate::control::ControlResponse::SettingsUrl { url } => url,
        crate::control::ControlResponse::Error { message } => anyhow::bail!("{message}"),
        other => anyhow::bail!("unexpected answer from the tray: {other:?}"),
    };
    run_settings_window_with(&url)
}

pub(crate) fn run_menu_window(spec: &crate::control::MenuWindowSpec) -> anyhow::Result<()> {
    menu_process::run(spec)
}

/// The configuration window as its own process: a plain GTK window with a
/// WebKitGTK view and no `tao` involved.
///
/// A native Wayland session is where a WebKitGTK view inside the tray's `tao`
/// window has crashed the whole application, so on that session the window runs
/// here instead. Its lifetime is independent: a page that fails cannot take the
/// tray with it, and this process can be asked to raise or close itself over
/// the socket `crate::control::publish_settings_window` registers.
fn run_settings_window_with(url: &str) -> anyhow::Result<()> {
    use gtk::prelude::{ContainerExt, GtkWindowExt, WidgetExt};
    use wry::WebViewBuilderExtUnix;

    apply_webview_quirks();

    // The toolkit decides its backend; forcing one produced a window with no
    // content, so the choice is left to GTK and only recorded.
    log::info!(
        "configuration window: WAYLAND_DISPLAY={} WAYLAND_SOCKET={} DISPLAY={} GDK_BACKEND={}",
        std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "-".into()),
        std::env::var("WAYLAND_SOCKET").unwrap_or_else(|_| "-".into()),
        std::env::var("DISPLAY").unwrap_or_else(|_| "-".into()),
        std::env::var("GDK_BACKEND").unwrap_or_else(|_| "-".into()),
    );

    // GTK's own schemas must be findable before GTK starts: a file chooser
    // aborts with `No GSettings schemas are installed on the system` when they
    // are not, and a binary started outside its package wrapper (a cargo run, a
    // hand copy) has no GSETTINGS_SCHEMA_DIR.
    if let Err(e) = gtk::init() {
        anyhow::bail!("cannot initialise GTK: {e}");
    }
    // GDK reported -1 dpi on the affected session. WebKitGTK reads the screen
    // resolution when it initialises, so this has to happen before the webview
    // exists, not after.
    fix_screen_resolution();
    // The settings process is a window of its own, so it carries the app icon.
    if let Some(icon) = crate::appicon::gtk_icon(crate::theme::current()) {
        gtk::Window::set_default_icon(&icon);
    }
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title("trayscripter");
    window.set_default_size(1000, 700);
    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    // The webview reports its own size to the page; without a request GTK can
    // hand it a zero or nonsensical allocation, and the page then draws at a
    // scale derived from that.
    container.set_size_request(1000, 700);
    window.add(&container);

    // Held for the window's lifetime: dropping the webview tears the page down,
    // even though nothing here reads it again.
    let _webview = wry::WebViewBuilder::new()
        // The window process has no configuration of its own: the tray decides
        // whether devtools are offered, and it passes that to its own window.
        .with_devtools(false)
        .with_url(url)
        .build_gtk(&container)
        .map_err(|e| anyhow::anyhow!("webview: {e}"))?;
    window.show_all();

    // The tray asks this process to raise or close itself here; the window must
    // stay alive as long as the page is shown.
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?.to_string();
    let token = crate::control::publish_settings_window(&addr)?;
    log::info!("configuration window listening on {addr}");
    let (sender, receiver) = std::sync::mpsc::channel::<Signal>();
    // A tray needs one signal at a time; anything beyond this is a stranger, and
    // a thread per stranger with no count would be a way to exhaust the process.
    // The number is high enough that ordinary use never reaches it, because a
    // refused connection costs the tray a second window: at the cap a local user
    // can *delay* a signal, never forge one.
    const MAX_SIGNALS: usize = 64;
    let open = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            use std::sync::atomic::Ordering;
            if open.fetch_add(1, Ordering::SeqCst) >= MAX_SIGNALS {
                open.fetch_sub(1, Ordering::SeqCst);
                log::debug!("configuration window: too many signal connections; dropped one");
                continue;
            }
            // One thread per connection, so a peer that drips bytes cannot hold
            // the only handler and lock the real tray out.
            let token = token.clone();
            let sender = sender.clone();
            let open = std::sync::Arc::clone(&open);
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                // The first word is the token this window published; a line that
                // is not terminated within the budget, or longer than any
                // signal, is dropped rather than grown or waited on. The bytes
                // are read one at a time: `read_line` keeps its own loop going
                // as long as bytes keep arriving, so a slow drip would outlive
                // any deadline checked around it.
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
                let mut line: Vec<u8> = Vec::with_capacity(32);
                let mut byte = [0u8; 1];
                while line.len() < 256 && !line.ends_with(b"\n") {
                    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                    if remaining.is_zero() {
                        break;
                    }
                    let _ = stream.set_read_timeout(Some(
                        remaining.min(std::time::Duration::from_millis(200)),
                    ));
                    match (&stream).read(&mut byte) {
                        Ok(0) => break,
                        Ok(_) => line.push(byte[0]),
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                || e.kind() == std::io::ErrorKind::TimedOut => {}
                        Err(_) => break,
                    }
                }
                let line = String::from_utf8_lossy(&line).into_owned();
                let mut words = line.trim().split(' ');
                let authorised = words.next().is_some_and(|word| word == token);
                let signal = words
                    .next()
                    .filter(|signal| matches!(*signal, "focus" | "close"))
                    .map(|signal| Signal::Simple(signal.to_string()));
                if let (true, Some(signal)) = (authorised, signal) {
                    if sender.send(signal).is_ok() {
                        let _ = (&stream).write_all(b"ok\n");
                    }
                }
                open.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            });
        }
    });
    // The listener runs on its own thread; the window may only be touched here.
    {
        let window = window.clone();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            while let Ok(Signal::Simple(signal)) = receiver.try_recv() {
                match signal.as_str() {
                    "focus" => window.present(),
                    "close" => window.close(),
                    other => log::debug!("configuration window: ignoring signal {other:?}"),
                }
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    window.connect_destroy(|_| {
        crate::control::unpublish_settings_window();
        gtk::main_quit();
    });
    gtk::main();
    Ok(())
}

/// Put GDK's screen resolution right before WebKitGTK reads it.
///
/// WebKitGTK derives its device scale as `resolution / 96`. On Wayland GDK can
/// report a resolution of 1 or 2 — the scale factor leaking through instead of
/// the DPI — so a CSS pixel ends up worth a fraction of a device pixel and the
/// page is drawn unreadably small. Telling GDK the resolution that matches its
/// own scale factor fixes it at the source, which no page-side trick can do.
pub fn fix_screen_resolution() {
    // GTK 3.22 replaced the screen-resolution API with the `gtk-xft-dpi`
    // setting, which is the value the toolkit and the engine actually read; on
    // Wayland GDK fills it from the session's XSettings. A session that
    // publishes no DPI (-1, as KDE's "scaled by the system" does) leaves WebKit
    // multiplying a negative factor into its device pixel ratio, and the page
    // then lays out in a negative viewport: nothing paints.
    use gtk::prelude::{GtkSettingsExt, MonitorExt};
    let Some(settings) = gtk::Settings::default() else {
        return;
    };
    let dpi = settings.gtk_xft_dpi();
    let scale = gtk::gdk::Display::default()
        .and_then(|display| display.primary_monitor())
        .map(|monitor| f64::from(monitor.scale_factor()))
        .unwrap_or(1.0);
    // On Wayland the compositor scales the finished surface, so the engine's
    // own factor must be neutral or the two multiply: 4K at 200 % measured a
    // 960px viewport instead of 1920. On X11 the DPI *is* the scale, so it only
    // needs repairing when it is missing.
    // The screen resolution is what the engine multiplies into its device
    // pixel ratio, and a session can publish `-1` for it ("no resolution"), as
    // KDE's "scaled by the system" does. That has to be neutral before the
    // engine is created, or the first page lays out in a negative viewport.
    let resolution = gtk::gdk::Screen::default().map(|screen| screen.resolution());
    let resolution_unusable = resolution.is_some_and(|value| value < 48.0);
    let wanted = if menu_process::wayland_display() || dpi <= 0 || resolution_unusable {
        96 * 1024
    } else {
        (96.0 * scale * 1024.0) as i32
    };
    if resolution_unusable {
        if let Some(screen) = gtk::gdk::Screen::default() {
            screen.set_resolution(96.0);
            log::warn!(
                "menu process: screen resolution {resolution:?} is not usable; pinned to 96 dpi before the engine starts"
            );
        }
    }
    if dpi == wanted {
        return;
    }
    settings.set_gtk_xft_dpi(wanted);
    log::info!("font dpi {dpi} is not usable here; set to {wanted} (scale {scale})");
}
