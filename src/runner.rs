use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::plugin::{self, Plugin};
use crate::scheduler::RefreshReason;
use crate::theme::Theme;

const STDOUT_CAP: usize = 1_048_576;
const STDERR_CAP: usize = 65_536;

pub struct RunRequest<'a> {
    pub plugin: &'a Plugin,
    pub reason: RefreshReason,
    pub cfg: &'a Config,
    pub theme: Theme,
    pub shell: Option<&'a str>,
    pub item_args: Vec<String>,
}

pub struct RunResult {
    pub stdout: String,
    pub stderr: String,
    pub status: Option<i32>,
    pub timed_out: bool,
    pub stdout_truncated: bool,
}

pub fn run(req: &RunRequest, child_slot: &Arc<Mutex<Option<u32>>>) -> RunResult {
    let mut command = match build_command(req) {
        Ok(command) => command,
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

    let data = data_dir(req.plugin);
    let cache = cache_dir(req.plugin);
    if let Err(e) = std::fs::create_dir_all(&data) {
        log::warn!("cannot create {}: {e}", data.display());
    }
    if let Err(e) = std::fs::create_dir_all(&cache) {
        log::warn!("cannot create {}: {e}", cache.display());
    }

    command
        .current_dir(req.plugin.working_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    for (key, value) in build_env(req.plugin, req.reason, req.theme) {
        command.env(key, value);
    }
    for (key, value) in build_variables(req.plugin) {
        if command.get_envs().any(|(k, _)| k == key.as_str()) {
            continue;
        }
        command.env(key, value);
    }

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }

    let mut child = match command.spawn() {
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

    let pid = child.id();
    if let Ok(mut slot) = child_slot.lock() {
        *slot = Some(pid);
    }

    let stdout = child
        .stdout
        .take()
        .map(|mut reader| std::thread::spawn(move || read_capped(&mut reader, STDOUT_CAP)));
    let stderr = child
        .stderr
        .take()
        .map(|mut reader| std::thread::spawn(move || read_capped(&mut reader, STDERR_CAP)));

    let deadline = Instant::now() + Duration::from_secs(req.cfg.timeout_secs.max(1));
    let mut timed_out = false;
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
                log::warn!("waiting for plugin {}: {e}", req.plugin.id);
                kill_tree(pid);
                break None;
            }
        }
    };

    if let Ok(mut slot) = child_slot.lock() {
        *slot = None;
    }

    let (stdout, stdout_truncated) = join_reader(stdout);
    let (stderr, _) = join_reader(stderr);
    if stdout_truncated {
        log::warn!(
            "{}: stdout exceeded {} bytes; truncated",
            req.plugin.name,
            STDOUT_CAP
        );
    }
    RunResult {
        stdout,
        stderr,
        status,
        timed_out,
        stdout_truncated,
    }
}

fn join_reader(handle: Option<std::thread::JoinHandle<(String, bool)>>) -> (String, bool) {
    match handle {
        Some(handle) => handle.join().unwrap_or_else(|_| (String::new(), false)),
        None => (String::new(), false),
    }
}

fn read_capped(reader: &mut impl Read, cap: usize) -> (String, bool) {
    let mut buffer = Vec::with_capacity(cap.min(16 * 1024));
    let mut chunk = [0u8; 8192];
    let mut truncated = false;
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buffer.len() < cap {
                    let take = n.min(cap - buffer.len());
                    buffer.extend_from_slice(&chunk[..take]);
                }
                if buffer.len() >= cap {
                    truncated = true;
                    // Keep draining so the child is not blocked on a full pipe.
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    let mut text = String::from_utf8_lossy(&buffer).to_string();
    if truncated {
        text.push_str("\n\u{2026}");
    }
    (text, truncated)
}

pub fn data_dir(plugin: &Plugin) -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-data")
        .join(plugin.fnv8())
}

pub fn cache_dir(plugin: &Plugin) -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-cache")
        .join(plugin.fnv8())
}

pub fn build_env(plugin: &Plugin, reason: RefreshReason, theme: Theme) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    let launch = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let (major, minor, patch) = crate::platform::os_version();
    env.insert("SWIFTBAR".into(), "1".into());
    env.insert("SWIFTBAR_VERSION".into(), env!("CARGO_PKG_VERSION").into());
    env.insert("SWIFTBAR_BUILD".into(), env!("CARGO_PKG_VERSION").into());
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
        cache_dir(plugin).to_string_lossy().into_owned(),
    );
    env.insert(
        "SWIFTBAR_PLUGIN_DATA_PATH".into(),
        data_dir(plugin).to_string_lossy().into_owned(),
    );
    env.insert(
        "SWIFTBAR_PLUGIN_REFRESH_REASON".into(),
        reason.as_str().into(),
    );
    env.insert("SWIFTBAR_LAUNCH_TIME".into(), launch);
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

fn build_command(req: &RunRequest) -> Result<Command, String> {
    #[cfg(unix)]
    {
        unix_command(req)
    }
    #[cfg(windows)]
    {
        windows_command(req)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = req;
        Err("unsupported platform".to_string())
    }
}

#[cfg(unix)]
fn unix_command(req: &RunRequest) -> Result<Command, String> {
    let script = req.plugin.entry.to_string_lossy().to_string();
    if req.plugin.metadata.run_in_bash {
        let shell = if let Some(shell) = req.shell.filter(|s| !s.is_empty()) {
            shell.to_string()
        } else if !req.cfg.shell.trim().is_empty() {
            req.cfg.shell.clone()
        } else {
            std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string())
        };
        let basename = Path::new(&shell)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let mut words = vec![shell_quote(&script)];
        for arg in &req.item_args {
            words.push(shell_quote(arg));
        }
        let cmd = words.join(" ");
        let mut command = Command::new(&shell);
        if matches!(basename.as_str(), "bash" | "zsh" | "fish") {
            command.args(["-l", "-c", &cmd]);
        } else {
            command.args(["-c", &cmd]);
        }
        Ok(command)
    } else {
        let mut command = Command::new(&req.plugin.entry);
        command.args(&req.item_args);
        Ok(command)
    }
}

#[cfg(windows)]
fn windows_command(req: &RunRequest) -> Result<Command, String> {
    let shebang = first_line(&req.plugin.entry);
    if let Some(line) = shebang {
        let mut parts = line.trim_start_matches("#!").split_whitespace();
        if let Some(interpreter) = parts.next() {
            if let Some(path) = crate::platform::find_executable(interpreter) {
                let mut command = Command::new(path);
                command.arg(&req.plugin.entry);
                command.args(&req.item_args);
                return Ok(command);
            }
        }
    }
    let bash = req.cfg.windows_bash.trim();
    if bash.is_empty() {
        return Err("plugin has no runnable interpreter: set windows_bash".into());
    }
    let mut words = vec![shell_quote(&req.plugin.entry.to_string_lossy())];
    for arg in &req.item_args {
        words.push(shell_quote(arg));
    }
    let mut command = Command::new(bash);
    command.args(["-c", &words.join(" ")]);
    Ok(command)
}

#[cfg(windows)]
fn first_line(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().next().map(str::to_string)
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
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(any(unix, windows)))]
    let _ = pid;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_single_quotes() {
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }
}
