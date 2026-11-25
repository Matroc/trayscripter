use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};

use crate::config::Config;
use crate::confirm;

use crate::control::{self, ControlRequest, ControlResponse, ControlServer};
use crate::logging;
use crate::menu::{self, ClickAction};
use crate::model::has_action;
use crate::plugin;
use crate::runner;
use crate::scheduler::{self, PluginState, RefreshReason};
use crate::theme;
use crate::tray;

pub enum UserEvent {
    /// An activated menu entry, by action id.
    Menu(String),
    Tray(tray::Event),
    /// A global `shortcut=` chord was pressed; the payload is the hotkey id.
    Hotkey(u32),
    /// A shortcut pressed on a Wayland session: the portal names the chord it
    /// was asked for, and the binding belongs to the user.
    PortalShortcut(String),
    RunDone {
        /// Plugin id: a `reload_plugins` between spawn and completion can
        /// change every index in `states`.
        plugin: crate::plugin::PluginId,
        result: runner::RunResult,
        reason: RefreshReason,
        seq: u64,
    },
    StreamFrame {
        plugin: crate::plugin::PluginId,
        seq: u64,
        frame: String,
        truncated: bool,
        /// Reason the stream was started; a stream keeps it for every frame.
        reason: RefreshReason,
    },
    StreamEnded {
        plugin: crate::plugin::PluginId,
        seq: u64,
        status: Option<i32>,
        stderr: String,
        cancelled: bool,
    },
    Refresh {
        plugin: crate::plugin::PluginId,
        reason: RefreshReason,
    },
    Tick,
    /// `webview=true` asked for an embedded document window.
    OpenWebView {
        plugin: crate::plugin::PluginId,
        request: crate::webview::DocumentRequest,
    },
    /// A menu process died without showing its menu, after its own retry.
    MenuProcessFailed {
        plugin: crate::plugin::PluginId,
    },
    /// A menu process ended on its own: the page closed itself (a row, Escape)
    /// or the compositor destroyed its window. Either way the menu is gone and
    /// the next click must be able to open a new one.
    MenuProcessEnded {
        plugin: crate::plugin::PluginId,
    },
    /// A message from an open menu's page.
    WebviewIpc {
        plugin: crate::plugin::PluginId,
        message: String,
    },
    /// A document page finished loading; its `zoom` script is applied then.
    WebviewZoom {
        plugin: crate::plugin::PluginId,
    },
    Control {
        request: ControlRequest,
        reply: mpsc::Sender<ControlResponse>,
    },
    /// A `trayscripter://` command a menu row named in `href`, run here so it
    /// needs neither the OS opener nor a registered handler.
    Scheme {
        url: String,
    },
    /// A deferred scheme command finished; its message goes to the log.
    SchemeApplied {
        outcome: Result<String, String>,
        /// Whether a plugin set may have changed and must be rediscovered.
        reload: bool,
    },
    /// A downloaded `setephemeralplugin?src=` script arrived.
    SchemeDownloaded {
        name: String,
        body: Vec<u8>,
        exit_after: Option<u64>,
    },
    /// What a confirmation was waiting for arrived, or the fetch failed: the
    /// package's own root name when the source carried one, and its files.
    ConfirmationReady {
        id: u64,
        outcome: Result<(Option<String>, Vec<crate::package::StagedFile>), String>,
    },
}

/// Where a scheme command came from.
///
/// A menu row names code that is already installed, so it runs at once. The
/// command line and a macOS Apple Event may install code this machine has
/// never seen, and the reader must be shown what it is first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Internal,
    Cli,
    Handler,
}

impl Origin {
    fn source(self) -> crate::url::Source {
        match self {
            Origin::Internal => crate::url::Source::Internal,
            Origin::Cli => crate::url::Source::Cli,
            Origin::Handler => crate::url::Source::Handler,
        }
    }
}

/// The prompt an external caller must answer before this command runs, or
/// `None` when it runs now. A menu row is internal: its code is installed.
fn confirm_kind(
    command: &crate::url::Command,
    origin: Origin,
) -> Option<confirm::ConfirmationKind> {
    if origin == Origin::Internal {
        return None;
    }
    match command {
        crate::url::Command::AddPlugin { .. } => Some(confirm::ConfirmationKind::Install),
        crate::url::Command::SetEphemeralPlugin { .. } => {
            Some(confirm::ConfirmationKind::Ephemeral)
        }
        crate::url::Command::RefreshPlugin { env, .. } if !env.is_empty() => {
            Some(confirm::ConfirmationKind::Variables)
        }
        _ => None,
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
fn source_of(body: crate::url::EphemeralBody) -> crate::url::PluginSource {
    match body {
        crate::url::EphemeralBody::Content(text) => crate::url::PluginSource::Content(text),
        crate::url::EphemeralBody::Url(src) => crate::url::PluginSource::Url(src),
    }
}

/// Why a configuration save did not happen.
enum SaveFailure {
    /// The draft itself: the page lists these beside the fields.
    Problems(crate::config::Audit),
    /// Something the save started and could not finish (autostart, the URL
    /// handler); a sentence for the status line.
    Message(String),
}

/// A prompt waiting for its answer.
struct PendingConfirmation {
    summary: confirm::ConfirmationSummary,
    started: Instant,
    /// What answering it will do, once the code is in hand.
    ready: Option<Ready>,
    /// How long an accepted ephemeral plugin lives; unused by the other kinds.
    exit_after: Option<u64>,
    /// The request named the target, so a package's own root must not take
    /// that name back when the files arrive.
    named: bool,
}

/// What an accepted prompt does, decided when its code arrives.
enum Ready {
    Install {
        files: Vec<crate::package::StagedFile>,
        /// The request installs one script file rather than a package: an
        /// inline body or a single non-archive URL.
        single: bool,
    },
    Ephemeral {
        bytes: Vec<u8>,
        exit_after: Option<u64>,
    },
    Variables {
        plugin_id: String,
        env: std::collections::BTreeMap<String, String>,
    },
}

struct App {
    store: crate::store::ConfigStore,
    installer: crate::install::Installer,
    plugin_dir_override: Vec<PathBuf>,
    host: crate::host::PluginHost,
    /// Every surface the user sees: trays, menus, windows, shortcuts.
    presentation: crate::present::Presentation,
    control: Option<ControlServer>,
    proxy: EventLoopProxy<UserEvent>,
    last_cycle: Instant,
    last_theme_poll: Instant,
    action_registry: Arc<menu::action::ActionRegistry>,
    /// The scripts `setephemeralplugin` created, and when each expires.
    ephemeral: crate::ephemeral::Store,
    /// The external URL command waiting for its answer, if any.
    pending_confirmation: Option<PendingConfirmation>,
    /// The id the next confirmation gets.
    next_confirmation_id: u64,
}

impl App {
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
        desktop: crate::portal::Rect,
    ) -> Self {
        let file_plugin_dirs = config.plugin_dirs.clone();
        let mut config = config;
        config.set_plugin_dirs(plugin_dir_override.clone());
        plugin::ensure_plugin_dirs(&config);
        plugin::migrate_legacy_disabled(&config);
        // An ephemeral plugin belongs to the run that made it: a crashed run
        // must not leave its scripts for the next one to discover.
        let mut ephemeral = crate::ephemeral::Store::new();
        ephemeral.clear();
        let notify_proxy = proxy.clone();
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
                proxy.clone(),
                tray_events,
                activate,
                desktop,
            ),
            control,
            proxy,
            last_cycle: Instant::now(),
            last_theme_poll: Instant::now(),
            action_registry: Arc::new(menu::action::ActionRegistry::default()),
            ephemeral,
            pending_confirmation: None,
            next_confirmation_id: 1,
        }
    }

    fn config(&self) -> &Config {
        self.store.config()
    }

    fn config_mut(&mut self) -> &mut Config {
        self.store.config_mut()
    }

    fn states(&self) -> &[PluginState] {
        self.host.plugins()
    }

    fn states_mut(&mut self) -> &mut Vec<PluginState> {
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
        for index in 0..self.states().len() {
            if self.states_mut()[index].enabled {
                self.start_run(index, RefreshReason::FirstLaunch);
            }
        }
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
    fn reload_plugins(&mut self) -> String {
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
        for index in 0..self.states().len() {
            self.start_run(index, RefreshReason::Manual);
        }
        message
    }

    fn start_run(&mut self, index: usize, reason: RefreshReason) {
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
    fn dispatch(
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
            ClickAction::RefreshAll => {
                for index in 0..self.states().len() {
                    if self.states_mut()[index].enabled {
                        self.start_run(index, RefreshReason::Manual);
                    }
                }
            }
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
        let scheme_proxy = self.proxy.clone();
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

    fn stop_plugins_at(&mut self, path: &std::path::Path) {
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
    fn on_webview_ipc(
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

    fn snapshot(&self) -> control::Snapshot {
        let now = Instant::now();
        let wall = scheduler::now_millis();
        let mut inline_budget = SNAPSHOT_INLINE_LIMIT;
        let plugins = self
            .states()
            .iter()
            .enumerate()
            .map(|(index, state)| {
                let mut environment = runner::build_env(
                    &state.plugin,
                    RefreshReason::Manual,
                    self.presentation.theme(),
                );
                let spec = self.config().environment(
                    self.config()
                        .plugin_environment(&state.plugin.paths.name_part.clone()),
                );
                for var in spec.vars {
                    let name = var.name.trim();
                    if crate::config::env_name_ok(name) {
                        environment.insert(name.to_string(), var.value.clone());
                    }
                }
                for (key, value) in runner::build_variables(&state.plugin) {
                    environment.entry(key).or_insert(value);
                }
                let rendering = self.presentation.renderings().get(index).cloned().flatten();
                control::PluginSnapshot {
                    id: state.plugin.id.clone(),
                    name: state.plugin.paths.name.clone(),
                    name_part: state.plugin.paths.name_part.clone(),
                    interval_part: state.plugin.paths.interval_part.clone(),
                    entry: state.plugin.entry().to_path_buf(),
                    display_path: state.plugin.display_path().to_path_buf(),
                    root: state.plugin.root().to_path_buf(),
                    enabled: state.enabled,
                    running: state.is_running(),
                    blocked: state.blocked().map(str::to_string),
                    interval_secs: state.plugin.interval().map(|d| d.as_secs_f64()),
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
                    error: state.error().map(|error| scheduler::RunError {
                        message: clipped(&error.message, SNAPSHOT_LINE_LIMIT),
                        detail: clipped(&error.detail, control::SNAPSHOT_TEXT_LIMIT),
                    }),
                    rendering,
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
        control::Snapshot {
            version: env!("CARGO_PKG_VERSION").to_string(),
            config_path: self.store.path().to_path_buf(),
            config: self.store.file_config(),
            plugin_dir_override: self.plugin_dir_override.clone(),
            log_path: logging::log_path(),
            log_start: logging::file_start_offset(),
            theme: format!("{:?}", self.presentation.theme()).to_ascii_lowercase(),
            scale: self.presentation.scale(),
            launch_defaults: control::LaunchDefaults {
                environment_command: crate::platform::default_environment_command(),
                environment_script: crate::platform::default_environment_script(),
                environment_path: crate::platform::default_environment_path(),
                presentation_command: crate::platform::default_presentation_command(),
                presentation_script: crate::platform::default_presentation_script(),
            },
            platform: std::env::consts::OS.to_string(),
            rich_unavailable: crate::webview::rich_unavailable_reason().map(str::to_string),
            logs: logging::recent(500).iter().map(bounded_log).collect(),
            plugins,
            disabled_plugins: self.disabled().to_vec(),
            confirmation: self
                .pending_confirmation
                .as_ref()
                .filter(|pending| pending.started.elapsed() < confirm::PENDING_TTL)
                .map(|pending| pending.summary.clone()),
        }
    }

    /// Run the platform's chooser and report what it returned.
    ///
    /// The XDG desktop portal on Linux hands the dialog to the desktop, so it is
    /// KDE's or GNOME's own and needs no GSettings schema of ours. It takes no
    /// application state, which is what lets a worker thread run it while the tray
    /// keeps refreshing.
    fn choose(kind: &str) -> Option<std::path::PathBuf> {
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

    /// Run one `trayscripter://` command.
    ///
    /// A command that only touches plugin state answers here, with its real
    /// result. One that waits on the network or on the notifier runs on a
    /// worker thread and answers `Ok` at once: the control reply times out
    /// after ten seconds and the event loop must never wait on either.
    fn run_scheme_command(
        &mut self,
        command: crate::url::Command,
        origin: Origin,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
        use crate::url::{Command, EphemeralBody};
        if let Some(message) = url_refusal(self.config().url_access_level(), origin) {
            // A menu row and a macOS Apple Event have their answer logged by
            // the event-loop arm that called this. A control request has a
            // caller that prints it, and this line is the tray's own record —
            // it is the only trace when the registered handler started the
            // process and its stderr went nowhere.
            if origin == Origin::Cli {
                log::warn!("{message}");
            }
            return ControlResponse::Error { message };
        }
        // What the tray was asked to do, before it does it, in full: a command
        // that changes nothing visible (`refreshallplugins`) otherwise leaves no
        // trace, the client that sent it may have had no console at all, and a
        // hostile URL is exactly what the log has to be able to show. One
        // message is bounded by the logger's own line cap.
        log::info!("trayscripter:// command: {command:?}");
        // A URL from anywhere but a menu row names code this machine may never
        // have seen: the policy says whether the reader has to answer first.
        if let Some(kind) = confirm_kind(&command, origin) {
            match (&command, kind) {
                (Command::AddPlugin { name, sources }, confirm::ConfirmationKind::Install) => {
                    return self.begin_install(name.clone(), sources.clone(), false, None, target);
                }
                (
                    Command::SetEphemeralPlugin {
                        name,
                        body,
                        exit_after,
                    },
                    confirm::ConfirmationKind::Ephemeral,
                ) => {
                    return self.begin_install(
                        Some(name.clone()),
                        crate::url::PluginSources::Single(source_of(body.clone())),
                        true,
                        *exit_after,
                        target,
                    );
                }
                (
                    Command::RefreshPlugin { name, index, env },
                    confirm::ConfirmationKind::Variables,
                ) => {
                    let resolved = match (name, index) {
                        (Some(name), _) => self
                            .plugin_index_by_name(name)
                            .ok_or_else(|| format!("unknown plugin: {name}")),
                        (None, Some(index)) => self
                            .plugin_index_by_index(*index)
                            .ok_or_else(|| format!("unknown plugin: {index}")),
                        (None, None) => Err("refreshplugin needs ?name= or ?index=".to_string()),
                    };
                    let index = match resolved {
                        Ok(index) => index,
                        Err(message) => return ControlResponse::Error { message },
                    };
                    let allowed = self.config().refresh_env_allowed.iter().any(|allowed| {
                        allowed.eq_ignore_ascii_case(self.states()[index].plugin.name())
                    });
                    if !allowed {
                        return self.begin_variables(index, env.clone(), target);
                    }
                }
                _ => {}
            }
        }
        match command {
            Command::RefreshAllPlugins => {
                self.refresh_all();
                ControlResponse::Ok
            }
            Command::RefreshPlugin { name, index, env } => {
                let resolved = match (name, index) {
                    (Some(name), _) => self
                        .plugin_index_by_name(&name)
                        .ok_or_else(|| format!("unknown plugin: {name}")),
                    (None, Some(index)) => self
                        .plugin_index_by_index(index)
                        .ok_or_else(|| format!("unknown plugin: {index}")),
                    (None, None) => Err("refreshplugin needs ?name= or ?index=".to_string()),
                };
                let index = match resolved {
                    Ok(index) => index,
                    Err(message) => return ControlResponse::Error { message },
                };
                if !env.is_empty() {
                    let id = self.states()[index].plugin.id.clone();
                    self.host.set_url_env(id, env);
                }
                self.start_run(index, RefreshReason::Manual);
                ControlResponse::Ok
            }
            Command::SetPluginEnabled { name, state } => {
                // A disabled plugin is not in `states`: it has no menu, no
                // tray icon and no run. It is still the one a name must reach,
                // or `enableplugin` could never enable anything.
                let resolved = self
                    .states()
                    .iter()
                    .find(|existing| existing.plugin.name().eq_ignore_ascii_case(&name))
                    .map(|existing| {
                        (
                            existing.plugin.display_path().to_path_buf(),
                            existing.enabled,
                        )
                    })
                    .or_else(|| {
                        self.disabled()
                            .iter()
                            .find(|existing| existing.name.eq_ignore_ascii_case(&name))
                            .map(|existing| (existing.path.clone(), false))
                    });
                let Some((path, enabled)) = resolved else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {name}"),
                    };
                };
                let enabled = state.unwrap_or(!enabled);
                match self.set_plugin_enabled(&path, enabled) {
                    Ok(_) => ControlResponse::Ok,
                    Err(message) => ControlResponse::Error { message },
                }
            }
            Command::AddPlugin { name, sources } => {
                if sources.urls().is_empty() {
                    match self.installer.add(name.as_deref(), &sources) {
                        Ok(target) => {
                            log::info!("added plugin {}", target.display());
                            self.reload_plugins();
                            ControlResponse::Ok
                        }
                        Err(message) => ControlResponse::Error { message },
                    }
                } else {
                    let installer = self.installer.clone();
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        let outcome = installer
                            .add(name.as_deref(), &sources)
                            .map(|target| format!("added plugin {}", target.display()));
                        let _ = proxy.send_event(UserEvent::SchemeApplied {
                            outcome,
                            reload: true,
                        });
                    });
                    ControlResponse::Ok
                }
            }
            Command::Notify(notification) => {
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let outcome = crate::platform::notifier()
                        .send(&notification)
                        .map(|()| "notification shown".to_string());
                    let _ = proxy.send_event(UserEvent::SchemeApplied {
                        outcome,
                        reload: false,
                    });
                });
                ControlResponse::Ok
            }
            Command::SetEphemeralPlugin {
                name,
                body,
                exit_after,
            } => match body {
                EphemeralBody::Content(text) => {
                    let outcome = self.ephemeral.set(&name, text.as_bytes(), exit_after);
                    match outcome {
                        Ok(()) => {
                            log::info!(
                                "ephemeral plugin {name} {}",
                                if text.is_empty() { "removed" } else { "set" }
                            );
                            self.reload_plugins();
                            ControlResponse::Ok
                        }
                        Err(message) => ControlResponse::Error { message },
                    }
                }
                EphemeralBody::Url(src) => {
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || match crate::url::download(&src) {
                        Ok(body) => {
                            let _ = proxy.send_event(UserEvent::SchemeDownloaded {
                                name,
                                body,
                                exit_after,
                            });
                        }
                        Err(error) => {
                            let _ = proxy.send_event(UserEvent::SchemeApplied {
                                outcome: Err(error.to_string()),
                                reload: false,
                            });
                        }
                    });
                    ControlResponse::Ok
                }
            },
        }
    }

    /// Ask before installing a plugin an external URL named.
    ///
    /// The request may carry one script, several files, or an archive; staging
    /// decides which, and the prompt lists what will be written.
    fn begin_install(
        &mut self,
        name: Option<String>,
        sources: crate::url::PluginSources,
        ephemeral: bool,
        exit_after: Option<u64>,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
        use crate::url::{PluginSource, PluginSources};
        let kind = if ephemeral {
            confirm::ConfirmationKind::Ephemeral
        } else {
            confirm::ConfirmationKind::Install
        };
        // An ephemeral plugin lives in a file of its own, so a package has
        // nowhere to go.
        if ephemeral && !crate::install::is_one_script(&sources) {
            return ControlResponse::Error {
                message: "an ephemeral plugin is one file".to_string(),
            };
        }
        let source_url = sources.first_url().map(str::to_string);
        // The name the request itself implies; a package's own root can still
        // take it back when the files arrive.
        let derived = match &sources {
            PluginSources::Single(PluginSource::Content(_)) => {
                name.clone().unwrap_or_else(|| "plugin.1m.sh".to_string())
            }
            PluginSources::Single(PluginSource::Url(src)) => {
                if crate::package::is_zip_source(src) {
                    crate::package::package_name_for(src)
                } else {
                    crate::url::name_from_url(src)
                }
            }
            PluginSources::Files(urls) => urls
                .first()
                .map(|src| crate::package::package_name_for(src))
                .unwrap_or_else(|| "plugin".to_string()),
        };
        let named = name.is_some();
        let name = name.unwrap_or(derived);
        let dirs = self.config().plugin_dirs.clone();
        let overwrite = if ephemeral {
            self.ephemeral.taken(&name)
        } else {
            dirs.first().is_some_and(|dir| dir.join(&name).exists())
        };
        let taken = |candidate: &str| dirs.first().is_some_and(|dir| dir.join(candidate).exists());
        let id = match self.reserve_confirmation() {
            Ok(id) => id,
            Err(response) => return response,
        };
        let mut pending = PendingConfirmation {
            summary: confirm::ConfirmationSummary {
                id,
                kind,
                name: name.clone(),
                plugin: None,
                source: source_url.clone(),
                overwrite,
                preparing: matches!(sources, PluginSources::Single(PluginSource::Url(_)))
                    || matches!(sources, PluginSources::Files(_)),
                warnings: confirm::warnings(&name, source_url.as_deref(), false, kind),
                variables: std::collections::BTreeMap::new(),
                files: Vec::new(),
                danger: false,
            },
            started: Instant::now(),
            ready: None,
            exit_after,
            named,
        };
        match &sources {
            PluginSources::Single(PluginSource::Content(_)) => {
                match self.installer.fetch(&name, &sources) {
                    Ok((root, files)) => {
                        describe_staged(&mut pending, files, root, true, true, &taken);
                    }
                    Err(message) => {
                        self.drop_confirmation();
                        return ControlResponse::Error { message };
                    }
                }
            }
            _ => {
                self.pending_confirmation = Some(pending);
                // A download may hang for the whole of its deadline: the prompt
                // opens at once with only Cancel live, and the files arrive
                // here.
                let id = self
                    .pending_confirmation
                    .as_ref()
                    .map(|pending| pending.summary.id);
                let Some(id) = id else {
                    return ControlResponse::Error {
                        message: "no confirmation is waiting".to_string(),
                    };
                };
                let sources = sources.clone();
                let fetch_name = name.clone();
                let proxy = self.proxy.clone();
                let installer = self.installer.clone();
                std::thread::spawn(move || {
                    let outcome = installer.fetch(&fetch_name, &sources);
                    if let Err(e) = proxy.send_event(UserEvent::ConfirmationReady { id, outcome }) {
                        log::debug!("confirmation reply dropped: {e}");
                    }
                });
                let asked = match &source_url {
                    Some(src) => format!("{name} from {src}"),
                    None => name,
                };
                return self.show_confirmation(&asked, target);
            }
        }
        self.pending_confirmation = Some(pending);
        let asked = match &source_url {
            Some(src) => format!("{name} from {src}"),
            None => name,
        };
        self.show_confirmation(&asked, target)
    }

    /// Ask before installing a file, directory or archive the configuration
    /// page picked.
    ///
    /// A path discovery already walks is refused rather than copied onto
    /// itself, and everything is staged before the prompt opens so the list of
    /// files is what will be written.
    fn begin_local_install(
        &mut self,
        path: &std::path::Path,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
        let canonical = match path.canonicalize() {
            Ok(canonical) => canonical,
            Err(e) => {
                return ControlResponse::Error {
                    message: format!("cannot read {}: {e}", path.display()),
                }
            }
        };
        // A path discovery already walks is a plugin: installing it would copy
        // it over itself and the reader would learn nothing.
        let already = plugin::is_inside(&canonical, &self.config().plugin_dirs)
            && (canonical.is_file() || plugin::is_bundle_dir(&canonical));
        if already {
            let message = format!("{} is already a plugin here", canonical.display());
            log::info!("{message}");
            return ControlResponse::Notice { message };
        }
        let staged = match crate::package::stage_path(&canonical) {
            Ok(staged) => staged,
            Err(error) => {
                return ControlResponse::Error {
                    message: error.to_string(),
                }
            }
        };
        let name = staged
            .root
            .as_deref()
            .map(|root| root.strip_suffix(".swiftbar").unwrap_or(root).to_string())
            .filter(|name| crate::package::valid_package_name(name))
            .or_else(|| {
                canonical
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "plugin".to_string());
        let id = match self.reserve_confirmation() {
            Ok(id) => id,
            Err(response) => return response,
        };
        let kind = confirm::ConfirmationKind::Install;
        let source = Some(canonical.display().to_string());
        let mut pending = PendingConfirmation {
            summary: confirm::ConfirmationSummary {
                id,
                kind,
                name: name.clone(),
                plugin: None,
                source: source.clone(),
                overwrite: self
                    .config()
                    .plugin_dirs
                    .first()
                    .is_some_and(|dir| dir.join(&name).exists()),
                preparing: false,
                warnings: Vec::new(),
                variables: std::collections::BTreeMap::new(),
                files: Vec::new(),
                danger: false,
            },
            started: Instant::now(),
            ready: None,
            exit_after: None,
            named: false,
        };
        let dirs = self.config().plugin_dirs.clone();
        let taken = |candidate: &str| dirs.first().is_some_and(|dir| dir.join(candidate).exists());
        let single =
            canonical.is_file() && !crate::package::is_zip_source(&canonical.to_string_lossy());
        describe_staged(&mut pending, staged.files, None, true, single, &taken);
        self.pending_confirmation = Some(pending);
        self.show_confirmation(&name, target)
    }

    /// Ask before running a plugin with variables an external URL supplied.
    fn begin_variables(
        &mut self,
        index: usize,
        env: std::collections::BTreeMap<String, String>,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
        let plugin = self.states()[index].plugin.clone();
        let kind = confirm::ConfirmationKind::Variables;
        let name = plugin.name().to_string();
        let plugin_id = plugin.id.clone();
        let id = match self.reserve_confirmation() {
            Ok(id) => id,
            Err(response) => return response,
        };
        self.pending_confirmation = Some(PendingConfirmation {
            summary: confirm::ConfirmationSummary {
                id,
                kind,
                name: name.clone(),
                plugin: Some(plugin_id.clone()),
                source: None,
                overwrite: false,
                preparing: false,
                warnings: confirm::warnings(&name, None, false, kind),
                variables: env.clone(),
                files: Vec::new(),
                danger: false,
            },
            started: Instant::now(),
            ready: Some(Ready::Variables {
                plugin_id: plugin_id.as_str().to_string(),
                env,
            }),
            exit_after: None,
            named: true,
        });
        self.show_confirmation(&name, target)
    }

    /// Take the one prompt slot, dropping an expired prompt first.
    fn reserve_confirmation(&mut self) -> Result<u64, ControlResponse> {
        if self.pending_confirmation.is_some() {
            let expired = self
                .pending_confirmation
                .as_ref()
                .is_some_and(|pending| pending.started.elapsed() >= confirm::PENDING_TTL);
            if !expired {
                return Err(ControlResponse::Error {
                    message: "a confirmation is already open".to_string(),
                });
            }
            log::info!("a confirmation expired; replaced");
            self.drop_confirmation();
        }
        let id = self.next_confirmation_id;
        self.next_confirmation_id += 1;
        Ok(id)
    }

    /// Show the pending prompt in the configuration window, or in a browser tab
    /// when no window can open. A session that can do neither refuses the
    /// request: nothing is installed without an answer.
    fn show_confirmation(
        &mut self,
        asked: &str,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
        let id = match self.pending_confirmation.as_ref() {
            Some(pending) => pending.summary.id,
            None => {
                return ControlResponse::Error {
                    message: "no confirmation is waiting".to_string(),
                }
            }
        };
        let window = self
            .presentation
            .open_settings_at(target, self.control.as_ref(), None, None);
        if let ControlResponse::Ok = window {
            log::info!("asking about {asked}");
            return ControlResponse::Confirming { id };
        }
        let result = self.control.as_ref().map_or_else(
            || Err("this session cannot show the confirmation a URL install needs".to_string()),
            |server| {
                let url = server.confirm_url(id)?;
                crate::platform::opener().open_url(&url)
            },
        );
        match result {
            Ok(()) => {
                log::info!("asking about {asked} in a browser tab");
                ControlResponse::Confirming { id }
            }
            Err(message) => {
                log::warn!("cannot show a confirmation: {message}");
                self.drop_confirmation();
                ControlResponse::Error {
                    message: "this session cannot show the confirmation a URL install needs"
                        .to_string(),
                }
            }
        }
    }

    /// Answer the open prompt: run what it asked about, or drop it.
    fn resolve_confirmation(
        &mut self,
        id: u64,
        accept: bool,
        name: Option<String>,
        always_allow: bool,
    ) -> ControlResponse {
        let Some(pending) = self.pending_confirmation.as_ref() else {
            return ControlResponse::Error {
                message: "that confirmation is no longer open".to_string(),
            };
        };
        if pending.summary.id != id {
            return ControlResponse::Error {
                message: "that confirmation is no longer open".to_string(),
            };
        }
        if pending.started.elapsed() >= confirm::PENDING_TTL {
            self.drop_confirmation();
            return ControlResponse::Error {
                message: "that confirmation is no longer open".to_string(),
            };
        }
        if !accept {
            // Cancel works while a source is still being fetched, so it is
            // checked before readiness.
            let message = format!("declined {}", pending.summary.name);
            match &pending.summary.source {
                Some(src) => log::info!("{message} from {src}"),
                None => log::info!("{message}"),
            }
            self.drop_confirmation();
            return ControlResponse::Notice { message };
        }
        if pending.ready.is_none() {
            return ControlResponse::Error {
                message: "the plugin is still being fetched".to_string(),
            };
        }
        let Some(pending) = self.pending_confirmation.take() else {
            return ControlResponse::Error {
                message: "that confirmation is no longer open".to_string(),
            };
        };
        let PendingConfirmation { summary, ready, .. } = pending;
        let Some(ready) = ready else {
            return ControlResponse::Error {
                message: "the plugin is still being fetched".to_string(),
            };
        };
        // What the page shows in its status line is the sentence logged here;
        // a source URL is in the log only, because it can be very long.
        let outcome: Result<String, String> = match ready {
            Ready::Install { files, single } => {
                let name = name.unwrap_or_else(|| summary.name.clone());
                let one_script = single;
                if one_script && !crate::install::file_name_ok(&name)
                    || !one_script && !crate::package::valid_package_name(&name)
                {
                    Err(format!("invalid plugin name {name:?}"))
                } else if one_script
                    && !plugin::staged_is_plugin(&name, files.first().map_or(&[][..], |f| &f.bytes))
                {
                    Err(format!(
                        "{name} would not be discovered: a plugin here is named .sh, or starts with a #! line"
                    ))
                } else {
                    plugin::ensure_plugin_dirs(self.config());
                    match self.config().plugin_dirs.first().cloned() {
                        None => Err("addplugin needs a plugin directory".to_string()),
                        Some(dir) => {
                            let exists_now = dir.join(&name).exists();
                            if exists_now && !summary.overwrite {
                                Err(format!("a plugin appeared at {name:?}; ask again"))
                            } else {
                                match self
                                    .installer
                                    .install(&name, &files, one_script, exists_now)
                                {
                                    Ok(target) => {
                                        let message = if one_script {
                                            match summary.source {
                                                Some(_) => format!(
                                                    "Successfully added plugin {name} from a url"
                                                ),
                                                None => format!(
                                                    "Successfully added plugin {name} from a link"
                                                ),
                                            }
                                        } else {
                                            format!("Successfully added package {name}")
                                        };
                                        match &summary.source {
                                            Some(src) => log::info!("{message}: {src}"),
                                            None => log::info!("{message}"),
                                        }
                                        log::debug!("wrote {}", target.display());
                                        self.reload_plugins();
                                        Ok(message)
                                    }
                                    Err(message) => Err(message),
                                }
                            }
                        }
                    }
                }
            }
            Ready::Ephemeral { bytes, exit_after } => {
                let name = name.unwrap_or_else(|| summary.name.clone());
                if !crate::install::file_name_ok(&name) {
                    Err(format!("invalid plugin name {name:?}"))
                } else {
                    match self.ephemeral.set(&name, &bytes, exit_after) {
                        Ok(()) => {
                            let message = format!("Successfully added ephemeral plugin {name}");
                            match &summary.source {
                                Some(src) => log::info!("{message}: {src}"),
                                None => log::info!("{message}"),
                            }
                            self.reload_plugins();
                            Ok(message)
                        }
                        Err(message) => Err(message),
                    }
                }
            }
            Ready::Variables { plugin_id, env } => {
                let index = self
                    .states()
                    .iter()
                    .position(|state| state.plugin.id == plugin_id.as_str());
                match index {
                    Some(index) => {
                        // The run consumes the variables by plugin id, so the
                        // insert precedes it.
                        self.host
                            .set_url_env(crate::plugin::PluginId::from(plugin_id.as_str()), env);
                        self.start_run(index, RefreshReason::Manual);
                        if always_allow {
                            let known = self
                                .config()
                                .refresh_env_allowed
                                .iter()
                                .any(|allowed| allowed.eq_ignore_ascii_case(&summary.name));
                            if !known {
                                self.config_mut()
                                    .refresh_env_allowed
                                    .push(summary.name.clone());
                                if let Err(e) = self.persist_config() {
                                    log::warn!("cannot record the URL variables allowance: {e}");
                                }
                            }
                        }
                        let message =
                            format!("refreshed {} with the variables from a link", summary.name);
                        log::info!("{message}");
                        Ok(message)
                    }
                    None => Err(format!("unknown plugin: {plugin_id}")),
                }
            }
        };
        self.drop_confirmation();
        match outcome {
            Ok(message) => ControlResponse::Notice { message },
            Err(message) => {
                log::warn!("{message}");
                ControlResponse::Error { message }
            }
        }
    }

    /// Drop the open prompt and forget the tokens minted for it.
    fn drop_confirmation(&mut self) {
        let Some(pending) = self.pending_confirmation.take() else {
            return;
        };
        if let Some(server) = &self.control {
            server.drop_scoped(pending.summary.id);
        }
    }

    fn refresh_all(&mut self) {
        for index in 0..self.states().len() {
            self.start_run(index, RefreshReason::Manual);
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
            .filter(|(_, state)| state.enabled)
            .nth(index)
            .map(|(position, _)| position)
    }

    /// Rename a plugin file to enable or disable it, then rediscover. The
    /// returned sentence is both the log line and the status the page shows.
    fn set_plugin_enabled(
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
    fn ephemeral_name(&self, path: &std::path::Path) -> Option<String> {
        self.ephemeral.name_of(path)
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
                let Some(index) = self.states().iter().position(|s| s.plugin.id == plugin) else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                self.start_run(index, RefreshReason::Manual);
                let message = format!(
                    "restarted plugin {}",
                    self.states_mut()[index].plugin.name()
                );
                log::info!("{message}");
                ControlResponse::Notice { message }
            }
            ControlRequest::RefreshAll => {
                self.refresh_all();
                let message = "refreshed every plugin".to_string();
                log::info!("{message}");
                ControlResponse::Notice { message }
            }
            ControlRequest::ReloadPlugins => {
                let message = self.reload_plugins();
                ControlResponse::Notice { message }
            }
            ControlRequest::AddPlugin { path } => self.begin_local_install(&path, target),
            ControlRequest::EditPlugin {
                path,
                name,
                interval,
                enabled,
            } => {
                self.stop_plugins_at(&path);
                let result = plugin::apply_edit(
                    &path,
                    &name,
                    &interval,
                    enabled,
                    &self.config().plugin_dirs,
                );
                match result {
                    Ok(target) => {
                        let message =
                            format!("renamed plugin {} to {}", path.display(), target.display());
                        log::info!("{message}");
                        let from = plugin::name_parts(&path).0;
                        let to = plugin::name_parts(&target).0;
                        if from != to && self.config_mut().rename_plugin_environment(&from, &to) {
                            if let Err(e) = self.persist_config() {
                                log::warn!("cannot write configuration: {e}");
                            }
                        }
                        self.reload_plugins();
                        ControlResponse::Renamed { name: to, message }
                    }
                    Err(error) => ControlResponse::Error {
                        message: error.to_string(),
                    },
                }
            }
            ControlRequest::PluginSource { plugin } => {
                match self.states().iter().find(|state| state.plugin.id == plugin) {
                    Some(state) => match plugin::source_text(state.plugin.entry(), 256 * 1024) {
                        Ok((text, truncated)) => ControlResponse::Source { text, truncated },
                        Err(error) => ControlResponse::Error {
                            message: error.to_string(),
                        },
                    },
                    None => ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    },
                }
            }
            ControlRequest::RemovePlugin { path } => {
                self.stop_plugins_at(&path);
                if self
                    .config_mut()
                    .forget_plugin_environment(&plugin::name_parts(&path).0)
                {
                    if let Err(e) = self.persist_config() {
                        log::warn!("cannot write configuration: {e}");
                    }
                }
                if let Some(name) = self.ephemeral_name(&path) {
                    return match self.ephemeral.set(&name, b"", None) {
                        Ok(()) => {
                            let message = format!("removed ephemeral plugin {name}");
                            log::info!("{message}");
                            self.reload_plugins();
                            ControlResponse::Notice { message }
                        }
                        Err(message) => ControlResponse::Error { message },
                    };
                }
                match plugin::remove_plugin(&path, &self.config().plugin_dirs) {
                    Ok(()) => {
                        let message = format!("removed plugin {}", path.display());
                        log::info!("{message}");
                        self.reload_plugins();
                        ControlResponse::Notice { message }
                    }
                    Err(e) => ControlResponse::Error {
                        message: format!("{e:#}"),
                    },
                }
            }
            ControlRequest::SetPluginEnabled { path, enabled } => {
                match self.set_plugin_enabled(&path, enabled) {
                    Ok(message) => ControlResponse::Notice { message },
                    Err(message) => ControlResponse::Error { message },
                }
            }
            ControlRequest::SetPluginEnvironment {
                plugin,
                environment,
            } => {
                let Some(state) = self.states().iter().find(|state| state.plugin.id == plugin)
                else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                let key = state.plugin.paths.name_part.clone();
                let canonical = match &environment {
                    Some(name) => match self.config().environment_named(name) {
                        // `Default` is what an absent mapping means, so it is
                        // never stored.
                        Some(entry) if entry.is_default() => None,
                        Some(entry) => Some(entry.name.clone()),
                        None => {
                            return ControlResponse::Error {
                                message: format!("unknown environment: {name}"),
                            }
                        }
                    },
                    None => None,
                };
                let mut notice = None;
                if self
                    .config_mut()
                    .set_plugin_environment(&key, canonical.as_deref())
                {
                    if let Err(e) = self.persist_config() {
                        return ControlResponse::Error { message: e };
                    }
                    let message = format!(
                        "plugin {key}: environment {}",
                        canonical.as_deref().unwrap_or("Default")
                    );
                    log::info!("{message}");
                    notice = Some(message);
                }
                // A plugin whose environment was just created has to run in it.
                self.reload_plugins();
                match notice {
                    Some(message) => ControlResponse::Notice { message },
                    None => ControlResponse::Ok,
                }
            }
            ControlRequest::ValidateDraft { config } => {
                let audit = config.audit();
                ControlResponse::Problems {
                    errors: audit.errors,
                    repairs: audit.repairs,
                }
            }
            ControlRequest::SaveConfig { config } => match self.save_config(*config) {
                Err(SaveFailure::Problems(audit)) => ControlResponse::Problems {
                    errors: audit.errors,
                    repairs: audit.repairs,
                },
                Err(SaveFailure::Message(message)) => ControlResponse::Error { message },
                Ok(message) => {
                    // A mode that no longer paints the screen drops the picture
                    // it kept, and a mode that now wants one takes it.
                    self.presentation.forget_stale_backdrop();
                    if self.presentation.wants_screen_picture()
                        && !self.presentation.backdrop_ready()
                    {
                        self.presentation.refresh_backdrop();
                    }
                    ControlResponse::Notice { message }
                }
            },
            ControlRequest::SaveVariables { plugin, values } => {
                let Some(index) = self.states().iter().position(|s| s.plugin.id == plugin) else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                let state = &self.states()[index];
                let variables = &state.plugin.metadata.variables;
                if variables.is_empty() {
                    return ControlResponse::Error {
                        message: "plugin declares no variables".to_string(),
                    };
                }
                let path = state.plugin.paths.vars.clone();
                let result = crate::metadata::ensure_vars_file(&path, variables)
                    .and_then(|path| crate::metadata::read_vars(&path))
                    .and_then(|existing| {
                        crate::metadata::merge_variable_values(variables, &existing, &values)
                    })
                    .and_then(|merged| crate::metadata::write_vars(&path, &merged));
                match result {
                    Ok(()) => {
                        let name = self.states()[index].plugin.name().to_string();
                        let message = format!("variables saved for {name}");
                        logging::plugin_log(
                            &self.states()[index].plugin.id,
                            log::Level::Info,
                            format_args!("{message}"),
                        );
                        self.start_run(index, RefreshReason::Manual);
                        ControlResponse::Notice { message }
                    }
                    Err(message) => ControlResponse::Error { message },
                }
            }
            ControlRequest::Preview { plugin } => {
                match self.presentation.preview_png(&self.host, &plugin) {
                    Ok((png, width, height)) => ControlResponse::Preview { png, width, height },
                    Err(message) => ControlResponse::Error { message },
                }
            }
            ControlRequest::OpenSettings => {
                self.presentation
                    .open_settings_at(target, self.control.as_ref(), None, None)
            }
            ControlRequest::SettingsPage { plugin, tab } => {
                // The window process names no place; the tray's pending hint
                // says where the click that opened it pointed.
                let hint = self
                    .control
                    .as_ref()
                    .and_then(|server| server.take_page_hint());
                let plugin = plugin.or_else(|| hint.as_ref().map(|(plugin, _)| plugin.clone()));
                let tab = tab.or_else(|| hint.as_ref().map(|(_, tab)| tab.clone()));
                match self
                    .control
                    .as_ref()
                    .map(|server| server.settings_url_at(plugin.as_deref(), tab.as_deref()))
                {
                    Some(Ok(url)) => ControlResponse::SettingsUrl { url },
                    Some(Err(message)) => ControlResponse::Error { message },
                    None => ControlResponse::Error {
                        message: "the control server is unavailable".to_string(),
                    },
                }
            }
            // The tray has no window of its own, and GTK on Wayland refuses to
            // map a dialog whose parent is not topmost (`Tried to map a popup
            // with a non-top most parent`). The configuration window is a real
            // window, so it runs the chooser when it exists.
            ControlRequest::PickFile => ControlResponse::Path {
                path: Self::choose(kind_file()),
            },
            ControlRequest::PickDirectory => ControlResponse::Path {
                path: Self::choose(kind_directory()),
            },
            // The menu process draws what the tray knows: the document once,
            // the rows while it is open, and the actions it reports.
            ControlRequest::MenuDocument {
                plugin,
                opaque,
                device_pixels,
                damage,
            } => {
                let Some(index) = self
                    .states()
                    .iter()
                    .position(|state| state.plugin.id == plugin)
                else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                let Some(model) =
                    self.presentation
                        .model(&self.host, self.control.is_some(), index)
                else {
                    return ControlResponse::Error {
                        message: "the menu cannot be built".to_string(),
                    };
                };
                // A surface whose page is in device pixels needs the anchor in
                // them: it was stored in logical pixels, which is what the tray
                // host and the Wayland surfaces speak.
                let anchor = self
                    .presentation
                    .menu_anchor(index)
                    .map(|anchor| {
                        if device_pixels {
                            anchor.scaled(self.presentation.monitor_factor())
                        } else {
                            anchor
                        }
                    })
                    .unwrap_or(menu::html::MenuAnchor::Tray {
                        x: 0.0,
                        y: 0.0,
                        width: 0.0,
                        height: 0.0,
                    });
                log::debug!(
                    "menu document: opaque {opaque}, device pixels {device_pixels}, damage {damage}"
                );
                let html = menu::html::document(
                    &self.states()[index].plugin,
                    &model.nodes,
                    anchor,
                    self.presentation.theme(),
                    self.presentation.scale(),
                    self.config().menu_scale,
                    opaque,
                    crate::webview::system_font_px(),
                    damage,
                    self.config().menu_shadow_enabled(),
                    self.config().hide_empty_icon_column,
                );
                ControlResponse::MenuHtml { html }
            }
            ControlRequest::Trigger { action } => {
                match self
                    .presentation
                    .resolve_trigger(&self.host, self.control.is_some(), &action)
                {
                    Some(id) => match self.presentation.action(&id) {
                        Some(click) => {
                            self.dispatch(target, click);
                            ControlResponse::Ok
                        }
                        None => ControlResponse::Error {
                            message: format!("{action:?} names no action"),
                        },
                    },
                    None => ControlResponse::Error {
                        message: format!(
                        "no action named {action:?}: pass an action id, or <plugin>:<row title>"
                    ),
                    },
                }
            }
            ControlRequest::Url { url } => {
                // The tray's own record of what arrived, before it is judged:
                // the client that sent it may have had no console, and the
                // settings window shows this ring, not another process's log
                // file. A URL that fails to parse is still what came in.
                log::info!("URL request: {url}");
                match crate::url::parse(&url) {
                    Ok(command) => self.run_scheme_command(command, Origin::Cli, target),
                    Err(error) => {
                        log::warn!("{error}");
                        ControlResponse::Error {
                            message: error.to_string(),
                        }
                    }
                }
            }
            ControlRequest::Confirmation { id } => {
                let pending = self.pending_confirmation.as_ref().filter(|pending| {
                    pending.summary.id == id && pending.started.elapsed() < confirm::PENDING_TTL
                });
                match pending {
                    None => ControlResponse::Error {
                        message: "that confirmation is no longer open".to_string(),
                    },
                    Some(pending) => ControlResponse::Confirmation {
                        confirmation: pending.ready.as_ref().map(|ready| {
                            Box::new(confirm::Confirmation {
                                summary: pending.summary.clone(),
                                body: match ready {
                                    // The primary text file keeps the browser
                                    // fallback readable without the page.
                                    Ready::Install { files, .. } => files
                                        .iter()
                                        .find(|file| {
                                            crate::package::kind_of(&file.path, &file.bytes)
                                                == confirm::FileKind::Text
                                        })
                                        .map(|file| body_text(&file.bytes))
                                        .unwrap_or_default(),
                                    Ready::Ephemeral { bytes, .. } => body_text(bytes),
                                    Ready::Variables { .. } => String::new(),
                                },
                                files: match ready {
                                    Ready::Install { files, .. } => previews(files),
                                    Ready::Ephemeral { bytes, .. } => {
                                        previews(&[crate::package::StagedFile {
                                            path: std::path::PathBuf::from(&pending.summary.name),
                                            bytes: bytes.clone(),
                                        }])
                                    }
                                    Ready::Variables { .. } => Vec::new(),
                                },
                            })
                        }),
                    },
                }
            }
            ControlRequest::ResolveConfirmation {
                id,
                accept,
                name,
                always_allow,
            } => self.resolve_confirmation(id, accept, name, always_allow),
            ControlRequest::PluginName {
                name,
                ephemeral,
                package,
            } => ControlResponse::PluginName {
                valid: if package {
                    crate::package::valid_package_name(&name)
                } else {
                    crate::install::file_name_ok(&name)
                },
                taken: if ephemeral {
                    self.ephemeral.taken(&name)
                } else {
                    self.config()
                        .plugin_dirs
                        .first()
                        .is_some_and(|dir| dir.join(&name).exists())
                },
            },
            ControlRequest::MenuBackdrop { monitor } => {
                if self.presentation.wants_screen_picture() && !self.presentation.backdrop_ready() {
                    // The grab for this menu is in flight (or was never asked
                    // for): wait for it rather than answer "no picture" while
                    // the menu is already opening. Bounded, because the portal
                    // may be waiting for the person to allow it.
                    self.presentation.refresh_backdrop();
                    let waited = self
                        .presentation
                        .wait_backdrop(std::time::Duration::from_millis(900));
                    if !waited {
                        log::debug!("no screen picture after 900 ms; the menu opens transparent");
                    }
                }
                ControlResponse::Backdrop {
                    uri: if self.presentation.wants_screen_picture() {
                        self.presentation.backdrop_uri(monitor, 640)
                    } else {
                        None
                    },
                    // An X11 *session* can be read by the process that draws
                    // the menu; a Wayland session cannot, whatever surface the
                    // menu happens to be drawn on.
                    direct: crate::webview::screen_grab_possible(),
                }
            }
            ControlRequest::MenuRows { plugin, applied } => {
                let Some(index) = self
                    .states()
                    .iter()
                    .position(|state| state.plugin.id == plugin)
                else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                // The signature is the whole comparison: an unchanged menu is
                // answered without building it, which is what the 700 ms poll
                // needs to stay cheap.
                let signature =
                    self.presentation
                        .menu_signature_for(&self.host, self.control.is_some(), index);
                if applied == signature {
                    return ControlResponse::RowsUnchanged;
                }
                let Some(model) =
                    self.presentation
                        .model(&self.host, self.control.is_some(), index)
                else {
                    return ControlResponse::Error {
                        message: "the menu cannot be built".to_string(),
                    };
                };
                ControlResponse::Rows {
                    rows: menu::html::body(
                        &model.nodes,
                        self.presentation.theme(),
                        self.presentation.scale(),
                        self.config().hide_empty_icon_column,
                    ),
                    dark: self.presentation.theme().is_dark(),
                    signature,
                }
            }
            ControlRequest::MenuEvent { plugin, message } => {
                self.on_webview_ipc(target, &plugin, &message);
                ControlResponse::Ok
            }
            ControlRequest::LogHistory => {
                let path = crate::platform::log_file_path();
                match control::read_log_history(&path, logging::file_start_offset()) {
                    Ok((text, lines, truncated)) => ControlResponse::History {
                        text,
                        lines,
                        truncated,
                    },
                    Err(message) => ControlResponse::Error { message },
                }
            }
            ControlRequest::OpenConfigFolder => {
                let path = self
                    .store
                    .path()
                    .parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_else(|| self.store.path().to_path_buf());
                open_path(&path)
            }
            ControlRequest::OpenLogFile => open_path(&crate::platform::log_file_path()),
            ControlRequest::OpenLogFolder => {
                let path = crate::platform::log_file_path();
                let folder = path.parent().map(std::path::Path::to_path_buf);
                match folder {
                    Some(folder) => open_path(&folder),
                    None => ControlResponse::Error {
                        message: format!("{} has no parent directory", path.display()),
                    },
                }
            }
            ControlRequest::OpenPluginFolder => {
                let dir = self
                    .config()
                    .plugin_dirs
                    .first()
                    .cloned()
                    .unwrap_or_else(crate::platform::default_plugin_dir);
                open_path(&dir)
            }
            ControlRequest::PopupMenu { plugin } => {
                let Some(index) = self.states().iter().position(|s| s.plugin.id == plugin) else {
                    return ControlResponse::Error {
                        message: format!("unknown plugin: {plugin}"),
                    };
                };
                if !crate::webview::rich_supported() {
                    return ControlResponse::Error {
                        message: "the rich menu renderer is unavailable in this session"
                            .to_string(),
                    };
                }
                if self.config().menu_renderer == "native" {
                    return ControlResponse::Error {
                        message: "menu_renderer is native".to_string(),
                    };
                }
                if self.presentation.rich_menu_failed(index) {
                    return ControlResponse::Error {
                        message: "cannot open the rich menu".to_string(),
                    };
                }
                self.presentation.present_menu_at_icon(
                    &self.host,
                    self.control.as_ref(),
                    target,
                    index,
                );
                if self.presentation.has_popup(index) {
                    ControlResponse::Ok
                } else {
                    ControlResponse::Error {
                        message: "cannot open the rich menu".to_string(),
                    }
                }
            }
        }
    }

    /// Write the in-memory configuration to the configured path, keeping the
    /// command-line plugin directories out of the file.
    fn persist_config(&self) -> Result<(), String> {
        self.store.persist()
    }

    fn save_config(&mut self, mut next: Config) -> Result<String, SaveFailure> {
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
    bounded.droptypes = metadata
        .droptypes
        .iter()
        .take(SNAPSHOT_ITEMS_LIMIT)
        .map(|item| clipped(item, SNAPSHOT_LINE_LIMIT))
        .collect();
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

fn kind_file() -> &'static str {
    "file"
}

fn kind_directory() -> &'static str {
    "directory"
}

/// Open one of the application's own paths with the platform opener.
fn open_path(path: &std::path::Path) -> ControlResponse {
    match crate::platform::opener().open_url(&path.to_string_lossy()) {
        Ok(()) => ControlResponse::Ok,
        Err(message) => ControlResponse::Error { message },
    }
}

/// Fill a prompt from what was staged: every file it will write, the sentence a
/// package carrying something unreadable must show, and — when the request
/// named no target — the package's own root as the name.
fn describe_staged(
    pending: &mut PendingConfirmation,
    files: Vec<crate::package::StagedFile>,
    root: Option<String>,
    named: bool,
    single: bool,
    taken: &dyn Fn(&str) -> bool,
) {
    let before = pending.summary.name.clone();
    if !named {
        if let Some(root) = root {
            let root = root.strip_suffix(".swiftbar").unwrap_or(&root).to_string();
            if crate::package::valid_package_name(&root) {
                pending.summary.name = root;
            }
        }
    }
    // A name the prompt already carries was checked when it was chosen; only a
    // name the package brought itself has to be checked here.
    if pending.summary.name != before {
        pending.summary.overwrite = taken(&pending.summary.name);
    }
    pending.summary.files = files
        .iter()
        .map(|file| confirm::PendingFile {
            path: file.path.to_string_lossy().replace('\\', "/"),
            bytes: file.bytes.len() as u64,
            kind: crate::package::kind_of(&file.path, &file.bytes),
        })
        .collect();
    pending.summary.warnings = confirm::warnings(
        &pending.summary.name,
        pending.summary.source.as_deref(),
        pending.summary.overwrite,
        pending.summary.kind,
    );
    pending.summary.danger = false;
    if let Some(warning) = confirm::binary_warning(&pending.summary.files) {
        pending.summary.danger = true;
        pending.summary.warnings.push(warning);
    }
    pending.summary.preparing = false;
    pending.ready = Some(match pending.summary.kind {
        confirm::ConfirmationKind::Ephemeral => {
            let bytes = files
                .into_iter()
                .next()
                .map(|file| file.bytes)
                .unwrap_or_default();
            Ready::Ephemeral {
                bytes,
                exit_after: pending.exit_after,
            }
        }
        _ => Ready::Install { files, single },
    });
}

/// Most files a prompt shows the contents of; the rest it lists only.
const MAX_PREVIEWS: usize = 24;
/// Most bytes of a text file a prompt shows.
const PREVIEW_TEXT_BYTES: usize = 16 * 1024;
/// Largest edge of an image preview, so the page draws it quickly.
const PREVIEW_IMAGE_PX: u32 = 256;

/// The files a prompt shows: text to read, pictures to look at, or a name.
fn previews(files: &[crate::package::StagedFile]) -> Vec<confirm::FilePreview> {
    files
        .iter()
        .take(MAX_PREVIEWS)
        .map(|file| {
            let kind = crate::package::kind_of(&file.path, &file.bytes);
            let path = file.path.to_string_lossy().replace('\\', "/");
            match kind {
                confirm::FileKind::Text => confirm::FilePreview {
                    path,
                    kind,
                    text: Some(
                        String::from_utf8_lossy(
                            &file.bytes[..file.bytes.len().min(PREVIEW_TEXT_BYTES)],
                        )
                        .into_owned(),
                    ),
                    truncated: file.bytes.len() > PREVIEW_TEXT_BYTES,
                    image: None,
                },
                confirm::FileKind::Image => confirm::FilePreview {
                    path,
                    kind,
                    text: None,
                    truncated: false,
                    image: image_preview(&file.path, &file.bytes),
                },
                confirm::FileKind::Binary => confirm::FilePreview {
                    path,
                    kind,
                    text: None,
                    truncated: false,
                    image: None,
                },
            }
        })
        .collect()
}

/// A picture as a data URI the page can draw: the SVG source itself, or a
/// raster scaled to a preview. `None` when the bytes are not a picture this
/// build can read, so the prompt lists the file without one.
fn image_preview(path: &std::path::Path, bytes: &[u8]) -> Option<String> {
    use base64::Engine;
    let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if extension == "svg" {
        return Some(format!("data:image/svg+xml;base64,{}", encode(bytes)));
    }
    let wrapped = format!("data:application/octet-stream;base64,{}", encode(bytes));
    let image =
        crate::icons::decode_image(&wrapped, crate::theme::Theme::Light, [0, 0, 0], false, None)
            .ok()?;
    let scaled = image::DynamicImage::ImageRgba8(image).resize(
        PREVIEW_IMAGE_PX,
        PREVIEW_IMAGE_PX,
        image::imageops::FilterType::Triangle,
    );
    crate::menu::html::png_data_uri(&scaled.to_rgba8())
}

/// A prompt shows the code as text. A binary body is still installable, so it
/// is described rather than refused.
fn body_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => format!("the file is not text ({} bytes)", bytes.len()),
    }
}

/// The name rule a plugin file must satisfy, shared by the writer and the
/// prompt's name check so a name the page accepts is one the writer takes.
///
/// Discovery ignores dot names and reads the suffixes as sidecars, so a name
/// with either would report success for a plugin that never appears.
pub fn run(
    config: Config,
    config_path: Option<PathBuf>,
    plugin_dir_override: Vec<PathBuf>,
) -> anyhow::Result<()> {
    // The renderer mitigation is an environment variable the engine's driver
    // reads when the first webview starts: the tray hosts `webview=true`
    // documents itself, so it needs the same protection the menu and settings
    // processes apply. A no-op off Linux.
    crate::webview::apply_webview_quirks();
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
    // A notification's click is only delivered to a delegate that was in place
    // before it was posted.
    crate::platform::notifier().prepare();
    let proxy = event_loop.create_proxy();
    let control = match ControlServer::start(proxy.clone()) {
        Ok(server) => Some(server),
        Err(e) => {
            log::warn!("control server unavailable: {e:#}");
            None
        }
    };
    let config_path = config_path.unwrap_or_else(crate::config::default_config_path);
    // A first run writes the configuration once, so the platform's own launch
    // templates are there to read and edit instead of living only in the code.
    if !config_path.exists() {
        match config.write_to(&config_path) {
            Ok(()) => log::info!("wrote configuration {}", config_path.display()),
            Err(e) => log::warn!(
                "cannot write configuration {}: {e:#}",
                config_path.display()
            ),
        }
    }
    // The configuration file is the source of truth for both OS integrations:
    // an edit applies at the next start, a save applies at once. A failure is
    // not fatal. Only macOS is quiet about it: a development build there has no
    // bundle, so it would say so on every start.
    let quiet = cfg!(target_os = "macos");
    if let Err(e) = crate::platform::autostart().set_enabled(config.run_at_startup) {
        let message = format!(
            "cannot {} running at startup: {e}",
            if config.run_at_startup {
                "enable"
            } else {
                "disable"
            }
        );
        if quiet {
            log::debug!("{message}");
        } else {
            log::warn!("{message}");
        }
    }
    let applied = match config.url_access_level() {
        crate::url::Access::All => crate::url::register_scheme(),
        _ => crate::url::unregister_scheme(),
    };
    if let Err(e) = applied {
        if quiet {
            log::debug!("URL handler: {e}");
        } else {
            log::warn!("URL handler: {e}");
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

    // The grab covers the whole desktop, so the crop of one monitor can be
    // placed: the union of every monitor's rectangle.
    let desktop = event_loop
        .available_monitors()
        .map(|monitor| {
            let position = monitor.position();
            let size = monitor.size();
            (
                f64::from(position.x),
                f64::from(position.y),
                f64::from(size.width),
                f64::from(size.height),
            )
        })
        .reduce(|left, right| {
            let x = left.0.min(right.0);
            let y = left.1.min(right.1);
            let right_edge = (left.0 + left.2).max(right.0 + right.2);
            let bottom_edge = (left.1 + left.3).max(right.1 + right.3);
            (x, y, right_edge - x, bottom_edge - y)
        })
        .unwrap_or((0.0, 0.0, 1920.0, 1080.0));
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
        desktop,
    );
    event_loop.run(move |event, event_loop, control_flow| {
        *control_flow = ControlFlow::WaitUntil(app.host.next_deadline(Instant::now()));
        match event {
            Event::NewEvents(StartCause::Init) => {
                app.initialize();
            }
            Event::UserEvent(UserEvent::Menu(id)) => app.on_menu(event_loop, id),
            Event::UserEvent(UserEvent::Tray(event)) => app.on_tray(event_loop, event),
            Event::UserEvent(UserEvent::RunDone {
                plugin,
                result,
                reason,
                seq,
            }) => {
                let Some(index) =
                    app.host
                        .apply_result(&plugin, result, reason, seq, Instant::now())
                else {
                    return;
                };
                app.presentation.settle(
                    &app.host,
                    app.control.as_ref(),
                    app.control.is_some(),
                    event_loop,
                    index,
                );
            }
            Event::UserEvent(UserEvent::StreamFrame {
                plugin,
                seq,
                frame,
                truncated,
                reason,
            }) => {
                let Some(index) =
                    app.host
                        .apply_frame(&plugin, seq, &frame, truncated, reason, Instant::now())
                else {
                    return;
                };
                app.presentation.settle(
                    &app.host,
                    app.control.as_ref(),
                    app.control.is_some(),
                    event_loop,
                    index,
                );
            }
            Event::UserEvent(UserEvent::StreamEnded {
                plugin,
                seq,
                status,
                stderr,
                cancelled,
            }) => {
                let Some(index) = app.host.apply_stream_end(
                    &plugin,
                    seq,
                    status,
                    &stderr,
                    cancelled,
                    Instant::now(),
                ) else {
                    return;
                };
                app.presentation.settle(
                    &app.host,
                    app.control.as_ref(),
                    app.control.is_some(),
                    event_loop,
                    index,
                );
            }
            Event::UserEvent(UserEvent::Refresh { plugin, reason }) => {
                match app.host.position(&plugin) {
                    Some(index) => app.start_run(index, reason),
                    None => log::debug!("ignoring refresh for removed plugin {plugin}"),
                }
            }
            Event::UserEvent(UserEvent::PortalShortcut(chord)) => {
                let action_id = app.presentation.action_for_chord(&chord);
                match action_id.and_then(|id| app.presentation.action(&id)) {
                    Some(action) => app.dispatch(event_loop, action),
                    None => log::debug!("portal shortcut {chord} has no action"),
                }
            }
            Event::UserEvent(UserEvent::Hotkey(id)) => {
                let Some(action_id) = app.presentation.action_for(id) else {
                    log::debug!("global shortcut {id} has no registration");
                    return;
                };
                match app.presentation.action(&action_id) {
                    Some(action) => app.dispatch(event_loop, action),
                    None => log::debug!("global shortcut {action_id} has no action"),
                }
            }
            Event::UserEvent(UserEvent::Tick) => app.on_tick(),
            Event::UserEvent(UserEvent::Scheme { url }) => match crate::url::parse(&url) {
                Ok(command) => {
                    if let ControlResponse::Error { message } =
                        app.run_scheme_command(command, Origin::Internal, event_loop)
                    {
                        log::warn!("{message}");
                    }
                }
                Err(message) => log::warn!("{message}"),
            },
            Event::UserEvent(UserEvent::SchemeApplied { outcome, reload }) => match outcome {
                Ok(message) => {
                    log::info!("{message}");
                    if reload {
                        app.reload_plugins();
                    }
                }
                Err(message) => log::warn!("{message}"),
            },
            Event::UserEvent(UserEvent::SchemeDownloaded {
                name,
                body,
                exit_after,
            }) => match app.ephemeral.set(&name, &body, exit_after) {
                Ok(()) => {
                    log::info!("ephemeral plugin {name} set");
                    app.reload_plugins();
                }
                Err(message) => log::warn!("{message}"),
            },
            Event::UserEvent(UserEvent::ConfirmationReady { id, outcome }) => {
                let applies = app
                    .pending_confirmation
                    .as_ref()
                    .is_some_and(|pending| pending.summary.id == id);
                if !applies {
                    log::debug!("a confirmation closed before its plugin arrived");
                    return;
                }
                match outcome {
                    Ok((root, files)) => {
                        let dirs = app.config().plugin_dirs.clone();
                        let taken = |candidate: &str| {
                            dirs.first().is_some_and(|dir| dir.join(candidate).exists())
                        };
                        if let Some(pending) = app.pending_confirmation.as_mut() {
                            let named = pending.named;
                            // Only an inline body or a bare script URL is one
                            // file; a download that produced one file is still
                            // a package.
                            describe_staged(pending, files, root, named, false, &taken);
                        }
                    }
                    Err(message) => {
                        // A prompt whose code cannot be fetched has nothing to
                        // ask about: it is dropped, and the log says why.
                        let source = app
                            .pending_confirmation
                            .as_ref()
                            .and_then(|pending| pending.summary.source.clone())
                            .unwrap_or_default();
                        app.drop_confirmation();
                        log::warn!("cannot fetch {source}: {message}");
                    }
                }
            }
            Event::UserEvent(UserEvent::OpenWebView { plugin, request }) => {
                app.presentation
                    .open_webview(event_loop, &app.host, plugin, request);
            }
            Event::UserEvent(UserEvent::WebviewIpc { plugin, message }) => {
                app.on_webview_ipc(event_loop, &plugin, &message);
            }
            Event::UserEvent(UserEvent::WebviewZoom { plugin }) => {
                app.presentation.apply_document_zoom(&plugin);
            }
            Event::WindowEvent {
                window_id, event, ..
            } => app.presentation.on_window_event(window_id, event),
            Event::UserEvent(UserEvent::MenuProcessEnded { plugin }) => {
                // A process spawned since is a different menu and stays. An
                // entry whose process is gone can never be presented again, so
                // keeping it would silently eat every later click.
                app.presentation
                    .forget_dead_menu_process(&app.host, &plugin);
            }
            Event::UserEvent(UserEvent::MenuProcessFailed { plugin }) => {
                app.presentation.menu_process_failed(&app.host, &plugin);
            }
            Event::UserEvent(UserEvent::Control { request, reply }) => {
                // A chooser can stay open for minutes, so it runs off this
                // thread and answers when the person is done. Other platforms
                // present their dialogs on the main thread and keep the call
                // where it is.
                #[cfg(target_os = "linux")]
                let off_thread = matches!(
                    request,
                    ControlRequest::PickFile | ControlRequest::PickDirectory
                );
                #[cfg(not(target_os = "linux"))]
                let off_thread = false;
                if off_thread {
                    std::thread::spawn(move || {
                        let response = App::choose_on_thread(request);
                        if let Err(e) = reply.send(response) {
                            log::debug!("control reply dropped: {e}");
                        }
                    });
                } else {
                    let response = app.handle_control(request, event_loop);
                    if let Err(e) = reply.send(response) {
                        log::debug!("control reply dropped: {e}");
                    }
                }
            }
            // macOS delivers a registered scheme as an Apple Event, not as a
            // command line, so the URL arrives here rather than in `main`.
            Event::Opened { urls } => {
                for url in urls {
                    match crate::url::parse(url.as_str()) {
                        Ok(command) => {
                            if let ControlResponse::Error { message } =
                                app.run_scheme_command(command, Origin::Handler, event_loop)
                            {
                                log::warn!("{message}");
                            }
                        }
                        Err(message) => log::warn!("{message}"),
                    }
                }
            }
            Event::LoopDestroyed => {
                if crate::webview::settings_window_is_separate() {
                    control::close_settings_window();
                }
                app.kill_all();
                app.control = None;
            }
            _ => {}
        }
    });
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

#[cfg(test)]
mod tests {
    use super::{click_policy, confirm_kind, known_plugin_keys, page_anchor, url_refusal, Origin};
    use crate::config::{Config, Override};
    use crate::confirm::ConfirmationKind;
    use crate::plugin;
    use std::collections::BTreeMap;

    /// What a request installs decides the name rule and the write: an inline
    /// body or a bare script URL is one file, while an archive is a package even
    /// when it holds a single `plugin.sh` — installing that as a file would put
    /// it under the archive's name with no interval.
    #[test]
    fn an_archive_is_always_a_package() {
        use crate::url::{PluginSource, PluginSources};
        assert!(crate::install::is_one_script(&PluginSources::Single(
            PluginSource::Content("echo hi".into())
        )));
        assert!(crate::install::is_one_script(&PluginSources::Single(
            PluginSource::Url("https://example.com/weather.5m.sh".into())
        )));
        assert!(!crate::install::is_one_script(&PluginSources::Single(
            PluginSource::Url("https://example.com/fx.zip".into())
        )));
        assert!(!crate::install::is_one_script(&PluginSources::Files(vec![
            "https://example.com/a.sh".into()
        ])));
    }

    /// A mapping names a plugin that exists, so a save keeps it while the
    /// plugin is here — including one a configuration override hides, which a
    /// plain discovery pass does not return.
    #[test]
    fn a_save_keeps_mappings_for_plugins_an_override_hides() {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-known-keys-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("kept.1m.sh"), "#!/bin/sh\necho kept\n").unwrap();
        std::fs::write(dir.join("hidden.1m.sh"), "#!/bin/sh\necho hidden\n").unwrap();
        let config = Config {
            plugin_dirs: vec![dir.clone()],
            overrides: vec![Override {
                path: "hidden.*".into(),
                enabled: Some(false),
            }],
            ..Config::default()
        };
        let discovered: Vec<String> = plugin::discover(&config)
            .into_iter()
            .map(|plugin| plugin.name().to_string())
            .collect();
        assert_eq!(discovered, ["kept"], "the override hides `hidden`");
        let keys = known_plugin_keys(&config, &[]);
        assert!(keys.contains("kept"), "{keys:?}");
        assert!(keys.contains("hidden"), "{keys:?}");

        // A file renamed `.disabled` is not in the walk, so the disabled list
        // carries it.
        let keys = known_plugin_keys(
            &config,
            &[plugin::DisabledPlugin {
                name: "sleepy".into(),
                name_part: "sleepy".into(),
                path: dir.join("sleepy.1m.sh.disabled"),
            }],
        );
        assert!(keys.contains("sleepy"), "{keys:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A name is claimed by a check and a rename, and the prompt decides
    /// replacement from what the reader was told: the writer honours that
    /// decision and refuses a name discovery would not find.
    #[test]
    fn a_plugin_name_is_written_once_unless_replaced() {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-write-plugin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let first =
            crate::install::write_for_test(&dir, "x.1m.sh", b"#!/bin/sh\necho one\n", false)
                .unwrap();
        assert_eq!(std::fs::read(&first).unwrap(), b"#!/bin/sh\necho one\n");

        let refused =
            crate::install::write_for_test(&dir, "x.1m.sh", b"#!/bin/sh\necho two\n", false)
                .unwrap_err();
        assert!(refused.starts_with("plugin already exists"), "{refused}");
        assert_eq!(std::fs::read(&first).unwrap(), b"#!/bin/sh\necho one\n");

        crate::install::write_for_test(&dir, "x.1m.sh", b"#!/bin/sh\necho two\n", true).unwrap();
        assert_eq!(std::fs::read(&first).unwrap(), b"#!/bin/sh\necho two\n");

        let invalid = crate::install::write_for_test(&dir, "../x", b"", true).unwrap_err();
        assert_eq!(invalid, "invalid plugin name \"../x\"");

        // The staging file is gone either way: only the plugin is left.
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, ["x.1m.sh"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A menu row names code that is installed, so its command runs at once. A
    /// URL from anywhere else asks first, and only where the command installs
    /// code or changes what a plugin runs.
    #[test]
    fn only_an_external_caller_is_asked_before_code_runs() {
        use crate::url::{Command, EphemeralBody, Notification, PluginSource};
        let env = std::collections::BTreeMap::from([("FOO".to_string(), "bar".to_string())]);
        let install = Command::AddPlugin {
            name: None,
            sources: crate::url::PluginSources::Single(PluginSource::Url(
                "https://example.com/x.1m.sh".into(),
            )),
        };
        let ephemeral = Command::SetEphemeralPlugin {
            name: "e".into(),
            body: EphemeralBody::Content("#!/bin/sh\necho hi\n".into()),
            exit_after: None,
        };
        let commands = [
            Command::RefreshAllPlugins,
            Command::RefreshPlugin {
                name: Some("a".into()),
                index: None,
                env: BTreeMap::new(),
            },
            Command::SetPluginEnabled {
                name: "a".into(),
                state: None,
            },
            Command::Notify(Notification {
                title: "t".into(),
                subtitle: String::new(),
                body: String::new(),
                href: None,
                silent: false,
            }),
            install.clone(),
            ephemeral.clone(),
        ];
        for command in &commands {
            assert_eq!(
                confirm_kind(command, Origin::Internal),
                None,
                "internal {command:?}"
            );
        }

        assert_eq!(
            confirm_kind(&install, Origin::Cli),
            Some(ConfirmationKind::Install)
        );
        assert_eq!(
            confirm_kind(&ephemeral, Origin::Cli),
            Some(ConfirmationKind::Ephemeral)
        );
        // A macOS Apple Event is the same untrusted caller as the command line.
        assert_eq!(
            confirm_kind(&install, Origin::Handler),
            Some(ConfirmationKind::Install)
        );
        assert_eq!(
            confirm_kind(
                &Command::RefreshPlugin {
                    name: Some("a".into()),
                    index: None,
                    env,
                },
                Origin::Cli
            ),
            Some(ConfirmationKind::Variables)
        );
        // A refresh without variables runs what the plugin already runs.
        assert_eq!(
            confirm_kind(
                &Command::RefreshPlugin {
                    name: Some("a".into()),
                    index: None,
                    env: BTreeMap::new(),
                },
                Origin::Cli
            ),
            None
        );
        assert_eq!(confirm_kind(&Command::RefreshAllPlugins, Origin::Cli), None);
        assert_eq!(
            confirm_kind(
                &Command::SetPluginEnabled {
                    name: "a".into(),
                    state: None,
                },
                Origin::Cli
            ),
            None
        );
    }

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

    /// The anchor reconciles three frames: a host that speaks logical pixels,
    /// a monitor described in physical ones, and a page that lays out in one or
    /// the other. Each case is a position on screen that used to move.
    #[test]
    fn an_anchor_is_converted_out_of_the_hosts_logical_frame() {
        let primary = (0.0, 0.0, 3840.0, 2160.0);
        let click = |x: f64, y: f64| crate::webview::Anchor::Click((x, y));
        let page = |x: f64, y: f64| crate::menu::html::MenuAnchor::Click { x, y };

        // A logical page on a logical host: the point is used as it is, offset
        // by the monitor's own logical origin (zero on the primary).
        assert_eq!(
            page_anchor(click(100.0, 50.0), primary, 2.0, false, false),
            page(100.0, 50.0)
        );

        // The same page, but the host reported device pixels: a point beyond the
        // monitor's logical size can only be device pixels, so it is halved.
        assert_eq!(
            page_anchor(click(2000.0, 600.0), primary, 2.0, false, false),
            page(1000.0, 300.0)
        );

        // An X11 page lays out in device pixels, so a logical point is scaled up
        // again after the monitor's origin is taken out.
        assert_eq!(
            page_anchor(click(100.0, 50.0), primary, 2.0, false, true),
            page(200.0, 100.0)
        );

        // A secondary monitor: its origin is not zero, so the logical size must
        // be compared against the point's offset *inside* it. This is the case
        // that used to produce a negative anchor.
        let secondary = (3840.0, 0.0, 3840.0, 2160.0);
        assert_eq!(
            page_anchor(click(2000.0, 400.0), secondary, 2.0, false, false),
            page(80.0, 400.0)
        );
    }

    /// Regression: on a Retina display the macOS tray reports its rect in
    /// device pixels while the page lays out in logical ones, so a point used
    /// as-is opened the panel at twice its distance from the left edge — far to
    /// the right of its icon, worst for the icons left of the notch.
    #[test]
    fn a_device_pixel_host_is_divided_down_for_a_logical_page() {
        let built_in = (0.0, 0.0, 3024.0, 1964.0);
        let tray = |x: f64, y: f64, width: f64, height: f64| {
            crate::webview::Anchor::Tray(crate::tray::Rect {
                x,
                y,
                width,
                height,
            })
        };
        // An icon at 600 device pixels (300 logical) with a 44-pixel (22
        // logical) width.
        assert_eq!(
            page_anchor(tray(600.0, 0.0, 44.0, 44.0), built_in, 2.0, true, false),
            crate::menu::html::MenuAnchor::Tray {
                x: 300.0,
                y: 0.0,
                width: 22.0,
                height: 22.0
            }
        );
        // A device-pixel page keeps the pixels as they are.
        assert_eq!(
            page_anchor(tray(600.0, 0.0, 44.0, 44.0), built_in, 2.0, true, true),
            crate::menu::html::MenuAnchor::Tray {
                x: 600.0,
                y: 0.0,
                width: 22.0,
                height: 22.0
            }
        );
        // A click point is converted the same way.
        assert_eq!(
            page_anchor(
                crate::webview::Anchor::Click((600.0, 100.0)),
                built_in,
                2.0,
                true,
                false
            ),
            crate::menu::html::MenuAnchor::Click { x: 300.0, y: 50.0 }
        );
    }

    /// The level decides every source, and the sentence names the level's
    /// reason so the reader can find the row that refuses it.
    #[test]
    fn an_access_level_refuses_the_sources_it_excludes() {
        use crate::url::Access;
        let off = "URL access is off (Settings → URL access)";
        let cli =
            "the command line may not run trayscripter:// commands here (Settings → URL access)";
        let handler = "links from other applications may not run trayscripter:// commands here \
                       (Settings → URL access)";
        let table = [
            (Access::Off, Origin::Internal, Some(off)),
            (Access::Off, Origin::Cli, Some(off)),
            (Access::Off, Origin::Handler, Some(off)),
            (Access::Internal, Origin::Internal, None),
            (Access::Internal, Origin::Cli, Some(cli)),
            (Access::Internal, Origin::Handler, Some(handler)),
            (Access::Cli, Origin::Internal, None),
            (Access::Cli, Origin::Cli, None),
            (Access::Cli, Origin::Handler, Some(handler)),
            (Access::All, Origin::Internal, None),
            (Access::All, Origin::Cli, None),
            (Access::All, Origin::Handler, None),
        ];
        for (access, origin, expected) in table {
            assert_eq!(
                url_refusal(access, origin).as_deref(),
                expected,
                "{access:?} and {origin:?}"
            );
        }
    }
}
