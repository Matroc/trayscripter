#![cfg(windows)]

mod common;

use std::process::Command;

/// A Windows machine can have no POSIX shell at all, and a plugin is a POSIX
/// shell script. The failure has to name the setting that fixes it.
#[test]
fn a_plugin_with_no_runner_names_the_settings() {
    let dir = std::env::temp_dir().join(format!("trayscripter-win-dump-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let plugin = dir.join("p.1m.sh");
    std::fs::write(&plugin, "echo hello\n").unwrap();

    let config = dir.join("config.toml");
    common::write_raw(
        &config,
        "[[environments]]\nname = \"Default\"\ncommand = \"definitely-not-a-shell {launcher}\"\n",
    );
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
    let detail = json["error"]["detail"].as_str().unwrap();
    assert!(detail.contains("no environment command from"), "{detail}");
    assert!(detail.contains("environment's command"), "{detail}");
    let _ = std::fs::remove_dir_all(&dir);
}
