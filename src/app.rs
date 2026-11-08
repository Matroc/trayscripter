use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};

use crate::config::Config;

use crate::control::{self, ControlRequest, ControlResponse, ControlServer};
use crate::logging;
use crate::menu::{self, ClickAction};
use crate::model::has_action;
use crate::plugin;
use crate::runner;
use crate::scheduler::{self, PluginState, RefreshReason};
use crate::theme::{self, Theme};
use crate::tray::{self, Tray};

pub enum UserEvent {
    /// An activated menu entry, by action id.
    Menu(String),
    Tray(tray::Event),
    /// A global `shortcut=` chord was pressed; the payload is the hotkey id.
    Hotkey(u32),
    RunDone {
        /// Plugin id: a `reload_plugins` between spawn and completion can
        /// change every index in `states`.
        plugin: String,
        result: runner::RunResult,
        reason: RefreshReason,
        seq: u64,
    },
    StreamFrame {
        plugin: String,
        seq: u64,
        frame: String,
        truncated: bool,
        /// Reason the stream was started; a stream keeps it for every frame.
        reason: RefreshReason,
    },
    StreamEnded {
        plugin: String,
        seq: u64,
        status: Option<i32>,
        stderr: String,
        cancelled: bool,
    },
    Refresh {
        plugin: String,
        reason: RefreshReason,
    },
    Tick,
    /// `webview=true` asked for an embedded document window.
    OpenWebView {
        plugin: String,
        request: crate::webview::DocumentRequest,
    },
    /// A message from an open menu's page.
    WebviewIpc {
        plugin: String,
        message: String,
    },
    /// A document page finished loading; its `zoom` script is applied then.
    WebviewZoom {
        plugin: String,
    },
    Control {
        request: ControlRequest,
        reply: mpsc::Sender<ControlResponse>,
    },
}

struct App {
    config: Config,
    config_path: PathBuf,
    plugin_dir_override: Vec<PathBuf>,
    /// Plugin directories as stored in the configuration file, before the
    /// command-line override. The window edits these; the override only
    /// affects this run.
    file_plugin_dirs: Vec<PathBuf>,
    states: Vec<PluginState>,
    trays: Vec<Option<Tray>>,
    /// Rendered content hash per plugin, so an unchanged menu is not replaced.
    menu_signatures: Vec<u64>,
    /// Content a plugin menu waits to show, with the signature it was built
    /// from; installed when the menu is about to be presented.
    pending_menus: Vec<Option<(u64, menu::MenuModel)>>,
    /// Same for the app tray menu.
    pending_app_menu: Option<u64>,
    app_tray: Option<Tray>,
    actions: HashMap<String, ClickAction>,
    disabled_plugins: Vec<plugin::DisabledPlugin>,
    control: Option<ControlServer>,
    proxy: EventLoopProxy<UserEvent>,
    /// Sinks the tray icons report through.
    tray_events: tray::Sink,
    activate: tray::Activate,
    theme: Theme,
    last_cycle: Instant,
    last_theme_poll: Instant,
    action_registry: Arc<menu::action::ActionRegistry>,
    /// Platform shortcut registrations; `None` when the platform cannot
    /// provide them.
    hotkeys: Option<crate::hotkey::Registry>,
    /// `shortcut=` values per plugin menu, as built.
    shortcuts: Vec<std::collections::BTreeMap<String, String>>,
    /// Plugins whose menu open started a `refreshOnOpen` run; that run's
    /// completion presents the menu.
    pending_menu_open: HashSet<usize>,
    app_menu_key: Option<u64>,
    scale: f32,
    monitor_scale: f64,
    /// Open `webview=true` documents, keyed by plugin id.
    documents: HashMap<String, crate::webview::Document>,
    /// Open rich-menu popups, keyed by plugin index.
    menu_popups: HashMap<usize, crate::webview::MenuPopup>,
    /// Plugins whose popup could not be created; they keep the native menu.
    menu_popup_failures: HashSet<usize>,
    /// Plugins whose webview failure was already logged.
    logged_webview_errors: HashSet<String>,
    /// Until each menu's instant, a focus loss is our own window mapping, not
    /// the user clicking elsewhere.
    focus_guards: HashMap<usize, std::time::Instant>,
}

impl App {
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn new(
        config: Config,
        config_path: PathBuf,
        plugin_dir_override: Vec<PathBuf>,
        monitor_scale: f64,
        proxy: EventLoopProxy<UserEvent>,
        scale: f32,
        control: Option<ControlServer>,
        tray_events: tray::Sink,
        activate: tray::Activate,
    ) -> Self {
        let file_plugin_dirs = config.plugin_dirs.clone();
        let mut config = config;
        config.set_plugin_dirs(plugin_dir_override.clone());
        plugin::ensure_plugin_dirs(&config);
        plugin::migrate_legacy_disabled(&config);
        let states: Vec<PluginState> = plugin::discover(&config)
            .into_iter()
            .map(|plugin| PluginState::new(plugin, true))
            .collect();
        let disabled_plugins = plugin::discover_disabled(&config);
        let trays = (0..states.len()).map(|_| None).collect();
        let menu_signatures = vec![0; states.len()];
        let pending_menus = (0..states.len()).map(|_| None).collect();
        Self {
            config,
            config_path,
            plugin_dir_override,
            file_plugin_dirs,
            tray_events,
            activate,
            states,
            trays,
            menu_signatures,
            pending_menus,
            pending_app_menu: None,
            app_tray: None,
            actions: HashMap::new(),
            disabled_plugins,
            control,
            proxy,
            theme: theme::current(),
            last_cycle: Instant::now(),
            last_theme_poll: Instant::now(),
            action_registry: Arc::new(menu::action::ActionRegistry::default()),
            hotkeys: crate::hotkey::Registry::new()
                .map_err(|e| log::warn!("global hotkeys unavailable: {e}"))
                .ok(),
            shortcuts: Vec::new(),
            pending_menu_open: HashSet::new(),
            app_menu_key: None,
            scale,
            monitor_scale,
            documents: HashMap::new(),
            menu_popups: HashMap::new(),
            menu_popup_failures: HashSet::new(),
            logged_webview_errors: HashSet::new(),
            focus_guards: HashMap::new(),
        }
    }

    fn initialize(&mut self) {
        self.build_trays();
        for index in 0..self.states.len() {
            if self.states[index].enabled {
                self.start_run(index, RefreshReason::FirstLaunch);
            }
        }
    }

    /// Build a menu and tray icon for every plugin state.
    fn build_trays(&mut self) {
        self.trays = (0..self.states.len()).map(|_| None).collect();
        self.menu_signatures = vec![0; self.states.len()];
        self.pending_menus = (0..self.states.len()).map(|_| None).collect();
        self.pending_app_menu = None;
        self.shortcuts = vec![std::collections::BTreeMap::new(); self.states.len()];
        for index in 0..self.states.len() {
            let signature = menu::plugin_menu_signature(
                index,
                &self.states,
                &self.disabled_plugins,
                self.control.is_some(),
                self.theme,
            );
            match menu::model(
                index,
                &self.states,
                &self.disabled_plugins,
                self.control.is_some(),
                self.theme,
                self.scale,
            ) {
                Ok(model) => self.install_model(index, signature, model),
                Err(e) => logging::plugin_log(
                    &self.states[index].plugin.id,
                    log::Level::Warn,
                    format_args!("cannot build menu: {e}"),
                ),
            }
        }
        // A build that failed for every plugin still drops their chords.
        self.sync_hotkeys();
        self.update_app_tray();
    }

    /// Replace every plugin state with a fresh discovery of the configured
    /// directories, keeping the previous output and run history where the
    /// plugin still exists.
    fn reload_plugins(&mut self) {
        plugin::ensure_plugin_dirs(&self.config);
        let mut previous: HashMap<String, PluginState> = HashMap::new();
        for mut state in std::mem::take(&mut self.states) {
            state.cancel.store(true, Ordering::SeqCst);
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
            state.running = false;
            state.run_seq = state.run_seq.wrapping_add(1);
            previous.insert(state.plugin.id.clone(), state);
        }
        self.trays.clear();
        self.app_tray = None;
        self.actions.clear();
        self.pending_menu_open.clear();
        self.app_menu_key = None;
        self.close_webviews();
        self.menu_popup_failures.clear();

        let mut states = Vec::new();
        for plugin in plugin::discover(&self.config) {
            match previous.remove(&plugin.id) {
                Some(mut state) => {
                    state.set_plugin(plugin);
                    state.enabled = true;
                    states.push(state);
                }
                None => states.push(PluginState::new(plugin, true)),
            }
        }
        self.states = states;
        self.disabled_plugins = plugin::discover_disabled(&self.config);
        self.build_trays();
        for index in 0..self.states.len() {
            self.start_run(index, RefreshReason::Manual);
        }
        log::info!(
            "reloaded {} plugins, {} disabled",
            self.states.len(),
            self.disabled_plugins.len()
        );
    }

    fn build_app_menu(&mut self) -> Option<crate::menu::BuiltMenu> {
        match menu::build_app_menu(&self.states, &self.disabled_plugins, self.control.is_some()) {
            Ok(built) => {
                self.actions.extend(built.actions.clone());
                Some(built)
            }
            Err(e) => {
                log::warn!("cannot build app menu: {e}");
                None
            }
        }
    }

    fn any_plugin_tray_visible(&self) -> bool {
        self.states.iter().enumerate().any(|(index, state)| {
            state.enabled
                && self
                    .trays
                    .get(index)
                    .and_then(Option::as_ref)
                    .is_some_and(|tray| tray.visible)
        })
    }

    fn app_menu_signature(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.config.always_show_app_tray.hash(&mut hasher);
        self.control.is_some().hash(&mut hasher);
        self.states.len().hash(&mut hasher);
        for state in &self.states {
            state.plugin.id.hash(&mut hasher);
            state.plugin.name.hash(&mut hasher);
            state.enabled.hash(&mut hasher);
        }
        for plugin in &self.disabled_plugins {
            plugin.name.hash(&mut hasher);
            plugin.path.hash(&mut hasher);
        }
        hasher.finish()
    }

    fn update_app_tray(&mut self) {
        let should_show = self.config.always_show_app_tray || !self.any_plugin_tray_visible();
        if !should_show {
            if let Some(tray) = &self.app_tray {
                tray.set_visible(false);
            }
            return;
        }
        let signature = self.app_menu_signature();
        if self.app_tray.is_none() {
            let Some(menu) = self.build_app_menu() else {
                return;
            };
            self.app_tray = tray::create_app(
                self.theme,
                self.scale,
                menu,
                &self.tray_events,
                &self.activate,
            );
            self.app_menu_key = Some(signature);
        } else if self.app_menu_key != Some(signature) {
            if tray::PRESENT_MENUS_OURSELVES {
                self.pending_app_menu = Some(signature);
            } else {
                let Some(menu) = self.build_app_menu() else {
                    return;
                };
                if let Some(tray) = &self.app_tray {
                    tray.set_menu(Some(menu));
                }
                self.app_menu_key = Some(signature);
            }
        }
        if let Some(tray) = &self.app_tray {
            tray.set_visible(true);
        }
    }

    /// Notice that a plugin's menu content changed.
    ///
    /// Where the app presents menus itself the new content is kept pending and
    /// installed from the click handler that is about to present it, so an open
    /// menu is never replaced. Elsewhere (Linux) the host owns presentation and
    /// the menu is installed immediately.
    fn rebuild_menu(&mut self, index: usize) {
        if index >= self.states.len() {
            return;
        }
        let signature = menu::plugin_menu_signature(
            index,
            &self.states,
            &self.disabled_plugins,
            self.control.is_some(),
            self.theme,
        );
        let has_tray = self.trays.get(index).and_then(Option::as_ref).is_some();
        if has_tray && self.menu_signatures.get(index) == Some(&signature) {
            return;
        }
        if tray::PRESENT_MENUS_OURSELVES {
            // The native menu waits for the click that presents it, but its
            // actions and global shortcuts must work without the menu ever
            // having been opened.
            let Some(model) = self.menu_model(index) else {
                return;
            };
            self.record_menu_actions(index, &model);
            if self.menu_popups.contains_key(&index) {
                self.update_webview_menu(index, &model);
            }
            self.pending_menus[index] = Some((signature, model));
            return;
        }
        let Some(model) = self.menu_model(index) else {
            return;
        };
        if self.menu_popups.contains_key(&index) {
            self.update_webview_menu(index, &model);
        }
        self.install_model(index, signature, model);
    }

    fn log_menu_build_failure(&self, index: usize) {
        if let Some(state) = self.states.get(index) {
            logging::plugin_log(
                &state.plugin.id,
                log::Level::Warn,
                format_args!("cannot build menu"),
            );
        }
    }

    /// Keep the dispatch map and the global shortcuts in step with the menu a
    /// model describes.
    fn record_menu_actions(&mut self, index: usize, model: &menu::MenuModel) {
        let prefix = self.states[index].plugin.fnv8();
        self.actions.retain(|id, _| !id.starts_with(&prefix));
        self.actions.extend(model.actions.clone());
        if let Some(slot) = self.shortcuts.get_mut(index) {
            *slot = model.shortcuts.clone();
        }
        self.sync_hotkeys();
    }

    /// Turn a model into native widgets and record its signature.
    fn install_model(&mut self, index: usize, signature: u64, model: menu::MenuModel) {
        if index >= self.states.len() {
            return;
        }
        self.record_menu_actions(index, &model);
        if let Some(slot) = self.menu_signatures.get_mut(index) {
            *slot = signature;
        }
        let attach_menu = !self.webview_owns_menu(index, &model);
        let Ok(built) = menu::to_native(model) else {
            self.log_menu_build_failure(index);
            return;
        };
        if let Some(tray) = self.trays.get(index).and_then(Option::as_ref) {
            if attach_menu {
                tray.set_menu(Some(built));
            } else {
                tray.set_menu(None);
            }
            self.apply_click_policy(index, tray);
        } else {
            let tray = tray::create(
                &self.states[index],
                self.theme,
                self.scale,
                attach_menu,
                built,
                &self.tray_events,
                &self.activate,
            );
            if let Some(tray) = &tray {
                self.apply_click_policy(index, tray);
            }
            self.trays[index] = tray;
        }
        log::debug!("menu rebuilt for {}", self.states[index].plugin.name);
    }

    /// Install a plugin's pending menu, if any. Only reached where the app
    /// presents menus itself; Linux keeps its menus installed eagerly.
    #[cfg(not(target_os = "linux"))]
    fn apply_pending_menu(&mut self, index: usize) {
        let Some((signature, model)) = self
            .pending_menus
            .get_mut(index)
            .map(Option::take)
            .flatten()
        else {
            return;
        };
        self.install_model(index, signature, model);
    }

    /// Build a plugin's menu model, reporting a failure once per plugin.
    fn menu_model(&self, index: usize) -> Option<menu::MenuModel> {
        match menu::model(
            index,
            &self.states,
            &self.disabled_plugins,
            self.control.is_some(),
            self.theme,
            self.scale,
        ) {
            Ok(model) => Some(model),
            Err(e) => {
                self.log_menu_build_failure(index);
                log::debug!("cannot build menu for {index}: {e}");
                None
            }
        }
    }

    /// True when this plugin's menu must be drawn by the webview renderer.
    fn webview_renders(&self, index: usize, model: &menu::MenuModel) -> bool {
        self.config.menu_renderer == "auto"
            && crate::webview::menu_supported()
            && model.needs_webview()
            && !self.menu_popup_failures.contains(&index)
    }

    /// True where the popup replaces the native menu entirely (Linux X11): the
    /// tray icon then gets no native menu at all.
    fn webview_owns_menu(&self, index: usize, model: &menu::MenuModel) -> bool {
        cfg!(target_os = "linux") && self.webview_renders(index, model)
    }

    /// Where a plugin's menu belongs: under its tray icon when the platform
    /// reports one, else at the click the caller holds.
    fn anchor(&self, index: usize, click: Option<(f64, f64)>) -> crate::webview::Anchor {
        if let Some(rect) = self
            .trays
            .get(index)
            .and_then(Option::as_ref)
            .and_then(Tray::rect)
        {
            return crate::webview::Anchor::Tray(rect);
        }
        crate::webview::Anchor::Click(click.unwrap_or((0.0, 0.0)))
    }

    /// How the menu shows the desktop behind it.
    ///
    /// Transparency is native on macOS and Windows; on Linux it needs a
    /// compositing manager and could not be verified here, so `auto` grabs the
    /// screen instead. `screenshot` forces the grab everywhere and
    /// `transparent` forces the transparent window.
    fn backdrop(&self) -> crate::webview::Backdrop {
        use crate::webview::Backdrop;
        match self.config.menu_backdrop.as_str() {
            "screenshot" => Backdrop::Screenshot,
            "transparent" => Backdrop::Transparent,
            _ if cfg!(target_os = "linux") => Backdrop::Screenshot,
            _ => Backdrop::Transparent,
        }
    }

    /// The monitor an anchor sits on, in physical pixels.
    fn monitor_for(
        &self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        anchor: crate::webview::Anchor,
    ) -> ((f64, f64, f64, f64), f64) {
        let point = anchor.point();
        let rect = |monitor: &tao::monitor::MonitorHandle| {
            let position = monitor.position();
            let size = monitor.size();
            (
                (
                    f64::from(position.x),
                    f64::from(position.y),
                    f64::from(size.width),
                    f64::from(size.height),
                ),
                monitor.scale_factor(),
            )
        };
        let monitors: Vec<tao::monitor::MonitorHandle> = target.available_monitors().collect();
        monitors
            .iter()
            .find(|monitor| {
                let ((x, y, width, height), _) = rect(monitor);
                point.0 >= x && point.0 <= x + width && point.1 >= y && point.1 <= y + height
            })
            .or_else(|| monitors.first())
            .map(rect)
            .unwrap_or((
                (0.0, 0.0, 1920.0, 1080.0),
                target
                    .primary_monitor()
                    .map(|monitor| monitor.scale_factor())
                    .unwrap_or(1.0),
            ))
    }

    /// The anchor of the root panel, in page pixels inside the monitor window.
    fn page_anchor(
        anchor: crate::webview::Anchor,
        monitor: (f64, f64, f64, f64),
        factor: f64,
    ) -> menu::html::MenuAnchor {
        let (monitor_x, monitor_y, _, _) = monitor;
        match anchor {
            crate::webview::Anchor::Tray(rect) => menu::html::MenuAnchor::Tray {
                x: (rect.x - monitor_x) / factor,
                y: (rect.y - monitor_y) / factor,
                width: rect.width / factor,
                height: rect.height / factor,
            },
            crate::webview::Anchor::Click((x, y)) => menu::html::MenuAnchor::Click {
                x: (x - monitor_x) / factor,
                y: (y - monitor_y) / factor,
            },
        }
    }

    /// Present a plugin's menu with current content. Only reached where the
    /// app presents its own menus; on Linux the host does.
    #[cfg(not(target_os = "linux"))]
    fn present_menu(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        index: usize,
        click: Option<(f64, f64)>,
    ) {
        let Some(model) = self.menu_model(index) else {
            return;
        };
        if self.webview_renders(index, &model) {
            let anchor = self.anchor(index, click);
            self.show_webview_menu(target, index, &model, anchor);
            return;
        }
        self.apply_pending_menu(index);
        if let Some(Some(tray)) = self.trays.get(index) {
            tray.show_menu();
        }
    }

    /// Create or update the transparent menu surface for `index`.
    fn show_webview_menu(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        index: usize,
        model: &menu::MenuModel,
        anchor: crate::webview::Anchor,
    ) {
        let (monitor, factor) = self.monitor_for(target, anchor);
        if self.menu_popups.contains_key(&index) {
            let rows = menu::html::body(&model.nodes, self.theme, self.scale);
            let dark = self.theme.is_dark();
            let page_anchor = Self::page_anchor(anchor, monitor, factor);
            if let Some(popup) = self.menu_popups.get_mut(&index) {
                if let Err(e) = popup.set_rows(&rows, dark) {
                    log::warn!("cannot update the webview menu: {e}");
                }
                popup.present(monitor, factor, page_anchor);
            }
            self.guard_focus(index);
            self.record_presentation(index, model);
            return;
        }
        let plugin = self.states[index].plugin.clone();
        let page_anchor = Self::page_anchor(anchor, monitor, factor);
        let html = menu::html::document(&plugin, &model.nodes, page_anchor, self.theme, self.scale);
        let spec = crate::webview::PopupSpec {
            plugin: &plugin,
            html,
            monitor,
            factor,
            backdrop: self.backdrop(),
            devtools: self.config.webview_devtools,
        };
        match crate::webview::show_popup(target, self.proxy.clone(), spec) {
            Ok(popup) => {
                self.menu_popups.insert(index, popup);
                self.guard_focus(index);
                self.record_presentation(index, model);
            }
            Err(e) => {
                if self.menu_popup_failures.insert(index) {
                    logging::plugin_log(
                        &plugin.id,
                        log::Level::Warn,
                        format_args!("cannot open the webview menu: {e}; using the native menu"),
                    );
                }
                self.show_native_menu(index);
            }
        }
    }

    /// Record the menu a webview popup just presented, so a later run with the
    /// same content is skipped instead of rebuilding it.
    fn record_presentation(&mut self, index: usize, model: &menu::MenuModel) {
        self.record_menu_actions(index, model);
        let signature = menu::plugin_menu_signature(
            index,
            &self.states,
            &self.disabled_plugins,
            self.control.is_some(),
            self.theme,
        );
        if let Some(slot) = self.menu_signatures.get_mut(index) {
            *slot = signature;
        }
    }

    /// Re-render a *visible* menu from a new model.
    ///
    /// A dismissed menu keeps its rows for the next presentation but stays
    /// dismissed: a plugin that refreshes every second must not reopen it. Open
    /// submenus are part of the document, so a new model closes them.
    fn update_webview_menu(&mut self, index: usize, model: &menu::MenuModel) {
        let dark = self.theme.is_dark();
        let Some(popup) = self.menu_popups.get_mut(&index) else {
            return;
        };
        if !popup.is_visible() {
            return;
        }
        let rows = menu::html::body(&model.nodes, self.theme, self.scale);
        if let Err(e) = popup.set_rows(&rows, dark) {
            log::warn!("cannot update the webview menu: {e}");
        }
    }

    /// Present the native menu for a plugin whose popup is unavailable.
    fn show_native_menu(&mut self, index: usize) {
        #[cfg(not(target_os = "linux"))]
        {
            self.apply_pending_menu(index);
            if let Some(Some(tray)) = self.trays.get(index) {
                tray.show_menu();
            }
        }
        #[cfg(target_os = "linux")]
        {
            // Give the host a menu to show even though the popup is unavailable.
            let signature = menu::plugin_menu_signature(
                index,
                &self.states,
                &self.disabled_plugins,
                self.control.is_some(),
                self.theme,
            );
            if let Some(model) = self.menu_model(index) {
                self.install_model(index, signature, model);
            }
        }
    }

    /// Open a `webview=true` document, honouring `persistentWebView`.
    fn open_webview(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        plugin_id: String,
        request: crate::webview::DocumentRequest,
    ) {
        let Some(index) = self.states.iter().position(|s| s.plugin.id == plugin_id) else {
            log::debug!("dropping webview request of removed plugin {plugin_id}");
            return;
        };
        let plugin = self.states[index].plugin.clone();
        if plugin.metadata.persistent_web_view {
            if let Some(document) = self.documents.get(&plugin_id) {
                if document.url == request.url
                    && (document.zoom - request.zoom).abs() < f64::EPSILON
                {
                    document.window.set_visible(true);
                    document.window.set_focus();
                    return;
                }
            }
        }
        self.documents.remove(&plugin_id);
        match crate::webview::create_document(
            target,
            self.proxy.clone(),
            &plugin,
            request.clone(),
            self.config.webview_devtools,
        ) {
            Ok(document) => {
                self.documents.insert(plugin_id, document);
            }
            Err(e) => {
                if self.logged_webview_errors.insert(plugin_id.clone()) {
                    logging::plugin_log(
                        &plugin_id,
                        log::Level::Warn,
                        format_args!("cannot open a webview: {e}; opening in the browser"),
                    );
                }
                if let Err(e) = crate::platform::open_url(&request.url) {
                    log::warn!("cannot open {}: {e}", request.url);
                }
            }
        }
    }

    /// Drop every open document and menu.
    fn close_webviews(&mut self) {
        self.documents.clear();
        self.menu_popups.clear();
        self.focus_guards.clear();
    }

    /// Install the app tray's pending menu, if any.
    #[cfg(not(target_os = "linux"))]
    fn apply_pending_app_menu(&mut self) {
        let Some(signature) = self.pending_app_menu.take() else {
            return;
        };
        let Some(menu) = self.build_app_menu() else {
            return;
        };
        if let Some(tray) = &self.app_tray {
            tray.set_menu(Some(menu));
        }
        self.app_menu_key = Some(signature);
        log::debug!("app menu applied on click");
    }

    /// Present the app tray menu with current content.
    #[cfg(not(target_os = "linux"))]
    fn show_app_menu(&mut self) {
        self.apply_pending_app_menu();
        if let Some(tray) = &self.app_tray {
            tray.show_menu();
        }
    }

    /// Reconcile platform shortcut registrations with what the built menus
    /// declare. Later plugins win when two menus use the same chord.
    fn sync_hotkeys(&mut self) {
        let Some(registry) = &mut self.hotkeys else {
            return;
        };
        let mut wanted = std::collections::BTreeMap::new();
        for shortcuts in &self.shortcuts {
            for (shortcut, action) in shortcuts {
                wanted.insert(crate::hotkey::normalize(shortcut), action.clone());
            }
        }
        registry.sync(&wanted);
    }

    fn apply_click_policy(&self, index: usize, tray: &Tray) {
        if tray::PRESENT_MENUS_OURSELVES {
            // The click handler presents the menu after installing pending
            // content; an attached menu would be shown by the platform first.
            tray.set_click_policy(false, false);
            return;
        }
        let header_action = self.states[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        let (left, right) = click_policy(
            self.states[index].plugin.metadata.refresh_on_open,
            header_action,
        );
        tray.set_click_policy(left, right);
    }

    fn update_tray(&mut self, index: usize) {
        if index >= self.states.len() {
            return;
        }
        if !self.states[index].enabled {
            if let Some(Some(tray)) = self.trays.get_mut(index) {
                tray.visible = false;
                tray.set_visible(false);
            }
            return;
        }
        let header_action = self.states[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        if let Some(Some(tray)) = self.trays.get_mut(index) {
            tray::update(tray, &self.states[index], self.theme, self.scale);
            if !tray::PRESENT_MENUS_OURSELVES {
                let (left, right) = click_policy(
                    self.states[index].plugin.metadata.refresh_on_open,
                    header_action,
                );
                tray.set_click_policy(left, right);
            }
        }
    }

    fn start_run(&mut self, index: usize, reason: RefreshReason) {
        let state = &mut self.states[index];
        if !state.enabled {
            return;
        }
        if state.running {
            // A new run supersedes the old one. A pending refreshOnOpen
            // presentation stays: it is presented by the run that replaces the
            // cancelled one, which is the run the click asked for.
            state.cancel.store(true, Ordering::SeqCst);
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
        }
        state.running = true;
        state.run_seq = state.run_seq.wrapping_add(1);
        let seq = state.run_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        state.cancel = Arc::clone(&cancel);
        let plugin = state.plugin.clone();
        let config = self.config.clone();
        let child = Arc::clone(&state.child);
        let theme = self.theme;
        let proxy = self.proxy.clone();
        if plugin
            .metadata
            .plugin_type
            .eq_ignore_ascii_case("streamable")
        {
            // Each stream owns its stdin slot, so a previous generation's
            // cleanup can only ever drop its own handle.
            let stdin = Arc::new(Mutex::new(None));
            state.stdin = Arc::clone(&stdin);
            let id = plugin.id.clone();
            crate::stream::spawn(
                crate::stream::StreamRequest {
                    plugin,
                    reason,
                    cfg: config,
                    theme,
                    seq,
                    cancel,
                    data_root: None,
                    cache_root: None,
                },
                child,
                stdin,
                move |event| match event {
                    crate::stream::StreamEvent::Frame { text, truncated } => {
                        let _ = proxy.send_event(UserEvent::StreamFrame {
                            plugin: id.clone(),
                            seq,
                            frame: text,
                            truncated,
                            reason,
                        });
                    }
                    crate::stream::StreamEvent::Ended {
                        status,
                        stderr,
                        cancelled,
                    } => {
                        let _ = proxy.send_event(UserEvent::StreamEnded {
                            plugin: id.clone(),
                            seq,
                            status,
                            stderr,
                            cancelled,
                        });
                    }
                },
            );
            return;
        }
        std::thread::spawn(move || {
            let request = runner::RunRequest {
                plugin: &plugin,
                reason,
                cfg: &config,
                theme,
                item_args: Vec::new(),
                seq,
                cancel,
                data_root: None,
                cache_root: None,
            };
            let result = runner::run(&request, &child);
            let _ = proxy.send_event(UserEvent::RunDone {
                plugin: plugin.id.clone(),
                result,
                reason,
                seq,
            });
        });
    }

    fn kill_all(&mut self) {
        self.close_webviews();
        self.action_registry.kill_all();
        for state in &mut self.states {
            state.cancel.store(true, Ordering::SeqCst);
            if let Ok(mut slot) = state.stdin.lock() {
                slot.take();
            }
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
        }
    }

    fn on_menu(&mut self, id: String) {
        let Some(action) = self.actions.get(&id).cloned() else {
            return;
        };
        self.dispatch(action);
    }

    /// Run a menu action, whether it came from a click or a global shortcut.
    fn dispatch(&mut self, action: ClickAction) {
        match action {
            ClickAction::Header { plugin, params, .. } => {
                self.run_actions(plugin, &params);
            }
            ClickAction::Item { plugin, params, .. } => {
                self.run_actions(plugin, &params);
            }
            ClickAction::Refresh { plugin } => self.start_run(plugin, RefreshReason::Manual),
            ClickAction::RefreshAll => {
                for index in 0..self.states.len() {
                    if self.states[index].enabled {
                        self.start_run(index, RefreshReason::Manual);
                    }
                }
            }
            ClickAction::DisablePlugin { plugin } => self.disable_plugin(plugin),
            ClickAction::Manage => match &self.control {
                Some(server) => match control::raise_window() {
                    // Not an error, and said out loud: a window that was merely
                    // raised shows nothing new in the log otherwise.
                    Ok(()) => log::info!("raised the open configuration window"),
                    Err(_) => {
                        if let Err(e) = control::launch_ui(server.endpoint_path(), "settings") {
                            log::warn!("{e}");
                        }
                    }
                },
                None => log::warn!("the control server is unavailable"),
            },
            ClickAction::EnablePlugin { path } => {
                self.stop_plugins_at(&path);
                match plugin::enable_plugin(&path, &self.config.plugin_dirs) {
                    Ok(target) => {
                        log::info!("enabled plugin {} to {}", path.display(), target.display());
                        self.reload_plugins();
                    }
                    Err(e) => log::warn!("cannot enable {}: {e:#}", path.display()),
                }
            }
            ClickAction::EditVars { plugin } => self.edit_vars(plugin),
            ClickAction::About { plugin } => {
                let metadata = &self.states[plugin].plugin.metadata;
                if !metadata.about_url.is_empty() {
                    if let Err(e) = crate::platform::open_url(&metadata.about_url) {
                        logging::plugin_log(
                            &self.states[plugin].plugin.id,
                            log::Level::Warn,
                            format_args!("cannot open {}: {e}", metadata.about_url),
                        );
                    }
                } else {
                    log::info!(
                        "{} {}: {}",
                        metadata.title,
                        metadata.version,
                        metadata.description
                    );
                }
            }
            ClickAction::Quit => {
                control::close_window();
                self.kill_all();
                // Dropping the server removes its endpoint file; `process::exit`
                // skips destructors, so do it explicitly.
                self.control = None;
                std::process::exit(0);
            }
        }
    }

    fn run_actions(&mut self, index: usize, params: &crate::model::Params) {
        let actions = menu::action::plan(params);
        if actions.is_empty() {
            return;
        }
        let plugin = self.states[index].plugin.clone();
        let webview_proxy = self.proxy.clone();
        let webview_id = plugin.id.clone();
        let webview: crate::webview::Sink = Arc::new(move |request| {
            let _ = webview_proxy.send_event(UserEvent::OpenWebView {
                plugin: webview_id.clone(),
                request,
            });
        });
        let refresh_proxy = self.proxy.clone();
        let refresh_id = plugin.id.clone();
        let callback = Arc::new(move || {
            let _ = refresh_proxy.send_event(UserEvent::Refresh {
                plugin: refresh_id.clone(),
                reason: RefreshReason::Manual,
            });
        });
        menu::action::spawn(
            actions,
            plugin,
            self.config.clone(),
            self.theme,
            callback,
            Arc::clone(&self.action_registry),
            Some(Arc::clone(&self.states[index].stdin)),
            Some(webview),
        );
    }

    /// Cancel and kill any run of the plugins at `path` before their files are
    /// renamed or deleted: Windows refuses both while an interpreter holds the
    /// file open, and a running plugin can rewrite what is being moved.
    fn stop_plugins_at(&mut self, path: &std::path::Path) {
        for index in 0..self.states.len() {
            let state = &self.states[index];
            let matches = state.plugin.display_path == path
                || state.plugin.entry == path
                || state.plugin.id == path.to_string_lossy();
            if !matches {
                continue;
            }
            let state = &mut self.states[index];
            state.run_seq = state.run_seq.wrapping_add(1);
            state
                .cancel
                .store(true, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut slot) = state.stdin.lock() {
                slot.take();
            }
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
            state.running = false;
            self.pending_menu_open.remove(&index);
        }
    }

    /// Rename the plugin file to `<name>.disabled` and reload the plugin set.
    fn disable_plugin(&mut self, index: usize) {
        let path = self.states[index].plugin.display_path.clone();
        self.stop_plugins_at(&path);
        match plugin::disable_plugin(&path, &self.config.plugin_dirs) {
            Ok(target) => {
                log::info!("disabled plugin {} to {}", path.display(), target.display());
                self.reload_plugins();
            }
            Err(e) => log::warn!("cannot disable {}: {e:#}", path.display()),
        }
    }

    fn edit_vars(&mut self, index: usize) {
        let plugin = &self.states[index].plugin;
        let path = plugin.vars_path();
        match crate::metadata::ensure_vars_file(&path, &plugin.metadata.variables) {
            Ok(path) => {
                if let Err(e) = crate::platform::open_url(&path.to_string_lossy()) {
                    logging::plugin_log(
                        &self.states[index].plugin.id,
                        log::Level::Warn,
                        format_args!("cannot open {}: {e}", path.display()),
                    );
                }
            }
            Err(e) => logging::plugin_log(
                &self.states[index].plugin.id,
                log::Level::Warn,
                format_args!("cannot create {}: {e}", path.display()),
            ),
        }
    }

    fn on_tray(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        event: tray::Event,
    ) {
        match event {
            tray::Event::Click(click) => self.on_tray_click(target, click),
            tray::Event::MenuOpened { id } => self.on_menu_opened(target, &id),
        }
    }

    /// The host is about to show a plugin's menu. That is the moment a click
    /// on the icon happens on the other platforms, so the same work is done:
    /// the header action, a `refreshOnOpen` run and the menu-dwell timer.
    fn on_menu_opened(
        &mut self,
        _target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        id: &str,
    ) {
        let Some(index) = self.states.iter().position(|state| state.plugin.id == id) else {
            return;
        };
        if self
            .menu_popups
            .get(&index)
            .is_some_and(crate::webview::MenuPopup::is_visible)
        {
            self.close_menu(index);
            return;
        }
        self.delay_refresh_for_menu(index);
        let header_params = self.states[index]
            .current_header()
            .map(|line| line.params.clone());
        // A header action runs because the icon was clicked, which is what the
        // host has just reported; a refreshOnOpen run replaces the menu the
        // host is about to draw, so it goes first.
        if self.states[index].plugin.metadata.refresh_on_open {
            if let Some(params) = &header_params {
                if has_action(params) {
                    self.run_actions(index, params);
                }
            }
            if self.pending_menu_open.insert(index) {
                self.start_run(index, RefreshReason::MenuOpen);
            }
            return;
        }
        if let Some(params) = &header_params {
            if has_action(params) {
                self.run_actions(index, params);
            }
        }
    }

    fn on_tray_click(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        click: tray::ClickEvent,
    ) {
        if click.state != tray::ButtonState::Up {
            return;
        }
        let Some(index) = self
            .states
            .iter()
            .position(|state| state.plugin.id == click.id)
        else {
            // The app tray icon.
            #[cfg(not(target_os = "linux"))]
            if tray::PRESENT_MENUS_OURSELVES {
                self.show_app_menu();
            }
            return;
        };
        // A click on the icon of an open rich menu closes it, the way a native
        // status menu toggles.
        if self
            .menu_popups
            .get(&index)
            .is_some_and(crate::webview::MenuPopup::is_visible)
        {
            self.close_menu(index);
            return;
        }
        // Give the menu time before the next refresh changes it.
        self.delay_refresh_for_menu(index);
        let header_params = self.states[index]
            .current_header()
            .map(|line| line.params.clone());
        let refresh_on_open = self.states[index].plugin.metadata.refresh_on_open;
        if refresh_on_open {
            if let Some(params) = &header_params {
                if has_action(params) {
                    self.run_actions(index, params);
                }
            }
            if self.pending_menu_open.insert(index) {
                self.start_run(index, RefreshReason::MenuOpen);
                return;
            }
        }
        let header_action = header_params.as_ref().is_some_and(has_action);
        if click.button == tray::Button::Left && header_action {
            if let Some(params) = header_params {
                self.run_actions(index, &params);
            }
        }
        let (left_opens, right_opens) = click_policy(false, header_action);
        let opens = match click.button {
            tray::Button::Left => left_opens,
            _ => right_opens,
        };
        #[cfg(not(target_os = "linux"))]
        {
            // Nothing opened the menu: present it with current content.
            if opens && tray::PRESENT_MENUS_OURSELVES {
                self.present_menu(target, index, Some((click.x, click.y)));
            }
        }
        #[cfg(target_os = "linux")]
        {
            // The item declares `ItemIsMenu` when the host owns the menu, so a
            // click only reaches the app when the popup presents it.
            let _ = opens;
            // The host has no native menu for a rich plugin on an X11 session,
            // so the popup is drawn at the click position instead.
            let Some(model) = self.menu_model(index) else {
                return;
            };
            if self.webview_renders(index, &model) {
                let anchor = crate::webview::Anchor::Click((click.x, click.y));
                self.show_webview_menu(target, index, &model, anchor);
            }
        }
    }

    fn menu_popup_index_by_window(&self, window_id: tao::window::WindowId) -> Option<usize> {
        self.menu_popups
            .iter()
            .find(|(_, popup)| popup.window.id() == window_id)
            .map(|(index, _)| *index)
    }

    fn document_id_by_window(&self, window_id: tao::window::WindowId) -> Option<String> {
        self.documents
            .iter()
            .find(|(_, document)| document.window.id() == window_id)
            .map(|(id, _)| id.clone())
    }

    /// Handle a message from the menu page.
    fn on_webview_ipc(&mut self, plugin: &str, message: &str) {
        log::debug!("webview message from {plugin}: {message}");
        let Some(index) = self
            .states
            .iter()
            .position(|state| state.plugin.id == plugin)
        else {
            return;
        };
        match crate::webview::parse_ipc(message) {
            Some(crate::webview::IpcMessage::Activate(id)) => {
                // Only this menu's own ids and the shared application ids are
                // accepted: a page must not be able to drive another plugin's
                // menu.
                let own_prefix = format!("{}:", self.states[index].plugin.fnv8());
                if !id.starts_with(&own_prefix) && !id.starts_with("app:") {
                    log::debug!("ignoring foreign action id {id} from {plugin}");
                    self.close_menu(index);
                    return;
                }
                if let Some(action) = self.actions.get(&id).cloned() {
                    self.dispatch(action);
                }
                self.close_menu(index);
            }
            Some(crate::webview::IpcMessage::Close) => self.close_menu(index),
            None => log::debug!("unhandled webview message {message}"),
        }
    }

    /// Hide the menu. Its submenus live in the same page, so they go with it.
    fn close_menu(&mut self, index: usize) {
        log::debug!("closing menu {index}");
        if let Some(popup) = self.menu_popups.get(&index) {
            popup.hide();
        }
    }

    /// Window bookkeeping: a closed menu goes away, a closed document is
    /// dropped.
    fn on_window_event(
        &mut self,
        window_id: tao::window::WindowId,
        event: tao::event::WindowEvent,
    ) {
        match event {
            tao::event::WindowEvent::CloseRequested | tao::event::WindowEvent::Destroyed => {
                if let Some(index) = self.menu_popup_index_by_window(window_id) {
                    self.menu_popups.remove(&index);
                    return;
                }
                if let Some(id) = self.document_id_by_window(window_id) {
                    self.documents.remove(&id);
                }
            }
            tao::event::WindowEvent::Focused(false) => {
                if let Some(index) = self.menu_popup_index_by_window(window_id) {
                    if self.focus_guarded(index) {
                        // The menu takes the focus itself; a loss right after
                        // it is shown is ours, not the user clicking away.
                        if let Some(popup) = self.menu_popups.get(&index) {
                            popup.window.set_focus();
                        }
                        return;
                    }
                    self.close_menu(index);
                }
            }
            _ => {}
        }
    }

    /// Ignore focus losses until this menu's windows have settled: mapping or
    /// re-placing one of our own windows briefly takes the focus away.
    fn guard_focus(&mut self, index: usize) {
        self.focus_guards
            .insert(index, std::time::Instant::now() + FOCUS_GUARD);
    }

    /// True while a window of this menu may be holding the focus.
    fn focus_guarded(&self, index: usize) -> bool {
        self.focus_guards
            .get(&index)
            .is_some_and(|until| std::time::Instant::now() < *until)
    }

    /// Apply `refreshDelay`: a refresh that would land sooner than the delay
    /// is moved out so the menu stays readable. A forced refresh on open
    /// (`refreshOnOpen`) already resets the timer, so no delay is needed there.
    fn delay_refresh_for_menu(&mut self, index: usize) {
        let Some(state) = self.states.get(index) else {
            return;
        };
        // A forced refresh on open already resets the timer - but only where
        // it runs; on Linux `refreshOnOpen` cannot run, so the delay still
        // applies.
        if state.plugin.metadata.refresh_on_open && !cfg!(target_os = "linux") {
            return;
        }
        // A cron occurrence is a fixed point in time and has no interval to cap
        // a postponement, so delaying it would move the run past the schedule
        // and repeated menu opens could starve it.
        if !state.schedule.is_empty() {
            return;
        }
        let Some(delay) = state
            .plugin
            .metadata
            .refresh_delay_secs
            .filter(|secs| *secs > 0)
            .map(Duration::from_secs)
        else {
            return;
        };
        let now = Instant::now();
        let postponed = scheduler::delay_for_menu(
            state.next_due,
            delay,
            state.plugin.interval,
            state.last_updated,
            now,
        );
        if postponed != state.next_due {
            let state = &mut self.states[index];
            state.next_due = postponed;
            logging::plugin_log(
                &state.plugin.id,
                log::Level::Debug,
                format_args!(
                    "refresh delayed to {delay:?} after the menu opened, next due in {:?}",
                    postponed.map(|due| due.saturating_duration_since(now))
                ),
            );
        }
    }

    fn on_tick(&mut self) {
        let now = Instant::now();
        let due = scheduler::due_plugins(&self.states, now);
        for index in due {
            self.start_run(index, RefreshReason::Schedule);
        }
        if now.duration_since(self.last_cycle) >= Duration::from_secs(5) {
            self.last_cycle = now;
            let disabled = plugin::discover_disabled(&self.config);
            let disabled_changed = disabled != self.disabled_plugins;
            if disabled_changed {
                self.disabled_plugins = disabled;
            }
            for index in 0..self.states.len() {
                self.states[index].advance_cycle();
                if disabled_changed {
                    self.rebuild_menu(index);
                }
                self.update_tray(index);
            }
            self.update_app_tray();
        }
        if now.duration_since(self.last_theme_poll) >= Duration::from_secs(5) {
            self.last_theme_poll = now;
            let detected = theme::current();
            if detected != self.theme {
                self.theme = detected;
                for index in 0..self.states.len() {
                    self.rebuild_menu(index);
                    self.update_tray(index);
                }
                self.update_app_tray();
            }
        }
    }

    fn snapshot(&self) -> control::Snapshot {
        let now = Instant::now();
        let wall = scheduler::now_millis();
        let mut inline_budget = SNAPSHOT_INLINE_LIMIT;
        let plugins = self
            .states
            .iter()
            .map(|state| {
                let mut environment =
                    runner::build_env(&state.plugin, RefreshReason::Manual, self.theme);
                for (key, value) in runner::build_variables(&state.plugin) {
                    environment.entry(key).or_insert(value);
                }
                control::PluginSnapshot {
                    id: state.plugin.id.clone(),
                    name: state.plugin.name.clone(),
                    entry: state.plugin.entry.clone(),
                    display_path: state.plugin.display_path.clone(),
                    root: state.plugin.root.clone(),
                    enabled: state.enabled,
                    running: state.running,
                    interval_secs: state.plugin.interval.map(|d| d.as_secs_f64()),
                    // The DTO is bounded: a chatty plugin must not blow the
                    // response past the client's read limit.
                    schedule: clipped(&state.plugin.metadata.schedule, SNAPSHOT_LINE_LIMIT),
                    schedule_errors: state
                        .schedule_errors
                        .iter()
                        .map(|error| clipped(error, SNAPSHOT_LINE_LIMIT))
                        .collect(),
                    last_updated_ms: state.last_updated.map(|updated| {
                        wall - now.saturating_duration_since(updated).as_millis() as i64
                    }),
                    next_due_ms: state
                        .next_due
                        .map(|due| wall + due.saturating_duration_since(now).as_millis() as i64),
                    error: state.error.as_ref().map(|error| scheduler::RunError {
                        message: clipped(&error.message, SNAPSHOT_LINE_LIMIT),
                        detail: clipped(&error.detail, control::SNAPSHOT_TEXT_LIMIT),
                    }),
                    output: state
                        .output
                        .as_ref()
                        .map(|output| bounded(output, &mut inline_budget)),
                    last_run: state.last_run.as_ref().map(bounded_run),
                    metadata: bounded_metadata(&state.plugin.metadata),
                    environment: environment
                        .into_iter()
                        .map(|(key, value)| {
                            (
                                clipped(&key, SNAPSHOT_LINE_LIMIT),
                                clipped(&value, control::SNAPSHOT_TEXT_LIMIT),
                            )
                        })
                        .collect(),
                    variables: declared_variables(&state.plugin),
                    logs: logging::plugin_recent(&state.plugin.id, 500)
                        .iter()
                        .map(bounded_log)
                        .collect(),
                }
            })
            .collect();
        let mut file_config = self.config.clone();
        file_config.plugin_dirs = self.file_plugin_dirs.clone();
        control::Snapshot {
            version: env!("CARGO_PKG_VERSION").to_string(),
            config_path: self.config_path.clone(),
            config: file_config,
            plugin_dir_override: self.plugin_dir_override.clone(),
            log_path: logging::log_path(),
            log_start: logging::file_start_offset(),
            theme: format!("{:?}", self.theme).to_ascii_lowercase(),
            scale: self.scale,
            logs: logging::recent(500).iter().map(bounded_log).collect(),
            plugins,
            disabled_plugins: self.disabled_plugins.clone(),
        }
    }

    fn handle_control(
        &mut self,
        request: ControlRequest,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
        match request {
            ControlRequest::Snapshot => ControlResponse::Snapshot {
                snapshot: Box::new(self.snapshot()),
            },
            ControlRequest::Restart { plugin } => {
                let Some(index) = self.states.iter().position(|s| s.plugin.id == plugin) else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                self.start_run(index, RefreshReason::Manual);
                ControlResponse::Ok
            }
            ControlRequest::RefreshAll => {
                for index in 0..self.states.len() {
                    self.start_run(index, RefreshReason::Manual);
                }
                ControlResponse::Ok
            }
            ControlRequest::ReloadPlugins => {
                self.reload_plugins();
                ControlResponse::Ok
            }
            ControlRequest::AddPlugin { path } => {
                match plugin::add_plugin(&path, &self.config.plugin_dirs, self.config.auto_chmod) {
                    Ok(target) => {
                        log::info!("added plugin {}", target.display());
                        self.reload_plugins();
                        ControlResponse::Ok
                    }
                    Err(e) => ControlResponse::Error {
                        message: format!("{e:#}"),
                    },
                }
            }
            ControlRequest::RemovePlugin { path } => {
                self.stop_plugins_at(&path);
                match plugin::remove_plugin(&path, &self.config.plugin_dirs) {
                    Ok(()) => {
                        log::info!("removed plugin {}", path.display());
                        self.reload_plugins();
                        ControlResponse::Ok
                    }
                    Err(e) => ControlResponse::Error {
                        message: format!("{e:#}"),
                    },
                }
            }
            ControlRequest::SetPluginEnabled { path, enabled } => {
                self.stop_plugins_at(&path);
                let result = if enabled {
                    plugin::enable_plugin(&path, &self.config.plugin_dirs)
                } else {
                    plugin::disable_plugin(&path, &self.config.plugin_dirs)
                };
                match result {
                    Ok(target) => {
                        log::info!(
                            "{} plugin {} to {}",
                            if enabled { "enabled" } else { "disabled" },
                            path.display(),
                            target.display()
                        );
                        self.reload_plugins();
                        ControlResponse::Ok
                    }
                    Err(e) => ControlResponse::Error {
                        message: format!("{e:#}"),
                    },
                }
            }
            ControlRequest::SaveConfig { config } => match self.save_config(config) {
                Ok(()) => ControlResponse::Ok,
                Err(message) => ControlResponse::Error { message },
            },
            ControlRequest::SaveVariables { plugin, values } => {
                let Some(index) = self.states.iter().position(|s| s.plugin.id == plugin) else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                let state = &self.states[index];
                let variables = &state.plugin.metadata.variables;
                if variables.is_empty() {
                    return ControlResponse::Error {
                        message: "plugin declares no variables".to_string(),
                    };
                }
                let path = state.plugin.vars_path();
                let result = crate::metadata::ensure_vars_file(&path, variables)
                    .and_then(|path| crate::metadata::read_vars(&path))
                    .and_then(|existing| {
                        crate::metadata::merge_variable_values(variables, &existing, &values)
                    })
                    .and_then(|merged| crate::metadata::write_vars(&path, &merged));
                match result {
                    Ok(()) => {
                        logging::plugin_log(
                            &self.states[index].plugin.id,
                            log::Level::Info,
                            format_args!("variables saved"),
                        );
                        self.start_run(index, RefreshReason::Manual);
                        ControlResponse::Ok
                    }
                    Err(message) => ControlResponse::Error { message },
                }
            }
            ControlRequest::Preview { plugin } => match self.preview_png(&plugin) {
                Ok(png) => ControlResponse::Preview { png },
                Err(message) => ControlResponse::Error { message },
            },
            ControlRequest::PopupMenu { plugin } => {
                let Some(index) = self.states.iter().position(|s| s.plugin.id == plugin) else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                if !crate::webview::menu_supported() {
                    return ControlResponse::Error {
                        message: "the webview menu renderer is unavailable in this session"
                            .to_string(),
                    };
                }
                if self.config.menu_renderer != "auto" {
                    return ControlResponse::Error {
                        message: "menu_renderer is native".to_string(),
                    };
                }
                if self.menu_popup_failures.contains(&index) {
                    return ControlResponse::Error {
                        message: "cannot open the webview menu".to_string(),
                    };
                }
                let Some(model) = self.menu_model(index) else {
                    return ControlResponse::Error {
                        message: "cannot build the menu".to_string(),
                    };
                };
                let anchor = self.anchor(index, None);
                self.show_webview_menu(target, index, &model, anchor);
                if self.menu_popups.contains_key(&index) {
                    ControlResponse::Ok
                } else {
                    ControlResponse::Error {
                        message: "cannot open the webview menu".to_string(),
                    }
                }
            }
        }
    }

    fn save_config(&mut self, mut next: Config) -> Result<(), String> {
        next.normalize();
        if !crate::terminal::valid_template(&next.terminal) {
            return Err("terminal command must contain {script}".to_string());
        }
        if !crate::config::valid_log_level(&next.log_level) {
            return Err(format!(
                "invalid log level {:?}; use trace, debug, info, warn or error",
                next.log_level
            ));
        }
        if !crate::config::valid_menu_renderer(&next.menu_renderer) {
            return Err("menu_renderer must be auto or native".to_string());
        }
        next.write_to(&self.config_path)
            .map_err(|e| format!("{e:#}"))?;
        next.terminal_defaulted = false;
        self.file_plugin_dirs = next.plugin_dirs.clone();
        let mut effective = next;
        effective.set_plugin_dirs(self.plugin_dir_override.clone());
        self.config = effective;
        logging::set_level(&self.config.log_level);
        self.scale =
            crate::tray::render::scale_for(Some(self.monitor_scale), self.config.tray_scale);
        self.reload_plugins();
        log::info!("configuration reloaded");
        Ok(())
    }

    fn preview_png(&self, id: &str) -> Result<Vec<u8>, String> {
        let Some(state) = self.states.iter().find(|state| state.plugin.id == id) else {
            return Err(format!("unknown plugin: {id}"));
        };
        let Some(line) = state.current_header() else {
            return Err("no current header".to_string());
        };
        let rendered = crate::tray::render::render_line(line, self.theme, self.scale)
            .ok_or_else(|| "empty tray line".to_string())?;
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(rendered.image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .map_err(|e| format!("cannot encode preview: {e}"))?;
        Ok(bytes)
    }
}

/// How long after the menu is presented a focus loss is treated as our own
/// window mapping rather than the user clicking elsewhere.
const FOCUS_GUARD: Duration = Duration::from_millis(400);

/// Characters kept from one rendered string in a snapshot.
const SNAPSHOT_LINE_LIMIT: usize = 1024;
/// Menu rows carried per snapshot body level.
const SNAPSHOT_ITEMS_LIMIT: usize = 2000;
/// Inline symbols carried across the whole snapshot. A line cannot show
/// hundreds, and one long stdout line can contain tens of thousands.
const SNAPSHOT_INLINE_LIMIT: usize = 4096;

fn clipped(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push('\u{2026}');
    out
}

fn bounded_params(params: &crate::model::Params) -> crate::model::Params {
    let mut bounded = crate::model::Params::new();
    for (key, value) in params.iter() {
        bounded.insert(key, clipped(value, SNAPSHOT_LINE_LIMIT));
    }
    bounded
}

fn bounded_line(
    line: &crate::model::MenuLine,
    inline_budget: &mut usize,
) -> crate::model::MenuLine {
    let take = line.inline.len().min(*inline_budget);
    *inline_budget -= take;
    crate::model::MenuLine {
        title: clipped(&line.title, SNAPSHOT_LINE_LIMIT),
        params: bounded_params(&line.params),
        icon: line.icon.clone(),
        icon_filled: line.icon_filled,
        inline: line
            .inline
            .iter()
            .take(take)
            .map(|symbol| crate::model::InlineSymbol {
                index: symbol.index,
                icon: clipped(&symbol.icon, SNAPSHOT_LINE_LIMIT),
                filled: symbol.filled,
            })
            .collect(),
        spans: line
            .spans
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(bound_span)
            .collect(),
    }
}

fn bound_span(span: &crate::model::Span) -> crate::model::Span {
    match span {
        crate::model::Span::Text {
            text,
            color,
            bold,
            italic,
            underline,
            code,
        } => crate::model::Span::Text {
            text: clipped(text, SNAPSHOT_LINE_LIMIT),
            color: color.clone(),
            bold: *bold,
            italic: *italic,
            underline: *underline,
            code: *code,
        },
        crate::model::Span::Symbol { name, filled } => crate::model::Span::Symbol {
            name: clipped(name, SNAPSHOT_LINE_LIMIT),
            filled: *filled,
        },
    }
}

fn bounded_item(item: &crate::model::Item, inline_budget: &mut usize) -> crate::model::Item {
    crate::model::Item {
        line: bounded_line(&item.line, inline_budget),
        children: item
            .children
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|child| bounded_item(child, inline_budget))
            .collect(),
        separator: item.separator,
    }
}

fn bounded(output: &crate::model::Output, inline_budget: &mut usize) -> crate::model::Output {
    crate::model::Output {
        header: output
            .header
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|line| bounded_line(line, inline_budget))
            .collect(),
        body: output
            .body
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|item| bounded_item(item, inline_budget))
            .collect(),
        diagnostics: output
            .diagnostics
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|diagnostic| crate::model::Diagnostic {
                line: diagnostic.line,
                severity: diagnostic.severity,
                message: clipped(&diagnostic.message, SNAPSHOT_LINE_LIMIT),
            })
            .collect(),
    }
}

/// Bound a log record so a chatty plugin cannot inflate a snapshot.
fn bounded_log(entry: &crate::logging::LogEntry) -> crate::logging::LogEntry {
    let mut bounded = entry.clone();
    bounded.message = clipped(&entry.message, SNAPSHOT_LINE_LIMIT);
    bounded
}

/// Bound the metadata strings a plugin file can set to any length.
fn bounded_metadata(metadata: &crate::metadata::Metadata) -> crate::metadata::Metadata {
    let mut bounded = metadata.clone();
    bounded.title = clipped(&metadata.title, SNAPSHOT_LINE_LIMIT);
    bounded.version = clipped(&metadata.version, SNAPSHOT_LINE_LIMIT);
    bounded.author = clipped(&metadata.author, SNAPSHOT_LINE_LIMIT);
    bounded.author_github = clipped(&metadata.author_github, SNAPSHOT_LINE_LIMIT);
    bounded.description = clipped(&metadata.description, SNAPSHOT_LINE_LIMIT);
    bounded.image = clipped(&metadata.image, SNAPSHOT_LINE_LIMIT);
    bounded.dependencies = clipped(&metadata.dependencies, SNAPSHOT_LINE_LIMIT);
    bounded.about_url = clipped(&metadata.about_url, SNAPSHOT_LINE_LIMIT);
    bounded.drop_types = clipped(&metadata.drop_types, SNAPSHOT_LINE_LIMIT);
    bounded.schedule = clipped(&metadata.schedule, SNAPSHOT_LINE_LIMIT);
    bounded.plugin_type = clipped(&metadata.plugin_type, SNAPSHOT_LINE_LIMIT);
    bounded.environment = metadata
        .environment
        .iter()
        .take(SNAPSHOT_ITEMS_LIMIT)
        .map(|(key, value)| {
            (
                clipped(key, SNAPSHOT_LINE_LIMIT),
                clipped(value, SNAPSHOT_LINE_LIMIT),
            )
        })
        .collect();
    bounded.variables = metadata
        .variables
        .iter()
        .take(SNAPSHOT_ITEMS_LIMIT)
        .map(|variable| {
            let mut variable = variable.clone();
            variable.name = clipped(&variable.name, SNAPSHOT_LINE_LIMIT);
            variable.default = clipped(&variable.default, SNAPSHOT_LINE_LIMIT);
            variable.description = clipped(&variable.description, SNAPSHOT_LINE_LIMIT);
            variable.options = variable
                .options
                .iter()
                .take(SNAPSHOT_ITEMS_LIMIT)
                .map(|option| clipped(option, SNAPSHOT_LINE_LIMIT))
                .collect();
            variable
        })
        .collect();
    bounded
}

/// Effective value of every declared variable, keyed by name. These are not
/// clipped: the configuration window submits them back, and a shortened value
/// would overwrite the user's file with a truncated one.
fn declared_variables(
    plugin: &crate::plugin::Plugin,
) -> std::collections::BTreeMap<String, String> {
    let values = runner::build_variables(plugin);
    plugin
        .metadata
        .variables
        .iter()
        .filter_map(|variable| {
            values
                .get(&variable.name)
                .map(|value| (variable.name.clone(), value.clone()))
        })
        .collect()
}

fn bounded_run(run: &scheduler::LastRun) -> scheduler::LastRun {
    let mut bounded = run.clone();
    bounded.stdout = clipped(&run.stdout, control::SNAPSHOT_TEXT_LIMIT);
    bounded.stderr = clipped(&run.stderr, control::SNAPSHOT_TEXT_LIMIT);
    bounded
}

fn click_policy(refresh_on_open: bool, header_action: bool) -> (bool, bool) {
    #[cfg(target_os = "linux")]
    {
        let _ = refresh_on_open;
        (!header_action, true)
    }
    #[cfg(not(target_os = "linux"))]
    {
        if refresh_on_open {
            (false, false)
        } else {
            (!header_action, true)
        }
    }
}

pub fn run(
    config: Config,
    config_path: Option<PathBuf>,
    plugin_dir_override: Vec<PathBuf>,
) -> anyhow::Result<()> {
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let monitor_scale = event_loop
        .primary_monitor()
        .map(|monitor| monitor.scale_factor())
        .unwrap_or(2.0);
    let scale = crate::tray::render::scale_for(Some(monitor_scale), config.tray_scale);
    let proxy = event_loop.create_proxy();
    let control = match ControlServer::start(proxy.clone()) {
        Ok(server) => Some(server),
        Err(e) => {
            log::warn!("control server unavailable: {e:#}");
            None
        }
    };
    let config_path = config_path.unwrap_or_else(crate::config::default_config_path);
    if config.terminal_defaulted {
        match config.write_to(&config_path) {
            Ok(()) => log::info!("wrote configuration {}", config_path.display()),
            Err(e) => log::warn!(
                "cannot write configuration {}: {e:#}",
                config_path.display()
            ),
        }
    }
    // The sinks the tray icons report through. Linux items carry them; the
    // other platforms install a process-wide handler that feeds the same ones.
    let menu_proxy = proxy.clone();
    let activate: tray::Activate = Arc::new(move |id| {
        let _ = menu_proxy.send_event(UserEvent::Menu(id));
    });
    let tray_proxy = proxy.clone();
    let tray_events: tray::Sink = Arc::new(move |event| {
        let _ = tray_proxy.send_event(UserEvent::Tray(event));
    });
    #[cfg(not(target_os = "linux"))]
    {
        let menu = Arc::clone(&activate);
        tray_icon::menu::MenuEvent::set_event_handler(Some(
            move |event: tray_icon::menu::MenuEvent| {
                menu(event.id.0);
            },
        ));
        let events = Arc::clone(&tray_events);
        tray_icon::TrayIconEvent::set_event_handler(Some(move |event| {
            events(tray::convert(event))
        }));
    }
    let hotkey_proxy = proxy.clone();
    global_hotkey::GlobalHotKeyEvent::set_event_handler(Some(
        move |event: global_hotkey::GlobalHotKeyEvent| {
            if event.state() == global_hotkey::HotKeyState::Pressed {
                let _ = hotkey_proxy.send_event(UserEvent::Hotkey(event.id()));
            }
        },
    ));
    let tick_proxy = proxy.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        if tick_proxy.send_event(UserEvent::Tick).is_err() {
            break;
        }
    });

    let mut app = App::new(
        config,
        config_path,
        plugin_dir_override,
        monitor_scale,
        proxy,
        scale,
        control,
        tray_events,
        activate,
    );
    event_loop.run(move |event, event_loop, control_flow| {
        *control_flow =
            ControlFlow::WaitUntil(scheduler::next_deadline(&app.states, Instant::now()));
        match event {
            Event::NewEvents(StartCause::Init) => {
                app.initialize();
            }
            Event::UserEvent(UserEvent::Menu(event)) => app.on_menu(event),
            Event::UserEvent(UserEvent::Tray(event)) => app.on_tray(event_loop, event),
            Event::UserEvent(UserEvent::RunDone {
                plugin,
                result,
                reason,
                seq,
            }) => {
                let Some(index) = app.states.iter().position(|s| s.plugin.id == plugin) else {
                    log::debug!("dropping result of removed plugin {plugin}");
                    return;
                };
                if let Some(state) = app.states.get_mut(index) {
                    if state.run_seq != seq {
                        logging::plugin_log(
                            &state.plugin.id,
                            log::Level::Debug,
                            format_args!("ignoring stale run result"),
                        );
                        return;
                    }
                    state.apply_result(result, reason, Instant::now());
                }
                app.rebuild_menu(index);
                app.update_tray(index);
                app.update_app_tray();
                if app.pending_menu_open.remove(&index) {
                    #[cfg(not(target_os = "linux"))]
                    app.present_menu(event_loop, index, None);
                }
            }
            Event::UserEvent(UserEvent::StreamFrame {
                plugin,
                seq,
                frame,
                truncated,
                reason,
            }) => {
                let Some(index) = app.states.iter().position(|s| s.plugin.id == plugin) else {
                    log::debug!("dropping frame of removed plugin {plugin}");
                    return;
                };
                let Some(state) = app.states.get_mut(index) else {
                    return;
                };
                if state.run_seq != seq {
                    logging::plugin_log(
                        &state.plugin.id,
                        log::Level::Debug,
                        format_args!("ignoring stale run result"),
                    );
                    return;
                }
                state.apply_frame(&frame, truncated, Instant::now(), reason);
                app.rebuild_menu(index);
                app.update_tray(index);
                app.update_app_tray();
                if app.pending_menu_open.remove(&index) {
                    #[cfg(not(target_os = "linux"))]
                    app.present_menu(event_loop, index, None);
                }
            }
            Event::UserEvent(UserEvent::StreamEnded {
                plugin,
                seq,
                status,
                stderr,
                cancelled,
            }) => {
                let Some(index) = app.states.iter().position(|s| s.plugin.id == plugin) else {
                    log::debug!("dropping end of removed plugin {plugin}");
                    return;
                };
                let Some(state) = app.states.get_mut(index) else {
                    return;
                };
                if state.run_seq != seq {
                    logging::plugin_log(
                        &state.plugin.id,
                        log::Level::Debug,
                        format_args!("ignoring stale run result"),
                    );
                    return;
                }
                state.apply_stream_end(status, stderr, cancelled, Instant::now());
                app.rebuild_menu(index);
                app.update_tray(index);
                app.update_app_tray();
                app.pending_menu_open.remove(&index);
            }
            Event::UserEvent(UserEvent::Refresh { plugin, reason }) => {
                match app.states.iter().position(|s| s.plugin.id == plugin) {
                    Some(index) => app.start_run(index, reason),
                    None => log::debug!("ignoring refresh for removed plugin {plugin}"),
                }
            }
            Event::UserEvent(UserEvent::Hotkey(id)) => {
                let Some(action_id) = app.hotkeys.as_ref().and_then(|r| r.action_for(id)) else {
                    log::debug!("global shortcut {id} has no registration");
                    return;
                };
                match app.actions.get(&action_id).cloned() {
                    Some(action) => app.dispatch(action),
                    None => log::debug!("global shortcut {action_id} has no action"),
                }
            }
            Event::UserEvent(UserEvent::Tick) => app.on_tick(),
            Event::UserEvent(UserEvent::OpenWebView { plugin, request }) => {
                app.open_webview(event_loop, plugin, request);
            }
            Event::UserEvent(UserEvent::WebviewIpc { plugin, message }) => {
                app.on_webview_ipc(&plugin, &message);
            }
            Event::UserEvent(UserEvent::WebviewZoom { plugin }) => {
                if let Some(document) = app.documents.get(&plugin) {
                    crate::webview::apply_zoom(document);
                }
            }
            Event::WindowEvent {
                window_id, event, ..
            } => app.on_window_event(window_id, event),
            Event::UserEvent(UserEvent::Control { request, reply }) => {
                let response = app.handle_control(request, event_loop);
                if let Err(e) = reply.send(response) {
                    log::debug!("control reply dropped: {e}");
                }
            }
            Event::LoopDestroyed => {
                control::close_window();
                app.kill_all();
                app.control = None;
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::click_policy;

    #[test]
    fn click_policy_matrix() {
        #[cfg(target_os = "linux")]
        {
            assert_eq!(click_policy(true, true), (false, true));
            assert_eq!(click_policy(true, false), (true, true));
        }
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(click_policy(true, true), (false, false));
            assert_eq!(click_policy(true, false), (false, false));
            assert_eq!(click_policy(false, false), (true, true));
        }
    }
}
