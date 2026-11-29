mod common;

use std::path::PathBuf;
#[cfg(unix)]
use std::process::Command;

#[test]
fn log_path_is_under_a_platform_root() {
    let path = trayscripter::logging::log_path();
    assert!(!path.as_os_str().is_empty());
    assert!(path.ends_with("trayscripter.log"), "{}", path.display());
    let parent = path.parent().expect("log path has a parent");
    let roots: Vec<PathBuf> = [
        dirs::state_dir(),
        dirs::data_dir(),
        dirs::home_dir(),
        trayscripter::platform::data_root(),
    ]
    .into_iter()
    .flatten()
    .collect();
    assert!(
        roots.iter().any(|root| parent.starts_with(root)),
        "{} is not under any platform root: {roots:?}",
        parent.display()
    );
}

/// Where the child process must put its log file, given the redirected HOME and
/// XDG directories, per the platform rules.
///
/// Unix only: the platform directories there are read from the environment, so a
/// test can redirect them. On Windows they come from the shell's known-folder
/// API, which ignores the environment — a test could only assert on the
/// developer's real log file.
#[cfg(unix)]
fn expected_log(dir: &std::path::Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        dir.join("Library")
            .join("Logs")
            .join("trayscripter")
            .join("trayscripter.log")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dir.join("state")
            .join("trayscripter")
            .join("trayscripter.log")
    }
}

/// Unix only, for the reason on [`expected_log`]. The mode half is Unix's
/// anyway; the Windows half would be a single "a log file exists somewhere under
/// the real data root", which `log_path_is_under_a_platform_root` already says.
#[cfg(unix)]
#[test]
fn startup_creates_a_private_log_file() {
    let dir = common::private_home("logging-startup");
    let state = dir.join("state");
    let config = dir.join("config.toml");
    common::write_raw(&config, "");
    // Copy the fixture: `--dump` applies `auto_chmod`, which would change a
    // tracked file's mode.
    let plugin = dir.join("full.1m.sh");
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("testdata")
            .join("plugins")
            .join("full.1m.sh"),
        &plugin,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_trayscripter"))
        .arg("--config")
        .arg(&config)
        .arg("--dump")
        .arg(&plugin)
        .env("HOME", &dir)
        .env("XDG_CONFIG_HOME", &dir)
        .env("XDG_STATE_HOME", &state)
        .env("XDG_DATA_HOME", dir.join("data"))
        .env("XDG_CACHE_HOME", dir.join("cache"))
        .env("APPDATA", dir.join("data"))
        .env("LOCALAPPDATA", dir.join("data"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let log = expected_log(&dir);
    assert!(log.is_file(), "expected the log file at {}", log.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&log).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
