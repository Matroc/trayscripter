mod common;

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_trayscripter")
}

fn command() -> Command {
    let dir = common::temp_dir("cli");
    let config = dir.join("config.toml");
    common::write_raw(&config, "");
    let mut command = Command::new(bin());
    command
        .arg("--config")
        .arg(&config)
        .env("HOME", &dir)
        .env("XDG_CONFIG_HOME", &dir)
        .env("XDG_DATA_HOME", &dir)
        .env("XDG_CACHE_HOME", &dir)
        .env("APPDATA", &dir)
        .env("LOCALAPPDATA", &dir);
    command
}

#[test]
fn unknown_flag_exits_2_with_usage() {
    let output = command().arg("--nope").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown argument"), "{stderr}");
    assert!(stderr.contains("Usage:"), "{stderr}");
}

#[test]
fn version_prints_name_and_version() {
    let output = command().arg("--version").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.trim(),
        format!("trayscripter {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn dump_without_value_exits_2() {
    let output = command().arg("--dump").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--dump requires a value"));
}

/// Regression for N18: CLI tests use an isolated config and home.
#[test]
fn invalid_log_level_exits_2() {
    let output = command()
        .args(["--log-level", "verbose", "--dump", "/tmp/nope.sh"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid log level"));
}

#[test]
fn render_tray_requires_out() {
    let output = command().args(["--render-tray", "x.sh"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--out"));
}

#[test]
fn ui_without_endpoint_exits_2() {
    let output = command().arg("--ui").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--endpoint"), "{stderr}");
}

#[test]
fn endpoint_without_ui_exits_2() {
    let output = command().args(["--endpoint", "/tmp/x"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--ui"), "{stderr}");
}

#[test]
fn ui_cannot_be_combined_with_dump() {
    let output = command()
        .args(["--ui", "--endpoint", "/tmp/x", "--dump", "/tmp/p.sh"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--ui"));
}

#[test]
fn ui_tab_requires_ui_and_a_known_tab() {
    let output = command().args(["--ui-tab", "settings"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--ui-tab requires --ui"));

    let output = command()
        .args(["--ui", "--endpoint", "/tmp/x", "--ui-tab", "nope"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--ui-tab must be plugins, settings or logs"),
        "{stderr}"
    );
}
