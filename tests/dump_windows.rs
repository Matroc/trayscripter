#![cfg(windows)]

mod common;

use std::process::Command;

#[test]
fn shebangless_plugin_reports_windows_bash_error() {
    let dir = std::env::temp_dir().join(format!("trayscripter-win-dump-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let plugin = dir.join("p.1m.sh");
    std::fs::write(&plugin, "echo hello\n").unwrap();

    let config = dir.join("config.toml");
    common::write_raw(&config, "");
    let output = Command::new(env!("CARGO_BIN_EXE_trayscripter"))
        .arg("--config")
        .arg(&config)
        .args(["--dump", plugin.to_str().unwrap()])
        .env("HOME", &dir)
        .env("APPDATA", &dir)
        .env("LOCALAPPDATA", &dir)
        .output()
        .unwrap();
    assert!(output.status.success());
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(json["error"]["detail"]
        .as_str()
        .unwrap()
        .contains("windows_bash"));
    let _ = std::fs::remove_dir_all(&dir);
}
