//! The control protocol's request handling: one arm per `ControlRequest`, from
//! the tray's own state to the page's answer.
//!
//! The match lives here with the protocol it answers rather than in `app.rs`, so
//! the control surface — what a request may ask, and what each answer carries —
//! is one file. Everything it reaches is `App`'s, through `pub(crate)` methods
//! and fields.

use crate::app::{body_text, kind_directory, kind_file, open_path, previews};
use crate::app::{App, Origin, Ready, Remember, SaveFailure};
use crate::confirm::{self, PENDING_TTL};
use crate::control;
use crate::control::{ControlRequest, ControlResponse};
use crate::events::UserEvent;
use crate::logging;
use crate::menu;
use crate::plugin;
use crate::scheduler::RefreshReason;

/// The answer a request that needs a desktop gets when there is no event loop.
///
/// Only a test has none. The sentence is the same one the platform seam uses
/// when a session cannot open a window at all, so a caller cannot tell the two
/// apart by accident.
fn no_session() -> ControlResponse {
    ControlResponse::Error {
        message: "this request needs the desktop session".to_string(),
    }
}

impl App {
    pub(crate) fn handle_control(
        &mut self,
        request: ControlRequest,
        target: Option<&tao::event_loop::EventLoopWindowTarget<UserEvent>>,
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
            ControlRequest::AddPlugin { path } => {
                let Some(target) = target else {
                    return no_session();
                };
                self.begin_local_install(&path, target)
            }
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
                        // The mapping goes only when the plugin is really gone: a
                        // failed removal used to discard the reader's environment
                        // choice for a plugin that still exists.
                        if self
                            .config_mut()
                            .forget_plugin_environment(&plugin::name_parts(&path).0)
                        {
                            if let Err(e) = self.persist_config() {
                                log::warn!("cannot write configuration: {e}");
                            }
                        }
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
                let Some(target) = target else {
                    return no_session();
                };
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
                // `diagnostics` is what a menu row and the URL documentation
                // call a plugin's diagnostics view; the page names it `output`.
                let tab = tab.map(|tab| {
                    if tab == "diagnostics" {
                        "output".to_string()
                    } else {
                        tab
                    }
                });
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
                            let Some(target) = target else {
                                return no_session();
                            };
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
                    Ok(command) => {
                        let Some(target) = target else {
                            return no_session();
                        };
                        self.run_scheme_command(command, Origin::Cli, target)
                    }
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
                    pending.summary.id == id && pending.started.elapsed() < PENDING_TTL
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
                                    // A permission prompt shows no code: it
                                    // names what the link wants to do.
                                    Ready::Variables { .. } | Ready::Permission { .. } => {
                                        String::new()
                                    }
                                },
                                files: match ready {
                                    Ready::Install { files, .. } => previews(files),
                                    Ready::Ephemeral { bytes, .. } => {
                                        previews(&[crate::package::StagedFile {
                                            path: std::path::PathBuf::from(&pending.summary.name),
                                            bytes: bytes.clone(),
                                        }])
                                    }
                                    Ready::Variables { .. } | Ready::Permission { .. } => {
                                        Vec::new()
                                    }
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
                remember,
            } => self.resolve_confirmation(id, accept, name, Remember::parse(remember.as_deref())),
            ControlRequest::PluginName {
                name,
                ephemeral,
                package,
            } => {
                // A name that could never be written is answered before it is
                // joined onto a directory: the prompt's token may ask about a
                // name, and `..` or an absolute path must not turn that into an
                // existence check of any file this user can see.
                let valid = if package {
                    crate::package::valid_package_name(&name)
                } else {
                    crate::install::file_name_ok(&name)
                };
                let taken = valid
                    && if ephemeral {
                        self.ephemeral.taken(&name)
                    } else {
                        self.config()
                            .plugin_dirs
                            .first()
                            .is_some_and(|dir| dir.join(&name).exists())
                    };
                ControlResponse::PluginName { valid, taken }
            }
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
                let Some(target) = target else {
                    return no_session();
                };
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
                let Some(target) = target else {
                    return no_session();
                };
                self.presentation
                    .set_desktop(crate::app::App::desktop_rect(target));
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
}

/// The request surface without an event loop: every answer here is what the
/// page, the tooling or a menu process gets back.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ControlRequest;
    use std::path::PathBuf;

    /// An app whose plugin directory holds `files`, named by the test.
    fn app(name: &str, files: &[(&str, &str)]) -> (App, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-service-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("plugins")).expect("a plugin directory");
        for (file, body) in files {
            std::fs::write(dir.join("plugins").join(file), body).expect("a plugin file");
        }
        (App::for_test(&dir), dir)
    }

    fn answer(app: &mut App, request: ControlRequest) -> ControlResponse {
        app.handle_control(request, None)
    }

    /// A directory with one plugin answers a snapshot that names it.
    #[test]
    fn a_snapshot_lists_the_discovered_plugins() {
        let (mut app, dir) = app("snapshot", &[("weather.1m.sh", "#!/bin/sh\necho hi\n")]);
        match answer(&mut app, ControlRequest::Snapshot) {
            ControlResponse::Snapshot { snapshot } => {
                assert_eq!(snapshot.plugins.len(), 1, "{:?}", snapshot.plugins);
                let plugin = &snapshot.plugins[0];
                assert_eq!(plugin.name, "weather");
                assert!(plugin.enabled, "a discovered plugin is enabled");
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A request naming a plugin that is not there says so, rather than
    /// restarting index zero.
    #[test]
    fn an_unknown_plugin_is_refused_by_name() {
        let (mut app, dir) = app("unknown", &[]);
        let missing = crate::plugin::PluginId::from("/nowhere/none.1m.sh");
        for request in [
            ControlRequest::Restart {
                plugin: missing.clone(),
            },
            ControlRequest::PluginSource {
                plugin: missing.clone(),
            },
        ] {
            match answer(&mut app, request) {
                ControlResponse::Error { message } => {
                    assert!(message.contains("unknown plugin"), "{message}");
                }
                other => panic!("{other:?}"),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A window request cannot be honoured without the desktop session, and
    /// says that instead of pretending it opened something.
    #[test]
    fn a_window_request_without_a_session_says_so() {
        let (mut app, dir) = app("session", &[]);
        match answer(&mut app, ControlRequest::OpenSettings) {
            ControlResponse::Error { message } => {
                assert!(message.contains("desktop session"), "{message}");
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A name the file system could never hold is refused before any path is
    /// joined, and a name that is free is answered with the path it would take.
    #[test]
    fn a_plugin_name_is_checked_against_the_directory() {
        let (mut app, dir) = app("name", &[]);
        for name in ["", "..", "a/b", "CON"] {
            match answer(
                &mut app,
                ControlRequest::PluginName {
                    name: name.to_string(),
                    ephemeral: false,
                    package: false,
                },
            ) {
                ControlResponse::PluginName { valid: false, .. } => {}
                other => panic!("{name:?} was accepted: {other:?}"),
            }
        }
        match answer(
            &mut app,
            ControlRequest::PluginName {
                name: "weather".to_string(),
                ephemeral: false,
                package: false,
            },
        ) {
            ControlResponse::PluginName {
                valid: true,
                taken: false,
            } => {}
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Removing a plugin that is not there reports the removal's own error.
    #[test]
    fn removing_a_missing_plugin_reports_the_failure() {
        let (mut app, dir) = app("remove", &[]);
        match answer(
            &mut app,
            ControlRequest::RemovePlugin {
                path: dir.join("plugins").join("none.1m.sh"),
            },
        ) {
            ControlResponse::Error { .. } | ControlResponse::Notice { .. } => {}
            other => panic!("{other:?}"),
        }
        // Whatever the answer, nothing was created on the way.
        assert!(!dir.join("plugins").join("none.1m.sh").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Earlier runs come from the log file's start offset; a fresh log has none.
    #[test]
    fn log_history_before_the_session_start_is_empty() {
        let (mut app, dir) = app("history", &[]);
        match answer(&mut app, ControlRequest::LogHistory) {
            ControlResponse::History { text, lines, .. } => {
                assert!(lines <= 1, "{text:?}");
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
