use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::Config;
use crate::model::Params;
use crate::plugin::Plugin;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    OpenUrl(String),
    /// `webview=true`: show the URL in an embedded window.
    WebView(crate::webview::DocumentRequest),
    RunBash {
        command: String,
        args: Vec<String>,
        terminal: bool,
    },
    /// Write text to the stdin of a streamable plugin's child.
    Stdin(String),
    Refresh,
}

/// The action pipeline for a line, in execution order.
pub fn plan(params: &Params) -> Vec<Action> {
    let mut actions = Vec::new();
    if let Some(request) = crate::webview::DocumentRequest::from_params(params) {
        actions.push(Action::WebView(request));
    } else if let Some(href) = params.get("href").map(str::trim) {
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
    if let Some(value) = params.get("stdin").filter(|value| !value.trim().is_empty()) {
        actions.push(Action::Stdin(value.to_string()));
    }
    if params.bool("refresh", false) {
        actions.push(Action::Refresh);
    }
    actions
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

pub(crate) struct ActionContext<'a> {
    pub plugin: &'a Plugin,
    pub config: &'a Config,
    pub theme: crate::theme::Theme,
    pub registry: &'a ActionRegistry,
    /// stdin of the plugin's running stream, empty for one-shot plugins.
    pub stream: Option<Arc<Mutex<Option<std::process::ChildStdin>>>>,
    /// Where an embedded webview request goes; `None` outside the tray app.
    pub webview: Option<crate::webview::Sink>,
}

/// Execute actions synchronously. Intended to run on a worker thread.
pub(crate) fn execute(actions: &[Action], context: &ActionContext, refresh: &mut dyn FnMut()) {
    let mut ran_external = false;
    for action in actions {
        match action {
            Action::OpenUrl(url) => {
                ran_external = true;
                if let Err(e) = crate::platform::open_url(url) {
                    log::warn!("cannot open {url}: {e}");
                }
            }
            Action::WebView(request) => {
                ran_external = true;
                match &context.webview {
                    Some(sink) => sink(request.clone()),
                    None => {
                        crate::logging::plugin_log(
                            &context.plugin.id,
                            log::Level::Warn,
                            format_args!(
                                "webview support is not compiled in; opening in the browser"
                            ),
                        );
                        if let Err(e) = crate::platform::open_url(&request.url) {
                            log::warn!("cannot open {}: {e}", request.url);
                        }
                    }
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
            Action::Stdin(value) => {
                ran_external = true;
                send_stdin(value, context);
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

/// Write one line to the stdin of a running stream. A one-shot plugin has no
/// stdin to write to, which is reported once per click.
///
/// The handle is taken out of the slot before the write: a pipe write blocks
/// once the child stops draining it, and the slot mutex is also taken by the
/// event loop when it starts or kills a run, so holding it across the write
/// would freeze the tray.
fn send_stdin(value: &str, context: &ActionContext) {
    let Some(slot) = &context.stream else {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("stdin action ignored: plugin is not streaming"),
        );
        return;
    };
    let mut handle = match slot.lock() {
        Ok(mut guard) => match guard.take() {
            Some(handle) => handle,
            None => {
                drop(guard);
                crate::logging::plugin_log(
                    &context.plugin.id,
                    log::Level::Warn,
                    format_args!("stdin action ignored: plugin is not streaming"),
                );
                return;
            }
        },
        Err(_) => {
            crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Warn,
                format_args!("stdin action ignored: the stream slot is poisoned"),
            );
            return;
        }
    };
    let mut bytes = value.as_bytes().to_vec();
    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    let result = handle.write_all(&bytes).and_then(|()| handle.flush());
    match result {
        Ok(()) => {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(handle);
            }
            crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Debug,
                format_args!("sent {} bytes to the stream", bytes.len()),
            );
        }
        // A failed write drops the handle: the child is gone or not reading,
        // and keeping a dead pipe would turn every later click into an I/O
        // error instead of "not streaming".
        Err(e) => crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("stdin action failed: {e}"),
        ),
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
    let readers = crate::runner::read_output(&mut child);
    let exit = crate::runner::wait_for_exit(
        &mut child,
        pid,
        Duration::from_secs(context.config.timeout_secs.max(1)),
    );
    context.registry.remove(pid);
    if exit.timed_out {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} timed out"),
        );
    } else if let Some(code) = exit.status.filter(|code| *code != 0) {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} exited with status {code}"),
        );
    } else if exit.status.is_none() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} was terminated"),
        );
    }
    if let Some(error) = &exit.error {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command}: {error}"),
        );
    }

    let output = crate::runner::finish_readers(
        readers,
        pid,
        context.plugin.id.as_str(),
        &format!("action {command}"),
    );
    if !output.stdout.trim().is_empty() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Info,
            format_args!("action {command} stdout: {}", output.stdout),
        );
    }
    if !output.stderr.trim().is_empty() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} stderr: {}", output.stderr),
        );
    }
}

/// Execute actions on a background thread and trigger a refresh through the callback.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    actions: Vec<Action>,
    plugin: Plugin,
    config: Config,
    theme: crate::theme::Theme,
    refresh: Arc<dyn Fn() + Send + Sync>,
    registry: Arc<ActionRegistry>,
    stream: Option<Arc<Mutex<Option<std::process::ChildStdin>>>>,
    webview: Option<crate::webview::Sink>,
) {
    std::thread::spawn(move || {
        let context = ActionContext {
            plugin: &plugin,
            config: &config,
            theme,
            registry: &registry,
            stream,
            webview,
        };
        let mut callback = || refresh();
        execute(&actions, &context, &mut callback);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::time::Instant;

    #[test]
    fn pipeline_order_and_dot_href() {
        let mut params = Params::new();
        params.insert("href", "https://example.com");
        params.insert("bash", "/bin/true");
        params.insert("param1", "one");
        params.insert("stdin", "ping");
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
                Action::Stdin("ping".into()),
                Action::Refresh
            ]
        );

        params.insert("href", ".");
        let actions = plan(&params);
        assert!(!actions.iter().any(|a| matches!(a, Action::OpenUrl(_))));

        // `webview=true` replaces the browser action and leaves the rest of the
        // pipeline in place.
        params.insert("href", "https://example.com");
        params.insert("webview", "true");
        params.insert("webvieww", "640");
        params.insert("bash", "/bin/true");
        let actions = plan(&params);
        assert_eq!(
            actions.first(),
            Some(&Action::WebView(crate::webview::DocumentRequest {
                url: "https://example.com".into(),
                width: 640.0,
                height: 400.0,
                zoom: 1.0,
            }))
        );
        assert!(matches!(actions.get(1), Some(Action::RunBash { .. })));

        params.insert("stdin", "   ");
        assert!(!plan(&params).iter().any(|a| matches!(a, Action::Stdin(_))));
    }

    #[cfg(unix)]
    fn test_plugin() -> Plugin {
        crate::plugin::fixture_plugin("/tmp/stdin-test.sh", std::path::Path::new("/tmp"), None)
    }

    #[cfg(unix)]
    #[test]
    fn a_stdin_action_writes_one_line_to_the_stream() {
        use std::io::BufRead;

        let plugin = test_plugin();
        let config = crate::config::Config::default();
        let registry = ActionRegistry::default();
        let mut child = Command::new("/bin/cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let slot = Arc::new(Mutex::new(child.stdin.take()));
        let context = ActionContext {
            plugin: &plugin,
            config: &config,
            theme: crate::theme::Theme::Light,
            registry: &registry,
            stream: Some(Arc::clone(&slot)),
            webview: None,
        };
        let mut refreshed = false;
        execute(&[Action::Stdin("ping".into())], &context, &mut || {
            refreshed = true
        });
        assert!(!refreshed, "stdin alone does not refresh");
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line, "ping\n");
        // Without a stream the action is skipped instead of writing anywhere.
        let empty = ActionContext {
            stream: Some(Arc::new(Mutex::new(None))),
            ..context
        };
        execute(&[Action::Stdin("ping".into())], &empty, &mut || {});
        drop(slot);
        let _ = child.kill();
        let _ = child.wait();
    }

    #[cfg(unix)]
    #[test]
    fn action_timeout_kills_and_unregisters() {
        let plugin = crate::plugin::fixture_plugin(
            "/tmp/action-test.sh",
            std::path::Path::new("/tmp"),
            None,
        );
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
            stream: None,
            webview: None,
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
}
