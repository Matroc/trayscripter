use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};

use crate::config::Config;
use tray_icon::menu::Menu;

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
    Menu(tray_icon::menu::MenuEvent),
    Tray(tray_icon::TrayIconEvent),
    RunDone {
        plugin: usize,
        result: runner::RunResult,
        reason: RefreshReason,
        seq: u64,
    },
    Refresh {
        plugin: usize,
        reason: RefreshReason,
    },
    Tick,
    Control {
        request: ControlRequest,
        reply: mpsc::Sender<ControlResponse>,
    },
}

struct App {
    config: Config,
    config_path: PathBuf,
    plugin_dir_override: Vec<PathBuf>,
    states: Vec<PluginState>,
    trays: Vec<Option<Tray>>,
    /// Rendered content hash per plugin, so an unchanged menu is not replaced.
    menu_signatures: Vec<u64>,
    app_tray: Option<Tray>,
    actions: HashMap<String, ClickAction>,
    disabled_plugins: Vec<plugin::DisabledPlugin>,
    control: Option<ControlServer>,
    proxy: EventLoopProxy<UserEvent>,
    theme: Theme,
    last_cycle: Instant,
    last_theme_poll: Instant,
    logged_webview: HashSet<String>,
    action_registry: Arc<menu::action::ActionRegistry>,
    #[cfg(target_os = "linux")]
    logged_refresh_on_open: HashSet<String>,
    pending_menu_open: HashSet<usize>,
    app_menu_key: Option<u64>,
    scale: f32,
    monitor_scale: f64,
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
    ) -> Self {
        plugin::ensure_plugin_dirs(&config);
        plugin::migrate_legacy_disabled(&config);
        let states: Vec<PluginState> = plugin::discover(&config)
            .into_iter()
            .map(|plugin| PluginState::new(plugin, true))
            .collect();
        let disabled_plugins = plugin::discover_disabled(&config);
        let trays = (0..states.len()).map(|_| None).collect();
        let menu_signatures = vec![0; states.len()];
        Self {
            config,
            config_path,
            plugin_dir_override,
            states,
            trays,
            menu_signatures,
            app_tray: None,
            actions: HashMap::new(),
            disabled_plugins,
            control,
            proxy,
            theme: theme::current(),
            last_cycle: Instant::now(),
            last_theme_poll: Instant::now(),
            logged_webview: HashSet::new(),
            action_registry: Arc::new(menu::action::ActionRegistry::default()),
            #[cfg(target_os = "linux")]
            logged_refresh_on_open: HashSet::new(),
            pending_menu_open: HashSet::new(),
            app_menu_key: None,
            scale,
            monitor_scale,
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

    fn build_plugin_menu(&self, index: usize) -> Result<menu::BuiltMenu, String> {
        menu::build(
            index,
            &self.states,
            &self.disabled_plugins,
            self.control.is_some(),
            self.theme,
            self.scale,
        )
    }

    /// Build a menu and tray icon for every plugin state.
    fn build_trays(&mut self) {
        self.trays = (0..self.states.len()).map(|_| None).collect();
        self.menu_signatures = vec![0; self.states.len()];
        for index in 0..self.states.len() {
            match self.build_plugin_menu(index) {
                Ok(built) => {
                    self.actions.extend(built.actions);
                    self.menu_signatures[index] = menu::plugin_menu_signature(
                        index,
                        &self.states,
                        &self.disabled_plugins,
                        self.control.is_some(),
                        self.theme,
                    );
                    let tray =
                        tray::create(&self.states[index], self.theme, self.scale, built.menu);
                    if let Some(tray) = &tray {
                        self.apply_click_policy(index, tray);
                    }
                    self.trays[index] = tray;
                }
                Err(e) => logging::plugin_log(
                    &self.states[index].plugin.id,
                    log::Level::Warn,
                    format_args!("cannot build menu: {e}"),
                ),
            }
        }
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

        let mut states = Vec::new();
        for plugin in plugin::discover(&self.config) {
            match previous.remove(&plugin.id) {
                Some(mut state) => {
                    state.plugin = plugin;
                    state.enabled = true;
                    state.next_due = None;
                    state.child = Arc::new(Mutex::new(None));
                    state.cancel = Arc::new(AtomicBool::new(false));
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

    fn build_app_menu(&mut self) -> Option<Menu> {
        match menu::build_app_menu(&self.states, &self.disabled_plugins, self.control.is_some()) {
            Ok(built) => {
                self.actions.extend(built.actions);
                Some(built.menu)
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
                let _ = tray.icon.set_visible(false);
            }
            return;
        }
        let signature = self.app_menu_signature();
        if self.app_tray.is_none() || self.app_menu_key != Some(signature) {
            let Some(menu) = self.build_app_menu() else {
                return;
            };
            log::debug!("app menu rebuilt");
            if let Some(tray) = &self.app_tray {
                tray.icon.set_menu(Some(Box::new(menu)));
            } else {
                self.app_tray = tray::create_app(self.theme, self.scale, menu);
            }
            self.app_menu_key = Some(signature);
        }
        if let Some(tray) = &self.app_tray {
            let _ = tray.icon.set_visible(true);
        }
    }

    fn rebuild_menu(&mut self, index: usize) {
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
        let Ok(built) = self.build_plugin_menu(index) else {
            log::warn!("cannot build menu for {}", self.states[index].plugin.name);
            return;
        };
        let prefix = self.states[index].plugin.fnv8();
        self.actions.retain(|id, _| !id.starts_with(&prefix));
        self.actions.extend(built.actions);
        if let Some(slot) = self.menu_signatures.get_mut(index) {
            *slot = signature;
        }
        log::debug!("menu rebuilt for {}", self.states[index].plugin.name);
        if let Some(Some(tray)) = self.trays.get(index) {
            tray.icon.set_menu(Some(Box::new(built.menu)));
            self.apply_click_policy(index, tray);
        } else {
            let tray = tray::create(&self.states[index], self.theme, self.scale, built.menu);
            if let Some(tray) = &tray {
                self.apply_click_policy(index, tray);
            }
            self.trays[index] = tray;
        }
    }

    fn apply_click_policy(&self, index: usize, tray: &Tray) {
        let header_action = self.states[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        let (left, right) = click_policy(
            self.states[index].plugin.metadata.refresh_on_open,
            header_action,
        );
        tray.icon.set_show_menu_on_left_click(left);
        tray.icon.set_show_menu_on_right_click(right);
    }

    fn update_tray(&mut self, index: usize) {
        if !self.states[index].enabled {
            if let Some(Some(tray)) = self.trays.get_mut(index) {
                tray.visible = false;
                let _ = tray.icon.set_visible(false);
            }
            return;
        }
        let header_action = self.states[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        let (left, right) = click_policy(
            self.states[index].plugin.metadata.refresh_on_open,
            header_action,
        );
        if let Some(Some(tray)) = self.trays.get_mut(index) {
            tray::update(tray, &self.states[index], self.theme, self.scale);
            tray.icon.set_show_menu_on_left_click(left);
            tray.icon.set_show_menu_on_right_click(right);
        }
    }

    fn start_run(&mut self, index: usize, reason: RefreshReason) {
        let state = &mut self.states[index];
        if !state.enabled {
            return;
        }
        if state.running {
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
                plugin: index,
                result,
                reason,
                seq,
            });
        });
    }

    fn kill_all(&mut self) {
        self.action_registry.kill_all();
        for state in &mut self.states {
            state.cancel.store(true, Ordering::SeqCst);
            if let Ok(slot) = state.child.lock() {
                if let Some(handle) = *slot {
                    runner::kill_tree(handle.pid);
                }
            }
        }
    }

    fn on_menu(&mut self, event: tray_icon::menu::MenuEvent) {
        let id = event.id.0.clone();
        let Some(action) = self.actions.get(&id).cloned() else {
            return;
        };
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
                Some(server) => {
                    if control::raise_window().is_err() {
                        if let Err(e) = control::launch_ui(server.endpoint_path(), "settings") {
                            log::warn!("{e}");
                        }
                    }
                }
                None => log::warn!("the control server is unavailable"),
            },
            ClickAction::EnablePlugin { path } => {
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
        if menu::action::webview_fallback(params) && self.logged_webview.insert(plugin.id.clone()) {
            logging::plugin_log(
                &plugin.id,
                log::Level::Info,
                format_args!("webview=true opens the external browser (no embedded webview)"),
            );
        }
        let refresh_proxy = self.proxy.clone();
        let callback = Arc::new(move || {
            let _ = refresh_proxy.send_event(UserEvent::Refresh {
                plugin: index,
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
        );
    }

    /// Rename the plugin file to `<name>.disabled` and reload the plugin set.
    fn disable_plugin(&mut self, index: usize) {
        let path = self.states[index].plugin.display_path.clone();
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

    fn on_tray(&mut self, event: tray_icon::TrayIconEvent) {
        let tray_icon::TrayIconEvent::Click {
            id,
            button,
            button_state,
            ..
        } = event
        else {
            return;
        };
        if button_state != tray_icon::MouseButtonState::Up {
            return;
        }
        let Some(index) = self.states.iter().position(|state| state.plugin.id == id.0) else {
            return;
        };
        // The menu is about to open: give it time before the next refresh
        // replaces it.
        self.delay_refresh_for_menu(index);
        let header_params = self.states[index]
            .current_header()
            .map(|line| line.params.clone());
        let refresh_on_open = self.states[index].plugin.metadata.refresh_on_open;
        if refresh_on_open {
            #[cfg(target_os = "linux")]
            {
                if self
                    .logged_refresh_on_open
                    .insert(self.states[index].plugin.id.clone())
                {
                    logging::plugin_log(
                        &self.states[index].plugin.id,
                        log::Level::Info,
                        format_args!("refreshOnOpen is unsupported with native menus on Linux"),
                    );
                }
            }
            #[cfg(not(target_os = "linux"))]
            {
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
        }
        if button == tray_icon::MouseButton::Left {
            if let Some(params) = header_params {
                if has_action(&params) {
                    self.run_actions(index, &params);
                }
            }
        }
    }

    /// Apply `refreshDelay`: a refresh that would land sooner than the delay
    /// is moved out so the menu stays readable. A forced refresh on open
    /// (`refreshOnOpen`) already resets the timer, so no delay is needed there.
    fn delay_refresh_for_menu(&mut self, index: usize) {
        let Some(state) = self.states.get(index) else {
            return;
        };
        if state.plugin.metadata.refresh_on_open {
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
                    schedule: state.plugin.metadata.schedule.clone(),
                    last_updated_ms: state.last_updated.map(|updated| {
                        wall - now.saturating_duration_since(updated).as_millis() as i64
                    }),
                    next_due_ms: state
                        .next_due
                        .map(|due| wall + due.saturating_duration_since(now).as_millis() as i64),
                    error: state.error.clone(),
                    output: state.output.clone(),
                    last_run: state.last_run.clone(),
                    metadata: state.plugin.metadata.clone(),
                    environment,
                    logs: logging::plugin_recent(&state.plugin.id, 500),
                }
            })
            .collect();
        control::Snapshot {
            version: env!("CARGO_PKG_VERSION").to_string(),
            config_path: self.config_path.clone(),
            config: self.config.clone(),
            plugin_dir_override: self.plugin_dir_override.clone(),
            log_path: logging::log_path(),
            log_start: logging::file_start_offset(),
            theme: format!("{:?}", self.theme).to_ascii_lowercase(),
            scale: self.scale,
            logs: logging::recent(500),
            plugins,
            disabled_plugins: self.disabled_plugins.clone(),
        }
    }

    fn handle_control(&mut self, request: ControlRequest) -> ControlResponse {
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
            ControlRequest::Preview { plugin } => match self.preview_png(&plugin) {
                Ok(png) => ControlResponse::Preview { png },
                Err(message) => ControlResponse::Error { message },
            },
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
        next.set_plugin_dirs(self.plugin_dir_override.clone());
        next.write_to(&self.config_path)
            .map_err(|e| format!("{e:#}"))?;
        next.terminal_defaulted = false;
        self.config = next;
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
    let menu_proxy = proxy.clone();
    tray_icon::menu::MenuEvent::set_event_handler(Some(move |event| {
        let _ = menu_proxy.send_event(UserEvent::Menu(event));
    }));
    let tray_proxy = proxy.clone();
    tray_icon::TrayIconEvent::set_event_handler(Some(move |event| {
        let _ = tray_proxy.send_event(UserEvent::Tray(event));
    }));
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
    );
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(
            scheduler::next_deadline(&app.states, Instant::now())
                .unwrap_or_else(|| Instant::now() + Duration::from_secs(1)),
        );
        match event {
            Event::NewEvents(StartCause::Init) => {
                app.initialize();
            }
            Event::UserEvent(UserEvent::Menu(event)) => app.on_menu(event),
            Event::UserEvent(UserEvent::Tray(event)) => app.on_tray(event),
            Event::UserEvent(UserEvent::RunDone {
                plugin,
                result,
                reason,
                seq,
            }) => {
                if let Some(state) = app.states.get_mut(plugin) {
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
                app.rebuild_menu(plugin);
                app.update_tray(plugin);
                app.update_app_tray();
                if app.pending_menu_open.remove(&plugin) {
                    #[cfg(not(target_os = "linux"))]
                    if let Some(Some(tray)) = app.trays.get(plugin) {
                        tray.icon.show_menu();
                    }
                }
            }
            Event::UserEvent(UserEvent::Refresh { plugin, reason }) => {
                app.start_run(plugin, reason);
            }
            Event::UserEvent(UserEvent::Tick) => app.on_tick(),
            Event::UserEvent(UserEvent::Control { request, reply }) => {
                let response = app.handle_control(request);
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
