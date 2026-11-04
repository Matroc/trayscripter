use std::process::{Command, Stdio};
use std::sync::Arc;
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

pub struct ActionContext<'a> {
    pub plugin: &'a Plugin,
    pub config: &'a Config,
    pub theme: crate::theme::Theme,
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

fn run_bash(command: &str, args: &[String], terminal: bool, context: &ActionContext) {
    if terminal {
        log::warn!(
            "{}: terminal=true is unsupported, running the action headless",
            context.plugin.name
        );
    }
    let mut process = Command::new(command);
    process
        .args(args)
        .current_dir(context.plugin.working_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in crate::runner::build_env(
        context.plugin,
        crate::scheduler::RefreshReason::Manual,
        context.theme,
    ) {
        process.env(key, value);
    }
    for (key, value) in crate::runner::build_variables(context.plugin) {
        process.env(key, value);
    }

    let mut child = match process.spawn() {
        Ok(child) => child,
        Err(e) => {
            log::warn!("cannot run action {command}: {e}");
            return;
        }
    };
    let pid = child.id();
    let stdout = child.stdout.take().map(|mut pipe| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            text
        })
    });
    let stderr = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            text
        })
    });

    let deadline = Instant::now() + Duration::from_secs(context.config.timeout_secs.max(1));
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() >= deadline => {
                log::warn!("action {command} timed out");
                crate::runner::kill_tree(pid);
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                log::warn!("action {command}: {e}");
                crate::runner::kill_tree(pid);
                break;
            }
        }
    }
    if let Some(handle) = stdout {
        if let Ok(text) = handle.join() {
            if !text.trim().is_empty() {
                log::info!("action {command} stdout: {text}");
            }
        }
    }
    if let Some(handle) = stderr {
        if let Ok(text) = handle.join() {
            if !text.trim().is_empty() {
                log::warn!("action {command} stderr: {text}");
            }
        }
    }
}

/// Execute actions on a background thread and trigger a refresh through the callback.
pub fn spawn(
    actions: Vec<Action>,
    plugin: Plugin,
    config: Config,
    theme: crate::theme::Theme,
    refresh: Arc<dyn Fn() + Send + Sync>,
) {
    std::thread::spawn(move || {
        let context = ActionContext {
            plugin: &plugin,
            config: &config,
            theme,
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
