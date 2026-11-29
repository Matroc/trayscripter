use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::config::Config;
use crate::model::Params;
use crate::plugin::Plugin;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    OpenUrl(String),
    /// An `href` that names the `trayscripter://` scheme: run it here, so the
    /// row works without an OS registration and without a second process.
    Scheme(String),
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
            if href.to_ascii_lowercase().starts_with("trayscripter://") {
                actions.push(Action::Scheme(href.to_string()));
            } else {
                actions.push(Action::OpenUrl(href.to_string()));
            }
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
    /// Where a `trayscripter://` row goes; `None` outside the tray app.
    pub scheme: Option<Arc<dyn Fn(String) + Send + Sync>>,
}

/// Execute actions synchronously. Intended to run on a worker thread.
pub(crate) fn execute(actions: &[Action], context: &ActionContext, refresh: &mut dyn FnMut()) {
    let mut ran_external = false;
    for action in actions {
        match action {
            Action::OpenUrl(url) => {
                ran_external = true;
                if let Err(e) = crate::platform::opener().open_url(url) {
                    log::warn!("cannot open {url}: {e}");
                }
            }
            Action::Scheme(url) => {
                // A scheme command can change plugins or files, so it settles
                // like an external action before a following `refresh=true`
                // runs.
                ran_external = true;
                match &context.scheme {
                    Some(sink) => sink(url.clone()),
                    // No event loop to run it in (a library caller): the OS
                    // opener reaches a registered handler if there is one.
                    None => {
                        if let Err(e) = crate::platform::opener().open_url(url) {
                            log::warn!("cannot open {url}: {e}");
                        }
                    }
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
                        if let Err(e) = crate::platform::opener().open_url(&request.url) {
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
            restore(slot, handle);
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

/// Put a written-to pipe back, unless a newer stream owns the slot.
///
/// A stream restart between `take` and here installs the new child's pipe. The
/// old pipe must then lose: writing the new child's stdin into the slot would
/// hand it the old child's EOF, and keeping the slot empty would make every
/// later row log "not streaming" until the next run.
fn restore(slot: &Mutex<Option<std::process::ChildStdin>>, handle: std::process::ChildStdin) {
    if let Ok(mut guard) = slot.lock() {
        if guard.is_none() {
            *guard = Some(handle);
        }
    }
}

/// Environment names are written into shell scripts, where only portable
/// identifiers survive: a name with `-`, `;` or whitespace would not be
/// exported, and an unquoted name could inject a command.
pub fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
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
        let valid = valid_env_name(key);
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

/// The script a `bash=` action runs: its working directory, the plugin's
/// environment, then the action itself.
///
/// It is written as a file of its own instead of being pasted into the
/// environment body, so the environment template stays text the user wrote and
/// any environment (a container, a remote host) can be handed the same script.
fn action_script(
    path: &std::path::Path,
    command: &str,
    args: &[String],
    cwd: &std::path::Path,
    environment: &BTreeMap<String, String>,
) -> Result<(), String> {
    let mut text = String::from("#!/bin/sh\n");
    text.push_str(&format!(
        "cd {} || exit 1\n",
        crate::runner::shell_quote(&cwd.to_string_lossy())
    ));
    for (key, value) in environment {
        if !valid_env_name(key) {
            continue;
        }
        text.push_str(&format!(
            "export {}={}\n",
            key,
            crate::runner::shell_quote(value)
        ));
    }
    let mut words = vec![crate::runner::shell_quote(command)];
    words.extend(args.iter().map(|arg| crate::runner::shell_quote(arg)));
    text.push_str(&format!("exec {}\n", words.join(" ")));
    crate::exec::write_launcher(path, &text).map_err(|e| e.to_string())
}

fn run_bash(command: &str, args: &[String], terminal: bool, context: &ActionContext) {
    run_bash_in(
        &crate::exec::launcher_dir(None),
        command,
        args,
        terminal,
        context,
    )
}

/// The same action with its launcher directory named by the caller, so it can
/// be exercised without the user's cache location — which does not exist in a
/// build sandbox.
fn run_bash_in(
    dir: &std::path::Path,
    command: &str,
    args: &[String],
    terminal: bool,
    context: &ActionContext,
) {
    let environment = action_environment(context);
    let key = context.plugin.paths.name_part.clone();
    let launch = context
        .config
        .environment(context.config.plugin_environment(&key))
        .action;
    let dirs = launch.dirs();
    let script = crate::exec::launcher_path(dir, crate::exec::Language::Shell);
    if let Err(e) = action_script(
        &script,
        command,
        args,
        context.plugin.working_dir(),
        &environment,
    ) {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("cannot run action {command}: {e}"),
        );
        return;
    }
    if terminal {
        match crate::terminal::launch(&crate::terminal::Launch {
            command: &context.config.presentation_command,
            body: &context.config.presentation_script,
            environment_command: launch.command,
            environment_script: launch.body,
            script: &script,
            cwd: context.plugin.working_dir(),
            args: &[],
            dirs: &dirs,
        }) {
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
    let prepared = match (crate::exec::Environment {
        template: launch.body,
        command: launch.command,
        plugin: &script,
        cwd: context.plugin.working_dir(),
        args: &[],
        dirs: &dirs,
        login: false,
    })
    .prepare(dir)
    {
        Ok(prepared) => prepared,
        Err(e) => {
            crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Warn,
                format_args!("cannot run action {command}: {e}"),
            );
            return;
        }
    };
    let mut spec = crate::process::ProcessSpec::new(
        prepared.command,
        context.plugin.working_dir().to_path_buf(),
    );
    spec.env = environment.into_iter().collect();
    spec.timeout = Duration::from_secs(context.config.timeout_secs.max(1));
    crate::platform::hide_console(&mut spec.command);

    let running = match crate::exec::spawn_launcher(&mut spec) {
        Ok(running) => running,
        Err(e) => {
            crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Warn,
                format_args!("cannot run action {command}: {e}"),
            );
            return;
        }
    };
    let pid = running.pid();
    context.registry.add(pid);
    // An action is the user's own command: nothing cancels it but its timeout.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let outcome = running.wait_timeout(&cancel);
    context.registry.remove(pid);
    if outcome.timed_out {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} timed out"),
        );
    } else if let Some(code) = outcome.status.filter(|code| *code != 0) {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} exited with status {code}"),
        );
    } else if outcome.status.is_none() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} was terminated"),
        );
    }
    for (name, truncated) in [
        ("stdout", outcome.truncated_stdout),
        ("stderr", outcome.truncated_stderr),
    ] {
        if truncated {
            crate::logging::plugin_log(
                &context.plugin.id,
                log::Level::Warn,
                format_args!("action {command}: {name} was truncated"),
            );
        }
    }

    let stdout = outcome.stdout_text();
    let stderr = outcome.stderr_text();
    if !stdout.trim().is_empty() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Info,
            format_args!("action {command} stdout: {stdout}"),
        );
    }
    if !stderr.trim().is_empty() {
        crate::logging::plugin_log(
            &context.plugin.id,
            log::Level::Warn,
            format_args!("action {command} stderr: {stderr}"),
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
    scheme: Option<Arc<dyn Fn(String) + Send + Sync>>,
) {
    std::thread::spawn(move || {
        let context = ActionContext {
            plugin: &plugin,
            config: &config,
            theme,
            registry: &registry,
            stream,
            webview,
            scheme,
        };
        let mut callback = || refresh();
        execute(&actions, &context, &mut callback);
    });
}

/// A pipe that a restarted stream has replaced must not be restored.
#[cfg(all(test, unix))]
mod stdin_slot_tests {
    use super::restore;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, Command, Stdio};
    use std::sync::{mpsc, Mutex};
    use std::time::Duration;

    fn echoer() -> Child {
        Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("cat runs")
    }

    /// The slot keeps the pipe a restart installed, and the write in flight
    /// does not land on it: `newer`'s owner sees its own line, not the old
    /// child's, and its stdin is not replaced by an EOF-carrying pipe.
    #[test]
    fn a_restart_between_take_and_restore_keeps_the_new_pipe() {
        let mut older = echoer();
        let mut newer = echoer();
        let slot = Mutex::new(older.stdin.take());
        // The write in flight has taken the old pipe.
        let taken = slot.lock().expect("slot").take().expect("a pipe");
        // The stream ends and restarts: the new child owns the slot now.
        slot.lock()
            .expect("slot")
            .replace(newer.stdin.take().expect("newer stdin"));

        restore(&slot, taken);

        let mut handle = slot.lock().expect("slot").take().expect("a pipe");
        handle.write_all(b"hello\n").expect("the new pipe is open");
        drop(handle);
        // Read on a thread so a lost frame fails the test instead of hanging.
        let stdout = newer.stdout.take().expect("stdout");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = BufReader::new(stdout).read_line(&mut line);
            let _ = tx.send(read.map(|_| line));
        });
        let line = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the newer child answers")
            .expect("the pipe is readable");
        assert_eq!(line, "hello\n");
        let _ = older.kill();
        let _ = newer.kill();
        let _ = older.wait();
        let _ = newer.wait();
    }

    /// An empty slot gets its pipe back, so the next row can still write.
    #[test]
    fn an_empty_slot_gets_its_pipe_back() {
        let mut child = echoer();
        let slot = Mutex::new(None);
        let handle = child.stdin.take().expect("stdin");
        restore(&slot, handle);
        assert!(slot.lock().expect("slot").is_some(), "the pipe is restored");
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::process::Command;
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
        // By name: a system without `/bin/cat` (NixOS has none) still has one on
        // `PATH`, which is how the demos reach `true` and `echo` too.
        let mut child = Command::new("cat")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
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
            scheme: None,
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
            scheme: None,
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

    /// A `bash=` action is its own script — working directory, plugin
    /// environment, then the command — and the environment template wraps it, so
    /// an action runs exactly where a plugin does.
    #[cfg(unix)]
    #[test]
    fn an_action_runs_through_the_environment_layer() {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-action-run-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        let marker = dir.join("ran");
        std::fs::create_dir_all(&dir).unwrap();
        let plugin =
            crate::plugin::fixture_plugin(dir.join("a.sh").to_string_lossy().as_ref(), &dir, None);
        let config = crate::config::Config::default();
        let registry = ActionRegistry::default();
        let context = ActionContext {
            plugin: &plugin,
            config: &config,
            theme: crate::theme::Theme::Light,
            registry: &registry,
            stream: None,
            webview: None,
            scheme: None,
        };
        run_bash_in(
            &dir,
            "touch",
            &[marker.to_string_lossy().into_owned()],
            false,
            &context,
        );
        assert!(marker.exists(), "the action did not run");
        // Two launchers are written into this directory: the action's own script
        // and the environment launcher that runs it. A directory listing has no
        // order, so the action script is the one that starts with the working
        // directory line rather than the one that runs another script.
        let text = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
            .find(|text| text.starts_with("#!/bin/sh\ncd '"))
            .expect("the action script was written");
        assert!(
            text.contains(&format!("cd '{}' || exit 1", dir.display())),
            "{text}"
        );
        assert!(text.contains("export SWIFTBAR='1'"), "{text}");
        assert!(text.contains("exec 'touch'"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With `action_uses_environment` off, the action pair is used and
    /// `{script}` is the action itself.
    #[cfg(unix)]
    #[test]
    fn an_action_can_use_its_own_environment() {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-action-env-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        let marker = dir.join("own");
        std::fs::create_dir_all(&dir).unwrap();
        let plugin =
            crate::plugin::fixture_plugin(dir.join("a.sh").to_string_lossy().as_ref(), &dir, None);
        let config = crate::config::Config {
            environments: vec![crate::config::Environment {
                action_uses_environment: false,
                action_command: "sh {script}".into(),
                action_script: format!(
                    "#!/bin/sh\nprintf own > {}\nexec {{plugin}} {{args}}\n",
                    crate::runner::shell_quote(&marker.to_string_lossy())
                ),
                ..crate::config::Environment::default_entry()
            }],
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
            scheme: None,
        };
        run_bash_in(&dir, "true", &[], false, &context);
        assert!(marker.exists(), "the action's own body did not run");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
