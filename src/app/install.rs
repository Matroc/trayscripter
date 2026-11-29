//! Installing a plugin from a URL or a path, and the prompt that answers first.
//!
//! The code that arrives here has a name, a set of staged files and a person who
//! must see what will be written; this module owns all three, from the request
//! that begins an install to the answer that writes or discards it.

use std::time::Instant;

use crate::app::App;
use crate::confirm;
use crate::control::ControlResponse;
use crate::events::UserEvent;
use crate::plugin;
use crate::scheduler::RefreshReason;

/// A prompt waiting for its answer.
pub(crate) struct PendingConfirmation {
    pub(crate) summary: confirm::ConfirmationSummary,
    pub(crate) started: Instant,
    /// What answering it will do, once the code is in hand.
    pub(crate) ready: Option<Ready>,
    /// How long an accepted ephemeral plugin lives; unused by the other kinds.
    pub(crate) exit_after: Option<u64>,
    /// The request named the target, so a package's own root must not take
    /// that name back when the files arrive.
    pub(crate) named: bool,
}

/// What an accepted prompt does, decided when its code arrives.
pub(crate) enum Ready {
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
    /// A command the reader allowed: it runs when the prompt is answered.
    Permission {
        command: crate::url::Command,
        kind: crate::permission::RequestKind,
        plugin: Option<String>,
    },
}

/// The remembered part of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Remember {
    /// This answer only.
    None,
    /// Write an allow rule for this plugin and kind.
    Allow,
    /// Write a deny rule and refuse the command.
    Deny,
}

impl Remember {
    pub(crate) fn parse(value: Option<&str>) -> Self {
        match value.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("allow") => Remember::Allow,
            Some("deny") => Remember::Deny,
            _ => Remember::None,
        }
    }
}

/// Fill a prompt from what was staged: every file it will write, the sentence a
/// package carrying something unreadable must show, and — when the request
/// named no target — the package's own root as the name.
pub(crate) fn describe_staged(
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
pub(crate) fn previews(files: &[crate::package::StagedFile]) -> Vec<confirm::FilePreview> {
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
pub(crate) fn body_text(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => format!("the file is not text ({} bytes)", bytes.len()),
    }
}

impl App {
    /// Ask before installing a plugin an external URL named.
    ///
    /// The request may carry one script, several files, or an archive; staging
    /// decides which, and the prompt lists what will be written.
    pub(crate) fn begin_install(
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
                intent: format!("Install a plugin as \"{name}\"."),
                rememberable: false,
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
                let proxy = self.sink.clone();
                let installer = self.installer.clone();
                std::thread::spawn(move || {
                    let outcome = installer.fetch(&fetch_name, &sources);
                    if !proxy.send_event(UserEvent::ConfirmationReady { id, outcome }) {
                        log::debug!("confirmation reply dropped: the loop is gone");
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
    pub(crate) fn begin_local_install(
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
                intent: format!("Install a plugin as \"{name}\"."),
                rememberable: false,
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
    pub(crate) fn begin_variables(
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
                intent: format!("Run the plugin \"{name}\" with variables from the link."),
                rememberable: true,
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
    pub(crate) fn reserve_confirmation(&mut self) -> Result<u64, ControlResponse> {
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
    pub(crate) fn show_confirmation(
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
    pub(crate) fn resolve_confirmation(
        &mut self,
        id: u64,
        accept: bool,
        name: Option<String>,
        remember: Remember,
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
            Ready::Variables { plugin_id, env } if remember == Remember::Deny => {
                self.remember(
                    crate::permission::RequestKind::RunWithVariables,
                    Some(&summary.name),
                    crate::permission::Decision::Deny,
                );
                let _ = (plugin_id, env);
                Ok(format!(
                    "declined {}; variables from links are refused for it from now on",
                    summary.name
                ))
            }
            Ready::Permission {
                command,
                kind,
                plugin,
            } => {
                if remember == Remember::Deny {
                    self.remember(kind, plugin.as_deref(), crate::permission::Decision::Deny);
                    Ok(format!(
                        "declined {} for {}; remembered",
                        kind,
                        plugin.as_deref().unwrap_or("every plugin")
                    ))
                } else {
                    if remember == Remember::Allow {
                        self.remember(kind, plugin.as_deref(), crate::permission::Decision::Allow);
                    }
                    match self.run_command(command) {
                        ControlResponse::Ok => Ok(format!("allowed {kind}")),
                        ControlResponse::Notice { message } => Ok(message),
                        ControlResponse::Error { message } => Err(message),
                        _ => Err(format!("{kind} gave an unexpected answer")),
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
                        if remember == Remember::Allow {
                            self.remember(
                                crate::permission::RequestKind::RunWithVariables,
                                Some(&summary.name),
                                crate::permission::Decision::Allow,
                            );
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
        // The prompt is gone from the slot already, so `drop_confirmation` cannot
        // find it: revoke the page's token by id before forgetting the rest.
        if let Some(server) = &self.control {
            server.drop_scoped(summary.id);
        }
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
    pub(crate) fn drop_confirmation(&mut self) {
        let Some(pending) = self.pending_confirmation.take() else {
            return;
        };
        if let Some(server) = &self.control {
            server.drop_scoped(pending.summary.id);
        }
    }
}

/// Filling a prompt from staged files: the name a package brings, the files it
/// will write, and the warnings the reader must see before answering.
#[cfg(test)]
mod tests {
    use super::*;

    fn summary(kind: confirm::ConfirmationKind) -> confirm::ConfirmationSummary {
        confirm::ConfirmationSummary {
            id: 1,
            kind,
            intent: "install".to_string(),
            rememberable: false,
            name: "chosen".to_string(),
            plugin: None,
            source: Some("https://example.com/p.zip".to_string()),
            overwrite: false,
            preparing: true,
            warnings: Vec::new(),
            variables: std::collections::BTreeMap::new(),
            files: Vec::new(),
            danger: false,
        }
    }

    fn pending(kind: confirm::ConfirmationKind) -> PendingConfirmation {
        PendingConfirmation {
            summary: summary(kind),
            started: Instant::now(),
            ready: None,
            exit_after: None,
            named: false,
        }
    }

    fn staged(name: &str, bytes: &[u8]) -> crate::package::StagedFile {
        crate::package::StagedFile {
            path: std::path::PathBuf::from(name),
            bytes: bytes.to_vec(),
        }
    }

    /// A request that named no target takes the package's own root name; one
    /// that named a target keeps it.
    #[test]
    fn a_packages_own_root_names_the_prompt_unless_one_was_chosen() {
        let mut prompt = pending(confirm::ConfirmationKind::Install);
        describe_staged(
            &mut prompt,
            vec![staged("plugin.sh", b"#!/bin/sh\n")],
            Some("weather.5m.swiftbar".to_string()),
            false,
            false,
            &|_| false,
        );
        assert_eq!(prompt.summary.name, "weather.5m");

        let mut chosen = pending(confirm::ConfirmationKind::Install);
        describe_staged(
            &mut chosen,
            vec![staged("plugin.sh", b"#!/bin/sh\n")],
            Some("weather.5m.swiftbar".to_string()),
            true,
            false,
            &|_| false,
        );
        assert_eq!(chosen.summary.name, "chosen", "the chosen name wins");
    }

    /// The prompt lists every file with its size and kind, and says when a name
    /// already exists.
    #[test]
    fn the_prompt_lists_what_will_be_written() {
        let mut prompt = pending(confirm::ConfirmationKind::Install);
        describe_staged(
            &mut prompt,
            vec![
                staged("plugin.sh", b"#!/bin/sh\necho hi\n"),
                staged("icon.png", b"\x89PNG"),
            ],
            Some("weather".to_string()),
            false,
            false,
            &|name| name == "weather",
        );
        assert_eq!(prompt.summary.name, "weather");
        assert_eq!(prompt.summary.files.len(), 2);
        assert_eq!(prompt.summary.files[0].path, "plugin.sh");
        assert_eq!(prompt.summary.files[0].bytes, 18);
        assert!(prompt.summary.overwrite, "the name is taken");
        assert!(!prompt.summary.preparing, "the code is in hand");
        assert!(matches!(
            prompt.ready,
            Some(Ready::Install { single: false, .. })
        ));
    }

    /// An ephemeral body carries its lifetime and no file list of its own.
    #[test]
    fn an_ephemeral_prompt_carries_the_body_and_its_lifetime() {
        let mut prompt = pending(confirm::ConfirmationKind::Ephemeral);
        prompt.exit_after = Some(60_000);
        describe_staged(
            &mut prompt,
            vec![staged("body.sh", b"echo hi\n")],
            None,
            true,
            true,
            &|_| false,
        );
        match prompt.ready {
            Some(Ready::Ephemeral { bytes, exit_after }) => {
                assert_eq!(bytes, b"echo hi\n");
                assert_eq!(exit_after, Some(60_000));
            }
            Some(other) => panic!(
                "unexpected ready: {}",
                matches!(other, Ready::Install { .. })
            ),
            None => panic!("no ready state"),
        }
    }
}
