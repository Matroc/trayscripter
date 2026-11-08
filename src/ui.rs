//! Native configuration UI. Runs as a separate process that talks to the
//! running tray application over the loopback control protocol.

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use eframe::egui;

use crate::config::{Config, Override};
use crate::control::{self, ControlRequest, ControlResponse, PluginSnapshot, Snapshot, UiEndpoint};
use crate::logging::LogEntry;
use crate::metadata::VariableKind;
use crate::model::{Item, MenuLine, Output, Params};

/// Largest portion of the log file the viewer loads.
const MAX_LOG_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Lines of earlier runs the viewer lays out. egui builds one widget per line
/// on every repaint, so the tail is shown rather than megabytes of history.
const HISTORY_VIEW_LINES: usize = 2_000;
/// Bytes of script output rendered in one text pane.
const TEXT_VIEW_BYTES: usize = 64 * 1024;

pub fn run(endpoint_path: &Path, tab: Option<&str>) -> anyhow::Result<()> {
    let options = |size: [f32; 2]| eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(size),
        ..Default::default()
    };
    match control::read_endpoint(endpoint_path) {
        Ok(endpoint) => {
            // One window only: a second `Settings` click raises the open one.
            if control::raise_window().is_ok() {
                log::info!("another configuration window is open; raised it");
                return Ok(());
            }
            let (signals_tx, signals) = mpsc::channel();
            let window = match control::WindowServer::serve(signals_tx.clone()) {
                Ok(window) => Some(window),
                Err(control::ServeError::AlreadyRunning) => {
                    // One window only: raise the registered one, or take over
                    // after a window died without cleaning up.
                    if control::raise_window().is_ok() {
                        return Ok(());
                    }
                    let _ = std::fs::remove_file(control::window_path());
                    match control::WindowServer::serve(signals_tx) {
                        Ok(window) => Some(window),
                        Err(e) => {
                            log::warn!("cannot register the window: {e}");
                            None
                        }
                    }
                }
                Err(e) => {
                    log::warn!("cannot register the window: {e}");
                    None
                }
            };
            let result = eframe::run_native(
                "trayscripter",
                options([1000.0, 700.0]),
                Box::new(move |_cc| {
                    Ok(Box::new(ConfigUi::new(
                        endpoint_path.to_path_buf(),
                        endpoint,
                        Tab::parse(tab),
                        signals,
                    )) as Box<dyn eframe::App>)
                }),
            );
            drop(window);
            result
        }
        Err(message) => eframe::run_native(
            "trayscripter",
            options([560.0, 220.0]),
            Box::new(move |_cc| Ok(Box::new(StartupError { message }) as Box<dyn eframe::App>)),
        ),
    }
    .map_err(|e| anyhow::anyhow!("cannot run the configuration UI: {e}"))
}

/// Window shown when the endpoint file cannot be read.
struct StartupError {
    message: String,
}

impl eframe::App for StartupError {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default_margins().show(ui, |ui| {
            ui.heading("trayscripter");
            ui.label(&self.message);
            ui.add_space(8.0);
            if ui.button("Close").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }
}

enum WorkerResult {
    Snapshot(Result<Box<Snapshot>, String>),
    Action(Result<ControlResponse, String>),
}

fn worker(
    endpoint_path: PathBuf,
    mut endpoint: UiEndpoint,
    requests: Receiver<ControlRequest>,
    wake: Sender<ControlRequest>,
    results: Sender<WorkerResult>,
) {
    loop {
        match requests.recv_timeout(Duration::from_secs(1)) {
            Ok(request) => {
                let is_snapshot = matches!(request, ControlRequest::Snapshot);
                let mut response = control::send(&endpoint, &request);
                // The tray process may have restarted with a new port and
                // token; follow it instead of staying bound to a dead one.
                if response.is_err() {
                    if let Ok(fresh) = control::read_endpoint(&endpoint_path) {
                        if fresh.addr != endpoint.addr || fresh.token != endpoint.token {
                            log::info!("reconnecting to {}", fresh.addr);
                            endpoint = fresh;
                            response = control::send(&endpoint, &request);
                        }
                    }
                }
                match response {
                    Ok(ControlResponse::Snapshot { snapshot }) => {
                        if results.send(WorkerResult::Snapshot(Ok(snapshot))).is_err() {
                            break;
                        }
                    }
                    Ok(response) => {
                        if results.send(WorkerResult::Action(Ok(response))).is_err() {
                            break;
                        }
                        if wake.send(ControlRequest::Snapshot).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let result = if is_snapshot {
                            WorkerResult::Snapshot(Err(e))
                        } else {
                            WorkerResult::Action(Err(e))
                        };
                        if results.send(result).is_err() {
                            break;
                        }
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if wake.send(ControlRequest::Snapshot).is_err() {
                    break;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Plugins,
    Settings,
    Logs,
}

impl Tab {
    fn title(self) -> &'static str {
        match self {
            Tab::Plugins => "Plugins",
            Tab::Settings => "Settings",
            Tab::Logs => "Logs",
        }
    }

    fn parse(name: Option<&str>) -> Self {
        match name.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("settings") => Tab::Settings,
            Some("logs") => Tab::Logs,
            _ => Tab::Plugins,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Status,
    Output,
    Diagnostics,
    Info,
    Variables,
}

#[derive(Clone, PartialEq, Eq)]
enum Selection {
    Enabled(String),
    Disabled(PathBuf),
}

struct OverrideForm {
    path: String,
    enabled: Option<bool>,
}

/// Editable copy of the configuration.
struct Form {
    plugin_dirs: Vec<String>,
    timeout_secs: String,
    auto_chmod: bool,
    log_level: String,
    tray_scale: String,
    always_show_app_tray: bool,
    shell: String,
    windows_bash: String,
    terminal: String,
    menu_renderer: String,
    menu_backdrop: String,
    webview_devtools: bool,
    overrides: Vec<OverrideForm>,
}

impl Form {
    fn from_config(config: &Config) -> Self {
        Self {
            plugin_dirs: config
                .plugin_dirs
                .iter()
                .map(|dir| dir.to_string_lossy().to_string())
                .collect(),
            timeout_secs: config.timeout_secs.to_string(),
            auto_chmod: config.auto_chmod,
            log_level: config.log_level.clone(),
            tray_scale: config.tray_scale.to_string(),
            always_show_app_tray: config.always_show_app_tray,
            shell: config.shell.clone(),
            windows_bash: config.windows_bash.clone(),
            terminal: config.terminal.clone(),
            menu_renderer: config.menu_renderer.clone(),
            menu_backdrop: config.menu_backdrop.clone(),
            webview_devtools: config.webview_devtools,
            overrides: config
                .overrides
                .iter()
                .map(|over| OverrideForm {
                    path: over.path.clone(),
                    enabled: over.enabled,
                })
                .collect(),
        }
    }

    fn to_config(&self) -> Result<Config, String> {
        let timeout_secs =
            self.timeout_secs.trim().parse::<u64>().map_err(|_| {
                format!("timeout_secs is not a whole number: {}", self.timeout_secs)
            })?;
        let tray_scale = self
            .tray_scale
            .trim()
            .parse::<f32>()
            .map_err(|_| format!("tray_scale is not a number: {}", self.tray_scale))?;
        let mut plugin_dirs: Vec<PathBuf> = self
            .plugin_dirs
            .iter()
            .map(|dir| PathBuf::from(dir.trim()))
            .filter(|dir| !dir.as_os_str().is_empty())
            .collect();
        if plugin_dirs.is_empty() {
            plugin_dirs = vec![crate::platform::default_plugin_dir()];
        }
        Ok(Config {
            plugin_dirs,
            timeout_secs,
            auto_chmod: self.auto_chmod,
            log_level: self.log_level.clone(),
            tray_scale,
            always_show_app_tray: self.always_show_app_tray,
            shell: self.shell.clone(),
            windows_bash: self.windows_bash.clone(),
            terminal: self.terminal.clone(),
            menu_renderer: self.menu_renderer.clone(),
            menu_backdrop: self.menu_backdrop.clone(),
            webview_devtools: self.webview_devtools,
            terminal_defaulted: false,
            overrides: self
                .overrides
                .iter()
                .map(|over| Override {
                    path: over.path.clone(),
                    enabled: over.enabled,
                })
                .collect(),
        })
    }
}

/// Lines written to the log file before this run started.
struct History {
    text: String,
    lines: usize,
    truncated: bool,
}

/// Keep the last `lines` lines of `text`, reporting whether anything was cut.
fn tail_lines(text: &str, lines: usize) -> (String, bool) {
    let total = text.lines().count();
    if total <= lines {
        return (text.to_string(), false);
    }
    let skip = total - lines;
    let kept = text.lines().skip(skip).collect::<Vec<_>>().join("\n");
    (format!("{kept}\n"), true)
}

struct ConfigUi {
    requests: Sender<ControlRequest>,
    results: Receiver<WorkerResult>,
    snapshot: Option<Snapshot>,
    snapshot_error: Option<String>,
    status: String,
    signals: Receiver<control::WindowSignal>,
    window_title: String,
    tab: Tab,
    selection: Option<Selection>,
    detail_tab: DetailTab,
    /// Submitted values of the selected plugin's declared variables, keyed by
    /// plugin id.
    variable_form: Option<(String, BTreeMap<String, String>)>,
    form: Option<Form>,
    form_error: Option<String>,
    plugin_log_filter: String,
    global_log_filter: String,
    history: Option<Result<History, String>>,
    /// Filtered earlier-run lines, rebuilt only when the filter or the loaded
    /// history changes instead of on every repaint.
    history_filtered: Vec<String>,
    history_filter_key: (String, usize, usize),
    /// Bumped whenever the earlier-run text is (re)read, so the cache key
    /// changes even when the line count does not.
    history_generation: usize,
    preview: Option<egui::TextureHandle>,
    preview_error: Option<String>,
    confirm_remove: Option<PathBuf>,
}

impl ConfigUi {
    fn new(
        endpoint_path: PathBuf,
        endpoint: UiEndpoint,
        tab: Tab,
        signals: Receiver<control::WindowSignal>,
    ) -> Self {
        let (requests, request_rx) = mpsc::channel();
        let (result_tx, results) = mpsc::channel();
        let wake = requests.clone();
        let worker_endpoint = endpoint.clone();
        let worker_path = endpoint_path;
        std::thread::spawn(move || {
            worker(worker_path, worker_endpoint, request_rx, wake, result_tx)
        });
        let _ = requests.send(ControlRequest::Snapshot);
        Self {
            requests,
            results,
            snapshot: None,
            snapshot_error: None,
            status: String::new(),
            signals,
            window_title: String::new(),
            tab,
            selection: None,
            detail_tab: DetailTab::Status,
            variable_form: None,
            form: None,
            form_error: None,
            plugin_log_filter: String::new(),
            global_log_filter: String::new(),
            history: None,
            history_filtered: Vec::new(),
            history_filter_key: (String::new(), usize::MAX, usize::MAX),
            history_generation: 0,
            preview: None,
            preview_error: None,
            confirm_remove: None,
        }
    }

    /// Send one request, clearing a status message from the previous action so
    /// it cannot resurface out of context.
    fn send(&mut self, request: ControlRequest) {
        self.status.clear();
        let _ = self.requests.send(request);
    }

    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(result) = self.results.try_recv() {
            match result {
                WorkerResult::Snapshot(Ok(snapshot)) => {
                    if self.form.is_none() {
                        self.form = Some(Form::from_config(&snapshot.config));
                    }
                    self.snapshot = Some(*snapshot);
                    self.snapshot_error = None;
                }
                WorkerResult::Snapshot(Err(e)) => {
                    self.snapshot_error = Some(e);
                }
                WorkerResult::Action(Ok(response)) => match response {
                    ControlResponse::Ok => self.status = "done".to_string(),
                    ControlResponse::Error { message } => self.status = message,
                    ControlResponse::Preview { png } => self.load_preview(ctx, &png),
                    ControlResponse::Snapshot { .. } => {}
                },
                WorkerResult::Action(Err(e)) => {
                    self.status = e;
                }
            }
        }
    }

    fn load_preview(&mut self, ctx: &egui::Context, png: &[u8]) {
        match image::load_from_memory(png) {
            Ok(image) => {
                let rgba = image.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.preview =
                    Some(ctx.load_texture("tray-preview", color, egui::TextureOptions::NEAREST));
                self.preview_error = None;
            }
            Err(e) => {
                self.preview = None;
                self.preview_error = Some(format!("cannot decode preview: {e}"));
            }
        }
    }

    /// `Settings | trayscripter <version>`: the tab is the window's identity,
    /// so the window needs no header row of its own.
    fn update_title(&mut self, ctx: &egui::Context) {
        let version = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.version.clone())
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
        let title = format!("{} | trayscripter {version}", self.tab.title());
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
    }

    fn handle_window_signals(&mut self, ctx: &egui::Context) {
        while let Ok(signal) = self.signals.try_recv() {
            match signal {
                control::WindowSignal::Focus => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                control::WindowSignal::Close => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::Plugins, "Plugins");
            ui.selectable_value(&mut self.tab, Tab::Settings, "Settings");
            ui.selectable_value(&mut self.tab, Tab::Logs, "Logs");
        });
        ui.separator();
        if let Some(error) = &self.snapshot_error {
            ui.colored_label(egui::Color32::from_rgb(200, 60, 60), error);
            ui.separator();
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
            ui.separator();
        }
        match self.tab {
            Tab::Plugins => self.plugins_tab(ui),
            Tab::Settings => self.settings_tab(ui),
            Tab::Logs => self.logs_tab(ui),
        }
    }

    fn plugins_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("Add plugin…").clicked() {
                if let Some(path) = rfd::FileDialog::new().pick_file() {
                    self.send(ControlRequest::AddPlugin { path });
                }
            }
            if ui.button("Reload plugins").clicked() {
                self.send(ControlRequest::ReloadPlugins);
            }
            if ui.button("Refresh all").clicked() {
                self.send(ControlRequest::RefreshAll);
            }
        });
        ui.separator();
        let height = ui.available_height();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(300.0, height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| self.plugin_list(ui),
            );
            ui.separator();
            ui.vertical(|ui| self.plugin_detail(ui));
        });
    }

    fn plugin_list(&mut self, ui: &mut egui::Ui) {
        let mut rows: Vec<(String, String, bool, bool, Option<f64>)> = Vec::new();
        let mut disabled: Vec<(String, PathBuf)> = Vec::new();
        if let Some(snapshot) = &self.snapshot {
            for plugin in &snapshot.plugins {
                rows.push((
                    plugin.id.clone(),
                    plugin.name.clone(),
                    plugin.running,
                    plugin.error.is_some(),
                    plugin.interval_secs,
                ));
            }
            for plugin in &snapshot.disabled_plugins {
                disabled.push((plugin.name.clone(), plugin.path.clone()));
            }
        }
        let mut clicked: Option<Selection> = None;
        egui::ScrollArea::vertical()
            .id_salt("plugin-list")
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.label("No plugins found.");
                }
                for (id, name, running, error, interval) in &rows {
                    let marker = if *error {
                        "!"
                    } else if *running {
                        "*"
                    } else {
                        " "
                    };
                    let interval = interval
                        .map(|secs| format!(" ({})", format_interval(secs)))
                        .unwrap_or_default();
                    let selected = matches!(&self.selection, Some(Selection::Enabled(sel)) if sel == id);
                    let label = format!("{marker} {name}{interval}");
                    if ui.selectable_label(selected, label).clicked() {
                        clicked = Some(Selection::Enabled(id.clone()));
                    }
                }
                if !disabled.is_empty() {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label("Disabled");
                    for (name, path) in &disabled {
                        let selected =
                            matches!(&self.selection, Some(Selection::Disabled(sel)) if sel == path);
                        if ui.selectable_label(selected, name.as_str()).clicked() {
                            clicked = Some(Selection::Disabled(path.clone()));
                        }
                    }
                }
            });
        if let Some(selection) = clicked {
            if self.selection.as_ref() != Some(&selection) {
                self.preview = None;
                self.preview_error = None;
            }
            self.selection = Some(selection);
        }
    }

    fn plugin_detail(&mut self, ui: &mut egui::Ui) {
        let mut detail_tab = self.detail_tab;
        let mut variable_form = self.variable_form.take();
        let mut log_filter = std::mem::take(&mut self.plugin_log_filter);
        let mut request: Option<ControlRequest> = None;
        let mut remove: Option<PathBuf> = None;

        match self.selection.clone() {
            None => {
                ui.label("Select a plugin.");
            }
            Some(Selection::Disabled(path)) => {
                let found = self.snapshot.as_ref().and_then(|snapshot| {
                    snapshot
                        .disabled_plugins
                        .iter()
                        .find(|plugin| plugin.path == path)
                        .map(|plugin| plugin.name.clone())
                });
                let Some(name) = found else {
                    // Enabled, removed, or replaced outside the app.
                    ui.label("This plugin is no longer disabled. Select it in the list.");
                    self.selection = None;
                    ui.heading("");
                    ui.label("");
                    self.detail_tab = detail_tab;
                    self.variable_form = variable_form;
                    self.plugin_log_filter = log_filter;
                    return;
                };
                ui.heading(&name);
                ui.label(path.to_string_lossy().to_string());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Enable").clicked() {
                        request = Some(ControlRequest::SetPluginEnabled {
                            path: path.clone(),
                            enabled: true,
                        });
                    }
                    if ui.button("Remove").clicked() {
                        remove = Some(path.clone());
                    }
                });
            }
            Some(Selection::Enabled(id)) => {
                let plugin = self
                    .snapshot
                    .as_ref()
                    .and_then(|snapshot| snapshot.plugins.iter().find(|plugin| plugin.id == id));
                let mut gone = false;
                if plugin.is_none() {
                    gone = true;
                }
                if gone {
                    ui.label(
                        "This plugin moved to the disabled list. Select it there to enable it.",
                    );
                    self.selection = None;
                }
                if let Some(plugin) = plugin {
                    ui.heading(&plugin.name);
                    ui.label(plugin.display_path.to_string_lossy().to_string());
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("Restart").clicked() {
                            request = Some(ControlRequest::Restart {
                                plugin: plugin.id.clone(),
                            });
                        }
                        if ui.button("Disable").clicked() {
                            request = Some(ControlRequest::SetPluginEnabled {
                                path: plugin.display_path.clone(),
                                enabled: false,
                            });
                        }
                        if ui.button("Remove").clicked() {
                            remove = Some(plugin.display_path.clone());
                        }
                        if ui.button("Preview tray").clicked() {
                            request = Some(ControlRequest::Preview {
                                plugin: plugin.id.clone(),
                            });
                        }
                    });
                    if let Some(texture) = &self.preview {
                        let size = texture.size_vec2();
                        ui.add(egui::Image::new(egui::load::SizedTexture::new(
                            texture.id(),
                            size * 2.0,
                        )));
                    }
                    if let Some(error) = &self.preview_error {
                        ui.colored_label(egui::Color32::from_rgb(200, 60, 60), error);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut detail_tab, DetailTab::Status, "Status");
                        ui.selectable_value(&mut detail_tab, DetailTab::Output, "Output & logs");
                        ui.selectable_value(&mut detail_tab, DetailTab::Diagnostics, "Diagnostics");
                        ui.selectable_value(&mut detail_tab, DetailTab::Info, "Info");
                        if !plugin.metadata.variables.is_empty() {
                            ui.selectable_value(&mut detail_tab, DetailTab::Variables, "Variables");
                        }
                    });
                    detail_tab = detail_tab_for(detail_tab, plugin);
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("detail-scroll")
                        .show(ui, |ui| match detail_tab {
                            DetailTab::Status => status_view(ui, plugin),
                            DetailTab::Output => output_view(ui, plugin, &mut log_filter),
                            DetailTab::Diagnostics => diagnostics_view(ui, plugin),
                            DetailTab::Info => info_view(ui, plugin),
                            DetailTab::Variables => {
                                variables_view(ui, plugin, &mut variable_form, &mut request)
                            }
                        });
                }
            }
        }

        self.detail_tab = detail_tab;
        self.variable_form = variable_form;
        self.plugin_log_filter = log_filter;
        if let Some(request) = request {
            self.send(request);
        }
        if let Some(path) = remove {
            self.confirm_remove = Some(path);
        }
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        let Some(mut form) = self.form.take() else {
            ui.label("Waiting for the application…");
            return;
        };
        let override_dirs = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.plugin_dir_override.clone())
            .unwrap_or_default();
        let mut error = self.form_error.take();
        let mut save: Option<Config> = None;
        let mut revert = false;
        let mut open: Option<PathBuf> = None;

        egui::ScrollArea::vertical()
            .id_salt("settings")
            .show(ui, |ui| {
                if !override_dirs.is_empty() {
                    ui.colored_label(
                        egui::Color32::from_rgb(200, 120, 0),
                        "Command-line plugin directories are authoritative until restart.",
                    );
                    ui.separator();
                }

                ui.heading("Plugin directories");
                ui.label("The first directory is the managed plugin directory.");
                let mut move_up: Option<usize> = None;
                let mut move_down: Option<usize> = None;
                let mut remove_dir: Option<usize> = None;
                let mut browse: Option<usize> = None;
                let count = form.plugin_dirs.len();
                for (index, dir) in form.plugin_dirs.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        if index == 0 {
                            ui.label("Managed plugin directory");
                        } else {
                            ui.label(format!("Directory {}", index + 1));
                        }
                        ui.add(egui::TextEdit::singleline(dir).desired_width(420.0));
                        if ui.button("Browse…").clicked() {
                            browse = Some(index);
                        }
                        if ui
                            .add_enabled(index > 0, egui::Button::new("Move up"))
                            .clicked()
                        {
                            move_up = Some(index);
                        }
                        if ui
                            .add_enabled(index + 1 < count, egui::Button::new("Move down"))
                            .clicked()
                        {
                            move_down = Some(index);
                        }
                        if ui
                            .add_enabled(count > 1, egui::Button::new("Remove"))
                            .clicked()
                        {
                            remove_dir = Some(index);
                        }
                    });
                }
                if let Some(index) = browse {
                    if let Some(path) = rfd::FileDialog::new().pick_folder() {
                        form.plugin_dirs[index] = path.to_string_lossy().to_string();
                    }
                }
                if let Some(index) = move_up {
                    form.plugin_dirs.swap(index, index - 1);
                }
                if let Some(index) = move_down {
                    form.plugin_dirs.swap(index, index + 1);
                }
                if let Some(index) = remove_dir {
                    form.plugin_dirs.remove(index);
                }
                ui.horizontal(|ui| {
                    if ui.button("Add directory").clicked() {
                        form.plugin_dirs.push(String::new());
                    }
                    if ui.button("Open plugin folder").clicked() {
                        open = form
                            .plugin_dirs
                            .first()
                            .map(|dir| PathBuf::from(dir.trim()));
                    }
                });
                ui.separator();

                egui::Grid::new("settings-grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("timeout_secs");
                        ui.add(
                            egui::TextEdit::singleline(&mut form.timeout_secs).desired_width(120.0),
                        );
                        ui.end_row();

                        ui.label("auto_chmod");
                        ui.checkbox(&mut form.auto_chmod, "make plugins executable");
                        ui.end_row();

                        ui.label("log_level");
                        egui::ComboBox::from_id_salt("log-level")
                            .selected_text(form.log_level.clone())
                            .show_ui(ui, |ui| {
                                for level in ["trace", "debug", "info", "warn", "error"] {
                                    ui.selectable_value(
                                        &mut form.log_level,
                                        level.to_string(),
                                        level,
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("tray_scale");
                        ui.add(
                            egui::TextEdit::singleline(&mut form.tray_scale).desired_width(120.0),
                        );
                        ui.end_row();

                        ui.label("always_show_app_tray");
                        ui.checkbox(
                            &mut form.always_show_app_tray,
                            "always show the app tray icon",
                        );
                        ui.end_row();

                        ui.label("menu_renderer");
                        egui::ComboBox::from_id_salt("menu-renderer")
                            .selected_text(form.menu_renderer.clone())
                            .show_ui(ui, |ui| {
                                for renderer in ["auto", "native"] {
                                    ui.selectable_value(
                                        &mut form.menu_renderer,
                                        renderer.to_string(),
                                        renderer,
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("menu_backdrop");
                        egui::ComboBox::from_id_salt("menu-backdrop")
                            .selected_text(form.menu_backdrop.clone())
                            .show_ui(ui, |ui| {
                                for backdrop in ["auto", "screenshot", "transparent"] {
                                    ui.selectable_value(
                                        &mut form.menu_backdrop,
                                        backdrop.to_string(),
                                        backdrop,
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("webview_devtools");
                        ui.checkbox(&mut form.webview_devtools, "open developer tools");
                        ui.end_row();

                        ui.label("shell");
                        ui.add(
                            egui::TextEdit::singleline(&mut form.shell)
                                .desired_width(420.0)
                                .hint_text("empty uses $SHELL"),
                        );
                        ui.end_row();

                        ui.label("windows_bash");
                        ui.add(
                            egui::TextEdit::singleline(&mut form.windows_bash)
                                .desired_width(420.0)
                                .hint_text("bash used for plugins without a shebang"),
                        );
                        ui.end_row();

                        ui.label("terminal");
                        ui.vertical(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut form.terminal)
                                    .desired_width(520.0)
                                    .hint_text(crate::platform::default_terminal_command()),
                            );
                            ui.small("Must contain {script}; {cwd} is optional.");
                            if ui.button("Reset to platform default").clicked() {
                                form.terminal = crate::platform::default_terminal_command();
                            }
                        });
                        ui.end_row();
                    });
                ui.separator();

                ui.heading("Overrides");
                let mut remove_override: Option<usize> = None;
                for (index, over) in form.overrides.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut over.path)
                                .desired_width(360.0)
                                .hint_text("**/*.off.sh"),
                        );
                        let label = match over.enabled {
                            None => "inherit",
                            Some(true) => "enabled",
                            Some(false) => "disabled",
                        };
                        egui::ComboBox::from_id_salt(format!("override-{index}"))
                            .selected_text(label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut over.enabled, None, "inherit");
                                ui.selectable_value(&mut over.enabled, Some(true), "enabled");
                                ui.selectable_value(&mut over.enabled, Some(false), "disabled");
                            });
                        if ui.button("Remove").clicked() {
                            remove_override = Some(index);
                        }
                    });
                }
                if let Some(index) = remove_override {
                    form.overrides.remove(index);
                }
                if ui.button("Add override").clicked() {
                    form.overrides.push(OverrideForm {
                        path: String::new(),
                        enabled: None,
                    });
                }
                ui.separator();

                ui.horizontal(|ui| {
                    if ui.button("Save and reload").clicked() {
                        match form.to_config() {
                            Ok(config) => save = Some(config),
                            Err(message) => error = Some(message),
                        }
                    }
                    if ui.button("Revert from snapshot").clicked() {
                        revert = true;
                    }
                    if ui.button("Open config folder").clicked() {
                        open = self.snapshot.as_ref().and_then(|snapshot| {
                            snapshot.config_path.parent().map(Path::to_path_buf)
                        });
                    }
                });
                if let Some(message) = &error {
                    ui.colored_label(egui::Color32::from_rgb(200, 60, 60), message);
                }
            });

        self.form = Some(form);
        self.form_error = error;
        if revert {
            if let Some(snapshot) = &self.snapshot {
                self.form = Some(Form::from_config(&snapshot.config));
                self.form_error = None;
            }
        }
        if let Some(config) = save {
            self.send(ControlRequest::SaveConfig { config });
        }
        if let Some(path) = open {
            if let Err(e) = crate::platform::open_url(&path.to_string_lossy()) {
                self.status = e;
            }
        }
    }

    fn logs_tab(&mut self, ui: &mut egui::Ui) {
        let snapshot_path = self
            .snapshot
            .as_ref()
            .map(|snapshot| (snapshot.log_path.clone(), snapshot.log_start));
        // Load the earlier runs as soon as the tab is opened.
        if self.history.is_none() {
            if let Some((path, start)) = &snapshot_path {
                self.history = Some(read_history(path, *start));
                self.history_generation = self.history_generation.wrapping_add(1);
            }
        }
        let mut filter = std::mem::take(&mut self.global_log_filter);
        let history = self.history.take();
        let entries: &[LogEntry] = self
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.logs.as_slice())
            .unwrap_or_default();
        let mut reload = false;
        let mut open: Option<PathBuf> = None;

        ui.horizontal(|ui| {
            ui.label("Filter");
            ui.add(
                egui::TextEdit::singleline(&mut filter)
                    .desired_width(320.0)
                    .hint_text("substring"),
            );
            if ui.button("Reload earlier runs").clicked() {
                reload = true;
            }
            if ui.button("Open log file").clicked() {
                if let Some((path, _)) = &snapshot_path {
                    open = Some(path.clone());
                }
            }
            if ui.button("Open log folder").clicked() {
                if let Some((path, _)) = &snapshot_path {
                    open = path.parent().map(Path::to_path_buf);
                }
            }
        });
        if let Some((path, _)) = &snapshot_path {
            ui.small(format!("Log file: {}", path.display()));
        }
        match &history {
            Some(Err(message)) => {
                ui.colored_label(egui::Color32::from_rgb(200, 60, 60), message);
            }
            Some(Ok(view)) if view.truncated => {
                ui.colored_label(
                    egui::Color32::from_rgb(200, 120, 0),
                    "earlier runs truncated: showing the most recent lines",
                );
            }
            _ => {}
        }
        ui.separator();

        let history_line_count = match &history {
            Some(Ok(view)) => view.lines,
            _ => 0,
        };
        let key = (filter.clone(), history_line_count, self.history_generation);
        if key != self.history_filter_key {
            self.history_filtered = match &history {
                Some(Ok(view)) => view
                    .text
                    .lines()
                    .filter(|line| matches_filter(&filter, line))
                    .map(str::to_string)
                    .collect(),
                _ => Vec::new(),
            };
            self.history_filter_key = key;
        }
        let history_lines = &self.history_filtered;
        let height = ui.available_height().max(120.0);
        egui::ScrollArea::vertical()
            .id_salt("logs")
            .max_height(height)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for line in history_lines {
                    ui.monospace(line);
                }
                // This run's records follow the earlier runs, oldest first.
                let mut shown = 0usize;
                for entry in entries.iter().rev() {
                    let line = format_log_entry(entry);
                    if !matches_filter(&filter, &line) {
                        continue;
                    }
                    shown += 1;
                    ui.monospace(line);
                }
                if history_lines.is_empty() && shown == 0 {
                    let message = match &history {
                        Some(Ok(view)) if view.lines == 0 => "No log entries yet.",
                        Some(Ok(_)) => "No log entries match the filter.",
                        _ => "No log entries in this session.",
                    };
                    ui.label(message);
                }
            });

        self.global_log_filter = filter;
        self.history = history;
        if reload {
            if let Some((path, start)) = &snapshot_path {
                self.history = Some(read_history(path, *start));
                self.history_generation = self.history_generation.wrapping_add(1);
            }
        }
        if let Some(path) = open {
            if let Err(e) = crate::platform::open_url(&path.to_string_lossy()) {
                self.status = e;
            }
        }
    }

    fn remove_confirmation(&mut self, ctx: &egui::Context) {
        let Some(path) = self.confirm_remove.clone() else {
            return;
        };
        let mut close = false;
        let mut confirm = false;
        egui::Window::new("Remove plugin")
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label("This permanently deletes the file or bundle:");
                ui.monospace(path.to_string_lossy().to_string());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Remove and delete file").clicked() {
                        confirm = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
        if confirm {
            self.send(ControlRequest::RemovePlugin { path });
            self.confirm_remove = None;
            self.selection = None;
        } else if close {
            self.confirm_remove = None;
        }
    }
}

impl eframe::App for ConfigUi {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_window_signals(&ctx);
        self.drain(&ctx);
        self.update_title(&ctx);
        egui::CentralPanel::default_margins().show(ui, |ui| self.tabs(ui));
        self.remove_confirmation(&ctx);
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

fn status_view(ui: &mut egui::Ui, plugin: &PluginSnapshot) {
    egui::Grid::new("status-grid")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label("title");
            ui.label(metadata_title(plugin));
            ui.end_row();
            ui.label("version");
            ui.label(&plugin.metadata.version);
            ui.end_row();
            ui.label("author");
            ui.label(&plugin.metadata.author);
            ui.end_row();
            ui.label("entry");
            ui.monospace(plugin.entry.to_string_lossy().to_string());
            ui.end_row();
            ui.label("display path");
            ui.monospace(plugin.display_path.to_string_lossy().to_string());
            ui.end_row();
            ui.label("root");
            ui.monospace(plugin.root.to_string_lossy().to_string());
            ui.end_row();
            ui.label("interval");
            ui.label(
                plugin
                    .interval_secs
                    .map(format_interval)
                    .unwrap_or_else(|| "none (filename has no interval)".to_string()),
            );
            ui.end_row();
            ui.label("enabled");
            ui.label(if plugin.enabled { "yes" } else { "no" });
            ui.end_row();
            ui.label("running");
            ui.label(if plugin.running { "yes" } else { "no" });
            ui.end_row();
            ui.label("next due");
            ui.label(
                plugin
                    .next_due_ms
                    .map(format_until)
                    .unwrap_or_else(|| "not scheduled".to_string()),
            );
            ui.end_row();
            ui.label("last updated");
            ui.label(
                plugin
                    .last_updated_ms
                    .map(format_age)
                    .unwrap_or_else(|| "never".to_string()),
            );
            ui.end_row();
            ui.label("last run");
            ui.label(match &plugin.last_run {
                Some(run) => format!(
                    "{} (status {})",
                    run.reason.as_str(),
                    run.status
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "terminated".to_string())
                ),
                None => "never".to_string(),
            });
            ui.end_row();
            ui.label("last error");
            ui.label(
                plugin
                    .error
                    .as_ref()
                    .map(|error| error.message.clone())
                    .unwrap_or_else(|| "none".to_string()),
            );
            ui.end_row();
        });
    if !plugin.schedule.is_empty() {
        ui.add_space(6.0);
        if plugin.schedule_errors.is_empty() {
            ui.label("cron schedule");
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(200, 120, 0),
                "invalid schedule entries are ignored",
            );
            for error in &plugin.schedule_errors {
                ui.monospace(error);
            }
        }
        ui.monospace(&plugin.schedule);
    }
    ui.add_space(6.0);
    ui.collapsing("Effective environment", |ui| {
        egui::ScrollArea::vertical()
            .id_salt("environment")
            .max_height(220.0)
            .show(ui, |ui| {
                for (key, value) in &plugin.environment {
                    ui.monospace(format!("{key}={value}"));
                }
            });
    });
}

/// The tab a plugin actually shows: a remembered `Variables` tab is not
/// available for a plugin that declares none.
fn detail_tab_for(tab: DetailTab, plugin: &PluginSnapshot) -> DetailTab {
    if tab == DetailTab::Variables && plugin.metadata.variables.is_empty() {
        DetailTab::Status
    } else {
        tab
    }
}

/// Seed values of the variables form: the effective value of every declared
/// variable, else its declared default. The snapshot carries these unclipped,
/// so saving cannot write back a shortened value.
pub(crate) fn variable_form_values(plugin: &PluginSnapshot) -> (String, BTreeMap<String, String>) {
    let mut values = BTreeMap::new();
    for variable in &plugin.metadata.variables {
        let value = plugin
            .variables
            .get(&variable.name)
            .cloned()
            .unwrap_or_else(|| variable.default.clone());
        values.insert(variable.name.clone(), value);
    }
    (plugin.id.clone(), values)
}

/// Form for the variables a plugin declares. Values are submitted together
/// and validated by the tray process before they reach the vars file.
fn variables_view(
    ui: &mut egui::Ui,
    plugin: &PluginSnapshot,
    form: &mut Option<(String, BTreeMap<String, String>)>,
    request: &mut Option<ControlRequest>,
) {
    if form.as_ref().is_none_or(|(id, _)| id != &plugin.id) {
        *form = Some(variable_form_values(plugin));
    }
    let Some((_, values)) = form.as_mut() else {
        return;
    };

    ui.label("Values are written to the plugin's vars file.");
    ui.add_space(4.0);
    let red = egui::Color32::from_rgb(200, 60, 60);
    let mut invalid = false;
    egui::Grid::new("variables-grid")
        .num_columns(3)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for variable in &plugin.metadata.variables {
                ui.label(&variable.name);
                let value = values.entry(variable.name.clone()).or_default();
                match variable.kind {
                    VariableKind::String => {
                        ui.add(egui::TextEdit::singleline(value).desired_width(220.0));
                    }
                    VariableKind::Number => {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(value).desired_width(220.0));
                            if !value.trim().parse::<f64>().is_ok_and(f64::is_finite) {
                                invalid = true;
                                ui.colored_label(red, "not a number");
                            }
                        });
                    }
                    VariableKind::Boolean => {
                        let mut checked = value.trim().eq_ignore_ascii_case("true");
                        if ui.checkbox(&mut checked, "").changed() {
                            *value = checked.to_string();
                        }
                    }
                    VariableKind::Select => {
                        if variable.options.is_empty() {
                            ui.add(egui::TextEdit::singleline(value).desired_width(220.0));
                        } else {
                            egui::ComboBox::from_id_salt(&variable.name)
                                .selected_text(value.clone())
                                .show_ui(ui, |ui| {
                                    for option in &variable.options {
                                        ui.selectable_value(value, option.clone(), option);
                                    }
                                });
                        }
                    }
                }
                ui.small(&variable.description);
                ui.end_row();
            }
        });

    ui.add_space(8.0);
    let mut revert = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!invalid, egui::Button::new("Save variables"))
            .clicked()
        {
            *request = Some(ControlRequest::SaveVariables {
                plugin: plugin.id.clone(),
                values: values.clone(),
            });
        }
        if ui.button("Revert").clicked() {
            revert = true;
        }
    });
    if invalid {
        ui.colored_label(red, "Fix the invalid values before saving");
    }
    if revert {
        *form = None;
    }
}

fn output_view(ui: &mut egui::Ui, plugin: &PluginSnapshot, filter: &mut String) {
    ui.heading("Script output");
    match &plugin.last_run {
        None => {
            ui.label("No run yet");
        }
        Some(run) => {
            ui.label(format!(
                "status {}",
                run.status
                    .map(|code| code.to_string())
                    .unwrap_or_else(|| "terminated".to_string())
            ));
            if run.timed_out {
                ui.colored_label(egui::Color32::from_rgb(200, 60, 60), "timed out");
            }
            if run.stdout_truncated {
                ui.colored_label(egui::Color32::from_rgb(200, 120, 0), "stdout truncated");
            }
            ui.label("stdout");
            scrollable_text(ui, "stdout", &run.stdout);
            ui.label("stderr");
            scrollable_text(ui, "stderr", &run.stderr);
        }
    }
    ui.separator();
    ui.heading("Parsed output");
    match &plugin.output {
        None => {
            ui.label("No parsed output");
        }
        Some(output) => scrollable_text(ui, "parsed", &output_tree(output)),
    }
    ui.separator();
    ui.heading("Plugin logs");
    ui.horizontal(|ui| {
        ui.label("Filter");
        ui.add(
            egui::TextEdit::singleline(filter)
                .desired_width(280.0)
                .hint_text("substring"),
        );
    });
    if plugin.logs.is_empty() {
        ui.label("No plugin logs");
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt("plugin-logs")
        .max_height(240.0)
        .show(ui, |ui| {
            let mut shown = 0usize;
            for entry in &plugin.logs {
                let line = format_log_entry(entry);
                if !matches_filter(filter, &line) {
                    continue;
                }
                shown += 1;
                ui.monospace(line);
            }
            if shown == 0 {
                ui.label("No plugin logs match the filter");
            }
        });
}

fn diagnostics_view(ui: &mut egui::Ui, plugin: &PluginSnapshot) {
    let diagnostics = plugin
        .output
        .as_ref()
        .map(|output| output.diagnostics.as_slice())
        .unwrap_or_default();
    if diagnostics.is_empty() {
        ui.label("No diagnostics");
        return;
    }
    egui::Grid::new("diagnostics-grid")
        .num_columns(3)
        .striped(true)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.strong("line");
            ui.strong("severity");
            ui.strong("message");
            ui.end_row();
            for diagnostic in diagnostics {
                ui.monospace(diagnostic.line.to_string());
                ui.label(match diagnostic.severity {
                    crate::model::DiagnosticSeverity::Warning => "warning",
                    crate::model::DiagnosticSeverity::Error => "error",
                });
                ui.label(&diagnostic.message);
                ui.end_row();
            }
        });
}

fn info_view(ui: &mut egui::Ui, plugin: &PluginSnapshot) {
    egui::Grid::new("info-grid")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for (label, value) in [
                ("id", plugin.id.clone()),
                ("name", plugin.name.clone()),
                ("description", plugin.metadata.description.clone()),
                ("about url", plugin.metadata.about_url.clone()),
                ("dependencies", plugin.metadata.dependencies.clone()),
                ("plugin type", plugin.metadata.plugin_type.clone()),
                ("schedule", plugin.schedule.clone()),
                ("run in bash", plugin.metadata.run_in_bash.to_string()),
                (
                    "refresh on open",
                    plugin.metadata.refresh_on_open.to_string(),
                ),
                ("always visible", plugin.metadata.always_visible.to_string()),
            ] {
                ui.label(label);
                ui.monospace(value);
                ui.end_row();
            }
        });
    if !plugin.metadata.variables.is_empty() {
        ui.separator();
        ui.heading("Variables");
        egui::Grid::new("variables-grid")
            .num_columns(4)
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                ui.strong("name");
                ui.strong("type");
                ui.strong("default");
                ui.strong("description");
                ui.end_row();
                for variable in &plugin.metadata.variables {
                    ui.monospace(&variable.name);
                    ui.label(format!("{:?}", variable.kind).to_ascii_lowercase());
                    ui.monospace(&variable.default);
                    ui.label(&variable.description);
                    ui.end_row();
                }
            });
    }
}

fn metadata_title(plugin: &PluginSnapshot) -> String {
    if plugin.metadata.title.is_empty() {
        plugin.name.clone()
    } else {
        plugin.metadata.title.clone()
    }
}

fn scrollable_text(ui: &mut egui::Ui, salt: &str, text: &str) {
    let text = clipped_text(text, TEXT_VIEW_BYTES);
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .max_height(160.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.monospace(text.as_ref());
        });
}

/// Cut `text` to `bytes` on a char boundary, marking the cut.
fn clipped_text(text: &str, bytes: usize) -> std::borrow::Cow<'_, str> {
    if text.len() <= bytes {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut end = bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    std::borrow::Cow::Owned(format!(
        "{}\n\u{2026} (output truncated to {bytes} bytes)",
        &text[..end]
    ))
}

fn output_tree(output: &Output) -> String {
    let mut text = String::new();
    for line in &output.header {
        text.push_str(&format!("header: {}\n", line_text(line)));
    }
    for item in &output.body {
        item_text(item, 0, &mut text);
    }
    if text.is_empty() {
        text.push_str("no lines");
    }
    text
}

fn item_text(item: &Item, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    if item.separator {
        out.push_str(&format!("{indent}---\n"));
    } else {
        out.push_str(&format!("{indent}{}\n", line_text(&item.line)));
    }
    for child in &item.children {
        item_text(child, depth + 1, out);
    }
}

fn line_text(line: &MenuLine) -> String {
    if line.params.is_empty() {
        line.title.clone()
    } else {
        format!("{} | {}", line.title, params_text(&line.params))
    }
}

fn params_text(params: &Params) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_log_entry(entry: &LogEntry) -> String {
    format!(
        "{} {} {} {}",
        entry.time, entry.level, entry.target, entry.message
    )
}

fn matches_filter(filter: &str, line: &str) -> bool {
    let filter = filter.trim();
    filter.is_empty() || line.to_lowercase().contains(&filter.to_lowercase())
}

/// Interval text: the grammar accepts milliseconds, so a 500 ms plugin must not
/// read as `0s`.
fn format_interval(seconds: f64) -> String {
    if seconds < 1.0 {
        format!("{}ms", (seconds * 1000.0).round().max(1.0) as i64)
    } else {
        format_duration(seconds.round() as i64)
    }
}

fn format_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        match seconds % 60 {
            0 => format!("{}m", seconds / 60),
            rest => format!("{}m{rest}s", seconds / 60),
        }
    } else {
        match (seconds % 3600) / 60 {
            0 => format!("{}h", seconds / 3600),
            rest => format!("{}h{rest}m", seconds / 3600),
        }
    }
}

fn format_age(finished_ms: i64) -> String {
    let age = crate::scheduler::now_millis() - finished_ms;
    format!("{} ago", format_duration(age / 1000))
}

fn format_until(due_ms: i64) -> String {
    let until = due_ms - crate::scheduler::now_millis();
    format!("in {}", format_duration(until / 1000))
}

/// Read the part of the log file written before this run.
///
/// `start` is the file length when the tray process opened the log, so the
/// result holds exactly the earlier runs. A partial trailing line is dropped
/// and the last `MAX_LOG_FILE_BYTES` are kept when the file is larger.
fn read_history(path: &Path, start: u64) -> Result<History, String> {
    if start == 0 {
        return Ok(History {
            text: String::new(),
            lines: 0,
            truncated: false,
        });
    }
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let len = file
        .metadata()
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?
        .len();
    let end = len.min(start);
    let truncated = end > MAX_LOG_FILE_BYTES;
    let from = end.saturating_sub(MAX_LOG_FILE_BYTES);
    file.seek(SeekFrom::Start(from))
        .map_err(|e| format!("cannot seek {}: {e}", path.display()))?;
    let mut buffer = Vec::new();
    file.take(end - from)
        .read_to_end(&mut buffer)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut text = String::from_utf8_lossy(&buffer).to_string();
    if from > 0 {
        // Drop the partial first line produced by seeking into the middle.
        if let Some(index) = text.find('\n') {
            text.drain(..=index);
        }
    }
    // Drop the partial last line: the run that wrote it is still appending.
    if !text.ends_with('\n') {
        if let Some(index) = text.rfind('\n') {
            text.truncate(index + 1);
        } else {
            text.clear();
        }
    }
    let (text, trimmed) = tail_lines(&text, HISTORY_VIEW_LINES);
    let lines = text.lines().count();
    Ok(History {
        text,
        lines,
        truncated: truncated || trimmed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_log(contents: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-history-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("trayscripter.log");
        std::fs::write(&path, contents).unwrap();
        path
    }

    fn test_snapshot(variables: Vec<crate::metadata::Variable>) -> PluginSnapshot {
        PluginSnapshot {
            id: "/tmp/p.1m.sh".into(),
            name: "p".into(),
            entry: PathBuf::from("/tmp/p.1m.sh"),
            display_path: PathBuf::from("/tmp/p.1m.sh"),
            root: PathBuf::from("/tmp"),
            enabled: true,
            running: false,
            interval_secs: Some(60.0),
            schedule: String::new(),
            schedule_errors: Vec::new(),
            last_updated_ms: None,
            next_due_ms: None,
            error: None,
            output: None,
            last_run: None,
            metadata: crate::metadata::Metadata {
                variables,
                ..crate::metadata::Metadata::default()
            },
            environment: BTreeMap::new(),
            variables: BTreeMap::new(),
            logs: Vec::new(),
        }
    }

    fn number_variable(name: &str, default: &str) -> crate::metadata::Variable {
        crate::metadata::Variable {
            name: name.into(),
            kind: crate::metadata::VariableKind::Number,
            default: default.into(),
            description: String::new(),
            options: Vec::new(),
        }
    }

    #[test]
    fn the_variables_form_seeds_from_effective_values() {
        let mut plugin = test_snapshot(vec![number_variable("COUNT", "1")]);
        plugin.variables.insert("COUNT".into(), "42".into());
        // The clipped environment copy must not be what the form submits.
        plugin.environment.insert("COUNT".into(), "…".into());
        let (id, values) = variable_form_values(&plugin);
        assert_eq!(id, plugin.id);
        assert_eq!(values.get("COUNT").map(String::as_str), Some("42"));

        // Without a value the declared default seeds the field.
        let plugin = test_snapshot(vec![number_variable("COUNT", "7")]);
        let (_, values) = variable_form_values(&plugin);
        assert_eq!(values.get("COUNT").map(String::as_str), Some("7"));
    }

    #[test]
    fn a_variables_tab_falls_back_for_plugins_without_variables() {
        let empty = test_snapshot(Vec::new());
        assert_eq!(
            detail_tab_for(DetailTab::Variables, &empty),
            DetailTab::Status
        );
        assert_eq!(detail_tab_for(DetailTab::Output, &empty), DetailTab::Output);

        let with_variables = test_snapshot(vec![number_variable("COUNT", "1")]);
        assert_eq!(
            detail_tab_for(DetailTab::Variables, &with_variables),
            DetailTab::Variables
        );
    }

    #[test]
    fn history_holds_only_earlier_runs() {
        let path = write_log("a\nb\nc\n");
        let history = read_history(&path, 4).unwrap();
        assert_eq!(history.text, "a\nb\n");
        assert_eq!(history.lines, 2);
        assert!(!history.truncated);
    }

    #[test]
    fn history_is_empty_for_a_fresh_log() {
        let path = write_log("this run\n");
        let history = read_history(&path, 0).unwrap();
        assert!(history.text.is_empty(), "{:?}", history.text);
        assert_eq!(history.lines, 0);
    }

    #[test]
    fn history_drops_a_partial_last_line() {
        let path = write_log("aaa\nbbb\n");
        let history = read_history(&path, 5).unwrap();
        assert_eq!(history.text, "aaa\n");
        let path = write_log("aaa\nbbb\n");
        let history = read_history(&path, 6).unwrap();
        assert_eq!(history.text, "aaa\n");
    }

    #[test]
    fn filters_are_case_insensitive_substrings() {
        assert!(matches_filter("", "anything"));
        assert!(matches_filter("  ", "anything"));
        assert!(matches_filter("ERR", "an error happened"));
        assert!(!matches_filter("missing", "an error happened"));
    }

    #[test]
    fn sub_second_intervals_are_milliseconds() {
        assert_eq!(format_interval(0.5), "500ms");
        assert_eq!(format_interval(0.001), "1ms");
        assert_eq!(format_interval(1.0), "1s");
        assert_eq!(format_interval(90.0), "1m30s");
    }

    #[test]
    fn durations_are_human_readable() {
        assert_eq!(format_duration(5), "5s");
        assert_eq!(format_duration(60), "1m");
        assert_eq!(format_duration(65), "1m5s");
        assert_eq!(format_duration(3700), "1h1m");
        assert_eq!(format_duration(3600), "1h");
        assert_eq!(format_duration(-5), "0s");
    }

    #[test]
    fn output_tree_keeps_indentation() {
        let output = crate::parse::parse_output("H | a=1\n---\nA\n-- B\n");
        let text = output_tree(&output);
        assert!(text.contains("header: H | a=1"));
        assert!(text.contains("\nA\n"));
        assert!(text.contains("  B\n"));
    }

    #[test]
    fn forms_roundtrip_every_field() {
        let config = Config {
            plugin_dirs: vec![PathBuf::from("/a"), PathBuf::from("/b")],
            timeout_secs: 7,
            auto_chmod: false,
            log_level: "debug".into(),
            tray_scale: 1.5,
            always_show_app_tray: true,
            shell: "/bin/zsh".into(),
            windows_bash: "bash.exe".into(),
            terminal: "kitty -e {script}".into(),
            menu_renderer: "native".into(),
            menu_backdrop: "screenshot".into(),
            webview_devtools: true,
            terminal_defaulted: false,
            overrides: vec![
                Override {
                    path: "**/a.sh".into(),
                    enabled: Some(false),
                },
                Override {
                    path: "**/b.sh".into(),
                    enabled: None,
                },
            ],
        };
        let parsed = Form::from_config(&config).to_config().unwrap();
        assert_eq!(parsed.plugin_dirs, config.plugin_dirs);
        assert_eq!(parsed.timeout_secs, config.timeout_secs);
        assert_eq!(parsed.auto_chmod, config.auto_chmod);
        assert_eq!(parsed.log_level, config.log_level);
        assert_eq!(parsed.tray_scale, config.tray_scale);
        assert_eq!(parsed.always_show_app_tray, config.always_show_app_tray);
        assert_eq!(parsed.shell, config.shell);
        assert_eq!(parsed.windows_bash, config.windows_bash);
        assert_eq!(parsed.terminal, config.terminal);
        assert_eq!(parsed.menu_renderer, config.menu_renderer);
        assert_eq!(parsed.menu_backdrop, config.menu_backdrop);
        assert_eq!(parsed.webview_devtools, config.webview_devtools);
        let round_trip: Vec<_> = parsed
            .overrides
            .iter()
            .map(|over| (over.path.clone(), over.enabled))
            .collect();
        assert_eq!(
            round_trip,
            vec![
                ("**/a.sh".to_string(), Some(false)),
                ("**/b.sh".to_string(), None),
            ]
        );
    }

    #[test]
    fn invalid_numbers_are_reported() {
        let mut form = Form::from_config(&Config::default());
        form.timeout_secs = "soon".into();
        assert!(form.to_config().is_err());
        form.timeout_secs = "30".into();
        form.tray_scale = "big".into();
        assert!(form.to_config().is_err());
    }

    #[test]
    fn empty_directory_list_falls_back_to_the_default() {
        let mut form = Form::from_config(&Config::default());
        form.plugin_dirs = vec![String::new()];
        let parsed = form.to_config().unwrap();
        assert_eq!(
            parsed.plugin_dirs,
            vec![crate::platform::default_plugin_dir()]
        );
    }
}
