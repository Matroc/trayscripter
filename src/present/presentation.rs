//! The tray items and windows: what the user sees of a plugin.
//!
//! The presenter owns every surface the app draws — the tray items, the app
//! tray, native and rich menus, menu processes, documents and the configuration
//! window — and reads the plugin facts it needs from [`PluginHost`]. What a row
//! is belongs to [`crate::present`]; a run belongs to the host. Choosing a
//! renderer, placing a menu, deciding a backdrop and keeping the shortcut
//! registry in step are all presentation, and live here.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::app::UserEvent;
use crate::config::Config;
use crate::control::{self, ControlResponse, ControlServer};
use crate::host::PluginHost;
use crate::logging;
use crate::menu::{self, ClickAction};
use crate::model::has_action;

use crate::present::item::{self as items, ItemHost};
use crate::theme::Theme;
use crate::tray;

/// the actions.
enum RichMenu {
    Here(Box<crate::webview::MenuPopup>),
    /// A menu process, ended to close the menu.
    #[cfg(all(feature = "webview", target_os = "linux"))]
    Process(control::MenuProcess),
}

impl RichMenu {
    fn window_id(&self) -> Option<tao::window::WindowId> {
        match self {
            Self::Here(popup) => Some(popup.window.id()),
            #[cfg(all(feature = "webview", target_os = "linux"))]
            Self::Process(_) => None,
        }
    }

    fn is_visible(&mut self) -> bool {
        match self {
            Self::Here(popup) => popup.is_visible(),
            #[cfg(all(feature = "webview", target_os = "linux"))]
            Self::Process(process) => process.is_running(),
        }
    }

    /// Whether the same menu can present itself again after closing. A tao
    /// popup is reused; a menu process is gone once it is ended.
    fn reusable(&self) -> bool {
        match self {
            Self::Here(_) => true,
            #[cfg(all(feature = "webview", target_os = "linux"))]
            Self::Process(_) => false,
        }
    }

    fn hide(&mut self) {
        match self {
            Self::Here(popup) => popup.hide(),
            #[cfg(all(feature = "webview", target_os = "linux"))]
            Self::Process(process) => process.kill(),
        }
    }

    fn focus(&self) {
        match self {
            Self::Here(popup) => popup.window.set_focus(),
            #[cfg(all(feature = "webview", target_os = "linux"))]
            Self::Process(_) => {}
        }
    }
}

/// How long after a menu is presented a focus loss is treated as our own
/// window mapping rather than the user clicking elsewhere.
const FOCUS_GUARD: Duration = Duration::from_millis(400);

/// Every surface this process draws for the plugins it watches.
pub struct Presentation {
    // ---- tray items ----
    trays: Vec<Option<Box<dyn crate::present::item::Item>>>,
    app_tray: Option<Box<dyn crate::present::item::Item>>,
    /// Dispatch ids of every built menu.
    actions: HashMap<String, ClickAction>,
    /// Rendered content hash per plugin, so an unchanged menu is not replaced.
    menu_signatures: Vec<u64>,
    /// What drew each plugin's menu last, for the page to explain.
    renderings: Vec<Option<crate::control::Rendering>>,
    /// Content a plugin menu waits to show, with the signature it was built
    /// from; installed when the menu is about to be presented.
    pending_menus: Vec<Option<(u64, menu::MenuModel)>>,
    /// Same for the app tray menu.
    pending_app_menu: Option<u64>,
    app_menu_key: Option<u64>,
    /// `shortcut=` values per plugin menu, as built.
    shortcuts: Vec<BTreeMap<String, crate::hotkey::Shortcut>>,
    /// Platform shortcut registrations; `None` when the platform cannot
    /// provide them.
    hotkeys: Option<Box<dyn crate::platform::seams::HotkeyHost>>,
    /// Plugins whose menu open started a `refreshOnOpen` run; that run's
    /// completion presents the menu. The click anchor is kept for that, `None`
    /// when the host anchors the menu itself.
    pending_menu_open: HashMap<usize, Option<crate::webview::Anchor>>,
    // ---- menus and windows ----
    /// Open `webview=true` documents, keyed by plugin id.
    documents: HashMap<String, crate::webview::Document>,
    /// The configuration window, when it is open.
    settings_window: Option<crate::webview::SettingsWindow>,
    /// Open rich-menu popups, keyed by plugin index.
    menu_popups: HashMap<usize, RichMenu>,
    /// The page anchor each menu process was started with.
    menu_anchors: HashMap<usize, menu::html::MenuAnchor>,
    /// The monitor factor the open menus were anchored with.
    monitor_factor: f64,
    /// The spec file each menu process was started from.
    menu_specs: HashMap<usize, PathBuf>,
    /// Plugins whose popup could not be created; they keep the native menu.
    rich_menu_failures: HashSet<usize>,
    /// Plugins whose native menu could not be built, so the rich renderer is
    /// tried instead.
    native_menu_failures: HashSet<usize>,
    /// Plugins whose webview failure was already logged.
    logged_webview_errors: HashSet<String>,
    /// Until each menu's instant, a focus loss is our own window mapping.
    focus_guards: HashMap<usize, Instant>,
    /// The screen behind the menu, grabbed through the desktop portal when the
    /// session forbids reading it directly.
    backdrop_cache: crate::portal::Cache,
    /// The whole desktop in physical pixels, which is what a grab covers.
    desktop: crate::portal::Rect,
    // ---- context ----
    /// The configuration the presenter draws with: a copy, adopted whenever it
    /// changes, so a call never has to borrow the store.
    config: Config,
    theme: Theme,
    scale: f32,
    monitor_scale: f64,
    sink: crate::events::Shared,
    tray_events: tray::Sink,
    activate: tray::Activate,
    /// Where tray items come from: the platform's toolkit in the program, a
    /// recorder in a test.
    item_host: Box<dyn ItemHost>,
}

impl Presentation {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: &Config,
        theme: Theme,
        scale: f32,
        monitor_scale: f64,
        sink: crate::events::Shared,
        tray_events: tray::Sink,
        activate: tray::Activate,
        desktop: crate::portal::Rect,
    ) -> Self {
        Self::with_items(
            config,
            theme,
            scale,
            monitor_scale,
            sink,
            tray_events,
            activate,
            desktop,
            Box::new(items::items()),
        )
    }

    /// A presentation whose items come from `host`, which is what lets a test
    /// see what would have been drawn without a toolkit or a session.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn with_items(
        config: &Config,
        theme: Theme,
        scale: f32,
        monitor_scale: f64,
        sink: crate::events::Shared,
        tray_events: tray::Sink,
        activate: tray::Activate,
        desktop: crate::portal::Rect,
        item_host: Box<dyn ItemHost>,
    ) -> Self {
        let hotkey_proxy = sink.clone();
        Self {
            trays: Vec::new(),
            app_tray: None,
            actions: HashMap::new(),
            menu_signatures: Vec::new(),
            renderings: Vec::new(),
            pending_menus: Vec::new(),
            pending_app_menu: None,
            app_menu_key: None,
            shortcuts: Vec::new(),
            hotkeys: crate::platform::hotkeys(move |chord: &str| {
                let _ = hotkey_proxy.send_event(UserEvent::PortalShortcut(chord.to_string()));
            }),
            pending_menu_open: HashMap::new(),
            documents: HashMap::new(),
            settings_window: None,
            menu_popups: HashMap::new(),
            menu_anchors: HashMap::new(),
            monitor_factor: 1.0,
            menu_specs: HashMap::new(),
            rich_menu_failures: HashSet::new(),
            native_menu_failures: HashSet::new(),
            logged_webview_errors: HashSet::new(),
            focus_guards: HashMap::new(),
            backdrop_cache: crate::portal::Cache::new(),
            desktop,
            config: config.clone(),
            theme,
            scale,
            monitor_scale,
            sink,
            tray_events,
            activate,
            item_host,
        }
    }

    /// A document's window: apply the zoom its page asked for.
    pub fn apply_document_zoom(&mut self, plugin: &str) {
        if let Some(document) = self.documents.get(plugin) {
            crate::webview::apply_zoom(document);
        }
    }

    /// A menu process ended on its own: drop the entry so the next click can
    /// open a new one.
    pub fn forget_dead_menu_process(&mut self, host: &PluginHost, plugin: &str) {
        let Some(index) = host
            .plugins()
            .iter()
            .position(|state| state.plugin.id == plugin)
        else {
            return;
        };
        let stale = self
            .menu_popups
            .get_mut(&index)
            .is_some_and(|menu| !menu.reusable() && !menu.is_visible());
        if stale {
            self.menu_popups.remove(&index);
            if let Some(spec) = self.menu_specs.remove(&index) {
                let _ = std::fs::remove_file(spec);
            }
        }
    }

    /// A menu process that could not open its window: latch the native menu for
    /// this plugin for the rest of the run.
    pub fn menu_process_failed(&mut self, host: &PluginHost, plugin: &str) {
        let Some(index) = host
            .plugins()
            .iter()
            .position(|state| state.plugin.id == plugin)
        else {
            return;
        };
        if let Some(menu) = self.menu_popups.remove(&index) {
            drop(menu);
        }
        if let Some(spec) = self.menu_specs.remove(&index) {
            let _ = std::fs::remove_file(spec);
        }
        if self.rich_menu_failures.insert(index) {
            crate::logging::plugin_log(
                plugin,
                log::Level::Warn,
                format_args!(
                    "the rich menu could not open here; the native menu is used from now on"
                ),
            );
            self.show_native_menu(host, true, index);
        } else {
            log::warn!("no menu could be shown for {plugin}");
        }
    }

    /// Whether this plugin's rich menu failed here before.
    pub fn rich_menu_failed(&self, index: usize) -> bool {
        self.rich_menu_failures.contains(&index)
    }

    /// Whether a popup is open for this plugin.
    pub fn has_popup(&self, index: usize) -> bool {
        self.menu_popups.contains_key(&index)
    }

    /// Present a plugin's menu at the tray icon's own anchor, without a click.
    ///
    /// The control server is what a menu process needs on Linux (it fetches the
    /// rows and reports the chosen one), so it is passed through rather than
    /// dropped: without it the caller falls back to a native menu nobody shows.
    pub fn present_menu_at_icon(
        &mut self,
        host: &PluginHost,
        control: Option<&ControlServer>,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        index: usize,
    ) {
        let control_available = control.is_some();
        let Some(model) = self.menu_model(host, control_available, index) else {
            return;
        };
        let anchor = self.anchor(index, None);
        self.show_rich_menu(
            host,
            control,
            control_available,
            target,
            index,
            &model,
            anchor,
        );
    }

    /// A plugin's menu model, for a caller that needs the rows (the control
    /// server's menu requests).
    pub fn model(
        &self,
        host: &PluginHost,
        control_available: bool,
        index: usize,
    ) -> Option<menu::MenuModel> {
        self.menu_model(host, control_available, index)
    }

    /// The page anchor the menu process for `index` was started with.
    pub fn menu_anchor(&self, index: usize) -> Option<menu::html::MenuAnchor> {
        self.menu_anchors.get(&index).copied()
    }

    /// The monitor factor the open menus were anchored with.
    pub fn monitor_factor(&self) -> f64 {
        self.monitor_factor
    }

    /// Whether a screen picture is already in hand.
    pub fn backdrop_ready(&self) -> bool {
        self.backdrop_cache.ready()
    }

    /// Wait, bounded, for the screen picture a menu is about to paint.
    pub fn wait_backdrop(&mut self, budget: Duration) -> bool {
        self.backdrop_cache.wait_ready(budget)
    }

    /// The backdrop picture for `monitor`, as the menu page takes it.
    pub fn backdrop_uri(&self, monitor: (f64, f64, f64, f64), width: u32) -> Option<String> {
        self.backdrop_cache.uri(monitor, width)
    }

    /// Take the desktop the next grab covers.
    ///
    /// Monitors are added and removed while the tray runs, so a presentation
    /// never keeps the rectangle startup happened to see.
    pub fn set_desktop(&mut self, desktop: crate::portal::Rect) {
        self.desktop = desktop;
    }

    /// The desktop the last grab was asked for. The presentation tests that
    /// check it are Linux-only, so the accessor is too.
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn desktop(&self) -> crate::portal::Rect {
        self.desktop
    }

    /// Take the screen picture the next menu will paint, unless one is not
    /// wanted: a grab that includes our own menu would paint it under the next
    /// one.
    pub fn refresh_backdrop(&mut self) {
        if self.wants_screen_picture() {
            self.backdrop_cache.refresh(self.desktop);
        }
    }

    /// The click path of a platform whose host does not present menus: a
    /// plugin menu opens at the click when the rich renderer draws it.
    #[cfg(target_os = "linux")]
    pub fn click_menu(
        &mut self,
        host: &PluginHost,
        control: Option<&ControlServer>,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        index: usize,
        click: (f64, f64),
    ) {
        let control_available = control.is_some();
        let Some(model) = self.menu_model(host, control_available, index) else {
            return;
        };
        if self.rich_renders(index, &model) {
            let anchor = crate::webview::Anchor::Click(click);
            self.show_rich_menu(
                host,
                control,
                control_available,
                target,
                index,
                &model,
                anchor,
            );
        }
    }

    /// Adopt a changed configuration; the caller rebuilds what shows it.
    pub fn set_config(&mut self, config: &Config) {
        self.config = config.clone();
    }

    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn monitor_scale(&self) -> f64 {
        self.monitor_scale
    }

    /// Adopt a new theme; the caller rebuilds what shows it.
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Adopt a new scale, from the settings page's `tray_scale`.
    pub fn set_scale(&mut self, scale: f32, monitor_scale: f64) {
        self.scale = scale;
        self.monitor_scale = monitor_scale;
    }

    /// The renderer decision the page shows for each plugin.
    pub fn renderings(&self) -> &[Option<crate::control::Rendering>] {
        &self.renderings
    }

    /// Take the anchor a click recorded for the menu its run will present.
    pub fn take_menu_click(&mut self, index: usize) -> Option<Option<crate::webview::Anchor>> {
        self.pending_menu_open.remove(&index)
    }

    /// Record that the menu for `index` opens when its run finishes; `false`
    /// when a run is already waiting for that.
    pub fn expect_menu_open(
        &mut self,
        index: usize,
        anchor: Option<crate::webview::Anchor>,
    ) -> bool {
        self.pending_menu_open.insert(index, anchor).is_none()
    }

    pub fn is_menu_open(&mut self, index: usize) -> bool {
        self.menu_is_visible(index)
    }

    /// The dispatch id a menu activation names.
    pub fn action(&self, id: &str) -> Option<ClickAction> {
        self.actions.get(id).cloned()
    }

    /// The action id a registered global shortcut resolves to.
    pub fn action_for(&self, id: u32) -> Option<String> {
        self.hotkeys
            .as_ref()
            .and_then(|registry| registry.action_for(id))
    }

    /// The action id a shortcut chord resolves to.
    pub fn action_for_chord(&self, chord: &str) -> Option<String> {
        self.hotkeys
            .as_ref()
            .and_then(|registry| registry.action_for_chord(chord))
    }

    /// Forget everything a discovery invalidated: the plugin set changed.
    pub fn reset(&mut self) {
        self.trays.clear();
        self.app_tray = None;
        self.actions.clear();
        self.pending_menu_open.clear();
        self.app_menu_key = None;
        self.close_webviews();
        self.rich_menu_failures.clear();
        self.native_menu_failures.clear();
        self.menu_signatures.clear();
        self.renderings.clear();
        self.pending_menus.clear();
        self.shortcuts.clear();
    }

    /// Re-render everything after the scale changed.
    pub fn rescale(&mut self, host: &PluginHost, control_available: bool) {
        for index in 0..host.plugins().len() {
            if let Some(slot) = self.menu_signatures.get_mut(index) {
                *slot = 0;
            }
            self.update_tray(host, index);
        }
        for index in self.menu_popups.keys().copied().collect::<Vec<_>>() {
            self.close_menu(index);
        }
        self.app_tray = None;
        self.app_menu_key = None;
        self.update_app_tray(host, control_available);
    }

    /// A theme or translations change: rebuild every menu and icon.
    pub fn repaint(&mut self, host: &PluginHost, control_available: bool) {
        for index in 0..host.plugins().len() {
            self.rebuild_menu(host, control_available, index);
            self.update_tray(host, index);
        }
        self.update_app_tray(host, control_available);
    }

    /// Build a menu and tray icon for every plugin state.
    pub fn build_trays(&mut self, host: &PluginHost, control_available: bool) {
        self.trays = (0..host.plugins().len()).map(|_| None).collect();
        self.menu_signatures = vec![0; host.plugins().len()];
        self.renderings = (0..host.plugins().len()).map(|_| None).collect();
        self.pending_menus = (0..host.plugins().len()).map(|_| None).collect();
        self.pending_app_menu = None;
        self.shortcuts = vec![std::collections::BTreeMap::new(); host.plugins().len()];
        for index in 0..host.plugins().len() {
            let signature = self.menu_signature(host, control_available, index);
            match menu::model(
                index,
                host.plugins(),
                host.disabled(),
                control_available,
                self.theme,
                self.scale,
                crate::tray::compact_items(&self.config),
            ) {
                Ok(model) => self.install_model(host, index, signature, model),
                Err(e) => logging::plugin_log(
                    &host.plugins()[index].plugin.id,
                    log::Level::Warn,
                    format_args!("cannot build menu: {e}"),
                ),
            }
        }
        // A build that failed for every plugin still drops their chords.
        self.sync_hotkeys();
        self.update_app_tray(host, control_available);
    }

    fn build_app_menu(
        &mut self,
        host: &PluginHost,
        control_available: bool,
    ) -> Option<crate::menu::BuiltMenu> {
        match menu::build_app_menu(
            host.plugins(),
            host.disabled(),
            control_available,
            self.theme,
            self.scale,
        ) {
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

    fn any_plugin_tray_visible(&self, host: &PluginHost) -> bool {
        host.plugins().iter().enumerate().any(|(index, _state)| {
            self.trays
                .get(index)
                .and_then(Option::as_ref)
                .is_some_and(|tray| tray.visible())
        })
    }

    fn app_menu_signature(&self, host: &PluginHost, control_available: bool) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.config.always_show_app_tray.hash(&mut hasher);
        control_available.hash(&mut hasher);
        host.plugins().len().hash(&mut hasher);
        for state in host.plugins() {
            state.plugin.id.hash(&mut hasher);
            state.plugin.name().hash(&mut hasher);
            // The app menu shows every plugin's state, so one plugin's failure
            // changes the menu the others do not touch.
            state.error().is_some().hash(&mut hasher);
            state
                .output
                .as_ref()
                .is_none_or(|output| output.diagnostics.is_empty())
                .hash(&mut hasher);
        }
        for plugin in host.disabled() {
            plugin.name.hash(&mut hasher);
            plugin.path.hash(&mut hasher);
        }
        hasher.finish()
    }

    pub fn update_app_tray(&mut self, host: &PluginHost, control_available: bool) {
        let should_show = self.config.always_show_app_tray || !self.any_plugin_tray_visible(host);
        if !should_show {
            if let Some(tray) = &self.app_tray {
                tray.set_visible(false);
            }
            return;
        }
        let signature = self.app_menu_signature(host, control_available);
        if self.app_tray.is_none() {
            let Some(menu) = self.build_app_menu(host, control_available) else {
                return;
            };
            self.app_tray = self.item_host.create_app(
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
                let Some(menu) = self.build_app_menu(host, control_available) else {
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
    pub fn rebuild_menu(&mut self, host: &PluginHost, control_available: bool, index: usize) {
        if index >= host.plugins().len() {
            return;
        }
        let signature = self.menu_signature(host, control_available, index);
        let has_tray = self.trays.get(index).and_then(Option::as_ref).is_some();
        if has_tray && self.menu_signatures.get(index) == Some(&signature) {
            return;
        }
        if tray::PRESENT_MENUS_OURSELVES {
            // The native menu waits for the click that presents it, but its
            // actions and global shortcuts must work without the menu ever
            // having been opened.
            let Some(model) = self.menu_model(host, control_available, index) else {
                return;
            };
            self.record_menu_actions(host, index, &model);
            if self.menu_popups.contains_key(&index) {
                self.update_rich_menu(index, &model);
            }
            self.pending_menus[index] = Some((signature, model));
            return;
        }
        let Some(model) = self.menu_model(host, control_available, index) else {
            return;
        };
        if self.menu_popups.contains_key(&index) {
            self.update_rich_menu(index, &model);
        }
        self.install_model(host, index, signature, model);
    }

    fn log_menu_build_failure(&self, host: &PluginHost, index: usize) {
        if let Some(state) = host.plugins().get(index) {
            logging::plugin_log(
                &state.plugin.id,
                log::Level::Warn,
                format_args!("cannot build menu"),
            );
        }
    }

    /// Keep the dispatch map and the global shortcuts in step with the menu a
    /// model describes.
    fn record_menu_actions(&mut self, host: &PluginHost, index: usize, model: &menu::MenuModel) {
        let prefix = host.plugins()[index].plugin.id.fnv8();
        self.actions.retain(|id, _| !id.starts_with(&prefix));
        self.actions.extend(model.actions.clone());
        if let Some(slot) = self.shortcuts.get_mut(index) {
            *slot = model.shortcuts.clone();
        }
        self.sync_hotkeys();
    }

    /// Turn a model into native widgets and record its signature.
    fn install_model(
        &mut self,
        host: &PluginHost,
        index: usize,
        signature: u64,
        model: menu::MenuModel,
    ) {
        if index >= host.plugins().len() {
            return;
        }
        self.record_menu_actions(host, index, &model);
        if let Some(slot) = self.menu_signatures.get_mut(index) {
            *slot = signature;
        }
        let attach_menu = !self.rich_owns_menu(index, &model);
        let (rich, reason) = self.renderer_choice(index, Some(&model));
        let renderer = if rich { "rich" } else { "native" };
        let changed = self
            .renderings
            .get(index)
            .and_then(Option::as_ref)
            .is_none_or(|current| current.renderer != renderer || current.reason != reason);
        if changed {
            // One line per change, so a reader can copy the decision out of the
            // Logs tab instead of the page: which renderer, and what decided it.
            logging::plugin_log(
                &host.plugins()[index].plugin.id,
                log::Level::Info,
                format_args!("menu renderer: {renderer} ({reason})"),
            );
        }
        if let Some(slot) = self.renderings.get_mut(index) {
            *slot = Some(control::Rendering {
                renderer: renderer.to_string(),
                reason: reason.to_string(),
            });
        }
        let built = match menu::to_native(model) {
            Ok(built) => built,
            Err(e) => {
                self.log_menu_build_failure(host, index);
                // A native menu that cannot be built is the one failure the
                // renderer can react to: try the rich one instead, once.
                if attach_menu
                    && !self.native_menu_failures.contains(&index)
                    && !self.rich_menu_failures.contains(&index)
                {
                    self.native_menu_failures.insert(index);
                    logging::plugin_log(
                        &host.plugins()[index].plugin.id,
                        log::Level::Warn,
                        format_args!(
                            "cannot build the native menu ({e}); the rich renderer draws it instead"
                        ),
                    );
                }
                return;
            }
        };
        if let Some(tray) = self.trays.get(index).and_then(Option::as_ref) {
            if attach_menu {
                tray.set_menu(Some(built));
            } else {
                tray.set_menu(None);
            }
            self.apply_click_policy(host, index, tray.as_ref());
        } else {
            let tray = self.item_host.create(
                items::ItemRequest {
                    state: &host.plugins()[index],
                    theme: self.theme,
                    scale: self.scale,
                    presentation: tray::Presentation {
                        compact: crate::tray::compact_items(&self.config),
                        attach_menu,
                    },
                    events: &self.tray_events,
                    activate: &self.activate,
                },
                built,
            );
            if let Some(tray) = &tray {
                self.apply_click_policy(host, index, tray.as_ref());
            }
            self.trays[index] = tray;
        }
        log::debug!("menu rebuilt for {}", host.plugins()[index].plugin.name());
    }

    #[cfg(not(target_os = "linux"))]
    fn apply_pending_menu(&mut self, host: &PluginHost, index: usize) {
        let Some((signature, model)) = self.pending_menus.get_mut(index).and_then(Option::take)
        else {
            return;
        };
        self.install_model(host, index, signature, model);
    }

    /// Build a plugin's menu model, reporting a failure once per plugin.
    fn menu_model(
        &self,
        host: &PluginHost,
        control_available: bool,
        index: usize,
    ) -> Option<menu::MenuModel> {
        match menu::model(
            index,
            host.plugins(),
            host.disabled(),
            control_available,
            self.theme,
            self.scale,
            crate::tray::compact_items(&self.config),
        ) {
            Ok(model) => Some(model),
            Err(e) => {
                self.log_menu_build_failure(host, index);
                log::debug!("cannot build menu for {index}: {e}");
                None
            }
        }
    }

    /// True when this plugin's menu must be drawn by the rich renderer.
    fn rich_renders(&self, index: usize, model: &menu::MenuModel) -> bool {
        self.renderer_choice(index, Some(model)).0
    }

    /// Which renderer draws this plugin's menu, and why.
    ///
    /// One function answers both what the tray does and what the page shows, so
    /// the explanation cannot drift from the behaviour.
    fn renderer_choice(
        &self,
        index: usize,
        model: Option<&menu::MenuModel>,
    ) -> (bool, &'static str) {
        let Some(model) = model else {
            return (false, "the menu cannot be built");
        };
        menu::renderer_choice(
            &self.config.menu_renderer,
            crate::webview::rich_unavailable_reason(),
            self.rich_menu_failures.contains(&index),
            self.native_menu_failures.contains(&index),
            model.needs_rich(),
        )
    }

    /// True where the popup replaces the native menu entirely (Linux X11): the
    /// tray icon then gets no native menu at all.
    fn rich_owns_menu(&self, index: usize, model: &menu::MenuModel) -> bool {
        crate::present::select::capabilities().rich_replaces_native_menu()
            && self.rich_renders(index, model)
    }

    /// Where a plugin's menu belongs: under its tray icon when the platform
    /// reports one, else at the click the caller holds.
    fn anchor(&self, index: usize, click: Option<(f64, f64)>) -> crate::webview::Anchor {
        if let Some(rect) = self
            .trays
            .get(index)
            .and_then(Option::as_ref)
            .and_then(|tray| tray.rect())
        {
            return crate::webview::Anchor::Tray(rect);
        }
        crate::webview::Anchor::Click(click.unwrap_or((0.0, 0.0)))
    }

    /// How the menu shows the desktop behind it.
    ///
    /// Transparency is native on macOS and Windows; on Linux it needs a
    /// compositing manager and could not be verified here, so `auto` grabs the
    /// screen instead — but only where a grab is possible at all.
    ///
    /// A Wayland session forbids reading another window's pixels, so there the
    /// menu is transparent rather than painted with a failed grab.
    fn backdrop(&self) -> crate::webview::Backdrop {
        use crate::webview::Backdrop;
        match self.config.menu_backdrop.as_str() {
            "screenshot" => {
                if crate::webview::screen_grab_possible() {
                    Backdrop::Screenshot
                } else {
                    // A Wayland screen is read by the menu process through the
                    // portal; this window cannot hold that permission, so a
                    // menu drawn here keeps the live desktop instead.
                    log::debug!(
                        "menu_backdrop = screenshot cannot read this screen here; the window stays transparent"
                    );
                    Backdrop::Transparent
                }
            }
            "transparent" => Backdrop::Transparent,
            _ if crate::present::select::capabilities().backdrop_needs_picture
                && crate::webview::screen_grab_possible() =>
            {
                Backdrop::Screenshot
            }
            _ => Backdrop::Transparent,
        }
    }

    /// The monitor an anchor is on, and its scale factor.
    ///
    /// `host_device_pixels` says which frame the anchor is in: the macOS and
    /// Windows tray reports device pixels, so the monitor rectangles are
    /// compared as they are; a logical host is compared in each monitor's own
    /// logical frame, because a physical rectangle would never match a point on
    /// a scaled secondary display.
    fn monitor_for(
        &self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        anchor: crate::webview::Anchor,
        host_device_pixels: bool,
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
                let ((x, y, width, height), factor) = rect(monitor);
                if host_device_pixels {
                    // Both frames are physical, so no conversion is involved —
                    // and a device point compared against a logical rectangle
                    // would land on the neighbouring display.
                    return point.0 >= x
                        && point.0 <= x + width
                        && point.1 >= y
                        && point.1 <= y + height;
                }
                let factor = factor.max(0.1);
                let (x, y, width, height) =
                    (x / factor, y / factor, width / factor, height / factor);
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

    #[cfg(not(target_os = "linux"))]
    pub fn present_menu(
        &mut self,
        host: &PluginHost,
        control: Option<&ControlServer>,
        control_available: bool,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        index: usize,
        click: Option<(f64, f64)>,
    ) {
        let Some(model) = self.menu_model(host, control_available, index) else {
            return;
        };
        if self.rich_renders(index, &model) {
            let anchor = self.anchor(index, click);
            self.show_rich_menu(
                host,
                control,
                control_available,
                target,
                index,
                &model,
                anchor,
            );
            return;
        }
        self.apply_pending_menu(host, index);
        if let Some(Some(tray)) = self.trays.get(index) {
            tray.show_menu();
        }
    }

    /// Create or update the transparent menu surface for `index`.
    #[cfg_attr(
        not(all(feature = "webview", target_os = "linux")),
        allow(unused_variables)
    )]
    #[allow(clippy::too_many_arguments)]
    fn show_rich_menu(
        &mut self,
        host: &PluginHost,
        control: Option<&ControlServer>,
        control_available: bool,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        index: usize,
        model: &menu::MenuModel,
        anchor: crate::webview::Anchor,
    ) {
        // The macOS/Windows tray reports device pixels; a Linux StatusNotifier
        // host reports logical ones, including for the in-process X11 popup this
        // page is drawn in there.
        let device_pixels = !cfg!(all(feature = "webview", target_os = "linux"));
        let (monitor, factor) = self.monitor_for(target, anchor, device_pixels);
        let hide_empty_column = self.config.hide_empty_icon_column;
        if self.menu_popups.contains_key(&index) {
            // A menu process follows its plugin's output itself, so there is
            // nothing to push to it.
            if let Some(RichMenu::Here(popup)) = self.menu_popups.get_mut(&index) {
                let rows =
                    menu::html::body(&model.nodes, self.theme, self.scale, hide_empty_column);
                let dark = self.theme.is_dark();
                let page_anchor =
                    crate::app::page_anchor(anchor, monitor, factor, device_pixels, false);
                if let Err(e) = popup.set_rows(&rows, dark) {
                    log::warn!("cannot update the rich menu: {e}");
                }
                // The desktop has moved on since this window was created: its
                // picture is taken per open, not per window.
                if popup.backdrop == crate::webview::Backdrop::Screenshot {
                    if let Some(script) =
                        crate::webview::fresh_backdrop_script(monitor, self.monitor_factor)
                    {
                        popup.refresh_backdrop(&script);
                    }
                }
                popup.present(monitor, factor, page_anchor);
            }
            self.guard_focus(index);
            self.record_presentation(host, control_available, index, model);
            return;
        }
        #[cfg(all(feature = "webview", target_os = "linux"))]
        if crate::webview::rich_menu_in_process() {
            // The tray draws it.
        } else {
            return self.show_menu_process(host, control, index, model, anchor, monitor, factor);
        }
        let plugin = host.plugins()[index].plugin.clone();
        // The in-process popup is a GTK window whose page is laid out in
        // logical pixels, like the Wayland surfaces. Its tray reports device
        // pixels on macOS and Windows, which is where this function is used.
        self.monitor_factor = factor;
        let page_anchor = crate::app::page_anchor(anchor, monitor, factor, true, false);
        // Decided before the window exists: the grab cannot show the menu, and
        // the page, the window mode and the picture behind the panels agree.
        let plan = crate::webview::plan_backdrop(self.backdrop(), monitor, factor);
        // Only an X11 window loses what it did not just repaint.
        let damage = crate::webview::x11_damage_needed();
        log::debug!(
            "in-process menu page: {:?}, opaque {}, damage {damage}",
            plan.backdrop,
            !plan.transparent
        );
        let html = menu::html::document(
            &plugin,
            &model.nodes,
            page_anchor,
            self.theme,
            self.scale,
            self.config.menu_scale,
            // Where the window is not transparent the page carries the picture
            // of the screen, so it needs no background of its own.
            !plan.transparent,
            crate::webview::system_font_px(),
            damage,
            self.config.menu_shadow_enabled(),
            self.config.hide_empty_icon_column,
        );
        let spec = crate::webview::PopupSpec {
            plugin: &plugin,
            html,
            monitor,
            factor,
            plan,
            devtools: self.config.webview_devtools,
        };
        match crate::webview::show_popup(target, self.sink.clone(), spec) {
            Ok(popup) => {
                self.menu_popups
                    .insert(index, RichMenu::Here(Box::new(popup)));
                self.guard_focus(index);
                self.record_presentation(host, control_available, index, model);
            }
            Err(e) => {
                if self.rich_menu_failures.insert(index) {
                    logging::plugin_log(
                        &plugin.id,
                        log::Level::Warn,
                        format_args!("cannot open the rich menu: {e}; using the native menu"),
                    );
                }
                self.show_native_menu(host, control_available, index);
            }
        }
    }

    #[cfg(all(feature = "webview", target_os = "linux"))]
    #[cfg(all(feature = "webview", target_os = "linux"))]
    #[allow(clippy::too_many_arguments)]
    fn show_menu_process(
        &mut self,
        host: &PluginHost,
        control: Option<&ControlServer>,
        index: usize,
        model: &menu::MenuModel,
        anchor: crate::webview::Anchor,
        monitor: (f64, f64, f64, f64),
        factor: f64,
    ) {
        let plugin = host.plugins()[index].plugin.clone();
        // The control server is the same fact the rest of the presenter calls
        // `control_available`; this function only receives its handle.
        let control_available = control.is_some();
        let Some(server) = control else {
            self.show_native_menu(host, control_available, index);
            return;
        };
        // `auto` on a Wayland session means the layer shell, which the menu
        // process downgrades to a fullscreen window when the compositor has
        // none. An explicit `x11` is passed through even with no `DISPLAY`
        // here: a tray started over ssh inherits none while the session still
        // has XWayland, so the menu process looks for that display itself and
        // falls back to the Wayland surfaces if it cannot open a window.
        let surface = match self.config.menu_surface.as_str() {
            "auto" => "layer-shell".to_string(),
            other => other.to_string(),
        };
        // An X11 surface lays the page out in device pixels, so the anchor is
        // converted into them; a Wayland surface lays out in logical pixels,
        // which is what the tray host reports.
        let page_anchor = crate::app::page_anchor(anchor, monitor, factor, false, false);
        self.menu_anchors.insert(index, page_anchor);
        self.monitor_factor = factor;
        let spec = control::MenuWindowSpec {
            endpoint: server.endpoint(),
            plugin: plugin.id.clone(),
            surface: surface.clone(),
            monitor,
            factor,
            devtools: self.config.webview_devtools,
            log_level: self.config.log_level.clone(),
            backdrop: self.config.menu_backdrop.clone(),
            // A Wayland session always composites; an X11 session does with a
            // compositing manager, which the toolkit answers.
            composited: crate::webview::screen_composited(),
            fix_resolution: false,
        };
        let path = control::menu_spec_path(u64::from(std::process::id()) * 64 + index as u64);
        let written = serde_json::to_vec(&spec)
            .map_err(|e| format!("cannot encode the menu: {e}"))
            .and_then(|body| {
                if let Some(parent) = path.parent() {
                    let _ = crate::fsutil::create_private_dir(parent);
                }
                crate::fsutil::write_private(&path, &body).map_err(|e| format!("{e}"))
            });
        if let Err(message) = written {
            logging::plugin_log(
                &plugin.id,
                log::Level::Warn,
                format_args!("cannot write the menu spec: {message}"),
            );
            self.show_native_menu(host, control_available, index);
            return;
        }
        match control::MenuProcess::start(
            &path,
            surface == "x11",
            self.sink.clone(),
            plugin.id.clone(),
        ) {
            Ok(process) => {
                self.menu_specs.insert(index, path);
                self.menu_popups.insert(index, RichMenu::Process(process));
                self.record_presentation(host, control_available, index, model);
            }
            Err(message) => {
                let _ = std::fs::remove_file(&path);
                logging::plugin_log(
                    &plugin.id,
                    log::Level::Warn,
                    format_args!("cannot start the menu process: {message}"),
                );
                self.show_native_menu(host, control_available, index);
            }
        }
    }

    /// Record the menu a rich popup just presented, so a later run with the
    /// same content is skipped instead of rebuilding it.
    fn record_presentation(
        &mut self,
        host: &PluginHost,
        control_available: bool,
        index: usize,
        model: &menu::MenuModel,
    ) {
        self.record_menu_actions(host, index, model);
        let signature = self.menu_signature(host, control_available, index);
        if let Some(slot) = self.menu_signatures.get_mut(index) {
            *slot = signature;
        }
    }

    /// Re-render a *visible* menu from a new model.
    ///
    /// A dismissed menu keeps its rows for the next presentation but stays
    /// dismissed: a plugin that refreshes every second must not reopen it. Open
    /// submenus survive the new model in the in-process popup, whose
    /// `trayscripterSetRows` reopens each panel by id, while the Wayland menu
    /// process replaces the rows with `innerHTML` and closes them.
    fn update_rich_menu(&mut self, index: usize, model: &menu::MenuModel) {
        let dark = self.theme.is_dark();
        let hide_empty_column = self.config.hide_empty_icon_column;
        let Some(RichMenu::Here(popup)) = self.menu_popups.get_mut(&index) else {
            return;
        };
        if !popup.is_visible() {
            return;
        }
        let rows = menu::html::body(&model.nodes, self.theme, self.scale, hide_empty_column);
        if let Err(e) = popup.set_rows(&rows, dark) {
            log::warn!("cannot update the rich menu: {e}");
        }
    }

    /// Present the native menu for a plugin whose popup is unavailable.
    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    fn show_native_menu(&mut self, host: &PluginHost, control_available: bool, index: usize) {
        #[cfg(not(target_os = "linux"))]
        {
            self.apply_pending_menu(host, index);
            if let Some(Some(tray)) = self.trays.get(index) {
                tray.show_menu();
            }
        }
        #[cfg(target_os = "linux")]
        {
            // Give the host a menu to show even though the popup is unavailable.
            let signature = self.menu_signature(host, control_available, index);
            if let Some(model) = self.menu_model(host, control_available, index) {
                self.install_model(host, index, signature, model);
            }
        }
    }

    /// Open a `webview=true` document, honouring `persistentWebView`.
    pub fn open_webview(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        host: &PluginHost,
        plugin_id: crate::plugin::PluginId,
        request: crate::webview::DocumentRequest,
    ) {
        let Some(index) = host.plugins().iter().position(|s| s.plugin.id == plugin_id) else {
            log::debug!("dropping webview request of removed plugin {plugin_id}");
            return;
        };
        let plugin = host.plugins()[index].plugin.clone();
        if plugin.metadata.persistent_web_view {
            if let Some(document) = self.documents.get(plugin_id.as_str()) {
                if document.url == request.url
                    && (document.zoom - request.zoom).abs() < f64::EPSILON
                {
                    document.window.set_visible(true);
                    document.window.set_focus();
                    return;
                }
            }
        }
        self.documents.remove(plugin_id.as_str());
        match crate::webview::create_document(
            target,
            self.sink.clone(),
            &plugin,
            request.clone(),
            self.config.webview_devtools,
        ) {
            Ok(document) => {
                self.documents.insert(plugin_id.to_string(), document);
            }
            Err(e) => {
                if self.logged_webview_errors.insert(plugin_id.to_string()) {
                    logging::plugin_log(
                        &plugin_id,
                        log::Level::Warn,
                        format_args!("cannot open a webview: {e}; opening in the browser"),
                    );
                }
                if let Err(e) = crate::platform::opener().open_url(&request.url) {
                    log::warn!("cannot open {}: {e}", request.url);
                }
            }
        }
    }

    /// Drop every open document and menu.
    pub fn close_webviews(&mut self) {
        self.documents.clear();
        self.close_all_menus();
        self.focus_guards.clear();
    }

    #[cfg(not(target_os = "linux"))]
    fn apply_pending_app_menu(&mut self, host: &PluginHost, control_available: bool) {
        let Some(signature) = self.pending_app_menu.take() else {
            return;
        };
        let Some(menu) = self.build_app_menu(host, control_available) else {
            return;
        };
        if let Some(tray) = &self.app_tray {
            tray.set_menu(Some(menu));
        }
        self.app_menu_key = Some(signature);
        log::debug!("app menu applied on click");
    }

    #[cfg(not(target_os = "linux"))]
    pub fn show_app_menu(&mut self, host: &PluginHost, control_available: bool) {
        self.apply_pending_app_menu(host, control_available);
        if let Some(tray) = &self.app_tray {
            tray.show_menu();
        }
    }

    /// Find the action a `--trigger` argument names.
    ///
    /// An action id is taken as it is; anything else is `"<plugin>:<row
    /// title>"`, where the title only has to be a case-insensitive substring of
    /// the row — the ids are `prefix:hN` and nobody should have to read them.
    pub fn resolve_trigger(
        &self,
        host: &PluginHost,
        control_available: bool,
        query: &str,
    ) -> Option<String> {
        let query = query.trim();
        if self.actions.contains_key(query) {
            return Some(query.to_string());
        }
        let (plugin, title) = query.split_once(':')?;
        let title = title.trim();
        if title.is_empty() {
            return None;
        }
        for (index, state) in host.plugins().iter().enumerate() {
            let named = state.plugin.name().eq_ignore_ascii_case(plugin)
                || state.plugin.id.eq_ignore_ascii_case(plugin);
            if !named {
                continue;
            }
            let Some(model) = self.menu_model(host, control_available, index) else {
                continue;
            };
            if let Some(id) = crate::app::entry_named(&model.nodes, title) {
                return Some(id);
            }
        }
        None
    }

    /// What every completed run does to what the user sees: rebuild the menu,
    /// refresh both tray icons, and open a menu the run was asked to open.
    pub fn settle(
        &mut self,
        host: &PluginHost,
        control: Option<&ControlServer>,
        control_available: bool,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        index: usize,
    ) {
        self.rebuild_menu(host, control_available, index);
        // The `trayscripter` submenu of every other menu names this plugin's new
        // state. The rebuild is signature-guarded, so a menu whose content did
        // not change costs a hash and nothing else.
        for other in 0..host.plugins().len() {
            if other != index {
                self.rebuild_menu(host, control_available, other);
            }
        }
        self.update_tray(host, index);
        self.update_app_tray(host, control_available);
        if let Some(anchor) = self.pending_menu_open.remove(&index) {
            #[cfg(not(target_os = "linux"))]
            {
                let _ = anchor;
                self.present_menu(host, control, control_available, target, index, None);
            }
            // On Linux the app is the only presenter for a rich menu, so the
            // click that asked for a fresh run has to be followed by the menu it
            // asked for; a native menu was presented by the host already.
            #[cfg(target_os = "linux")]
            if let Some((anchor, model)) = anchor.zip(
                self.menu_model(host, control_available, index)
                    .filter(|model| self.rich_renders(index, model)),
            ) {
                self.show_rich_menu(
                    host,
                    control,
                    control_available,
                    target,
                    index,
                    &model,
                    anchor,
                );
            }
        }
    }

    /// The signature of a plugin's menu as it is now, for the control server:
    /// a menu process compares it with the rows it already shows and skips the
    /// rebuild when they agree.
    pub fn menu_signature_for(
        &self,
        host: &PluginHost,
        control_available: bool,
        index: usize,
    ) -> u64 {
        self.menu_signature(host, control_available, index)
    }

    /// The signature of a plugin's menu as it is now.
    fn menu_signature(&self, host: &PluginHost, control_available: bool, index: usize) -> u64 {
        menu::plugin_menu_signature(
            index,
            host.plugins(),
            host.disabled(),
            control_available,
            self.theme,
        )
    }

    /// Reconcile platform shortcut registrations with what the built menus
    /// declare. Later plugins win when two menus use the same chord.
    fn sync_hotkeys(&mut self) {
        let Some(registry) = &mut self.hotkeys else {
            return;
        };
        let mut wanted = std::collections::BTreeMap::new();
        for shortcuts in &self.shortcuts {
            for (shortcut, entry) in shortcuts {
                wanted.insert(crate::hotkey::normalize(shortcut), entry.clone());
            }
        }
        registry.sync(&wanted);
    }

    fn apply_click_policy(
        &self,
        host: &PluginHost,
        index: usize,
        tray: &dyn crate::present::item::Item,
    ) {
        if tray::PRESENT_MENUS_OURSELVES {
            // The click handler presents the menu after installing pending
            // content; an attached menu would be shown by the platform first.
            tray.set_click_policy(false, false);
            return;
        }
        let header_action = host.plugins()[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        let refresh_on_open = host.plugins()[index].plugin.metadata.refresh_on_open;
        let (left, right) = crate::app::click_policy(refresh_on_open, header_action);
        tray.set_click_policy(left, right);
    }

    pub fn update_tray(&mut self, host: &PluginHost, index: usize) {
        if index >= host.plugins().len() {
            return;
        }
        // A plugin whose environment cannot run anything shows no tray item,
        // whatever it last drew: its menu still explains itself, through the
        // app's own item.
        if host.plugins()[index].is_blocked() {
            if let Some(Some(tray)) = self.trays.get_mut(index) {
                tray.set_visible(false);
            }
            return;
        }
        let header_action = host.plugins()[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        let compact = crate::tray::compact_items(&self.config);
        let refresh_on_open = host.plugins()[index].plugin.metadata.refresh_on_open;
        let theme = self.theme;
        let scale = self.scale;
        let (state, trays) = (&host.plugins()[index], &mut self.trays);
        if let Some(Some(tray)) = trays.get_mut(index) {
            tray.update(state, theme, scale, compact);
            if !tray::PRESENT_MENUS_OURSELVES {
                let (left, right) = crate::app::click_policy(refresh_on_open, header_action);
                tray.set_click_policy(left, right);
            }
        }
    }

    fn menu_popup_index_by_window(&self, window_id: tao::window::WindowId) -> Option<usize> {
        self.menu_popups
            .iter()
            .find(|(_, menu)| menu.window_id() == Some(window_id))
            .map(|(index, _)| *index)
    }

    fn document_id_by_window(&self, window_id: tao::window::WindowId) -> Option<String> {
        self.documents
            .iter()
            .find(|(_, document)| document.window.id() == window_id)
            .map(|(id, _)| id.clone())
    }

    /// True when a rich menu is asked to paint the screen behind it.
    ///
    /// `auto` is transparent on a Wayland session, so the portal must not be
    /// asked for a picture nobody uses: on GNOME and KDE that request is a
    /// consent dialog.
    pub fn wants_screen_picture(&self) -> bool {
        self.config.menu_backdrop == "screenshot"
    }

    /// Drop the cached picture when the mode no longer wants one, so a menu
    /// that switches back does not paint a stale screen.
    pub fn forget_stale_backdrop(&mut self) {
        if !self.wants_screen_picture() {
            self.backdrop_cache.forget();
        }
    }

    /// Hide the menu. Its submenus live in the same page, so they go with it.
    pub fn close_menu(&mut self, index: usize) {
        log::debug!("closing menu {index}");
        if let Some(menu) = self.menu_popups.get_mut(&index) {
            menu.hide();
            if !menu.reusable() {
                self.menu_popups.remove(&index);
            }
        }
        // The next menu paints what the screen looks like without one: the grab
        // happens after this menu is gone, or the closing menu is in the picture.
        if self.wants_screen_picture() {
            self.backdrop_cache.refresh(self.desktop);
        }
        if let Some(spec) = self.menu_specs.remove(&index) {
            let _ = std::fs::remove_file(spec);
        }
    }

    /// End every menu, including the processes that draw them.
    pub fn close_all_menus(&mut self) {
        for (_, mut menu) in std::mem::take(&mut self.menu_popups) {
            menu.hide();
        }
        // After every menu is gone, so the grab cannot contain one of them.
        if self.wants_screen_picture() {
            self.backdrop_cache.refresh(self.desktop);
        }
        for (_, spec) in std::mem::take(&mut self.menu_specs) {
            let _ = std::fs::remove_file(spec);
        }
        self.menu_anchors.clear();
    }

    fn menu_is_visible(&mut self, index: usize) -> bool {
        self.menu_popups
            .get_mut(&index)
            .is_some_and(RichMenu::is_visible)
    }

    /// Window bookkeeping: a closed menu goes away, a closed document is
    /// dropped.
    pub fn on_window_event(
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
                    return;
                }
                if self
                    .settings_window
                    .as_ref()
                    .is_some_and(|window| window.id() == Some(window_id))
                {
                    self.settings_window = None;
                    log::debug!("configuration window closed");
                }
            }
            tao::event::WindowEvent::Focused(false) => {
                if let Some(index) = self.menu_popup_index_by_window(window_id) {
                    if self.focus_guarded(index) {
                        // The menu takes the focus itself; a loss right after
                        // it is shown is ours, not the user clicking away.
                        if let Some(menu) = self.menu_popups.get(&index) {
                            menu.focus();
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

    /// Show the configuration page in a window of this process, raising the
    /// open one instead of opening a second.
    pub fn open_settings_at(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        control: Option<&ControlServer>,
        plugin: Option<&str>,
        tab: Option<&str>,
    ) -> ControlResponse {
        let Some(server) = control else {
            return ControlResponse::Error {
                message: "the control server is unavailable; no configuration page to open"
                    .to_string(),
            };
        };
        let deep_link = plugin.is_some() || tab.is_some();
        if let Some(window) = &self.settings_window {
            // An open window is sent to the named place rather than only
            // raised, so a row that reports problems lands on its diagnostics.
            if deep_link {
                match server.settings_url_at(plugin, tab) {
                    Ok(url) => match window.load(&url) {
                        Ok(()) => {
                            window.focus();
                            log::info!("navigated the open configuration window");
                            return ControlResponse::Ok;
                        }
                        Err(message) => log::warn!("cannot navigate the window: {message}"),
                    },
                    Err(message) => return ControlResponse::Error { message },
                }
            }
            window.focus();
            log::info!("raised the open configuration window");
            return ControlResponse::Ok;
        }
        if crate::webview::settings_window_is_separate() {
            // The window runs as its own GTK process — a WebKitGTK view inside
            // the tray's toolkit has taken the whole application down — and it
            // asks for its page URL itself, so no ticket goes on a command line.
            // The place it should open waits in the server for that request.
            if deep_link {
                server.set_page_hint(plugin.unwrap_or_default(), tab.unwrap_or_default());
            }
            return match control::launch_settings_window() {
                Ok(raised) => {
                    if raised {
                        // The raised window keeps its page; the place this
                        // action named is not going to be used.
                        server.clear_page_hint();
                    }
                    ControlResponse::Ok
                }
                Err(message) => ControlResponse::Error { message },
            };
        }
        let url = match server.settings_url_at(plugin, tab) {
            Ok(url) => url,
            Err(message) => return ControlResponse::Error { message },
        };
        match crate::webview::open_settings(target, &url, self.config.webview_devtools) {
            Ok(window) => {
                self.settings_window = Some(window);
                ControlResponse::Ok
            }
            // There is no browser fallback: a page a browser may load needs its
            // credential in a URL, and a URL is readable by every local user
            // through the browser's own command line and history.
            Err(message) => ControlResponse::Error {
                message: format!("cannot open the configuration window: {message}"),
            },
        }
    }

    /// A picture of what a plugin's tray item shows, for the settings page.
    pub fn preview_png(&self, host: &PluginHost, id: &str) -> Result<(Vec<u8>, u32, u32), String> {
        let Some(state) = host.plugins().iter().find(|state| state.plugin.id == id) else {
            return Err(format!("unknown plugin: {id}"));
        };
        let Some(line) = state.current_header() else {
            return Err("no current header".to_string());
        };
        // The preview is what the tray shows: one glyph on a compact item, the
        // line with its text where the item carries a title.
        let compact = crate::tray::compact_items(&self.config);
        let slot = if compact {
            (22.0 * self.scale).round().max(1.0) as u32
        } else {
            (15.0 * self.scale).round().max(1.0) as u32
        };
        let view = crate::present::row(
            line,
            &crate::present::tray_context(
                self.theme,
                self.scale,
                Some(state.plugin.working_dir()),
                slot,
                &state.plugin.id,
            ),
        );
        let image = if compact {
            crate::tray::render::compact_image(&view, self.theme, self.scale)
        } else {
            crate::tray::render::render_line(&view, self.theme, self.scale).map(|r| r.image)
        };
        let image = image.ok_or_else(|| "empty tray line".to_string())?;
        let width = image.width();
        let height = image.height();
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .map_err(|e| format!("cannot encode preview: {e}"))?;
        Ok((bytes, width, height))
    }
}

/// What the presentation tells its items, without a session: the item backend is
/// a recorder, so these tests read the decisions instead of pixels.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::present::item::fake::FakeHost;
    use crate::runner::RunResult;
    use crate::scheduler::RefreshReason;
    use std::sync::Arc;

    /// A sink that drops what it is given; a test reads the items, not the loop.
    struct SilentSink;

    impl crate::events::Sink for SilentSink {
        fn send_event(&self, _event: UserEvent) -> bool {
            true
        }
    }

    /// A plugin directory with one file per `(name, body)`.
    fn plugin_host(dir: &std::path::Path, files: &[(&str, &str)]) -> PluginHost {
        std::fs::create_dir_all(dir).expect("a plugin directory");
        for (name, body) in files {
            std::fs::write(dir.join(name), body).expect("a plugin file");
        }
        let config = crate::config::Config {
            plugin_dirs: vec![dir.to_path_buf()],
            ..crate::config::Config::default()
        };
        PluginHost::new(&config, Theme::Light, Arc::new(|_| {}))
    }

    fn presentation(dir: &std::path::Path, fake: &FakeHost) -> Presentation {
        let config = crate::config::Config {
            plugin_dirs: vec![dir.to_path_buf()],
            ..crate::config::Config::default()
        };
        Presentation::with_items(
            &config,
            Theme::Light,
            2.0,
            2.0,
            Arc::new(SilentSink),
            Arc::new(|_| {}),
            Arc::new(|_| {}),
            (0.0, 0.0, 1920.0, 1080.0),
            Box::new(fake.clone()),
        )
    }

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-present-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Monitors are added and removed while the tray runs; the presentation
    /// adopts the desktop it is told about, so the next grab is of the screens
    /// that are there now.
    #[test]
    fn the_desktop_a_grab_covers_follows_the_session() {
        let dir = temp_dir("desktop");
        let fake = FakeHost::default();
        let mut presentation = presentation(&dir, &fake);
        assert_eq!(presentation.desktop(), (0.0, 0.0, 1920.0, 1080.0));
        presentation.set_desktop((-1280.0, 0.0, 3200.0, 1080.0));
        assert_eq!(presentation.desktop(), (-1280.0, 0.0, 3200.0, 1080.0));
        presentation.set_desktop((0.0, 0.0, 2560.0, 1440.0));
        assert_eq!(presentation.desktop(), (0.0, 0.0, 2560.0, 1440.0));
    }

    /// One item per plugin, each drawn from that plugin's own header.
    #[test]
    fn every_plugin_gets_an_item_with_its_own_text() {
        let dir = temp_dir("items");
        let host = plugin_host(
            &dir,
            &[
                ("first.1m.sh", "#!/bin/sh\necho\n"),
                ("second.1m.sh", "#!/bin/sh\necho\n"),
            ],
        );
        let mut host = host;
        let id = host.plugins()[0].plugin.id.clone();
        let seq = host.plugins()[0].run_seq;
        host.apply_result(
            &id,
            RunResult {
                status: Some(0),
                timed_out: false,
                stdout: "first title\n---\nrow | bash=echo\n".to_string(),
                stderr: String::new(),
                stdout_truncated: false,
            },
            RefreshReason::Manual,
            seq,
            std::time::Instant::now(),
        );
        let fake = FakeHost::default();
        let mut presentation = presentation(&dir, &fake);
        presentation.build_trays(&host, false);
        for index in 0..host.plugins().len() {
            presentation.update_tray(&host, index);
        }
        let log = fake.log.lock().expect("the recorder");
        assert_eq!(log.items.len(), 2, "one item per plugin");
        assert_eq!(
            log.items[0].lock().unwrap().text.as_deref(),
            Some("first title")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A plugin that has never run has nothing to draw, so its item is hidden:
    /// the failure is reported where it can be acted on, not as an error glyph.
    #[test]
    fn a_plugin_with_no_output_has_no_visible_item() {
        let dir = temp_dir("invisible");
        let host = plugin_host(&dir, &[("quiet.1m.sh", "#!/bin/sh\n")]);
        let fake = FakeHost::default();
        let mut presentation = presentation(&dir, &fake);
        presentation.build_trays(&host, false);
        presentation.update_tray(&host, 0);
        let log = fake.log.lock().expect("the recorder");
        let item = log.items[0].lock().unwrap();
        assert!(!item.visible, "no output means no item");
        assert_eq!(item.text, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The app item appears only when no plugin item is on screen, unless the
    /// configuration always asks for it.
    #[test]
    fn the_app_item_follows_the_plugin_items() {
        let dir = temp_dir("app-item");
        let host = plugin_host(&dir, &[("quiet.1m.sh", "#!/bin/sh\n")]);
        let fake = FakeHost::default();
        let mut presentation = presentation(&dir, &fake);
        presentation.build_trays(&host, false);
        let app = fake.log.lock().expect("the recorder").app.clone();
        let app = app.expect("the app item is created when no plugin item shows");
        assert!(app.lock().unwrap().visible, "the app item stands in");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A menu is installed when its signature changes, and not on every poll.
    #[test]
    fn an_unchanged_menu_is_not_reinstalled() {
        let dir = temp_dir("menu-signature");
        let mut host = plugin_host(&dir, &[("one.1m.sh", "#!/bin/sh\n")]);
        let id = host.plugins()[0].plugin.id.clone();
        let seq = host.plugins()[0].run_seq;
        host.apply_result(
            &id,
            RunResult {
                status: Some(0),
                timed_out: false,
                stdout: "title\n---\nrow | bash=echo\n".to_string(),
                stderr: String::new(),
                stdout_truncated: false,
            },
            RefreshReason::Manual,
            seq,
            std::time::Instant::now(),
        );
        let fake = FakeHost::default();
        let mut presentation = presentation(&dir, &fake);
        presentation.build_trays(&host, false);
        let item = fake.log.lock().expect("the recorder").items[0].clone();
        let installed = item.lock().unwrap().installed;
        presentation.rebuild_menu(&host, false, 0);
        presentation.rebuild_menu(&host, false, 0);
        assert_eq!(
            item.lock().unwrap().installed,
            installed,
            "an unchanged menu costs no replacement"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
