use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::Config;
use crate::plugin::{self, Plugin};
use crate::scheduler::RefreshReason;
use crate::theme::Theme;

pub use crate::process::kill_tree;
use crate::process::ProcessSpec;

static LAUNCH_TIME: LazyLock<String> = LazyLock::new(|| {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
});

static OS_VERSION: LazyLock<(u32, u32, u32)> = LazyLock::new(crate::platform::os_version);

#[derive(Debug, Clone, Copy)]
pub struct ChildHandle {
    pub seq: u64,
    pub pid: u32,
}

pub struct RunRequest<'a> {
    pub plugin: &'a Plugin,
    pub reason: RefreshReason,
    pub cfg: &'a Config,
    pub theme: Theme,
    pub item_args: Vec<String>,
    pub seq: u64,
    pub cancel: Arc<AtomicBool>,
    pub data_root: Option<PathBuf>,
    pub cache_root: Option<PathBuf>,
    /// Environment a `refreshplugin` URL passed, which outranks the standard
    /// variables for this run.
    pub url_env: BTreeMap<String, String>,
}

pub struct RunResult {
    pub stdout: String,
    pub stderr: String,
    pub status: Option<i32>,
    pub timed_out: bool,
    pub stdout_truncated: bool,
}

pub fn run(req: &RunRequest, child_slot: &Arc<Mutex<Option<ChildHandle>>>) -> RunResult {
    if req.cancel.load(Ordering::SeqCst) {
        return cancelled_result();
    }

    let prepared = match prepared_command(req, Stdio::null()) {
        Ok(prepared) => prepared,
        Err(e) => {
            return RunResult {
                stdout: String::new(),
                stderr: e,
                status: None,
                timed_out: false,
                stdout_truncated: false,
            };
        }
    };

    let mut spec = ProcessSpec::new(prepared.command, req.plugin.working_dir().to_path_buf());
    spec.timeout = Duration::from_secs(req.cfg.timeout_secs.max(1));
    let running = match crate::exec::spawn_launcher(&mut spec) {
        Ok(running) => running,
        Err(e) => {
            return RunResult {
                stdout: String::new(),
                stderr: format!("cannot start plugin: {e}"),
                status: None,
                timed_out: false,
                stdout_truncated: false,
            };
        }
    };

    let pid = running.pid();
    let started = running.started();
    store_slot(child_slot, req.seq, pid);
    let outcome = running.wait_timeout(&req.cancel);
    clear_slot(child_slot, req.seq, pid);
    if !outcome.success() {
        // A plugin that dies without a status was killed by a signal: the log
        // is where the difference between "exited 1" and "SIGPIPE" shows.
        crate::logging::plugin_log(
            &req.plugin.id,
            log::Level::Debug,
            format_args!(
                "run ended {:?} in {:?} (timeout {}, cancelled {})",
                outcome.status,
                started.elapsed(),
                outcome.timed_out,
                req.cancel.load(Ordering::SeqCst)
            ),
        );
    }
    if req.cancel.load(Ordering::SeqCst) {
        return cancelled_result();
    }
    if outcome.truncated_stdout {
        crate::logging::plugin_log(
            &req.plugin.id,
            log::Level::Warn,
            format_args!(
                "plugin: stdout exceeded {} bytes; truncated",
                crate::process::STDOUT_CAP
            ),
        );
    }
    if outcome.truncated_stderr {
        crate::logging::plugin_log(
            &req.plugin.id,
            log::Level::Warn,
            format_args!(
                "plugin: stderr exceeded {} bytes; truncated",
                crate::process::STDERR_CAP
            ),
        );
    }
    RunResult {
        stdout: clipped(outcome.stdout, outcome.truncated_stdout),
        stderr: clipped(outcome.stderr, outcome.truncated_stderr),
        status: outcome.status,
        timed_out: outcome.timed_out,
        stdout_truncated: outcome.truncated_stdout,
    }
}

/// The collected bytes as text, marked when the reader dropped some.
fn clipped(bytes: Vec<u8>, truncated: bool) -> String {
    let mut text = String::from_utf8_lossy(&bytes).to_string();
    if truncated {
        text.push_str("\n\u{2026}");
    }
    text
}

/// Build the child command of a run: executable, working directory, stdin
/// plumbing, environment and process group. Shared by one-shot runs and
/// streamable plugins.
pub(crate) fn prepared_command(
    req: &RunRequest,
    stdin: Stdio,
) -> Result<crate::exec::Prepared, String> {
    let mut prepared = build_command(req).map_err(|e| e.to_string())?;
    let command = &mut prepared.command;

    let data = data_dir_with(req.plugin, req.data_root.as_deref());
    let cache = cache_dir_with(req.plugin, req.cache_root.as_deref());
    if let Err(e) = crate::fsutil::create_private_dir(&data) {
        crate::logging::plugin_log(
            &req.plugin.id,
            log::Level::Warn,
            format_args!("cannot create {}: {e}", data.display()),
        );
    }
    if let Err(e) = crate::fsutil::create_private_dir(&cache) {
        crate::logging::plugin_log(
            &req.plugin.id,
            log::Level::Warn,
            format_args!("cannot create {}: {e}", cache.display()),
        );
    }

    command
        .current_dir(req.plugin.working_dir())
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for (key, value) in build_env_with_paths(
        req.plugin,
        req.reason,
        req.theme,
        req.data_root.as_deref(),
        req.cache_root.as_deref(),
    ) {
        command.env(key, value);
    }
    // The environment's own table sits above the built-in set and below what
    // the refresh URL passed and what the plugin declared.
    let spec = req
        .cfg
        .environment(req.cfg.plugin_environment(&req.plugin.paths.name_part));
    for var in spec.vars {
        let name = var.name.trim();
        if !crate::config::env_name_ok(name) {
            crate::logging::plugin_log(
                &req.plugin.id,
                log::Level::Warn,
                format_args!("ignoring unusable variable name {name:?}"),
            );
            continue;
        }
        command.env(name, &var.value);
    }
    for (key, value) in &req.url_env {
        command.env(key, value);
    }
    for (key, value) in build_variables(req.plugin) {
        if command.get_envs().any(|(k, _)| k == key.as_str()) {
            continue;
        }
        if key.is_empty() || key.contains('=') || key.contains('\0') {
            crate::logging::plugin_log(
                &req.plugin.id,
                log::Level::Warn,
                format_args!("ignoring unusable variable name {key:?}"),
            );
            continue;
        }
        command.env(key, value);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    Ok(prepared)
}

fn cancelled_result() -> RunResult {
    RunResult {
        stdout: String::new(),
        stderr: "run cancelled".to_string(),
        status: None,
        timed_out: false,
        stdout_truncated: false,
    }
}

pub(crate) fn store_slot(slot: &Arc<Mutex<Option<ChildHandle>>>, seq: u64, pid: u32) {
    if let Ok(mut slot) = slot.lock() {
        if slot.is_none_or(|handle| handle.seq <= seq) {
            *slot = Some(ChildHandle { seq, pid });
        }
    }
}

pub(crate) fn clear_slot(slot: &Arc<Mutex<Option<ChildHandle>>>, seq: u64, pid: u32) {
    if let Ok(mut slot) = slot.lock() {
        if slot.is_some_and(|handle| handle.seq == seq && handle.pid == pid) {
            *slot = None;
        }
    }
}

fn data_dir_with(plugin: &Plugin, root: Option<&Path>) -> PathBuf {
    root.map(Path::to_path_buf)
        .or_else(crate::platform::data_root)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-data")
        .join(plugin.id.fnv8())
}

fn cache_dir_with(plugin: &Plugin, root: Option<&Path>) -> PathBuf {
    root.map(Path::to_path_buf)
        .or_else(dirs::cache_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-cache")
        .join(plugin.id.fnv8())
}

pub fn build_env(plugin: &Plugin, reason: RefreshReason, theme: Theme) -> BTreeMap<String, String> {
    build_env_with_paths(plugin, reason, theme, None, None)
}

fn build_env_with_paths(
    plugin: &Plugin,
    reason: RefreshReason,
    theme: Theme,
    data_root: Option<&Path>,
    cache_root: Option<&Path>,
) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    let (major, minor, patch) = *OS_VERSION;
    env.insert("SWIFTBAR".into(), "1".into());
    env.insert(
        "SWIFTBAR_PLUGINS_PATH".into(),
        plugin.root().to_string_lossy().into_owned(),
    );
    env.insert(
        "SWIFTBAR_PLUGIN_PATH".into(),
        plugin.entry().to_string_lossy().into_owned(),
    );
    env.insert(
        "SWIFTBAR_PLUGIN_CACHE_PATH".into(),
        cache_dir_with(plugin, cache_root)
            .to_string_lossy()
            .into_owned(),
    );
    env.insert(
        "SWIFTBAR_PLUGIN_DATA_PATH".into(),
        data_dir_with(plugin, data_root)
            .to_string_lossy()
            .into_owned(),
    );
    env.insert(
        "SWIFTBAR_PLUGIN_REFRESH_REASON".into(),
        reason.as_str().into(),
    );
    env.insert("SWIFTBAR_LAUNCH_TIME".into(), LAUNCH_TIME.clone());
    env.insert(
        "OS_APPEARANCE".into(),
        if theme.is_dark() { "Dark" } else { "Light" }.into(),
    );
    env.insert("OS_VERSION_MAJOR".into(), major.to_string());
    env.insert("OS_VERSION_MINOR".into(), minor.to_string());
    env.insert("OS_VERSION_PATCH".into(), patch.to_string());
    env.insert("OS_LAST_SLEEP_TIME".into(), String::new());
    env.insert("OS_LAST_WAKE_TIME".into(), String::new());
    env.insert(
        "XBARDarkMode".into(),
        if theme.is_dark() { "true" } else { "false" }.into(),
    );
    env.insert("BitBar".into(), "1".into());
    env.insert(
        "BitBarDarkMode".into(),
        if theme.is_dark() { "true" } else { "false" }.into(),
    );
    env.insert("XBAR".into(), "1".into());
    env.insert(
        "XBAR_PLUGINS_DIR".into(),
        plugin.root().to_string_lossy().into_owned(),
    );
    env.insert("TRAYSCRIPTER".into(), "1".into());
    env.insert(
        "TRAYSCRIPTER_VERSION".into(),
        env!("CARGO_PKG_VERSION").into(),
    );
    if let Some(bundle) = &plugin.bundle {
        env.insert(
            "SWIFTBAR_PLUGIN_PACKAGE_PATH".into(),
            bundle.to_string_lossy().into_owned(),
        );
        env.insert("PACKAGE_DIR".into(), bundle.to_string_lossy().into_owned());
        for (key, sub) in [
            ("PACKAGE_LIB_DIR", "lib"),
            ("PACKAGE_BIN_DIR", "bin"),
            ("PACKAGE_ASSETS_DIR", "assets"),
            ("PACKAGE_RESOURCES_DIR", "resources"),
        ] {
            env.insert(key.into(), bundle.join(sub).to_string_lossy().into_owned());
        }
    }
    env
}

pub fn build_variables(plugin: &Plugin) -> BTreeMap<String, String> {
    plugin::effective_variables(plugin)
}

fn build_command(req: &RunRequest) -> Result<crate::exec::Prepared, crate::exec::LaunchError> {
    let key = req.plugin.paths.name_part.clone();
    let launch = req.cfg.environment(req.cfg.plugin_environment(&key)).script;
    let dirs = launch.dirs();
    crate::exec::Environment {
        template: launch.body,
        command: launch.command,
        plugin: req.plugin.entry(),
        cwd: req.plugin.working_dir(),
        args: &req.item_args,
        dirs: &dirs,
        login: req.plugin.metadata.run_in_bash,
    }
    .prepare(&crate::exec::launcher_dir(req.cache_root.as_deref()))
}

pub fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression for N7/F11: slot ownership is sequence and PID specific.
    #[test]
    fn slot_clears_only_for_the_owning_run() {
        let slot = Arc::new(Mutex::new(Some(ChildHandle { seq: 7, pid: 42 })));
        clear_slot(&slot, 8, 43);
        assert_eq!(slot.lock().unwrap().unwrap().seq, 7);
        clear_slot(&slot, 7, 42);
        assert!(slot.lock().unwrap().is_none());
    }

    /// Regression for N7: an older run must not overwrite a newer slot entry.
    #[test]
    fn slot_store_does_not_overwrite_a_newer_run() {
        let slot = Arc::new(Mutex::new(Some(ChildHandle { seq: 7, pid: 42 })));
        store_slot(&slot, 6, 41);
        assert_eq!(slot.lock().unwrap().unwrap().seq, 7);
        store_slot(&slot, 8, 43);
        assert_eq!(slot.lock().unwrap().unwrap().seq, 8);
    }

    #[test]
    fn quotes_single_quotes() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }
}
