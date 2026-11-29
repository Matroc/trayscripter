//! The `trayscripter://` command pipeline: what a link may do, what it must ask
//! first, and where each verb lands.
//!
//! A command from a menu row runs at once; one from the command line or another
//! application goes through the permission decision first, and the prompt it may
//! need is answered from the event loop.

use std::time::Instant;

use crate::app::{confirm_kind_of, source_of, url_refusal, App, PendingConfirmation, Ready};
use crate::confirm;
use crate::control::ControlResponse;
use crate::events::UserEvent;
use crate::scheduler::RefreshReason;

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
    pub(crate) fn source(self) -> crate::url::Source {
        match self {
            Origin::Internal => crate::url::Source::Internal,
            Origin::Cli => crate::url::Source::Cli,
            Origin::Handler => crate::url::Source::Handler,
        }
    }
}

impl App {
    /// A command that only touches plugin state answers here, with its real
    /// result. One that waits on the network or on the notifier runs on a
    /// worker thread and answers `Ok` at once: the control reply times out
    /// after ten seconds and the event loop must never wait on either.
    pub(crate) fn run_scheme_command(
        &mut self,
        command: crate::url::Command,
        origin: Origin,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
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
        // have seen. One decision function answers: the access ceiling first,
        // then a remembered rule for this plugin and kind, then "ask".
        let kind = crate::permission::RequestKind::of(&command);
        let plugin = self.permission_plugin(&command);
        let decision = crate::permission::decide(
            self.config().url_access_level(),
            origin.source(),
            kind,
            plugin.as_deref(),
            &self.config().url_rules,
        );
        log::info!(
            "trayscripter:// {kind} for {} from {origin:?}: {}",
            plugin.as_deref().unwrap_or("-"),
            decision.as_str()
        );
        match decision {
            crate::permission::Outcome::Deny => ControlResponse::Error {
                message: format!(
                    "refused: {} is not allowed from this origin",
                    crate::permission::intent(kind, plugin.as_deref(), &command)
                ),
            },
            crate::permission::Outcome::Allow => self.run_command(command),
            crate::permission::Outcome::Ask => {
                self.begin_permission(command, origin, kind, plugin, target)
            }
        }
    }

    /// The plugin a command names, by name or by the index a link used.
    pub(crate) fn permission_plugin(&self, command: &crate::url::Command) -> Option<String> {
        use crate::url::Command;
        match command {
            Command::RefreshPlugin { name, index, .. } => match (name, index) {
                (Some(name), _) => Some(name.clone()),
                (None, Some(index)) => self
                    .plugin_index_by_index(*index)
                    .map(|index| self.states()[index].plugin.name().to_string()),
                (None, None) => None,
            },
            Command::SetPluginEnabled { name, .. } => Some(name.clone()),
            Command::SetEphemeralPlugin { name, .. } => Some(name.clone()),
            Command::AddPlugin { name, .. } => name.clone(),
            Command::RefreshAllPlugins | Command::Notify(_) => None,
        }
    }

    /// Ask before running a command nobody has answered yet.
    ///
    /// The three verbs that show code keep their rich prompt; everything else
    /// gets the permission prompt, whose headline is the sentence
    /// [`crate::permission::intent`] builds.
    pub(crate) fn begin_permission(
        &mut self,
        command: crate::url::Command,
        _origin: Origin,
        kind: crate::permission::RequestKind,
        plugin: Option<String>,
        target: &tao::event_loop::EventLoopWindowTarget<UserEvent>,
    ) -> ControlResponse {
        use crate::url::Command;
        match (&command, kind) {
            (Command::AddPlugin { name, sources }, _) => {
                return self.begin_install(name.clone(), sources.clone(), false, None, target);
            }
            (
                Command::SetEphemeralPlugin {
                    name,
                    body,
                    exit_after,
                },
                _,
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
                crate::permission::RequestKind::RunWithVariables,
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
                return match resolved {
                    Ok(index) => self.begin_variables(index, env.clone(), target),
                    Err(message) => ControlResponse::Error { message },
                };
            }
            _ => {}
        }
        let id = match self.reserve_confirmation() {
            Ok(id) => id,
            Err(response) => return response,
        };
        let label = plugin.clone().unwrap_or_else(|| "trayscripter".to_string());
        self.pending_confirmation = Some(PendingConfirmation {
            summary: confirm::ConfirmationSummary {
                id,
                kind: confirm_kind_of(kind),
                intent: crate::permission::intent(kind, plugin.as_deref(), &command),
                rememberable: kind.rememberable(),
                name: label.clone(),
                plugin: None,
                source: None,
                overwrite: false,
                preparing: false,
                warnings: Vec::new(),
                variables: std::collections::BTreeMap::new(),
                files: Vec::new(),
                danger: false,
            },
            started: Instant::now(),
            ready: Some(Ready::Permission {
                command,
                kind,
                plugin,
            }),
            exit_after: None,
            named: false,
        });
        self.show_confirmation(&label, target)
    }

    /// Write the reader's remembered answer, replacing an earlier one for the
    /// same target.
    pub(crate) fn remember(
        &mut self,
        kind: crate::permission::RequestKind,
        plugin: Option<&str>,
        decision: crate::permission::Decision,
    ) {
        let rule = crate::permission::Rule::new(kind, plugin, decision);
        let config = self.config_mut();
        config
            .url_rules
            .retain(|existing| !crate::permission::Rule::same_target(existing, &rule));
        config.url_rules.push(rule.clone());
        if let Err(e) = self.persist_config() {
            log::warn!("cannot record the URL permission {}: {e}", rule.kind);
        } else {
            log::info!(
                "URL permission remembered: {} for {}",
                rule.decision,
                rule.plugin.as_deref().unwrap_or("every plugin")
            );
        }
    }

    /// What a command does, once permission is settled.
    pub(crate) fn run_command(&mut self, command: crate::url::Command) -> ControlResponse {
        use crate::url::{Command, EphemeralBody};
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
                    // A plugin in `states` is enabled: discovery lists only
                    // enabled files.
                    .map(|existing| (existing.plugin.display_path().to_path_buf(), true))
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
                    let proxy = self.sink.clone();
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
                let proxy = self.sink.clone();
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
                    let proxy = self.sink.clone();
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
}
