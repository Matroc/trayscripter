use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::Command;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::plugin::{self, Plugin};
use crate::scheduler::RefreshReason;
use crate::theme::Theme;

const STDOUT_CAP: usize = 1_048_576;
const STDERR_CAP: usize = 65_536;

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

    let mut prepared = match prepared_command(req, Stdio::null()) {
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

    let mut child = match crate::exec::spawn_launcher(&mut prepared.command) {
        Ok(child) => child,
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
    if let Some(body) = prepared.stdin_body.take() {
        write_stdin_body(&mut child, &body);
    }

    let pid = child.id();
    store_slot(child_slot, req.seq, pid);
    if req.cancel.load(Ordering::SeqCst) {
        kill_tree(pid);
        let _ = child.wait();
        clear_slot(child_slot, req.seq, pid);
        return cancelled_result();
    }

    let readers = read_output(&mut child);
    let exit = wait_for_exit(
        &mut child,
        pid,
        Duration::from_secs(req.cfg.timeout_secs.max(1)),
    );
    clear_slot(child_slot, req.seq, pid);
    if let Some(error) = &exit.error {
        crate::logging::plugin_log(
            &req.plugin.id,
            log::Level::Warn,
            format_args!("waiting for plugin: {error}"),
        );
    }
    let output = finish_readers(readers, pid, &req.plugin.id, "plugin");
    RunResult {
        stdout: output.stdout,
        stderr: output.stderr,
        status: exit.status,
        timed_out: exit.timed_out,
        stdout_truncated: output.stdout_truncated,
    }
}

/// Reader threads for a spawned child's piped stdout and stderr.
pub(crate) struct Readers {
    stdout: Option<mpsc::Receiver<ReadEvent>>,
    stderr: Option<mpsc::Receiver<ReadEvent>>,
}

pub(crate) fn read_output(child: &mut Child) -> Readers {
    Readers {
        stdout: child
            .stdout
            .take()
            .map(|reader| spawn_reader(reader, STDOUT_CAP)),
        stderr: child
            .stderr
            .take()
            .map(|reader| spawn_reader(reader, STDERR_CAP)),
    }
}

/// How a child ended: its exit code, whether the timeout fired, and the error
/// that made waiting impossible.
pub(crate) struct Exit {
    pub status: Option<i32>,
    pub timed_out: bool,
    pub error: Option<String>,
}

/// Poll a child until it exits or `timeout` expires. A timeout kills the whole
/// process group and reaps the child.
pub(crate) fn wait_for_exit(child: &mut Child, pid: u32, timeout: Duration) -> Exit {
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut error = None;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() >= deadline => {
                timed_out = true;
                kill_tree(pid);
                let _ = child.kill();
                break child.wait().ok().and_then(|status| status.code());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                error = Some(e.to_string());
                kill_tree(pid);
                let _ = child.wait();
                break None;
            }
        }
    };
    Exit {
        status,
        timed_out,
        error,
    }
}

/// What a finished child wrote, after the shared cap and detachment policy.
pub(crate) struct Output {
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
}

/// Join the readers of an exited child. A reader that never finishes means a
/// descendant still holds the pipe, so the process group is killed.
pub(crate) fn finish_readers(readers: Readers, pid: u32, plugin_id: &str, what: &str) -> Output {
    let (stdout, stdout_truncated, stdout_detached) =
        join_reader(readers.stdout, STDOUT_CAP, plugin_id);
    let (stderr, stderr_truncated, stderr_detached) =
        join_reader(readers.stderr, STDERR_CAP, plugin_id);
    if stdout_detached || stderr_detached {
        crate::logging::plugin_log(
            plugin_id,
            log::Level::Warn,
            format_args!("{what}: descendant kept output open; killing the process group"),
        );
        kill_tree(pid);
    }
    if stdout_truncated {
        crate::logging::plugin_log(
            plugin_id,
            log::Level::Warn,
            format_args!("{what}: stdout exceeded {STDOUT_CAP} bytes; truncated"),
        );
    }
    if stderr_truncated {
        crate::logging::plugin_log(
            plugin_id,
            log::Level::Warn,
            format_args!("{what}: stderr exceeded {STDERR_CAP} bytes; truncated"),
        );
    }
    Output {
        stdout,
        stderr,
        stdout_truncated,
    }
}

/// Build the child command of a run: executable, working directory, stdin
/// plumbing, environment and process group. Shared by one-shot runs and
/// streamable plugins.
pub(crate) fn prepared_command(
    req: &RunRequest,
    stdin: Stdio,
) -> Result<crate::exec::Prepared, String> {
    let mut prepared = build_command(req)?;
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
    let spec = req.cfg.environment(
        req.cfg
            .plugin_environment(&crate::plugin::environment_key(&req.plugin.display_path)),
    );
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

    // The body is the child's input when the environment command asked for it
    // there, so it owns stdin instead of the caller's choice.
    if prepared.stdin_body.is_some() {
        command.stdin(Stdio::piped());
    }
    Ok(prepared)
}

/// Give a started child the script on its stdin, then close the pipe so it sees
/// the end. Only a `{stdin}` environment command arranges this.
pub(crate) fn write_stdin_body(child: &mut Child, body: &str) {
    use std::io::Write;
    let Some(mut stdin) = child.stdin.take() else {
        return;
    };
    if let Err(e) = stdin.write_all(body.as_bytes()) {
        log::warn!("cannot give the script to the child on stdin: {e}");
    }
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

pub(crate) enum ReadEvent {
    Data(Vec<u8>),
    Truncated,
}

pub(crate) fn spawn_reader<R>(mut reader: R, cap: usize) -> mpsc::Receiver<ReadEvent>
where
    R: Read + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        let mut total = 0usize;
        let mut truncated = false;
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if total < cap {
                        let take = n.min(cap - total);
                        if take > 0 {
                            let _ = tx.send(ReadEvent::Data(chunk[..take].to_vec()));
                            total += take;
                        }
                        if take < n && !truncated {
                            let _ = tx.send(ReadEvent::Truncated);
                            truncated = true;
                        }
                    } else if !truncated {
                        let _ = tx.send(ReadEvent::Truncated);
                        truncated = true;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });
    rx
}

pub(crate) fn join_reader(
    rx: Option<mpsc::Receiver<ReadEvent>>,
    cap: usize,
    plugin_id: &str,
) -> (String, bool, bool) {
    let Some(rx) = rx else {
        return (String::new(), false, false);
    };
    let mut data = Vec::new();
    let mut truncated = false;
    let mut detached = false;
    // One budget for the whole join, not per message: a descendant that writes
    // a byte every few hundred milliseconds keeps restarting a per-message
    // timeout forever, and the run would never finish.
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            crate::logging::plugin_log(
                plugin_id,
                log::Level::Warn,
                format_args!("output reader did not finish; detached"),
            );
            detached = true;
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(ReadEvent::Data(chunk)) => {
                let remaining = cap.saturating_sub(data.len());
                if chunk.len() > remaining {
                    data.extend_from_slice(&chunk[..remaining]);
                    truncated = true;
                } else {
                    data.extend_from_slice(&chunk);
                }
            }
            Ok(ReadEvent::Truncated) => truncated = true,
            // Unreachable: the deadline above bounds every wait.
            Err(mpsc::RecvTimeoutError::Timeout) => {
                detached = true;
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let mut text = String::from_utf8_lossy(&data).to_string();
    if truncated {
        text.push_str("\n\u{2026}");
    }
    (text, truncated, detached)
}

fn data_dir_with(plugin: &Plugin, root: Option<&Path>) -> PathBuf {
    root.map(Path::to_path_buf)
        .or_else(crate::platform::data_root)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-data")
        .join(plugin.fnv8())
}

fn cache_dir_with(plugin: &Plugin, root: Option<&Path>) -> PathBuf {
    root.map(Path::to_path_buf)
        .or_else(dirs::cache_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-cache")
        .join(plugin.fnv8())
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
        plugin.root.to_string_lossy().into_owned(),
    );
    env.insert(
        "SWIFTBAR_PLUGIN_PATH".into(),
        plugin.entry.to_string_lossy().into_owned(),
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
        plugin.root.to_string_lossy().into_owned(),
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

fn build_command(req: &RunRequest) -> Result<crate::exec::Prepared, String> {
    let key = crate::plugin::environment_key(&req.plugin.display_path);
    let launch = req.cfg.environment(req.cfg.plugin_environment(&key)).script;
    let dirs = launch.dirs();
    crate::exec::Environment {
        template: launch.body,
        command: launch.command,
        script: &req.plugin.entry,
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

pub fn kill_tree(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as i32), libc::SIGKILL);
        libc::kill(pid as i32, libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("taskkill");
        command
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::platform::hide_console(&mut command);
        let _ = command.status();
    }
    #[cfg(not(any(unix, windows)))]
    let _ = pid;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capped_reader_marks_only_dropped_bytes() {
        let rx = spawn_reader(std::io::Cursor::new(vec![b'x'; 32]), 32);
        let (text, truncated, _) = join_reader(Some(rx), 32, "test");
        assert_eq!(text.len(), 32);
        assert!(!truncated);

        let rx = spawn_reader(std::io::Cursor::new(vec![b'x'; 33]), 32);
        let (text, truncated, _) = join_reader(Some(rx), 32, "test");
        assert_eq!(text.len(), 32 + 4);
        assert!(truncated);
    }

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
