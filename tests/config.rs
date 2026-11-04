mod common;

use std::path::PathBuf;

use trayscripter::config::Config;
use trayscripter::plugin;

#[test]
fn defaults_without_a_file() {
    let config = Config::load(None).unwrap();
    assert_eq!(config.timeout_secs, 120);
    assert!(config.auto_chmod);
    assert_eq!(config.plugin_dirs.len(), 1);
}

#[test]
fn missing_explicit_file_names_the_path() {
    let dir = common::temp_dir("config-missing");
    let path = dir.join("nope.toml");
    let error = Config::load(Some(&path)).unwrap_err().to_string();
    assert!(error.contains("nope.toml"), "{error}");
}

#[test]
fn unknown_key_is_reported() {
    let dir = common::temp_dir("config-unknown");
    let path = dir.join("config.toml");
    common::write_raw(&path, "mystery = 3\n");
    let error = format!("{:#}", Config::load(Some(&path)).unwrap_err());
    assert!(error.contains("mystery"), "{error}");
}

#[test]
fn home_prefixes_are_expanded() {
    let dir = common::temp_dir("config-home");
    let path = dir.join("config.toml");
    common::write_raw(&path, "plugin_dirs = [\"~/plugins\", \"$HOME/other\"]\n");
    let config = Config::load(Some(&path)).unwrap();
    let home = dirs::home_dir().unwrap();
    assert_eq!(
        config.plugin_dirs,
        [home.join("plugins"), home.join("other")]
    );
}

#[test]
fn cli_plugin_dirs_override_config() {
    let mut config = Config::default();
    config.set_plugin_dirs(vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]);
    assert_eq!(
        config.plugin_dirs,
        [PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]
    );
}

#[test]
fn override_globs_match_absolute_and_relative() {
    let dir = common::temp_dir("config-overrides");
    let path = dir.join("config.toml");
    common::write_raw(
        &path,
        "[[overrides]]\npath = \"**/*.off.sh\"\nenabled = false\n",
    );
    let config = Config::load(Some(&path)).unwrap();
    assert!(!config.is_enabled(
        &PathBuf::from("/plugins/x.off.sh"),
        std::path::Path::new("x.off.sh")
    ));
    assert!(config.is_enabled(
        &PathBuf::from("/plugins/x.sh"),
        std::path::Path::new("x.sh")
    ));
}

#[test]
fn invalid_scale_is_clamped() {
    let dir = common::temp_dir("config-scale");
    let path = dir.join("config.toml");
    common::write_raw(&path, "tray_scale = 0.0\n");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.tray_scale, 1.0);
}

#[test]
fn discover_uses_configured_root() {
    let dir = common::temp_dir("discover-root");
    common::write(&dir.join("a.1m.sh"), "#!/bin/sh\necho A\n");
    let config = Config {
        plugin_dirs: vec![dir.clone()],
        ..Config::default()
    };
    let plugins = plugin::discover(&config);
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].name, "a");
}
