use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};

use crate::config::Config;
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
    actions: HashMap<String, ClickAction>,
    proxy: EventLoopProxy<UserEvent>,
    theme: Theme,
    last_cycle: Instant,
    last_theme_poll: Instant,
    logged_webview: HashSet<String>,
    #[cfg(target_os = "linux")]
    logged_refresh_on_open: HashSet<String>,
    pending_menu_open: Option<usize>,
    scale: f32,
}

impl App {
    fn new(config: Config, proxy: EventLoopProxy<UserEvent>, scale: f32) -> Self {
        let state_file = plugin::load_state();
        let states: Vec<PluginState> = plugin::discover(&config)
            .into_iter()
            .map(|plugin| {
                let enabled = !state_file.disabled.iter().any(|id| id == &plugin.id);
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
            actions: HashMap::new(),
            proxy,
            theme: theme::current(),
            last_cycle: Instant::now(),
            last_theme_poll: Instant::now(),
            logged_webview: HashSet::new(),
            #[cfg(target_os = "linux")]
            logged_refresh_on_open: HashSet::new(),
            pending_menu_open: None,
            scale,
        }
    }

    fn initialize(&mut self) {
        for index in 0..self.states.len() {
            if let Ok(built) = menu::build(
                index,
                &self.states[index],
                self.theme,
                self.scale,
                Instant::now(),
            ) {
                self.actions.extend(built.actions);
                let tray = tray::create(&self.states[index], self.theme, self.scale, built.menu);
                if let Some(tray) = &tray {
                    self.apply_click_policy(index, tray);
                }
                self.trays[index] = tray;
            }
            if self.states[index].enabled {
                self.start_run(index, RefreshReason::FirstLaunch);
            }
        }
    }

    fn rebuild_menu(&mut self, index: usize) {
        let prefix = self.states[index].plugin.fnv8();
        self.actions.retain(|id, _| !id.starts_with(&prefix));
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
        self.actions.extend(built.actions);
        if let Some(Some(tray)) = self.trays.get(index) {
            tray.icon.set_menu(Some(Box::new(built.menu)));
            self.apply_click_policy(index, tray);
        }
    }

    fn apply_click_policy(&self, index: usize, tray: &Tray) {
        #[cfg(not(target_os = "linux"))]
        if self.states[index].plugin.metadata.refresh_on_open {
            tray.icon.set_show_menu_on_left_click(false);
            tray.icon.set_show_menu_on_right_click(false);
            return;
        }
        let header_action = self.states[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        tray.icon.set_show_menu_on_left_click(!header_action);
        tray.icon.set_show_menu_on_right_click(true);
    }

    fn update_tray(&mut self, index: usize) {
        if !self.states[index].enabled {
            if let Some(Some(tray)) = self.trays.get(index) {
                let _ = tray.icon.set_visible(false);
            }
            return;
        }
        let header_action = self.states[index]
            .current_header()
            .is_some_and(|line| has_action(&line.params));
        if let Some(Some(tray)) = self.trays.get_mut(index) {
            tray::update(tray, &self.states[index], self.theme, self.scale);
            tray.icon.set_show_menu_on_left_click(!header_action);
            tray.icon.set_show_menu_on_right_click(true);
        }
    }

    fn start_run(&mut self, index: usize, reason: RefreshReason) {
        let state = &mut self.states[index];
        if !state.enabled {
            return;
        }
        if state.running {
            if let Ok(slot) = state.child.lock() {
                if let Some(pid) = *slot {
                    runner::kill_tree(pid);
                }
            }
        }
        state.running = true;
        state.run_seq = state.run_seq.wrapping_add(1);
        let seq = state.run_seq;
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
                shell: None,
                item_args: Vec::new(),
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
        for state in &mut self.states {
            if let Ok(slot) = state.child.lock() {
                if let Some(pid) = *slot {
                    runner::kill_tree(pid);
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
            ClickAction::Header { plugin, index } => {
                let params = self
                    .states
                    .get(plugin)
                    .and_then(|state| state.output.as_ref())
                    .and_then(|output| output.header.get(index))
                    .map(|line| line.params.clone());
                if let Some(params) = params {
                    self.run_actions(plugin, &params);
                }
            }
            ClickAction::Item { plugin, path } => {
                let params = self
                    .states
                    .get(plugin)
                    .and_then(|state| state.output.as_ref())
                    .and_then(|output| item_at(&output.body, &path))
                    .map(|item| item.line.params.clone());
                if let Some(params) = params {
                    self.run_actions(plugin, &params);
                }
            }
            ClickAction::Refresh { plugin } => self.start_run(plugin, RefreshReason::Manual),
            ClickAction::Toggle { plugin } => self.toggle(plugin),
            ClickAction::EditVars { plugin } => self.edit_vars(plugin),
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
        menu::action::spawn(actions, plugin, self.config.clone(), self.theme, callback);
    }

    fn toggle(&mut self, index: usize) {
        let state = &mut self.states[index];
        state.enabled = !state.enabled;
        if !state.enabled {
            state.run_seq = state.run_seq.wrapping_add(1);
            if let Ok(slot) = state.child.lock() {
                if let Some(pid) = *slot {
                    runner::kill_tree(pid);
                }
            }
            state.running = false;
            if let Some(Some(tray)) = self.trays.get(index) {
                let _ = tray.icon.set_visible(false);
            }
        } else {
            if let Some(Some(tray)) = self.trays.get(index) {
                let _ = tray.icon.set_visible(true);
            }
            self.start_run(index, RefreshReason::Manual);
        }
        let disabled: Vec<String> = self
            .states
            .iter()
            .filter(|state| !state.enabled)
            .map(|state| state.plugin.id.clone())
            .collect();
        if let Err(e) = plugin::save_state(&plugin::StateFile { disabled }) {
            log::warn!("cannot save state: {e}");
        }
        self.rebuild_menu(index);
        self.update_tray(index);
    }

    fn edit_vars(&mut self, index: usize) {
        let plugin = &self.states[index].plugin;
        let path = plugin.vars_path();
        match crate::metadata::ensure_vars_file(&path, &plugin.variables) {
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
                if self.pending_menu_open != Some(index) {
                    self.pending_menu_open = Some(index);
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
        }
        if now.duration_since(self.last_theme_poll) >= Duration::from_secs(5) {
            self.last_theme_poll = now;
            let detected = theme::current();
            if detected != self.theme {
                self.theme = detected;
                for index in 0..self.states.len() {
                    self.update_tray(index);
                }
            }
        }
    }
}

fn item_at<'a>(items: &'a [crate::model::Item], path: &[usize]) -> Option<&'a crate::model::Item> {
    let (first, rest) = path.split_first()?;
    let item = items.get(*first)?;
    if rest.is_empty() {
        Some(item)
    } else {
        item_at(&item.children, rest)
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
    let scale = event_loop
        .primary_monitor()
        .map(|monitor| monitor.scale_factor() as f32 * config.tray_scale)
        .unwrap_or(2.0 * config.tray_scale)
        .clamp(1.0, 4.0);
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
                if app.pending_menu_open == Some(plugin) {
                    app.pending_menu_open = None;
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
