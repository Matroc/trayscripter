mod common;

use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_trayscripter")
}

fn command() -> Command {
    let dir = common::private_home("cli");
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
    // A nightly build appends `+<commit>`; a release build does not, because
    // that string is the tag and the bundle's version.
    let version = format!("trayscripter {}", env!("CARGO_PKG_VERSION"));
    assert!(
        stdout.trim() == version || stdout.trim().starts_with(&format!("{version}+")),
        "{stdout:?}"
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
///
/// The process exists on Linux only — macOS and Windows draw the window in the
/// tray itself, where the flag has nothing to start.
#[cfg(all(target_os = "linux", feature = "webview"))]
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

/// The endpoint is looked up under the user's data directory, which on Windows
/// comes from the shell's known-folder API and cannot be redirected for a test:
/// a tray running in the developer's own session answers instead of failing. The
/// flag exists for a Wayland compositor's key binding, so Unix is its home.
#[cfg(unix)]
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
///
/// `--render-menu` runs the plugin, and a plugin is a `#!` script: the platforms
/// that can execute one are where this is tested, as with `tests/dump.rs`.
#[cfg(unix)]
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

/// Registration returns before every command that talks to the tray, so the
/// combination would silently drop the other one.
#[test]
fn register_scheme_cannot_be_mixed_with_a_tray_command() {
    for extra in [
        ["--url", "trayscripter://refreshallplugins"],
        ["--trigger", "x"],
    ] {
        let mut command = command();
        command.arg("--register-scheme").args(extra);
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{extra:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("--register-scheme cannot be combined"),
            "{stderr}"
        );
    }
    let output = command()
        .args(["--register-scheme", "--open-settings"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

/// `--dump-docs` is a one-shot like `--dump`: it prints the two regions and
/// exits. Left out of the one-shot list it printed them and then started the
/// tray, which aborts without a display and hangs on one.
#[test]
fn dump_docs_prints_the_regions_and_exits() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let mut child = command()
        .arg("--dump-docs")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the child can be polled") {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("--dump-docs did not exit: it started the tray");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let output = child.wait_with_output().expect("the output is readable");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        status.success(),
        "{status:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains("<!-- generated:params -->"), "{stdout}");
    assert!(stdout.contains("<!-- /generated:tags -->"), "{stdout}");
}

/// A tray needs a display; without one the start is refused with a sentence
/// naming the variables, not a GTK abort inside `tao`.
#[cfg(target_os = "linux")]
#[test]
fn the_tray_refuses_to_start_without_a_display() {
    let output = command()
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{:?}", output.status);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no display"), "{stderr}");
    assert!(stderr.contains("WAYLAND_DISPLAY"), "{stderr}");
    assert!(stderr.contains("DISPLAY"), "{stderr}");
}
