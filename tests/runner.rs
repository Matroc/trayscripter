#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use trayscripter::config::Config;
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
        data_root: Some(plugin.root.join(".test-data")),
        cache_root: Some(plugin.root.join(".test-cache")),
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
#[test]
fn a_descendant_that_keeps_writing_does_not_hold_the_run() {
    let root = common::temp_dir("runner-trickle");
    common::write(
        &root.join("trickle.sh"),
        "#!/bin/sh\n(sh -c 'while :; do echo .; sleep 0.1; done' &) ; echo ok\n",
    );
    let started = Instant::now();
    let result = run(
        &common::load(&root, "trickle.sh"),
        &common::config_for(&root),
        RefreshReason::Manual,
    );
    // The descendant writes into the same pipe, so its dots arrive too; what
    // matters is that the run ends and the plugin's own output is complete.
    assert!(result.stdout.starts_with("ok"), "{:?}", result.stdout);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the run took {:?}; a writing descendant must not hold it",
        started.elapsed()
    );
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

#[test]
fn missing_plugin_is_an_error() {
    assert!(plugin::load_one(
        &PathBuf::from("/definitely/not/a/plugin.sh"),
        &Config::default()
    )
    .is_err());
}
