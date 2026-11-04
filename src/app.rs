use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};

use crate::config::Config;
use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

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
}

struct App {
    config: Config,
    states: Vec<PluginState>,
    trays: Vec<Option<Tray>>,
    app_tray: Option<Tray>,
    actions: HashMap<String, ClickAction>,
    disabled: HashSet<String>,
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
}

impl App {
    fn new(config: Config, proxy: EventLoopProxy<UserEvent>, scale: f32) -> Self {
        let state_file = plugin::load_state();
        let disabled: HashSet<String> = state_file.disabled.into_iter().collect();
        let states: Vec<PluginState> = plugin::discover(&config)
            .into_iter()
            .map(|plugin| {
                let enabled = !disabled.contains(&plugin.id);
                if !enabled {
                    log::info!("{} is disabled", plugin.name);
                }
                PluginState::new(plugin, enabled)
            })
            .collect();
        let trays = (0..states.len()).map(|_| None).collect();
        Self {
            config,
            states,
            trays,
            app_tray: None,
            actions: HashMap::new(),
            disabled,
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
        }
    }

    fn initialize(&mut self) {
        for index in 0..self.states.len() {
            match menu::build(
                index,
                &self.states[index],
                self.theme,
                self.scale,
                Instant::now(),
            ) {
                Ok(built) => {
                    self.actions.extend(built.actions);
                    let tray =
                        tray::create(&self.states[index], self.theme, self.scale, built.menu);
                    if let Some(tray) = &tray {
                        self.apply_click_policy(index, tray);
                    }
                    self.trays[index] = tray;
                }
                Err(e) => log::warn!(
                    "cannot build menu for {}: {e}",
                    self.states[index].plugin.name
                ),
            }
            if self.states[index].enabled {
                self.start_run(index, RefreshReason::FirstLaunch);
            }
        }
        self.update_app_tray();
    }

    fn build_app_menu(&mut self) -> Option<Menu> {
        let menu = Menu::new();
        let mut items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
        items.push(Box::new(MenuItem::new("trayscripter", false, None)));
        items.push(Box::new(PredefinedMenuItem::separator()));

        let refresh_id = "app:refresh".to_string();
        self.actions
            .insert(refresh_id.clone(), ClickAction::RefreshAll);
        items.push(Box::new(MenuItem::with_id(
            refresh_id,
            "Refresh all",
            true,
            None,
        )));

        let mut plugin_items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
        for (index, state) in self.states.iter().enumerate() {
            let id = format!("app:toggle:{index}");
            self.actions
                .insert(id.clone(), ClickAction::Toggle { plugin: index });
            let label = if state.enabled {
                format!("Disable {}", state.plugin.name)
            } else {
                format!("Enable {}", state.plugin.name)
            };
            plugin_items.push(Box::new(MenuItem::with_id(
                id,
                menu::escape_text(&label, false),
                true,
                None,
            )));
        }
        if plugin_items.is_empty() {
            plugin_items.push(Box::new(MenuItem::new("No plugins found", false, None)));
        }
        let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
            plugin_items.iter().map(|item| item.as_ref()).collect();
        match Submenu::with_items("Plugins", true, &refs) {
            Ok(submenu) => items.push(Box::new(submenu)),
            Err(e) => log::warn!("cannot build app Plugins submenu: {e}"),
        }

        items.push(Box::new(PredefinedMenuItem::separator()));
        let quit_id = "app:quit".to_string();
        self.actions.insert(quit_id.clone(), ClickAction::Quit);
        items.push(Box::new(MenuItem::with_id(
            quit_id,
            "Quit trayscripter",
            true,
            None,
        )));

        let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
            items.iter().map(|item| item.as_ref()).collect();
        if let Err(e) = menu.append_items(&refs) {
            log::warn!("cannot build app menu: {e}");
            return None;
        }
        Some(menu)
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
        self.states.len().hash(&mut hasher);
        for state in &self.states {
            state.plugin.id.hash(&mut hasher);
            state.plugin.name.hash(&mut hasher);
            state.enabled.hash(&mut hasher);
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
        let Ok(built) = menu::build(
            index,
            &self.states[index],
            self.theme,
            self.scale,
            Instant::now(),
        ) else {
            log::warn!("cannot build menu for {}", self.states[index].plugin.name);
            return;
        };
        let prefix = self.states[index].plugin.fnv8();
        self.actions.retain(|id, _| !id.starts_with(&prefix));
        self.actions.extend(built.actions);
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
            ClickAction::Toggle { plugin } => self.toggle(plugin),
            ClickAction::EditVars { plugin } => self.edit_vars(plugin),
            ClickAction::About { plugin } => {
                let metadata = &self.states[plugin].plugin.metadata;
                if !metadata.about_url.is_empty() {
                    if let Err(e) = crate::platform::open_url(&metadata.about_url) {
                        log::warn!("cannot open {}: {e}", metadata.about_url);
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
                self.kill_all();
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
            log::info!(
                "{}: webview=true opens the external browser (no embedded webview)",
                plugin.name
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

    fn toggle(&mut self, index: usize) {
        let enabled = {
            let state = &mut self.states[index];
            state.enabled = !state.enabled;
            if !state.enabled {
                state.run_seq = state.run_seq.wrapping_add(1);
                state.cancel.store(true, Ordering::SeqCst);
                if let Ok(slot) = state.child.lock() {
                    if let Some(handle) = *slot {
                        runner::kill_tree(handle.pid);
                    }
                }
                state.running = false;
            }
            state.enabled
        };
        let plugin_id = self.states[index].plugin.id.clone();
        if !enabled {
            self.pending_menu_open.remove(&index);
        }
        if enabled {
            self.disabled.remove(&plugin_id);
            if let Some(Some(tray)) = self.trays.get(index) {
                let _ = tray.icon.set_visible(true);
            }
            self.start_run(index, RefreshReason::Manual);
        } else {
            self.disabled.insert(plugin_id);
            if let Some(Some(tray)) = self.trays.get(index) {
                let _ = tray.icon.set_visible(false);
            }
        }
        let mut disabled: Vec<String> = self.disabled.iter().cloned().collect();
        disabled.sort();
        if let Err(e) = plugin::save_state(&plugin::StateFile { disabled }) {
            log::warn!("cannot save state: {e}");
        }
        self.rebuild_menu(index);
        self.update_tray(index);
        self.update_app_tray();
    }

    fn edit_vars(&mut self, index: usize) {
        let plugin = &self.states[index].plugin;
        let path = plugin.vars_path();
        match crate::metadata::ensure_vars_file(&path, &plugin.metadata.variables) {
            Ok(path) => {
                if let Err(e) = crate::platform::open_url(&path.to_string_lossy()) {
                    log::warn!("cannot open {}: {e}", path.display());
                }
            }
            Err(e) => log::warn!("cannot create {}: {e}", path.display()),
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
                    log::info!(
                        "{}: refreshOnOpen is unsupported with native menus on Linux",
                        self.states[index].plugin.name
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

    fn on_tick(&mut self) {
        let now = Instant::now();
        let due = scheduler::due_plugins(&self.states, now);
        for index in due {
            self.start_run(index, RefreshReason::Schedule);
        }
        if now.duration_since(self.last_cycle) >= Duration::from_secs(5) {
            self.last_cycle = now;
            for index in 0..self.states.len() {
                self.states[index].advance_cycle();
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

pub fn run(config: Config) -> anyhow::Result<()> {
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let scale = crate::tray::render::scale_for(
        event_loop
            .primary_monitor()
            .map(|monitor| monitor.scale_factor()),
        config.tray_scale,
    );
    let proxy = event_loop.create_proxy();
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

    let mut app = App::new(config, proxy, scale);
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
                        log::debug!("ignoring stale result for {}", state.plugin.name);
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
            Event::LoopDestroyed => app.kill_all(),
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
