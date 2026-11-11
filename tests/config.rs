mod common;

use std::path::PathBuf;

use trayscripter::config::{self, Config, Override, Overrides};
use trayscripter::plugin;

#[test]
fn defaults_without_a_file() {
    let dir = common::temp_dir("config-defaults");
    let config = Config::load_with_default(None, &dir.join("config.toml")).unwrap();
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
    let overrides = Overrides::new(&config.overrides);
    assert!(!overrides.is_enabled(
        &PathBuf::from("/plugins/x.off.sh"),
        std::path::Path::new("x.off.sh")
    ));
    assert!(overrides.is_enabled(
        &PathBuf::from("/plugins/x.sh"),
        std::path::Path::new("x.sh")
    ));
}

#[test]
fn huge_timeout_is_clamped() {
    let dir = common::temp_dir("config-timeout");
    let path = dir.join("config.toml");
    common::write_raw(&path, "timeout_secs = 999999\n");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.timeout_secs, 86_400);
}

#[test]
fn log_level_validation() {
    assert!(config::valid_log_level("debug"));
    assert!(config::valid_log_level("WARN"));
    assert!(!config::valid_log_level("verbose"));
}

#[test]
fn menu_renderer_is_normalised_and_validated() {
    let dir = common::temp_dir("config-renderer");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_renderer = \"NATIVE\"\n");
    assert_eq!(Config::load(Some(&path)).unwrap().menu_renderer, "native");

    let dir = common::temp_dir("config-renderer-rich");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_renderer = \" RICH \"\n");
    assert_eq!(Config::load(Some(&path)).unwrap().menu_renderer, "rich");

    let dir = common::temp_dir("config-renderer-bogus");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_renderer = \"bogus\"\n");
    assert_eq!(Config::load(Some(&path)).unwrap().menu_renderer, "auto");
    assert!(config::valid_menu_renderer("AUTO"));
    assert!(config::valid_menu_renderer("rich"));
    assert!(!config::valid_menu_renderer("webview"));
}

#[test]
fn menu_surface_is_normalised_and_validated() {
    let dir = common::temp_dir("config-surface");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_surface = \" Layer-Shell \"\n");
    assert_eq!(
        Config::load(Some(&path)).unwrap().menu_surface,
        "layer-shell"
    );

    let dir = common::temp_dir("config-surface-bogus");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_surface = \"wayland\"\n");
    assert_eq!(Config::load(Some(&path)).unwrap().menu_surface, "auto");
    assert!(config::valid_menu_surface("FULLSCREEN"));
    assert!(config::valid_menu_surface("x11"));
    assert!(!config::valid_menu_surface("popup"));
}

#[test]
fn menu_backdrop_is_normalised_and_validated() {
    let dir = common::temp_dir("config-backdrop");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_backdrop = \"SCREENSHOT\"\n");
    assert_eq!(
        Config::load(Some(&path)).unwrap().menu_backdrop,
        "screenshot"
    );

    let dir = common::temp_dir("config-backdrop-bogus");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_backdrop = \"blur\"\n");
    assert_eq!(Config::load(Some(&path)).unwrap().menu_backdrop, "auto");
    assert!(config::valid_menu_backdrop("TRANSPARENT"));
    assert!(!config::valid_menu_backdrop("opaque"));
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

#[test]
fn terminal_defaults_to_the_platform_template() {
    let dir = common::temp_dir("config-terminal-default");
    let path = dir.join("config.toml");
    common::write_raw(&path, "timeout_secs = 5\n");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(
        config.terminal,
        trayscripter::platform::default_terminal_command()
    );
    assert!(config.terminal.contains("{script}"));
    assert!(config.terminal_defaulted);
}

#[test]
fn an_explicit_terminal_is_kept() {
    let dir = common::temp_dir("config-terminal-explicit");
    let path = dir.join("config.toml");
    common::write_raw(&path, "terminal = \"alacritty -e {script}\"\n");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.terminal, "alacritty -e {script}");
    assert!(!config.terminal_defaulted);
}

#[test]
fn an_empty_terminal_normalises_to_the_default() {
    let mut config = Config {
        terminal: "   ".into(),
        ..Config::default()
    };
    config.normalize();
    assert_eq!(
        config.terminal,
        trayscripter::platform::default_terminal_command()
    );
    assert!(config.terminal_defaulted);
}

#[test]
fn an_empty_plugin_dir_list_restores_the_default() {
    let mut config = Config {
        plugin_dirs: Vec::new(),
        ..Config::default()
    };
    config.normalize();
    assert_eq!(
        config.plugin_dirs,
        vec![trayscripter::platform::default_plugin_dir()]
    );
}

#[test]
fn a_terminal_without_the_script_placeholder_is_rejected() {
    assert!(!trayscripter::terminal::valid_template("open -a Terminal"));
    assert!(trayscripter::terminal::valid_template(
        "open -a Terminal {script}"
    ));
    assert!(trayscripter::platform::default_terminal_command().contains("{script}"));
}

#[test]
fn writing_a_config_round_trips_and_hides_the_defaulted_flag() {
    let dir = common::temp_dir("config-write");
    let path = dir.join("config.toml");
    let config = Config {
        terminal: "my-terminal -e {script}".into(),
        overrides: vec![Override {
            path: "**/*.off.sh".into(),
            enabled: Some(false),
        }],
        ..Config::default()
    };
    config.write_to(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("terminal = "), "{text}");
    assert!(!text.contains("terminal_defaulted"), "{text}");
    let reloaded = Config::load(Some(&path)).unwrap();
    assert_eq!(reloaded.terminal, config.terminal);
    assert_eq!(reloaded.overrides.len(), 1);
    assert_eq!(reloaded.overrides[0].enabled, Some(false));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
