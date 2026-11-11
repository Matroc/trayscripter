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

/// The window process asks the tray for its page URL, so the flag takes no
/// value; with no tray running it says so instead of failing to parse.
#[test]
fn the_settings_window_flag_takes_no_url() {
    let output = command().arg("--settings-window").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("no running tray to ask for a page"),
        "{stderr}"
    );
}

#[test]
fn render_settings_prints_the_page() {
    let output = command().arg("--render-settings").output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("settings.js"), "{stdout}");
    assert!(stdout.contains("id=\"app\""), "{stdout}");
}

#[test]
fn render_settings_is_exclusive() {
    let output = command()
        .args(["--render-settings", "--dump", "/tmp/p.sh"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--render-settings"), "{stderr}");
}

#[test]
fn the_trigger_flag_needs_an_action() {
    let output = command().arg("--trigger").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--trigger"), "{stderr}");
}

#[test]
fn a_trigger_without_a_running_tray_says_so() {
    // The flag is what a compositor's key binding runs, so it has to fail
    // loudly when nothing is there to run the action.
    let output = command()
        .args(["--trigger", "rich:Toggle"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("no running instance"),
        "expected a clear failure, got {stderr}"
    );
}

/// Regression: `--render-menu` printed the rich menu without ever initialising a
/// toolkit, and the font size lookup panicked on a default Linux build ("GTK has
/// not been initialized"), so the documented inspection command crashed on every
/// machine without a display.
#[test]
fn render_menu_prints_the_document_without_a_toolkit() {
    let dir = common::temp_dir("cli-render-menu");
    common::write(
        &dir.join("menu.1m.sh"),
        "#!/bin/sh\necho Title\necho ---\necho Row | color=red\n",
    );
    let output = command()
        .args(["--render-menu", &dir.join("menu.1m.sh").to_string_lossy()])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("<html"), "{stdout}");
    assert!(
        stdout.contains("settings.js") || stdout.contains("<style"),
        "{stdout}"
    );
}
