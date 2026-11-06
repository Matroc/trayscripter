use std::collections::{BTreeMap, HashSet};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::model::Params;
use crate::plugin::Plugin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    OpenUrl(String),
    RunBash {
        command: String,
        args: Vec<String>,
        terminal: bool,
    },
    Refresh,
}

/// The action pipeline for a line, in execution order.
pub fn plan(params: &Params) -> Vec<Action> {
    let mut actions = Vec::new();
    if let Some(href) = params.get("href").map(str::trim) {
        if !href.is_empty() && href != "." {
            actions.push(Action::OpenUrl(href.to_string()));
        }
    }
    if let Some(command) = params
        .get("bash")
        .or_else(|| params.get("shell"))
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        actions.push(Action::RunBash {
            command: command.to_string(),
            args: params.args(),
            terminal: params.bool("terminal", true),
        });
    }
    if params.bool("refresh", false) {
        actions.push(Action::Refresh);
    }
    actions
}

pub fn webview_fallback(params: &Params) -> bool {
    params.bool("webview", false)
        && params.get("bash").is_none()
        && params.get("stdin").is_none()
        && params
            .get("href")
            .is_some_and(|href| !href.trim().is_empty() && href.trim() != ".")
}

#[derive(Default)]
pub struct ActionRegistry {
    pids: Mutex<HashSet<u32>>,
}

impl ActionRegistry {
    pub fn add(&self, pid: u32) {
        if let Ok(mut pids) = self.pids.lock() {
            pids.insert(pid);
        }
    }

    pub fn remove(&self, pid: u32) {
        if let Ok(mut pids) = self.pids.lock() {
            pids.remove(&pid);
        }
    }

    pub fn kill_all(&self) {
        if let Ok(pids) = self.pids.lock() {
            for pid in pids.iter() {
                crate::runner::kill_tree(*pid);
            }
        }
    }
}

pub struct ActionContext<'a> {
    pub plugin: &'a Plugin,
    pub config: &'a Config,
    pub theme: crate::theme::Theme,
    pub registry: &'a ActionRegistry,
}

/// Execute actions synchronously. Intended to run on a worker thread.
pub fn execute(actions: &[Action], context: &ActionContext, refresh: &mut dyn FnMut()) {
    let mut ran_external = false;
    for action in actions {
        match action {
            Action::OpenUrl(url) => {
                ran_external = true;
                if let Err(e) = crate::platform::open_url(url) {
                    log::warn!("cannot open {url}: {e}");
                }
            }
            Action::RunBash {
                command,
                args,
                terminal,
            } => {
                ran_external = true;
                run_bash(command, args, *terminal, context);
            }
            Action::Refresh => {
                if ran_external {
                    std::thread::sleep(Duration::from_millis(500));
                }
                refresh();
            }
        }
    }
}

/// Environment for an action: the plugin environment, then the variable
/// values for keys the environment does not already define. Names that are not
/// portable identifiers are dropped, so a variable declaration cannot inject a
/// command into the generated action script.
fn action_environment(context: &ActionContext) -> BTreeMap<String, String> {
    let mut environment = crate::runner::build_env(
        context.plugin,
        crate::scheduler::RefreshReason::Manual,
        context.theme,
    );
    for (key, value) in crate::runner::build_variables(context.plugin) {
        environment.entry(key).or_insert(value);
    }
    environment.retain(|key, _| {
        let valid = crate::terminal::valid_env_name(key);
        if !valid {
            crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Warn,
                format_args!("not exporting {key:?}: not a valid environment name"),
            );
        }
        valid
    });
    environment
}

fn run_bash(command: &str, args: &[String], terminal: bool, context: &ActionContext) {
    let environment = action_environment(context);
    if terminal {
        match crate::terminal::launch(
            &context.config.terminal,
            command,
            args,
            context.plugin.working_dir(),
            &environment,
        ) {
            Ok(()) => {
                crate::logging::plugin_log(
                    &context.plugin.id,
                    log::Level::Info,
                    format_args!("action {command}: launched in terminal"),
                );
                return;
            }
            Err(e) => crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Warn,
                format_args!("action {command}: cannot open terminal: {e}; running headless"),
            ),
        }
    }
    let mut process = Command::new(command);
    process
        .args(args)
        .current_dir(context.plugin.working_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        process.process_group(0);
    }
    crate::platform::hide_console(&mut process);
    for (key, value) in &environment {
        process.env(key, value);
    }

    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(e) => {
            crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Warn,
                format_args!("cannot run action {command}: {e}"),
            );
            return;
        }
    };
    let pid = child.id();
    context.registry.add(pid);
    let stdout = child
        .stdout
        .take()
        .map(|reader| crate::runner::spawn_reader(reader, 1_048_576));
    let stderr = child
        .stderr
        .take()
        .map(|reader| crate::runner::spawn_reader(reader, 65_536));

    let deadline = Instant::now() + Duration::from_secs(context.config.timeout_secs.max(1));
    let mut failed = false;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() >= deadline => {
                crate::logging::plugin_log(
                    &context.plugin.id,
                    log::Level::Warn,
                    format_args!("action {command} timed out"),
                );
                crate::runner::kill_tree(pid);
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                crate::logging::plugin_log(
                    &context.plugin.id,
                    log::Level::Warn,
                    format_args!("action {command}: {e}"),
                );
                crate::runner::kill_tree(pid);
                let _ = child.wait();
                failed = true;
                break;
            }
        }
    }
    context.registry.remove(pid);

    let (stdout, stdout_truncated, stdout_detached) =
        crate::runner::join_reader(stdout, 1_048_576, context.plugin.id.as_str());
    if !stdout.trim().is_empty() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Info,
            format_args!("action {command} stdout: {stdout}"),
        );
    }
    if stdout_truncated {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} stdout was truncated"),
        );
    }
    let (stderr, stderr_truncated, stderr_detached) =
        crate::runner::join_reader(stderr, 65_536, context.plugin.id.as_str());
    if !stderr.trim().is_empty() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} stderr: {stderr}"),
        );
    }
    if stderr_truncated {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} stderr was truncated"),
        );
    }
    if stdout_detached || stderr_detached {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!(
                "action {command}: descendant kept output open; killing the process group"
            ),
        );
        crate::runner::kill_tree(pid);
    }
    if failed {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} did not complete cleanly"),
        );
    }
}

/// Execute actions on a background thread and trigger a refresh through the callback.
pub fn spawn(
    actions: Vec<Action>,
    plugin: Plugin,
    config: Config,
    theme: crate::theme::Theme,
    refresh: Arc<dyn Fn() + Send + Sync>,
    registry: Arc<ActionRegistry>,
) {
    std::thread::spawn(move || {
        let context = ActionContext {
            plugin: &plugin,
            config: &config,
            theme,
            registry: &registry,
        };
        let mut callback = || refresh();
        execute(&actions, &context, &mut callback);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_order_and_dot_href() {
        let mut params = Params::new();
        params.insert("href", "https://example.com");
        params.insert("bash", "/bin/true");
        params.insert("param1", "one");
        params.insert("refresh", "true");
        assert_eq!(
            plan(&params),
            vec![
                Action::OpenUrl("https://example.com".into()),
                Action::RunBash {
                    command: "/bin/true".into(),
                    args: vec!["one".into()],
                    terminal: true,
                },
                Action::Refresh
            ]
        );

        params.insert("href", ".");
        let actions = plan(&params);
        assert!(!actions.iter().any(|a| matches!(a, Action::OpenUrl(_))));
    }

    #[cfg(unix)]
    #[test]
    fn action_timeout_kills_and_unregisters() {
        let plugin = Plugin {
            id: "action-test".into(),
            name: "action-test".into(),
            entry: std::path::PathBuf::from("/tmp/action-test.sh"),
            display_path: std::path::PathBuf::from("/tmp/action-test.sh"),
            bundle: None,
            root: std::path::PathBuf::from("/tmp"),
            interval: None,
            metadata: crate::metadata::Metadata::default(),
        };
        let config = crate::config::Config {
            timeout_secs: 1,
            ..crate::config::Config::default()
        };
        let registry = ActionRegistry::default();
        let context = ActionContext {
            plugin: &plugin,
            config: &config,
            theme: crate::theme::Theme::Light,
            registry: &registry,
        };
        let started = Instant::now();
        run_bash(
            "/bin/sh",
            &["-c".into(), "sleep 10".into()],
            false,
            &context,
        );
        assert!(started.elapsed() < Duration::from_secs(4));
        assert!(registry.pids.lock().unwrap().is_empty());
    }

    #[test]
    fn webview_fallback_only_without_bash() {
        let mut params = Params::new();
        params.insert("href", "https://example.com");
        params.insert("webview", "true");
        assert!(webview_fallback(&params));
        params.insert("bash", "/bin/true");
        assert!(!webview_fallback(&params));
    }
}
