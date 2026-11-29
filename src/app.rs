use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tao::event_loop::EventLoopProxy;

use crate::config::Config;
use crate::confirm;

use crate::control::{self, ControlRequest, ControlResponse, ControlServer};
use crate::logging;
use crate::menu::{self, ClickAction};
use crate::model::has_action;
use crate::plugin;
use crate::scheduler::{self, PluginState, RefreshReason};
use crate::theme;
use crate::tray;

mod install;
mod run;
mod scheme;
#[cfg(test)]
mod tests;

pub(crate) use install::{
    body_text, describe_staged, previews, PendingConfirmation, Ready, Remember,
};
pub use run::run;
pub(crate) use scheme::Origin;

pub use crate::events::UserEvent;

/// A sink that drops what it is given, for a test with no loop.
#[cfg(test)]
struct SilentSink;

#[cfg(test)]
impl crate::events::Sink for SilentSink {
    fn send_event(&self, _event: UserEvent) -> bool {
        true
    }
}

/// The tao event loop, as an [`crate::events::Sink`].
///
/// The only place in the program where an event is delivered to tao: the rest
/// reasons about a sink that can also record.
struct EventLoopSink(EventLoopProxy<UserEvent>);

impl crate::events::Sink for EventLoopSink {
    fn send_event(&self, event: UserEvent) -> bool {
        self.0.send_event(event).is_ok()
    }
}

/// The prompt kind a permission request renders as.
fn confirm_kind_of(kind: crate::permission::RequestKind) -> confirm::ConfirmationKind {
    use crate::permission::RequestKind;
    match kind {
        RequestKind::Run => confirm::ConfirmationKind::Run,
        RequestKind::RunWithVariables => confirm::ConfirmationKind::Variables,
        RequestKind::Enable => confirm::ConfirmationKind::Enable,
        RequestKind::Disable => confirm::ConfirmationKind::Disable,
        RequestKind::Toggle => confirm::ConfirmationKind::Toggle,
        RequestKind::RefreshAll => confirm::ConfirmationKind::RefreshAll,
        RequestKind::Notify => confirm::ConfirmationKind::Notify,
        RequestKind::Install => confirm::ConfirmationKind::Install,
        RequestKind::Ephemeral => confirm::ConfirmationKind::Ephemeral,
    }
}

/// The refusal the access level gives this source, or `None` when the command
/// may run. The sentence is what the caller prints and the log records.
fn url_refusal(access: crate::url::Access, origin: Origin) -> Option<String> {
    if access.allows(origin.source()) {
        return None;
    }
    // `off` is the only level that refuses a menu row, so the sentence above is
    // the one a refused `href` gets; the arms below name the other sources.
    Some(match (access, origin) {
        (crate::url::Access::Off, _) => "URL access is off (Settings → URL access)".to_string(),
        (_, Origin::Cli) => {
            "the command line may not run trayscripter:// commands here (Settings → URL access)"
                .to_string()
        }
        (_, Origin::Handler) => {
            "links from other applications may not run trayscripter:// commands here (Settings → URL access)"
                .to_string()
        }
        (_, Origin::Internal) => {
            "a menu row may not run trayscripter:// commands here (Settings → URL access)"
                .to_string()
        }
    })
}

/// The source an ephemeral body came from, so both install kinds share one
/// prompt.
pub(crate) fn source_of(body: crate::url::EphemeralBody) -> crate::url::PluginSource {
    match body {
        crate::url::EphemeralBody::Content(text) => crate::url::PluginSource::Content(text),
        crate::url::EphemeralBody::Url(src) => crate::url::PluginSource::Url(src),
    }
}

/// Why a configuration save did not happen.
pub(crate) enum SaveFailure {
    /// The draft itself: the page lists these beside the fields.
    Problems(crate::config::Audit),
    /// Something the save started and could not finish (autostart, the URL
    /// handler); a sentence for the status line.
    Message(String),
}

pub(crate) struct App {
    pub(crate) store: crate::store::ConfigStore,
    pub(crate) installer: crate::install::Installer,
    pub(crate) plugin_dir_override: Vec<PathBuf>,
    pub(crate) host: crate::host::PluginHost,
    /// Every surface the user sees: trays, menus, windows, shortcuts.
    pub(crate) presentation: crate::present::Presentation,
    pub(crate) control: Option<ControlServer>,
    pub(crate) sink: crate::events::Shared,
    pub(crate) last_cycle: Instant,
    pub(crate) last_theme_poll: Instant,
    pub(crate) action_registry: Arc<menu::action::ActionRegistry>,
    /// The scripts `setephemeralplugin` created, and when each expires.
    pub(crate) ephemeral: crate::ephemeral::Store,
    /// The external URL command waiting for its answer, if any.
    pub(crate) pending_confirmation: Option<PendingConfirmation>,
    /// The id the next confirmation gets.
    pub(crate) next_confirmation_id: u64,
}

impl App {
    #[allow(clippy::too_many_arguments)]
    fn new(
        config: Config,
        config_path: PathBuf,
        plugin_dir_override: Vec<PathBuf>,
        monitor_scale: f64,
        sink: crate::events::Shared,
        scale: f32,
        control: Option<ControlServer>,
        tray_events: tray::Sink,
        activate: tray::Activate,
        desktop: crate::portal::Rect,
        ephemeral: crate::ephemeral::Store,
    ) -> Self {
        let file_plugin_dirs = config.plugin_dirs.clone();
        let mut config = config;
        config.set_plugin_dirs(plugin_dir_override.clone());
        plugin::ensure_plugin_dirs(&config);
        plugin::migrate_legacy_disabled(&config);
        // An ephemeral plugin belongs to the run that made it: a crashed run
        // must not leave its scripts for the next one to discover.
        let mut ephemeral = ephemeral;
        ephemeral.clear();
        let notify_proxy = sink.clone();
        let host = crate::host::PluginHost::new(
            &config,
            theme::current(),
            Arc::new(move |event| {
                let _ = notify_proxy.send_event(event);
            }),
        );
        Self {
            store: crate::store::ConfigStore::new(
                config.clone(),
                config_path,
                file_plugin_dirs,
                plugin_dir_override.clone(),
            ),
            installer: crate::install::Installer::new(&config),
            plugin_dir_override,
            host,
            presentation: crate::present::Presentation::new(
                &config,
                theme::current(),
                scale,
                monitor_scale,
                sink.clone(),
                tray_events,
                activate,
                desktop,
            ),
            control,
            sink,
            last_cycle: Instant::now(),
            last_theme_poll: Instant::now(),
            action_registry: Arc::new(menu::action::ActionRegistry::default()),
            ephemeral,
            pending_confirmation: None,
            next_confirmation_id: 1,
        }
    }

    /// An `App` for a test: real state, no event loop and no window host.
    ///
    /// The configuration, the plugin directory and the ephemeral store all live
    /// under `dir`, so a test touches nothing of the user's. Every event the
    /// code under test would send to the loop is dropped: a test reads the
    /// answer, not the queue.
    #[cfg(test)]
    pub(crate) fn for_test(dir: &std::path::Path) -> App {
        let config = Config {
            plugin_dirs: vec![dir.join("plugins")],
            ..Config::default()
        };
        std::fs::create_dir_all(&config.plugin_dirs[0]).expect("a plugin directory");
        App::new(
            config,
            dir.join("config.toml"),
            Vec::new(),
            1.0,
            Arc::new(SilentSink),
            1.0,
            None,
            Arc::new(|_event| {}),
            Arc::new(|_id| {}),
            (0.0, 0.0, 1920.0, 1080.0),
            crate::ephemeral::Store::with_dir(dir.join("ephemeral")),
        )
    }

    /// The page's view of everything this process knows, built by
    /// `control::snapshot` from the state handed to it.
    pub(crate) fn snapshot(&self) -> control::Snapshot {
        control::snapshot::snapshot(control::snapshot::Inputs {
            host: &self.host,
            config: self.config(),
            config_path: self.store.path(),
            plugin_dir_override: &self.plugin_dir_override,
            theme: self.presentation.theme(),
            scale: self.presentation.scale(),
            renderings: self.presentation.renderings(),
            disabled: self.disabled(),
            confirmation: self
                .pending_confirmation
                .as_ref()
                .filter(|pending| pending.started.elapsed() < confirm::PENDING_TTL)
                .map(|pending| &pending.summary),
        })
    }

    pub(crate) fn config(&self) -> &Config {
        self.store.config()
    }

    pub(crate) fn config_mut(&mut self) -> &mut Config {
        self.store.config_mut()
    }

    pub(crate) fn states(&self) -> &[PluginState] {
        self.host.plugins()
    }

    pub(crate) fn states_mut(&mut self) -> &mut Vec<PluginState> {
        self.host.plugins_mut()
    }

    fn disabled(&self) -> &[plugin::DisabledPlugin] {
        self.host.disabled()
    }

    fn initialize(&mut self) {
        // A renderer chosen but impossible must say so, or the menus simply
        // arrive native and nothing explains it.
        self.warn_about_rich_availability();
        // Taken now, while nothing of ours is on screen: a grab that includes a
        // menu would paint it under the next one. Only when a menu will use it.
        if self.presentation.wants_screen_picture() {
            self.presentation.refresh_backdrop();
        }
        self.presentation
            .build_trays(&self.host, self.control.is_some());
        self.start_all(RefreshReason::FirstLaunch);
    }

    /// Say once, in the log, when the configured renderer cannot run here.
    fn warn_about_rich_availability(&self) {
        if self.config().menu_renderer == "native" {
            return;
        }
        if let Some(reason) = crate::webview::rich_unavailable_reason() {
            log::warn!(
                "rich menus are unavailable: {reason}; menus are drawn natively (menu_renderer = {})",
                self.config().menu_renderer
            );
        }
    }

    /// Replace every plugin state with a fresh discovery of the configured
    /// directories, keeping the previous output and run history where the
    /// plugin still exists, and rebuild what shows them.
    pub(crate) fn reload_plugins(&mut self) -> String {
        self.presentation.reset();
        // The ephemeral directory joins discovery for this call only, so the
        // configuration file never learns about a script that comes and goes.
        let extra: Vec<PathBuf> = self
            .ephemeral
            .dir()
            .map(PathBuf::from)
            .into_iter()
            .collect();
        let config = self.config().clone();
        self.host.set_config(&config);
        let message = self.host.reload(&extra);
        self.presentation
            .build_trays(&self.host, self.control.is_some());
        self.start_all(RefreshReason::Manual);
        message
    }

    pub(crate) fn start_run(&mut self, index: usize, reason: RefreshReason) {
        let config = self.config().clone();
        self.host.set_config(&config);
        self.host.set_theme(self.presentation.theme());
        self.host.start_run(index, reason);
    }

    fn kill_all(&mut self) {
        self.presentation.close_all_menus();
        self.presentation.close_webviews();
        self.action_registry.kill_all();
        self.host.kill_all();
    }

    fn on_menu(&mut self, target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, id: String) {
        self.presentation.set_desktop(Self::desktop_rect(target));
        let Some(action) = self.presentation.action(&id) else {
            return;
        };
        self.dispatch(target, action);
    }

    /// Run a menu action, whether it came from a click or a global shortcut.
    ///
    /// An action names its plugin by id, never by position: a discovery
    /// between the menu being built and its row being clicked can renumber
    /// every position, and an action must still reach the plugin it was built
    /// for.
    pub(crate) fn dispatch(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        action: ClickAction,
    ) {
        match action {
            ClickAction::Header { plugin, params, .. } => {
                self.run_actions_of(&plugin, &params);
            }
            ClickAction::Item { plugin, params, .. } => {
                self.run_actions_of(&plugin, &params);
            }
            ClickAction::Refresh { plugin } => match self.host.position(plugin.as_str()) {
                Some(index) => self.start_run(index, RefreshReason::Manual),
                None => log::debug!("refresh for removed plugin {plugin}"),
            },
            ClickAction::RefreshAll => self.start_all(RefreshReason::Manual),
            ClickAction::DisablePlugin { plugin } => match self.host.position(plugin.as_str()) {
                Some(index) => self.disable_plugin(index),
                None => log::debug!("disable for removed plugin {plugin}"),
            },
            ClickAction::Manage => {
                // The entry is named Settings, so it opens that tab rather than
                // the plugin list it used to land on.
                if let ControlResponse::Error { message } = self.presentation.open_settings_at(
                    target,
                    self.control.as_ref(),
                    None,
                    Some("settings"),
                ) {
                    log::warn!("{message}");
                }
            }
            ClickAction::PluginSettings { plugin } => {
                if let ControlResponse::Error { message } = self.presentation.open_settings_at(
                    target,
                    self.control.as_ref(),
                    Some(plugin.as_str()),
                    None,
                ) {
                    log::warn!("{message}");
                }
            }
            ClickAction::Diagnostics { plugin } => {
                if let ControlResponse::Error { message } = self.presentation.open_settings_at(
                    target,
                    self.control.as_ref(),
                    Some(plugin.as_str()),
                    Some("output"),
                ) {
                    log::warn!("{message}");
                }
            }
            ClickAction::EnablePlugin { path } => {
                self.stop_plugins_at(&path);
                match plugin::enable_plugin(&path, &self.config().plugin_dirs) {
                    Ok(target) => {
                        log::info!("enabled plugin {} to {}", path.display(), target.display());
                        self.reload_plugins();
                    }
                    Err(e) => log::warn!("cannot enable {}: {e:#}", path.display()),
                }
            }
            ClickAction::EditVars { plugin } => self.edit_vars(target, &plugin),
            ClickAction::About { plugin } => {
                let Some(index) = self.host.position(plugin.as_str()) else {
                    return;
                };
                let metadata = self.states()[index].plugin.metadata.clone();
                if !metadata.about_url.is_empty() {
                    if let Err(e) = crate::platform::opener().open_url(&metadata.about_url) {
                        logging::plugin_log(
                            &plugin,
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
                if crate::webview::settings_window_is_separate() {
                    control::close_settings_window();
                }
                self.kill_all();
                // The scripts belong to this run; nothing should survive it.
                self.ephemeral.clear();
                // Dropping the server removes its endpoint file; `process::exit`
                // skips destructors, so do it explicitly.
                self.control = None;
                std::process::exit(0);
            }
        }
    }

    /// Run the actions a row carries, for the plugin an id names.
    fn run_actions_of(&mut self, plugin: &crate::plugin::PluginId, params: &crate::model::Params) {
        match self.host.position(plugin.as_str()) {
            Some(index) => self.run_actions(index, params),
            None => log::debug!("action for removed plugin {plugin}"),
        }
    }

    fn run_actions(&mut self, index: usize, params: &crate::model::Params) {
        let actions = menu::action::plan(params);
        if actions.is_empty() {
            return;
        }
        let plugin = self.states_mut()[index].plugin.clone();
        let webview_proxy = self.sink.clone();
        let webview_id = plugin.id.clone();
        let webview: crate::webview::Sink = Arc::new(move |request| {
            let _ = webview_proxy.send_event(UserEvent::OpenWebView {
                plugin: webview_id.clone(),
                request,
            });
        });
        let refresh_proxy = self.sink.clone();
        let refresh_id = plugin.id.clone();
        let callback = Arc::new(move || {
            let _ = refresh_proxy.send_event(UserEvent::Refresh {
                plugin: refresh_id.clone(),
                reason: RefreshReason::Manual,
            });
        });
        let scheme_proxy = self.sink.clone();
        let scheme: Arc<dyn Fn(String) + Send + Sync> = Arc::new(move |url| {
            let _ = scheme_proxy.send_event(UserEvent::Scheme { url });
        });
        menu::action::spawn(
            actions,
            plugin,
            self.config().clone(),
            self.presentation.theme(),
            callback,
            Arc::clone(&self.action_registry),
            Some(Arc::clone(&self.states()[index].stdin)),
            Some(webview),
            Some(scheme),
        );
    }

    pub(crate) fn stop_plugins_at(&mut self, path: &std::path::Path) {
        for index in self.host.stop_at(path) {
            self.presentation.take_menu_click(index);
        }
    }

    /// Rename the plugin file to `<name>.disabled` and reload the plugin set.
    fn disable_plugin(&mut self, index: usize) {
        let path = self.states()[index].plugin.display_path().to_path_buf();
        if let Err(message) = self.set_plugin_enabled(&path, false) {
            log::warn!("cannot disable {}: {message}", path.display());
        }
    }

    fn edit_vars(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        id: &crate::plugin::PluginId,
    ) {
        let Some(index) = self.host.position(id.as_str()) else {
            log::debug!("variables for removed plugin {id}");
            return;
        };
        // The file has to exist before the window shows it, and keeping the
        // creation here means a plugin that declares no file does not arrive at
        // an empty tab.
        let plugin = self.states()[index].plugin.clone();
        let path = plugin.paths.vars.clone();
        if let Err(e) = crate::metadata::ensure_vars_file(&path, &plugin.metadata.variables) {
            logging::plugin_log(
                &self.states()[index].plugin.id,
                log::Level::Warn,
                format_args!("cannot create {}: {e}", path.display()),
            );
            return;
        }
        if let ControlResponse::Error { message } = self.presentation.open_settings_at(
            target,
            self.control.as_ref(),
            Some(id.as_str()),
            Some("variables"),
        ) {
            log::warn!("{message}");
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
        let Some(index) = self.states().iter().position(|state| state.plugin.id == id) else {
            return;
        };
        if self.presentation.is_menu_open(index) {
            self.presentation.close_menu(index);
            return;
        }
        self.host.delay_for_menu(index);
        let header_params = self.states()[index]
            .current_header()
            .map(|line| line.params.clone());
        // A header action runs because the icon was clicked, which is what the
        // host has just reported; a refreshOnOpen run replaces the menu the
        // host is about to draw, so it goes first.
        if self.states_mut()[index].plugin.metadata.refresh_on_open {
            if let Some(params) = &header_params {
                if has_action(params) {
                    self.run_actions(index, params);
                }
            }
            if self.presentation.expect_menu_open(index, None) {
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
        // A tray click is the other path into a menu, so it adopts the desktop
        // the same way a menu action does.
        self.presentation.set_desktop(Self::desktop_rect(target));
        let Some(index) = self
            .states()
            .iter()
            .position(|state| state.plugin.id == click.id)
        else {
            // The app tray icon.
            #[cfg(not(target_os = "linux"))]
            if tray::PRESENT_MENUS_OURSELVES {
                self.presentation
                    .show_app_menu(&self.host, self.control.is_some());
            }
            return;
        };
        // A click on the icon of an open rich menu closes it, the way a native
        // status menu toggles.
        if self.presentation.is_menu_open(index) {
            self.presentation.close_menu(index);
            return;
        }
        // Give the menu time before the next refresh changes it.
        self.host.delay_for_menu(index);
        let header_params = self.states()[index]
            .current_header()
            .map(|line| line.params.clone());
        let refresh_on_open = self.states_mut()[index].plugin.metadata.refresh_on_open;
        if refresh_on_open {
            if let Some(params) = &header_params {
                if has_action(params) {
                    self.run_actions(index, params);
                }
            }
            if self.presentation.expect_menu_open(
                index,
                Some(crate::webview::Anchor::Click((click.x, click.y))),
            ) {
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
                self.presentation.present_menu(
                    &self.host,
                    self.control.as_ref(),
                    self.control.is_some(),
                    target,
                    index,
                    Some((click.x, click.y)),
                );
            }
        }
        #[cfg(target_os = "linux")]
        {
            // The item declares `ItemIsMenu` when the host owns the menu, so a
            // click only reaches the app when the popup presents it.
            let _ = opens;
            // The host has no native menu for a rich plugin on an X11 session,
            // so the popup is drawn at the click position instead.
            self.presentation.click_menu(
                &self.host,
                self.control.as_ref(),
                target,
                index,
                (click.x, click.y),
            );
        }
    }

    /// Handle a message from the menu page.
    pub(crate) fn on_webview_ipc(
        &mut self,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
        plugin: &str,
        message: &str,
    ) {
        log::debug!("webview message from {plugin}: {message}");
        let Some(index) = self
            .states()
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
                let own_prefix = format!("{}:", self.states_mut()[index].plugin.id.fnv8());
                if !id.starts_with(&own_prefix) && !id.starts_with("app:") {
                    log::debug!("ignoring foreign action id {id} from {plugin}");
                    self.presentation.close_menu(index);
                    return;
                }
                let action = self.presentation.action(&id);
                // The menu goes away before the action runs: an action that
                // opens a window (the configuration does) must not leave the
                // menu covering it.
                self.presentation.close_menu(index);
                if let Some(action) = action {
                    self.dispatch(target, action);
                }
            }
            Some(crate::webview::IpcMessage::Close) => self.presentation.close_menu(index),

            None => log::debug!("unhandled webview message {message}"),
        }
    }

    fn on_tick(&mut self) {
        let gone = self.ephemeral.expired();
        if !gone.is_empty() {
            for name in &gone {
                log::info!("ephemeral plugin {name} expired");
            }
            self.reload_plugins();
        }
        let now = Instant::now();
        let due = scheduler::due_plugins(self.states(), now);
        for index in due {
            self.start_run(index, RefreshReason::Schedule);
        }
        if now.duration_since(self.last_cycle) >= Duration::from_secs(5) {
            self.last_cycle = now;
            let disabled = plugin::discover_disabled(self.config());
            let disabled_changed = disabled != self.disabled();
            if disabled_changed {
                self.host.set_disabled(disabled);
            }
            for index in 0..self.states().len() {
                self.states_mut()[index].advance_cycle();
                if disabled_changed {
                    self.presentation
                        .rebuild_menu(&self.host, self.control.is_some(), index);
                }
                self.presentation.update_tray(&self.host, index);
            }
            self.presentation
                .update_app_tray(&self.host, self.control.is_some());
        }
        if now.duration_since(self.last_theme_poll) >= Duration::from_secs(5) {
            self.last_theme_poll = now;
            let detected = theme::current();
            if detected != self.presentation.theme() {
                self.presentation.set_theme(detected);
                for index in 0..self.states().len() {
                    self.presentation
                        .rebuild_menu(&self.host, self.control.is_some(), index);
                    self.presentation.update_tray(&self.host, index);
                }
                self.presentation
                    .update_app_tray(&self.host, self.control.is_some());
            }
        }
    }

    /// Run the platform's chooser and report what it returned.
    ///
    /// The XDG desktop portal on Linux hands the dialog to the desktop, so it is
    /// KDE's or GNOME's own and needs no GSettings schema of ours. It takes no
    /// application state, which is what lets a worker thread run it while the tray
    /// keeps refreshing.
    pub(crate) fn choose(kind: &str) -> Option<std::path::PathBuf> {
        let picker = crate::platform::picker();
        if kind == kind_directory() {
            log::info!("opening the directory chooser");
            picker.pick_directory("Choose a directory")
        } else {
            log::info!("opening the file chooser");
            picker.pick_file(
                "Choose a plugin",
                &[
                    "sh", "bash", "zsh", "py", "rb", "js", "ts", "mjs", "pl", "php", "swift", "zip",
                ],
            )
        }
    }

    /// Answer a picker request on a worker thread.
    fn choose_on_thread(request: ControlRequest) -> ControlResponse {
        let kind = if matches!(request, ControlRequest::PickDirectory) {
            kind_directory()
        } else {
            kind_file()
        };
        ControlResponse::Path {
            path: Self::choose(kind),
        }
    }

    pub(crate) fn refresh_all(&mut self) {
        self.start_all(RefreshReason::Manual);
    }

    /// Start every plugin: what the first launch, a reload, `Refresh all` and
    /// `refreshallplugins` all mean.
    ///
    /// There is one loop, not four: the copies differed in whether they skipped
    /// a plugin whose `enabled` was false, and that field is never false — the
    /// list holds discovered plugins only, and disabling renames the file out
    /// of discovery.
    fn start_all(&mut self, reason: RefreshReason) {
        for index in 0..self.states().len() {
            self.start_run(index, reason);
        }
    }

    /// The first enabled plugin a URL names, compared as a name and not as a
    /// path: a URL is written by hand.
    fn plugin_index_by_name(&self, name: &str) -> Option<usize> {
        let mut found: Option<usize> = None;
        for (index, state) in self.states().iter().enumerate() {
            if !state.plugin.name().eq_ignore_ascii_case(name) {
                continue;
            }
            match found {
                None => found = Some(index),
                Some(first) => log::debug!(
                    "{name:?} is ambiguous: it also names {}; using {}",
                    self.states()[index].plugin.display_path().display(),
                    self.states()[first].plugin.display_path().display()
                ),
            }
        }
        found
    }

    /// The `index`-th enabled plugin in discovery order, which is the order
    /// the menus list them in.
    fn plugin_index_by_index(&self, index: usize) -> Option<usize> {
        self.states()
            .iter()
            .enumerate()
            .nth(index)
            .map(|(position, _)| position)
    }

    /// Rename a plugin file to enable or disable it, then rediscover. The
    /// returned sentence is both the log line and the status the page shows.
    pub(crate) fn set_plugin_enabled(
        &mut self,
        path: &std::path::Path,
        enabled: bool,
    ) -> Result<String, String> {
        self.stop_plugins_at(path);
        // An ephemeral plugin has no file to keep around while disabled: it is
        // this run's, so disabling it removes it.
        if !enabled {
            if let Some(name) = self.ephemeral_name(path) {
                self.ephemeral.set(&name, b"", None)?;
                let message = format!("removed ephemeral plugin {name}");
                log::info!("{message}");
                self.reload_plugins();
                return Ok(message);
            }
        }
        let result = if enabled {
            plugin::enable_plugin(path, &self.config().plugin_dirs)
        } else {
            plugin::disable_plugin(path, &self.config().plugin_dirs)
        };
        match result {
            Ok(target) => {
                let message = format!(
                    "{} plugin {}",
                    if enabled { "enabled" } else { "disabled" },
                    target.display()
                );
                log::info!("{message}");
                self.reload_plugins();
                Ok(message)
            }
            Err(e) => Err(format!("{e:#}")),
        }
    }

    /// The ephemeral plugin a path names, when it is one.
    pub(crate) fn ephemeral_name(&self, path: &std::path::Path) -> Option<String> {
        self.ephemeral.name_of(path)
    }

    /// Write the in-memory configuration to the configured path, keeping the
    /// command-line plugin directories out of the file.
    pub(crate) fn persist_config(&self) -> Result<(), String> {
        self.store.persist()
    }

    pub(crate) fn save_config(&mut self, mut next: Config) -> Result<String, SaveFailure> {
        let previous_startup = self.config().run_at_startup;
        let previous_access = self.config().url_access_level();
        // A mapping names a plugin that has to be here, so one that names none
        // is dropped: the walk that decides counts disabled plugins and the ones
        // an override hides. The store checks and writes the rest.
        next.normalize();
        let known = known_plugin_keys(self.config(), self.disabled());
        let before = next.plugin_environments.len();
        next.plugin_environments
            .retain(|key, _| known.contains(key));
        if next.plugin_environments.len() != before {
            log::info!("plugin_environments: dropped mappings for plugins that are not here");
        }
        let startup_wanted = next.run_at_startup;
        let access_wanted = next.url_access_level();
        if let Err(audit) = self.store.save(next) {
            return Err(SaveFailure::Problems(audit));
        }
        // The presentation reads the renderer, the backdrop, the menu scale and
        // the app-tray rule from its own copy: without this it kept every one of
        // them at the value the process started with, so a saved change looked
        // applied while the menu still used the old setting.
        let saved = self.config().clone();
        self.presentation.set_config(&saved);
        // The installer keeps its own copy for the name rules and the target
        // directory: a save that changed `plugin_dirs` must reach it, or an
        // install reports success into the directory it left behind.
        self.installer.refresh(&saved);
        logging::set_level(&self.config().log_level);
        self.warn_about_rich_availability();
        let scale = crate::tray::render::scale_for(
            Some(self.presentation.monitor_scale()),
            self.config().tray_scale,
        );
        self.presentation
            .set_scale(scale, self.presentation.monitor_scale());
        self.reload_plugins();
        // The scales are part of what is drawn: re-render every icon, and let
        // the next menu be built with the new menu_scale. The app's own icon is
        // drawn at the same scale, so it is rebuilt too.
        self.presentation
            .rescale(&self.host, self.control.is_some());
        if startup_wanted != previous_startup {
            crate::platform::autostart()
                .set_enabled(startup_wanted)
                .map_err(|e| {
                    SaveFailure::Message(format!(
                        "cannot {} running at startup: {e}",
                        if startup_wanted { "enable" } else { "disable" }
                    ))
                })?;
        }
        if access_wanted != previous_access {
            let result = match access_wanted {
                crate::url::Access::All => crate::url::register_scheme(),
                _ => crate::url::unregister_scheme(),
            };
            result.map_err(|e| {
                SaveFailure::Message(format!(
                    "cannot {} the URL handler: {e}",
                    if access_wanted == crate::url::Access::All {
                        "register"
                    } else {
                        "unregister"
                    }
                ))
            })?;
        }
        let message = "configuration reloaded".to_string();
        log::info!("{message}");
        Ok(message)
    }
}

/// The union of every monitor's rectangle, in physical pixels: one grab of the
/// whole desktop covers exactly this.
///
/// Passed as the monitor list rather than a toolkit type, so the arithmetic is
/// testable without a session.
pub(crate) fn monitors_rect(
    monitors: impl Iterator<Item = (f64, f64, f64, f64)>,
) -> crate::portal::Rect {
    monitors
        .reduce(|left, right| {
            let x = left.0.min(right.0);
            let y = left.1.min(right.1);
            let right_edge = (left.0 + left.2).max(right.0 + right.2);
            let bottom_edge = (left.1 + left.3).max(right.1 + right.3);
            (x, y, right_edge - x, bottom_edge - y)
        })
        // No monitor reported: a grab still has to cover something, and every
        // desktop this app runs on is at least this big.
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0))
}

impl App {
    /// The desktop as it is now: monitors come and go while the tray runs, so
    /// every presentation asks again rather than reusing what startup saw.
    pub(crate) fn desktop_rect(
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> crate::portal::Rect {
        monitors_rect(target.available_monitors().map(monitor_rect))
    }
}

/// One monitor's rectangle in physical pixels.
pub(crate) fn monitor_rect(monitor: tao::monitor::MonitorHandle) -> (f64, f64, f64, f64) {
    let position = monitor.position();
    let size = monitor.size();
    (
        f64::from(position.x),
        f64::from(position.y),
        f64::from(size.width),
        f64::from(size.height),
    )
}

pub(crate) fn click_policy(refresh_on_open: bool, header_action: bool) -> (bool, bool) {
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

pub(crate) fn kind_file() -> &'static str {
    "file"
}

pub(crate) fn kind_directory() -> &'static str {
    "directory"
}

/// Open one of the application's own paths with the platform opener.
pub(crate) fn open_path(path: &std::path::Path) -> ControlResponse {
    match crate::platform::opener().open_url(&path.to_string_lossy()) {
        Ok(()) => ControlResponse::Ok,
        Err(message) => ControlResponse::Error { message },
    }
}

/// The page-side anchor for a host anchor.
///
/// Three frames meet here: the host's anchor, a monitor described in physical
/// pixels, and a page that lays out in logical or in device pixels depending on
/// the surface. `host_device_pixels` says which frame the host speaks — the
/// macOS and Windows tray reports device pixels, a Wayland host reports logical
/// ones — and `page_device_pixels` which frame the page lays out in. This is the
/// single place that reconciles them.
pub(crate) fn page_anchor(
    anchor: crate::webview::Anchor,
    monitor: (f64, f64, f64, f64),
    factor: f64,
    host_device_pixels: bool,
    page_device_pixels: bool,
) -> menu::html::MenuAnchor {
    let (monitor_x, monitor_y, monitor_width, monitor_height) = monitor;
    // The page of a Wayland surface lays out in logical pixels, which is
    // what the tray host reports, so a point is used as it is; only a point
    // beyond the monitor's logical size can be device pixels. The page of
    // an X11 window lays out in device pixels, so it is scaled up instead.
    let logical = (monitor_width / factor, monitor_height / factor);
    let to_page = |x: f64, y: f64| {
        let offset = (x - monitor_x, y - monitor_y);
        if host_device_pixels {
            // A device-pixel anchor is offset from the monitor's physical
            // origin; a logical page gets that offset divided back down. Used
            // as a logical coordinate, a Retina tray rect sits at twice its
            // distance from the left edge, so the panel opens far to the right
            // of its icon.
            return if page_device_pixels {
                offset
            } else {
                (offset.0 / factor, offset.1 / factor)
            };
        }
        // The host reports logical pixels. A point beyond the monitor's
        // *logical* size, measured from the monitor's own origin, cannot be
        // logical: that host is reporting device pixels, so the offset it
        // gives is halved for a logical page instead of used as it is.
        let beyond_logical = offset.0 > logical.0 || offset.1 > logical.1;
        let logical_offset = (x - monitor_x / factor, y - monitor_y / factor);
        if page_device_pixels {
            (logical_offset.0 * factor, logical_offset.1 * factor)
        } else if factor > 1.0 && beyond_logical {
            (offset.0 / factor, offset.1 / factor)
        } else {
            logical_offset
        }
    };
    log::debug!(
        "menu anchor {anchor:?} on monitor {monitor:?} at scale {factor} → logical size {logical:?}, host device pixels {host_device_pixels}, page device pixels {page_device_pixels}"
    );
    match anchor {
        crate::webview::Anchor::Tray(rect) => {
            let (x, y) = to_page(rect.x, rect.y);
            menu::html::MenuAnchor::Tray {
                x,
                y,
                width: rect.width / factor,
                height: rect.height / factor,
            }
        }
        crate::webview::Anchor::Click((x, y)) => {
            let (x, y) = to_page(x, y);
            log::debug!("menu page anchor ({x}, {y})");
            menu::html::MenuAnchor::Click { x, y }
        }
    }
}

/// The id of the first row whose text contains `needle`, case-insensitively.
///
/// Only rows with an action answer: a `--trigger` that hit a label with nothing
/// behind it would report success and do nothing.
pub(crate) fn entry_named(nodes: &[menu::MenuNode], needle: &str) -> Option<String> {
    let needle = needle.to_lowercase();
    for node in nodes {
        match node {
            menu::MenuNode::Entry(entry) => {
                if entry.view.enabled
                    && entry.view.text.label.to_lowercase().contains(&needle)
                    && entry.id.is_some()
                {
                    return entry.id.clone();
                }
            }
            menu::MenuNode::Submenu(submenu) => {
                if let Some(id) = entry_named(&submenu.children, &needle) {
                    return Some(id);
                }
            }
            menu::MenuNode::Separator => {}
        }
    }
    None
}

/// The plugin keys a configuration save keeps a mapping for: every plugin the
/// plugin directories hold, whatever an override says about it, plus the files
/// renamed `.disabled`.
fn known_plugin_keys(config: &Config, disabled: &[plugin::DisabledPlugin]) -> HashSet<String> {
    // A disabled plugin is still here, and one a configuration override hides
    // is on disk too, so the walk that decides runs with no overrides at all.
    let mut every = config.clone();
    every.overrides.clear();
    plugin::discover(&every)
        .iter()
        .map(|plugin| plugin.paths.name_part.clone())
        .chain(disabled.iter().map(|plugin| plugin.name_part.clone()))
        .collect()
}
