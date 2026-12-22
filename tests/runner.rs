#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use trayscripter::config::{Config, Environment};
use trayscripter::plugin::{self, Plugin};
use trayscripter::runner::{self, RunRequest};
use trayscripter::scheduler::RefreshReason;
use trayscripter::theme::Theme;

fn run(plugin: &Plugin, cfg: &Config, reason: RefreshReason) -> runner::RunResult {
    let request = RunRequest {
        plugin,
        reason,
        cfg,
        theme: Theme::Light,
        item_args: Vec::new(),
        seq: 0,
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        data_root: Some(plugin.root().join(".test-data")),
        cache_root: Some(plugin.root().join(".test-cache")),
        url_env: std::collections::BTreeMap::new(),
    };
    runner::run(&request, &Arc::new(Mutex::new(None)))
}

#[test]
fn captures_stdout_and_success() {
    let root = common::temp_dir("runner-ok");
    common::write(&root.join("ok.sh"), "#!/bin/sh\nprintf 'hello\\n'\n");
    let result = run(
        &common::load(&root, "ok.sh"),
        &common::config_for(&root),
        RefreshReason::Manual,
    );
    assert_eq!(result.status, Some(0));
    assert_eq!(result.stdout, "hello\n");
    assert!(!result.timed_out);
}

#[test]
fn captures_stderr_and_nonzero_status() {
    let root = common::temp_dir("runner-fail");
    common::write(&root.join("fail.sh"), "#!/bin/sh\necho boom >&2\nexit 3\n");
    let result = run(
        &common::load(&root, "fail.sh"),
        &common::config_for(&root),
        RefreshReason::Manual,
    );
    assert_eq!(result.status, Some(3));
    // The plugin runs through the login shell, and a host without the caller's
    // locale makes that shell print its own warning first: what this test
    // measures is that the plugin's stderr reaches the result, not the shell's
    // opinion of the environment.
    assert!(
        result.stderr.lines().any(|line| line.trim() == "boom"),
        "{:?}",
        result.stderr
    );
    assert!(result.stdout.is_empty(), "{:?}", result.stdout);
}

#[test]
fn timeout_kills_the_process_tree() {
    let root = common::temp_dir("runner-timeout");
    common::write(&root.join("sleep.sh"), "#!/bin/sh\nsleep 30\n");
    let mut cfg = common::config_for(&root);
    cfg.timeout_secs = 1;
    let started = Instant::now();
    let result = run(
        &common::load(&root, "sleep.sh"),
        &cfg,
        RefreshReason::Schedule,
    );
    let elapsed = started.elapsed();
    assert!(result.timed_out);
    assert!(elapsed < Duration::from_secs(4), "{elapsed:?}");
}

#[test]
fn environment_contract_and_reason() {
    let root = common::temp_dir("runner-env");
    common::write(
        &root.join("env.sh"),
        "#!/bin/sh\nprintf '%s|%s|%s|%s|%s\\n' \"$SWIFTBAR_PLUGIN_REFRESH_REASON\" \"$OS_APPEARANCE\" \"$XBARDarkMode\" \"$TRAYSCRIPTER\" \"$SWIFTBAR\"\n",
    );
    let plugin = common::load(&root, "env.sh");
    let result = run(
        &plugin,
        &common::config_for(&root),
        RefreshReason::FirstLaunch,
    );
    assert_eq!(result.stdout.trim(), "FirstLaunch|Light|false|1|1");

    let dark = RunRequest {
        plugin: &plugin,
        reason: RefreshReason::MenuOpen,
        cfg: &common::config_for(&root),
        theme: Theme::Dark,
        item_args: Vec::new(),
        seq: 0,
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        data_root: Some(root.join("data")),
        cache_root: Some(root.join("cache")),
        url_env: std::collections::BTreeMap::new(),
    };
    let result = runner::run(&dark, &Arc::new(Mutex::new(None)));
    assert_eq!(result.stdout.trim(), "MenuOpen|Dark|true|1|1");
}

#[test]
fn background_descendant_holding_stdout_does_not_block() {
    let root = common::temp_dir("runner-background");
    common::write(&root.join("bg.sh"), "#!/bin/sh\nsleep 2 & echo ok\n");
    let started = Instant::now();
    let result = run(
        &common::load(&root, "bg.sh"),
        &common::config_for(&root),
        RefreshReason::Manual,
    );
    assert_eq!(result.stdout.trim(), "ok");
    assert!(started.elapsed() < Duration::from_secs(2));
}

/// A descendant that keeps *writing* is the case a per-message timeout misses:
/// every chunk restarts the wait, so the run never ends. The 500 ms budget is
/// for the whole join, so the run finishes and the reader is detached.
///
/// The plugin writes its own line *before* starting the descendant: both share
/// one pipe, so writing them the other way round would race, and a loaded
/// machine would put a dot in front of the plugin's output.
#[test]
fn a_descendant_that_keeps_writing_does_not_hold_the_run() {
    let root = common::temp_dir("runner-trickle");
    common::write(
        &root.join("trickle.sh"),
        "#!/bin/sh\necho ok\n(sh -c 'while :; do echo .; sleep 0.1; done' &)\n",
    );
    // The descendant writes into the same pipe, so its dots arrive too; what
    // matters is that the run ends and the plugin's own output is complete.
    // The run is waited for with a limit rather than timed: on a loaded runner
    // the wall clock of a correct run is scheduler noise (0.6 s here, 2.7 s
    // seen on CI), while a run that never ends is the defect this pins.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(run(
            &common::load(&root, "trickle.sh"),
            &common::config_for(&root),
            RefreshReason::Manual,
        ));
    });
    let result = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("a writing descendant held the run: the drain budget is not a whole-join budget");
    assert!(result.stdout.starts_with("ok"), "{:?}", result.stdout);
}

#[test]
fn launch_time_is_stable_across_runs() {
    let root = common::temp_dir("runner-launch-time");
    common::write(&root.join("env.sh"), "#!/bin/sh\n");
    let plugin = common::load(&root, "env.sh");
    let first = runner::build_env(&plugin, RefreshReason::Manual, Theme::Light);
    let second = runner::build_env(&plugin, RefreshReason::Manual, Theme::Light);
    assert_eq!(
        first.get("SWIFTBAR_LAUNCH_TIME"),
        second.get("SWIFTBAR_LAUNCH_TIME")
    );
    assert!(first
        .get("SWIFTBAR_LAUNCH_TIME")
        .is_some_and(|v| !v.is_empty()));
}

/// Regression for N8: a timed-out reader must kill descendants holding the pipe.
#[cfg(target_os = "linux")]
#[test]
fn detached_reader_kills_the_background_group() {
    let root = common::temp_dir("runner-background-kill");
    common::write(
        &root.join("bg.sh"),
        "#!/bin/sh\nsleep 30 & echo $! > bg.pid; echo ok\n",
    );
    let result = run(
        &common::load(&root, "bg.sh"),
        &common::config_for(&root),
        RefreshReason::Manual,
    );
    assert_eq!(result.stdout.trim(), "ok");
    std::thread::sleep(Duration::from_millis(100));
    let pid = std::fs::read_to_string(root.join("bg.pid")).unwrap();
    let pid = pid.trim();
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    let state = stat.split_whitespace().nth(2).unwrap_or("missing");
    assert!(
        matches!(state, "Z" | "X" | "missing"),
        "background process {pid} still running in state {state}"
    );
}

#[test]
fn working_directory_is_the_plugin_parent() {
    let root = common::temp_dir("runner-cwd");
    common::write(&root.join("pwd.sh"), "#!/bin/sh\npwd\n");
    let plugin = common::load(&root, "pwd.sh");
    let result = run(&plugin, &common::config_for(&root), RefreshReason::Manual);
    assert_eq!(
        std::fs::canonicalize(result.stdout.trim()).unwrap(),
        std::fs::canonicalize(&root).unwrap()
    );
}

#[test]
fn bundle_environment_paths_are_set() {
    let root = common::temp_dir("runner-bundle");
    let bundle = root.join("b.1h.swiftbar");
    common::write(
        &bundle.join("plugin.sh"),
        "#!/bin/sh\nprintf '%s|%s|%s\\n' \"$PACKAGE_DIR\" \"$PACKAGE_LIB_DIR\" \"$PACKAGE_BIN_DIR\"\n",
    );
    let plugin = common::load(&root, "b.1h.swiftbar");
    let result = run(&plugin, &common::config_for(&root), RefreshReason::Manual);
    let parts: Vec<_> = result.stdout.trim().split('|').collect();
    assert_eq!(parts.len(), 3);
    assert!(parts[0].ends_with("b.1h.swiftbar"), "{:?}", parts);
    assert!(parts[1].ends_with("lib"));
    assert!(parts[2].ends_with("bin"));
}

#[test]
fn variables_apply_but_do_not_override_computed_environment() {
    let root = common::temp_dir("runner-vars");
    common::write(
        &root.join("v.1m.sh"),
        "#!/bin/sh\n# <xbar.var>string(NAME=\"World\"): who</xbar.var>\n\
         # <swiftbar.environment>[SWIFTBAR=evil, EXTRA=meta]</swiftbar.environment>\n\
         printf '%s|%s|%s\\n' \"$NAME\" \"$EXTRA\" \"$SWIFTBAR\"\n",
    );
    let vars = root.join("v.1m.sh.vars.json");
    common::write_raw(&vars, r#"{"NAME":"Ada","EXTRA":"file"}"#);
    let plugin = common::load(&root, "v.1m.sh");
    let result = run(&plugin, &common::config_for(&root), RefreshReason::Manual);
    assert_eq!(result.stdout.trim(), "Ada|file|1");
}

#[test]
fn direct_execution_honours_the_shebang() {
    let root = common::temp_dir("runner-direct");
    let script = root.join("py.1m.sh");
    common::write(
        &script,
        "#!/bin/sh\n# <swiftbar.runInBash>false</swiftbar.runInBash>\necho direct\n",
    );
    let plugin = common::load(&root, "py.1m.sh");
    let result = run(&plugin, &common::config_for(&root), RefreshReason::Manual);
    assert_eq!(result.stdout.trim(), "direct");
}

/// The environment body runs before the script: it is the layer that decides
/// where the script runs, so anything it prints is the plugin's output too.
#[test]
fn the_environment_body_wraps_the_plugin() {
    let root = common::temp_dir("runner-body");
    common::write(&root.join("a.sh"), "#!/bin/sh\nprintf 'MARKER\\n'\n");
    let config = Config {
        environments: vec![Environment {
            script: "#!/bin/sh\nprintf 'BODY-RAN\\n'\nexec {shebang} {plugin} {args}\n".into(),
            command: "sh {script}".into(),
            ..Environment::default_entry()
        }],
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout, "BODY-RAN\nMARKER\n");
}

/// A runner that is not installed is skipped rather than fatal: the next
/// candidate runs, so one configuration file works on a machine with only some
/// of the shells it names.
#[test]
fn a_missing_environment_runner_falls_through_to_the_next() {
    let root = common::temp_dir("runner-fallback");
    common::write(&root.join("a.sh"), "#!/bin/sh\nprintf 'MARKER\\n'\n");
    let config = Config {
        environments: vec![Environment {
            command: "definitely-not-a-runner {script}; {script}".into(),
            ..Environment::default_entry()
        }],
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout, "MARKER\n");
}

#[test]
fn no_runnable_environment_runner_names_the_settings() {
    let root = common::temp_dir("runner-none");
    common::write(&root.join("a.sh"), "#!/bin/sh\nprintf 'MARKER\\n'\n");
    let config = Config {
        environments: vec![Environment {
            command: "definitely-not-a-runner {script}".into(),
            ..Environment::default_entry()
        }],
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert!(result.stdout.is_empty());
    assert!(
        result.stderr.contains("no environment command from"),
        "{:?}",
        result.stderr
    );
    assert!(
        result.stderr.contains("environment's command"),
        "{:?}",
        result.stderr
    );
}

/// The body is a file the command names with `{script}`: the body is the whole
/// program, and the plugin it would have wrapped never runs.
#[test]
fn the_body_file_is_the_program_the_runner_starts() {
    let root = common::temp_dir("runner-stdin");
    let marker = root.join("written");
    common::write(
        &root.join("a.sh"),
        &format!(
            "#!/bin/sh\nprintf done > {}\n",
            root.join("ignored").display()
        ),
    );
    let config = Config {
        environments: vec![Environment {
            command: "sh {script}".into(),
            script: format!(
                "#!/bin/sh\nprintf written > {}\n",
                trayscripter::runner::shell_quote(&marker.to_string_lossy())
            ),
            ..Environment::default_entry()
        }],
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert!(
        marker.exists(),
        "the body file was not the program that ran"
    );
    // The body is the whole program: the script it would have wrapped is never
    // named, so it never runs.
    assert!(!root.join("ignored").exists());
}

/// A remote host cannot read this disk, so the script itself is what travels:
/// a body of `{script_body}` makes the body the plugin.
#[test]
fn the_script_itself_can_be_the_body() {
    let root = common::temp_dir("runner-script-body");
    common::write(
        &root.join("a.sh"),
        "#!/bin/sh\nprintf 'FROM-THE-SCRIPT\\n'\n",
    );
    let config = Config {
        environments: vec![Environment {
            command: "sh {script}".into(),
            script: "{script_body}".into(),
            ..Environment::default_entry()
        }],
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout, "FROM-THE-SCRIPT\n");
}

/// A plugin mapped to a named environment runs in that one's body, and one with
/// no mapping runs in the default's.
#[test]
fn a_plugin_runs_in_its_named_environment() {
    let root = common::temp_dir("runner-named");
    common::write(&root.join("a.sh"), "#!/bin/sh\nprintf 'MARKER\\n'\n");
    let mut config = Config {
        environments: vec![
            Environment {
                script: "#!/bin/sh\nprintf 'DEFAULT\\n'\nexec {shebang} {plugin} {args}\n".into(),
                command: "sh {script}".into(),
                ..Environment::default_entry()
            },
            Environment {
                name: "docker".into(),
                script: "#!/bin/sh\nprintf 'DOCKER\\n'\nexec {shebang} {plugin} {args}\n".into(),
                command: "sh {script}".into(),
                ..Environment::default_entry()
            },
        ],
        plugin_environments: [("a".to_string(), "docker".to_string())].into(),
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout, "DOCKER\nMARKER\n");

    config.plugin_environments.clear();
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout, "DEFAULT\nMARKER\n");
}

/// A mapping to an environment that no longer exists cannot fail every run of
/// the plugin: the default environment takes it back.
#[test]
fn a_mapping_to_a_missing_environment_runs_in_the_default() {
    let root = common::temp_dir("runner-missing-env");
    common::write(&root.join("a.sh"), "#!/bin/sh\nprintf 'MARKER\\n'\n");
    let config = Config {
        environments: vec![Environment {
            script: "#!/bin/sh\nprintf 'DEFAULT\\n'\nexec {shebang} {plugin} {args}\n".into(),
            command: "sh {script}".into(),
            ..Environment::default_entry()
        }],
        plugin_environments: [("a".to_string(), "gone".to_string())].into(),
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "a.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout, "DEFAULT\nMARKER\n");
}

#[test]
fn large_stdout_is_truncated() {
    let root = common::temp_dir("runner-truncate");
    common::write(
        &root.join("big.sh"),
        "#!/bin/sh\ndd if=/dev/zero bs=1024 count=1100 2>/dev/null | tr '\\0' 'x'\n",
    );
    let result = run(
        &common::load(&root, "big.sh"),
        &common::config_for(&root),
        RefreshReason::Manual,
    );
    assert!(result.stdout_truncated);
    assert!(result.stdout.ends_with('\u{2026}'));
    assert!(result.stdout.len() <= 1_048_576 + 4);
}

/// Start `script` in its own process group and wait until it prints `ready`,
/// so the trap it installs is in place before the signal arrives.
#[cfg(unix)]
fn ready_child(script: &str) -> std::process::Child {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    let mut child = std::process::Command::new("sh")
        .arg("-c")
        .arg(script)
        .stdout(std::process::Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let mut ready = [0u8; 5];
    child.stdout.take().unwrap().read_exact(&mut ready).unwrap();
    assert_eq!(&ready, b"ready");
    child
}

#[test]
fn terminate_tree_stops_a_child_that_traps_term() {
    let mut child = ready_child("trap 'exit 0' TERM; sh -c 'printf ready; exec sleep 30'");
    let started = Instant::now();
    trayscripter::process::terminate_tree(child.id(), &mut child, Duration::from_secs(2));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(1), "{elapsed:?}");
    assert!(matches!(child.try_wait(), Ok(Some(_))));
}

#[test]
fn terminate_tree_kills_a_child_that_ignores_term_after_the_grace() {
    let mut child = ready_child("trap '' TERM; printf ready; while :; do sleep 0.1; done");
    let started = Instant::now();
    trayscripter::process::terminate_tree(child.id(), &mut child, Duration::from_millis(300));
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(300) && elapsed < Duration::from_secs(2),
        "{elapsed:?}"
    );
    assert!(matches!(child.try_wait(), Ok(Some(_))));
}

#[test]
fn missing_plugin_is_an_error() {
    assert!(plugin::load_one(
        &PathBuf::from("/definitely/not/a/plugin.sh"),
        &Config::default()
    )
    .is_err());
}

/// The BitBar-era markers say which surface the host speaks; none of them is a
/// version claim, and none invents a SwiftBar release number.
#[test]
fn the_bitbar_markers_are_set_and_no_version_is_invented() {
    let root = common::temp_dir("runner-markers");
    common::write(
        &root.join("markers.sh"),
        "#!/bin/sh\nprintf '%s|%s|%s|%s|%s\\n' \"$BitBar\" \"$BitBarDarkMode\" \"$XBAR\" \"$XBAR_PLUGINS_DIR\" \"${SWIFTBAR_VERSION-unset}\"\n",
    );
    let result = run(
        &common::load(&root, "markers.sh"),
        &common::config_for(&root),
        RefreshReason::Manual,
    );
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(
        result.stdout.trim(),
        format!("1|false|1|{}|unset", root.display())
    );
}

/// The variables table of the environment a plugin runs in is exported on top
/// of the built-in set.
#[test]
fn an_environment_variable_reaches_the_script() {
    let root = common::temp_dir("runner-env-vars");
    common::write(&root.join("v.sh"), "#!/bin/sh\nprintf '%s\\n' \"$DEMO\"\n");
    let config = Config {
        environments: vec![Environment {
            vars: vec![trayscripter::config::EnvVar {
                name: "DEMO".into(),
                value: "1".into(),
            }],
            ..Environment::default_entry()
        }],
        ..common::config_for(&root)
    };
    let result = run(&common::load(&root, "v.sh"), &config, RefreshReason::Manual);
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout.trim(), "1");
}

/// A `refreshplugin` URL outranks the environment table, and the plugin's own
/// declared values fill only what neither layer set.
#[test]
fn a_refresh_url_variable_wins_over_the_environment_table() {
    let root = common::temp_dir("runner-env-precedence");
    common::write(
        &root.join("v.sh"),
        "#!/bin/sh\n# <xbar.var>string(DECLARED=\"\"): d</xbar.var>\nprintf '%s|%s\\n' \"$DEMO\" \"$DECLARED\"\n",
    );
    let plugin = common::load(&root, "v.sh");
    let config = Config {
        environments: vec![Environment {
            vars: vec![
                trayscripter::config::EnvVar {
                    name: "DEMO".into(),
                    value: "table".into(),
                },
                trayscripter::config::EnvVar {
                    name: "DECLARED".into(),
                    value: "table".into(),
                },
            ],
            ..Environment::default_entry()
        }],
        ..common::config_for(&root)
    };
    let request = RunRequest {
        plugin: &plugin,
        reason: RefreshReason::Manual,
        cfg: &config,
        theme: Theme::Light,
        item_args: Vec::new(),
        seq: 0,
        cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        data_root: Some(root.join("data")),
        cache_root: Some(root.join("cache")),
        url_env: [("DEMO".to_string(), "url".to_string())]
            .into_iter()
            .collect(),
    };
    let result = runner::run(&request, &Arc::new(Mutex::new(None)));
    assert_eq!(result.status, Some(0), "{:?}", result.stderr);
    assert_eq!(result.stdout.trim(), "url|table");
}
