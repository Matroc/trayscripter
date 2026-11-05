mod common;

use std::path::PathBuf;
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

#[test]
fn startup_creates_a_private_log_file() {
    let dir = common::temp_dir("logging-startup");
    let state = dir.join("state");
    let config = dir.join("config.toml");
    common::write_raw(&config, "");
    let plugin = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join("plugins")
        .join("full.1m.sh");
    let output = Command::new(env!("CARGO_BIN_EXE_trayscripter"))
        .arg("--config")
        .arg(&config)
        .arg("--dump")
        .arg(&plugin)
        .env("HOME", &dir)
        .env("XDG_CONFIG_HOME", &dir)
        .env("XDG_STATE_HOME", &state)
        .env("XDG_DATA_HOME", &dir)
        .env("XDG_CACHE_HOME", &dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let log = state.join("trayscripter").join("trayscripter.log");
    assert!(log.is_file(), "expected the log file at {}", log.display());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&log).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
