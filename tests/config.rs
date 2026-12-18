mod common;

use std::path::PathBuf;

use trayscripter::config::{self, Config, Environment, Override, Overrides};
use trayscripter::plugin;

#[test]
fn defaults_without_a_file() {
    let dir = common::temp_dir("config-defaults");
    let config = Config::load_with_default(None, &dir.join("config.toml")).unwrap();
    assert_eq!(config.timeout_secs, 120);
    assert!(config.auto_chmod);
    assert!(!config.tray_compact);
    assert_eq!(config.plugin_dirs.len(), 1);
}

#[test]
fn missing_explicit_file_names_the_path() {
    let dir = common::temp_dir("config-missing");
    let path = dir.join("nope.toml");
    let error = Config::load(Some(&path)).unwrap_err().to_string();
    assert!(error.contains("nope.toml"), "{error}");
}

/// A key this build does not read is ignored, and the keys it does read still
/// load: a file from a newer build, or one with a typo, is not a dead end.
#[test]
fn an_unknown_key_is_ignored() {
    let dir = common::temp_dir("config-unknown");
    let path = dir.join("config.toml");
    common::write_raw(&path, "mystery = 3\ntimeout_secs = 5\n");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.timeout_secs, 5);
}

/// Ignoring an unknown key must not turn the check off: a known key with a
/// value of the wrong type is still refused.
#[test]
fn a_known_key_of_the_wrong_type_is_an_error() {
    let dir = common::temp_dir("config-wrong-type");
    let path = dir.join("config.toml");
    common::write_raw(&path, "timeout_secs = \"x\"\n");
    let error = Config::load(Some(&path)).unwrap_err().to_string();
    assert!(error.contains("timeout_secs"), "{error}");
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
    assert_eq!(plugins[0].name(), "a");
}

#[test]
fn the_launch_templates_default_to_the_platform_ones() {
    let dir = common::temp_dir("config-terminal-default");
    let path = dir.join("config.toml");
    common::write_raw(&path, "timeout_secs = 5\n");
    let config = Config::load(Some(&path)).unwrap();
    let default = &config.environments[0];
    assert!(default.is_default());
    assert_eq!(config.environments.len(), 1);
    assert_eq!(
        default.command,
        trayscripter::platform::default_environment_command()
    );
    assert_eq!(
        default.script,
        trayscripter::platform::default_environment_script()
    );
    // The PATH addition is the platform's, so a Windows default finds the bash
    // that starts the body without the command naming absolute paths.
    assert_eq!(
        default.path,
        trayscripter::platform::default_environment_path()
    );
    assert_eq!(
        config.presentation_command,
        trayscripter::platform::default_presentation_command()
    );
    assert!(config.presentation_command.contains("{script}"));
    assert!(default.action_uses_environment);
    assert!(
        config.audit().errors.is_empty(),
        "{:?}",
        config.audit().errors
    );
}

#[test]
fn an_explicit_template_is_kept() {
    let dir = common::temp_dir("config-terminal-explicit");
    let path = dir.join("config.toml");
    common::write_raw(
        &path,
        "presentation_command = \"alacritty -e {script}\"\n\
         \n\
         [[environments]]\n\
         name = \"Default\"\n\
         command = \"wsl -- sh {script_posix}\"\n",
    );
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.presentation_command, "alacritty -e {script}");
    assert_eq!(
        config.environment(None).script.command,
        "wsl -- sh {script_posix}"
    );
}

/// A template with an unknown placeholder cannot run anything, so it is
/// kept as written and reported, never replaced by a platform default: a
/// template decides where a plugin runs, and a silent substitution would move
/// it without the user saying so.
#[test]
fn a_broken_template_is_reported_and_kept() {
    let mut config = Config {
        presentation_command: "open -a Terminal".into(),
        presentation_script: "{command}".into(),
        environments: vec![Environment {
            command: "bash {bogus}".into(),
            action_script: "{run}".into(),
            ..Environment::default_entry()
        }],
        ..Config::default()
    };
    let audit = config.audit();
    assert_eq!(audit.errors.len(), 4, "{:?}", audit.errors);
    assert!(audit.repairs.is_empty(), "{:?}", audit.repairs);
    config.normalize();
    let broken = &config.environments[0];
    assert_eq!(broken.command, "bash {bogus}");
    // `{run}` belongs to a presentation body, so the action body is an error.
    assert_eq!(broken.action_script, "{run}");
    assert_eq!(config.presentation_command, "open -a Terminal");
    assert_eq!(config.presentation_script, "{command}");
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
fn a_presentation_command_without_the_body_is_rejected() {
    let mut config = Config {
        presentation_command: "open -a Terminal {cwd}".into(),
        ..Config::default()
    };
    assert_eq!(
        config.audit().errors[0].message,
        "presentation_command must name the body it opens: {script}"
    );
    config.normalize();
    // Nothing replaces it: the error stays until the user names the body.
    assert_eq!(config.presentation_command, "open -a Terminal {cwd}");
    assert!(
        !config.audit().errors.is_empty(),
        "the missing {{script}} is still reported"
    );
}

#[test]
fn writing_a_config_round_trips_the_templates() {
    let dir = common::temp_dir("config-write");
    let path = dir.join("config.toml");
    let config = Config {
        presentation_command: "my-terminal -e {script}".into(),
        tray_compact: true,
        run_at_startup: true,
        url_access: "cli".into(),
        refresh_env_allowed: vec!["overview".into()],
        overrides: vec![Override {
            path: "**/*.off.sh".into(),
            enabled: Some(false),
        }],
        ..Config::default()
    };
    config.write_to(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("presentation_command = "), "{text}");
    assert!(!text.contains("launch_defaults"), "{text}");
    let reloaded = Config::load(Some(&path)).unwrap();
    assert_eq!(reloaded.presentation_command, config.presentation_command);
    assert!(reloaded.tray_compact);
    assert!(reloaded.run_at_startup);
    assert_eq!(reloaded.url_access, "cli");
    // The single-kind allowance list is a thing of the past: it becomes a
    // remembered rule of the kind it meant, and the old key is not written.
    assert!(reloaded.refresh_env_allowed.is_empty());
    assert!(!text.contains("refresh_env_allowed"), "{text}");
    assert_eq!(
        reloaded.url_rules,
        vec![trayscripter::permission::Rule::new(
            trayscripter::permission::RequestKind::RunWithVariables,
            Some("overview"),
            trayscripter::permission::Decision::Allow,
        )]
    );
    assert_eq!(reloaded.overrides.len(), 1);
    assert_eq!(reloaded.overrides[0].enabled, Some(false));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

/// `url_access` decides which `trayscripter://` sources may run, so a value
/// this build does not know is closed rather than open: a typo must not widen
/// access.
#[test]
fn an_unknown_url_access_becomes_off() {
    let mut config = Config {
        url_access: "ALLOW".into(),
        ..Config::default()
    };
    config.normalize();
    assert_eq!(config.url_access, "off");
    assert_eq!(config.url_access_level(), trayscripter::url::Access::Off);
    assert_eq!(
        Config::default().url_access_level(),
        trayscripter::url::Access::All
    );
}

/// The rich menu's shadow is a choice with a platform default: `auto` is off on
/// macOS (its transparent windows draw a hairline at a faint shadow's edge).
/// A script written for Linux assumes `grep`, `sed` and friends; the directories
/// that hold them are prepended to a script's `PATH` only, and the separator is
/// the platform's own.
#[test]
fn the_environment_path_splits_on_the_platform_separator() {
    let config = Config {
        environments: vec![Environment {
            path: " C:/msys64/usr/bin ;; C:\\Tools\\bin; ".to_string(),
            ..Environment::default_entry()
        }],
        ..Config::default()
    };
    assert_eq!(
        config.environment(None).script.dirs_with(';'),
        vec![
            std::path::PathBuf::from("C:/msys64/usr/bin"),
            std::path::PathBuf::from("C:\\Tools\\bin"),
        ]
    );
    let unix = Config {
        environments: vec![Environment {
            path: " /a/bin: /b/bin :".to_string(),
            ..Environment::default_entry()
        }],
        ..Config::default()
    };
    assert_eq!(
        unix.environment(None).script.dirs_with(':'),
        vec![
            std::path::PathBuf::from("/a/bin"),
            std::path::PathBuf::from("/b/bin"),
        ]
    );
    // The default `path` is the platform's own: empty on Unix, the bash
    // directories that exist on Windows.
    let default = Config::default();
    let expected = trayscripter::platform::default_environment_path();
    let dirs = default.environment(None).script.dirs();
    if expected.trim().is_empty() {
        assert!(dirs.is_empty(), "{dirs:?}");
    } else {
        assert_eq!(
            dirs,
            expected
                .split(';')
                .map(std::path::PathBuf::from)
                .collect::<Vec<_>>()
        );
    }
}

/// A `bash=` action reuses the environment's pair unless it is switched off,
/// and a blank override field still inherits.
#[test]
fn actions_inherit_the_environment_unless_they_override_it() {
    let inherited = Config {
        environments: vec![Environment {
            command: "docker run {script}".into(),
            ..Environment::default_entry()
        }],
        ..Config::default()
    };
    let spec = inherited.environment(None);
    assert_eq!(spec.action.command, spec.script.command);

    let overridden = Config {
        environments: vec![Environment {
            action_uses_environment: false,
            action_command: "docker run {script}".into(),
            action_script: "#!/bin/sh\nexec {script}\n".into(),
            path: "/opt/bin".into(),
            ..Environment::default_entry()
        }],
        ..Config::default()
    };
    let spec = overridden.environment(None);
    assert_eq!(spec.action.command, "docker run {script}");
    assert_eq!(spec.action.body, "#!/bin/sh\nexec {script}\n");
    assert_eq!(spec.action.path, "/opt/bin");

    let half = Config {
        environments: vec![Environment {
            action_uses_environment: false,
            action_command: "   ".into(),
            ..Environment::default_entry()
        }],
        ..Config::default()
    };
    let spec = half.environment(None);
    assert_eq!(spec.action.command, spec.script.command);
    assert_eq!(spec.action.body, spec.script.body);
}

/// The default entry and a named one, with a mapping: what the file holds has
/// to come back unchanged, mapping included.
#[test]
fn environments_round_trip_through_toml() {
    let dir = common::temp_dir("config-environments");
    let path = dir.join("config.toml");
    let mut docker = Environment::default_entry();
    docker.name = "docker".into();
    docker.command = "docker run {script}".into();
    docker.script = "#!/bin/sh\nexec {script}\n".into();
    let config = Config {
        environments: vec![Environment::default_entry(), docker],
        plugin_environments: [("overview".to_string(), "docker".to_string())].into(),
        ..Config::default()
    };
    config.write_to(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[[environments]]"), "{text}");
    assert!(text.contains("[plugin_environments]"), "{text}");
    let loaded = Config::load(Some(&path)).unwrap();
    assert_eq!(loaded.environments, config.environments);
    assert!(loaded.environments[0].is_default());
    assert_eq!(loaded.plugin_environment("overview"), Some("docker"));
}

/// A mapping is a name, so one that names nothing leaves the plugin in the
/// default environment rather than failing its every run.
#[test]
fn an_unknown_environment_mapping_falls_back_to_the_default() {
    let mut config = Config {
        plugin_environments: [("a".to_string(), "nope".to_string())].into(),
        ..Config::default()
    };
    config.normalize();
    assert_eq!(config.plugin_environment("a"), None);
    assert_eq!(
        config.environment(Some("nope")).script.command,
        config.environment(None).script.command
    );
}

#[test]
fn environment_lookup_is_case_insensitive() {
    let mut docker = Environment::default_entry();
    docker.name = "docker".into();
    docker.command = "docker run {script}".into();
    let config = Config {
        environments: vec![Environment::default_entry(), docker],
        ..Config::default()
    };
    assert_eq!(
        config.environment(Some("DOCKER")).script.command,
        "docker run {script}"
    );
    assert!(config.environment_named("DoCkEr").is_some());
    assert!(config.environment_named("nope").is_none());
}

/// `environments[0]` is what a plugin gets, so a file without a default entry
/// gains one, first.
#[test]
fn a_missing_default_environment_is_added_first() {
    let mut docker = Environment::default_entry();
    docker.name = "docker".into();
    let mut config = Config {
        environments: vec![docker],
        ..Config::default()
    };
    config.normalize();
    assert_eq!(config.environments.len(), 2);
    assert!(config.environments[0].is_default());
    assert_eq!(config.environments[1].name, "docker");
}

/// A name the page and the mapping cannot use is refused with the reason, so
/// the person who typed it knows what to change.
#[test]
fn invalid_environment_names_are_refused() {
    let long = "a".repeat(65);
    let cases = [
        (String::new(), "an environment needs a name".to_string()),
        (
            "Default".to_string(),
            "\"Default\" is a reserved environment name".to_string(),
        ),
        (
            long.clone(),
            format!("an environment name is too long: {long}"),
        ),
        (
            "a\nb".to_string(),
            "an environment name must not contain control characters: \"a\\nb\"".to_string(),
        ),
        (
            "docker".to_string(),
            "environment names must be unique: docker".to_string(),
        ),
    ];
    for (name, expected) in cases {
        let mut config = named_config("docker");
        config.environments.push(environment(&name));
        assert_eq!(config.audit().errors[0].message, expected, "{name:?}");
    }
}

#[test]
fn a_bad_template_inside_an_environment_names_it() {
    let mut config = named_config("docker");
    config.environments[1].command = "x {run}".into();
    let error = config.audit().errors.remove(0).message;
    assert!(
        error.starts_with("environment \"docker\": command: unknown placeholder {run}"),
        "{error}"
    );
}

/// A mapping is a name, so it follows a plugin's rename, and a removed plugin
/// loses it.
#[test]
fn plugin_environment_mappings_move_and_drop() {
    let mut config = Config::default();
    assert!(config.set_plugin_environment("a", Some("docker")));
    assert_eq!(config.plugin_environment("a"), Some("docker"));
    // Writing the same mapping again changes nothing, so nothing is written.
    assert!(!config.set_plugin_environment("a", Some("docker")));
    assert!(config.set_plugin_environment("a", None));
    assert_eq!(config.plugin_environment("a"), None);

    assert!(config.set_plugin_environment("a", Some("docker")));
    assert!(config.rename_plugin_environment("a", "b"));
    assert_eq!(config.plugin_environment("a"), None);
    assert_eq!(config.plugin_environment("b"), Some("docker"));
    assert!(!config.rename_plugin_environment("missing", "c"));

    assert!(config.forget_plugin_environment("b"));
    assert_eq!(config.plugin_environment("b"), None);
    assert!(!config.forget_plugin_environment("b"));
}

fn environment(name: &str) -> Environment {
    Environment {
        name: name.to_string(),
        ..Environment::default_entry()
    }
}

/// The default entry, one named `docker`, and no mappings.
fn named_config(name: &str) -> Config {
    let mut entry = environment(name);
    entry.command = "docker run {script}".into();
    Config {
        environments: vec![Environment::default_entry(), entry],
        ..Config::default()
    }
}

#[test]
fn menu_shadow_is_normalised_and_has_a_platform_default() {
    let dir = common::temp_dir("config-shadow");
    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_shadow = \" OFF \"\n");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.menu_shadow, "off");
    assert!(!config.menu_shadow_enabled());

    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_shadow = \"on\"\n");
    assert!(Config::load(Some(&path)).unwrap().menu_shadow_enabled());

    let path = dir.join("config.toml");
    common::write_raw(&path, "menu_shadow = \"sometimes\"\n");
    let config = Config::load(Some(&path)).unwrap();
    assert_eq!(config.menu_shadow, "auto");
    assert_eq!(
        config.menu_shadow_enabled(),
        !cfg!(target_os = "macos"),
        "auto is off on macOS and on elsewhere"
    );
}

/// The rich menu's icon column is shown by default; hiding it is opt-in and
/// survives the round trip.
#[test]
fn the_empty_icon_column_setting_round_trips() {
    let default = Config::default();
    assert!(
        !default.hide_empty_icon_column,
        "the column is shown by default"
    );

    let dir = common::temp_dir("config-icon-column");
    let path = dir.join("config.toml");
    common::write_raw(&path, "hide_empty_icon_column = true\n");
    let config = Config::load(Some(&path)).unwrap();
    assert!(config.hide_empty_icon_column);

    let again = dir.join("again.toml");
    config.write_to(&again).unwrap();
    let reloaded = Config::load(Some(&again)).unwrap();
    assert!(reloaded.hide_empty_icon_column);
}

/// The variables table is part of an environment, so it round-trips through the
/// configuration file unchanged.
#[test]
fn environment_variables_round_trip() {
    let dir = common::temp_dir("config-vars");
    let path = dir.join("config.toml");
    common::write_raw(
        &path,
        "[[environments]]\n\
         name = \"Default\"\n\
         vars = [{ name = \"FOO\", value = \"bar\" }, { name = \"SPACED\", value = \" a  b \" }]\n",
    );
    let config = Config::load(Some(&path)).unwrap();
    let vars = &config.environments[0].vars;
    assert_eq!(vars.len(), 2);
    assert_eq!(vars[0].name, "FOO");
    assert_eq!(vars[0].value, "bar");
    // The value is used literally, so its spaces survive.
    assert_eq!(vars[1].value, " a  b ");

    let again = dir.join("again.toml");
    config.write_to(&again).unwrap();
    let reloaded = Config::load(Some(&again)).unwrap();
    assert_eq!(reloaded.environments[0].vars, *vars);
}

/// A variable is a pair of strings and nothing else: a typo in a key is
/// reported instead of being silently ignored.
#[test]
fn an_unknown_variable_field_is_rejected() {
    let dir = common::temp_dir("config-vars-unknown");
    let path = dir.join("config.toml");
    common::write_raw(
        &path,
        "[[environments]]\nname = \"Default\"\nvars = [{ nmae = \"FOO\", value = \"bar\" }]\n",
    );
    let error = format!("{:#}", Config::load(Some(&path)).unwrap_err());
    assert!(error.contains("nmae"), "{error}");
}

/// A page row whose name was never typed is dropped; a name the launch cannot
/// export is kept so the launch reports it instead of the typo vanishing.
#[test]
fn normalise_drops_empty_variable_names_and_keeps_bad_ones() {
    let mut config = Config {
        environments: vec![Environment {
            vars: vec![
                trayscripter::config::EnvVar {
                    name: "  ".into(),
                    value: "dropped".into(),
                },
                trayscripter::config::EnvVar {
                    name: " BAD-NAME ".into(),
                    value: "kept".into(),
                },
                trayscripter::config::EnvVar {
                    name: " GOOD ".into(),
                    value: "kept".into(),
                },
            ],
            ..Environment::default_entry()
        }],
        ..Config::default()
    };
    config.normalize();
    let vars = &config.environments[0].vars;
    assert_eq!(vars.len(), 2, "{vars:?}");
    assert_eq!(vars[0].name, "BAD-NAME");
    assert_eq!(vars[1].name, "GOOD");
    assert!(!config::env_name_ok("BAD-NAME"));
    assert!(config::env_name_ok("GOOD"));
    assert!(!config::env_name_ok("1LEADING"));
    assert!(!config::env_name_ok(""));
}

#[test]
fn the_override_file_sits_next_to_the_base() {
    let base = PathBuf::from("/home/user/Library/Application Support/trayscripter/config.toml");
    assert_eq!(
        config::override_path(&base),
        PathBuf::from("/home/user/Library/Application Support/trayscripter/config.local.toml")
    );
}

#[test]
fn a_local_override_loads_over_the_base() {
    let dir = common::temp_dir("config-override-load");
    let base = dir.join("config.toml");
    std::fs::write(&base, "tray_compact = true\nurl_access = \"cli\"\n").unwrap();
    std::fs::write(dir.join("config.local.toml"), "tray_compact = false\n").unwrap();
    let config = Config::load(Some(&base)).unwrap();
    assert!(!config.tray_compact, "the override wins");
    assert_eq!(
        config.url_access, "cli",
        "the base keeps what it alone sets"
    );
}

#[test]
fn a_save_writes_only_what_differs_from_the_base() {
    let dir = common::temp_dir("config-override-save");
    let base = dir.join("config.toml");
    std::fs::write(&base, "tray_compact = true\nrun_at_startup = true\n").unwrap();
    let base_before = std::fs::read_to_string(&base).unwrap();
    let mut config = Config::load(Some(&base)).unwrap();
    config.tray_compact = false;
    config.presentation_command = "my-terminal -e {script}".into();
    config.write_override(&base).unwrap();
    let text = std::fs::read_to_string(dir.join("config.local.toml")).unwrap();
    assert!(text.contains("tray_compact = false"), "{text}");
    assert!(text.contains("presentation_command = "), "{text}");
    assert!(
        !text.contains("run_at_startup"),
        "unchanged keys stay out: {text}"
    );
    assert_eq!(std::fs::read_to_string(&base).unwrap(), base_before);
    let reloaded = Config::load(Some(&base)).unwrap();
    assert!(!reloaded.tray_compact);
    assert!(reloaded.run_at_startup);
    assert_eq!(reloaded.presentation_command, "my-terminal -e {script}");
}

#[test]
fn a_key_set_back_to_the_base_value_leaves_the_override() {
    let dir = common::temp_dir("config-override-revert");
    let base = dir.join("config.toml");
    std::fs::write(&base, "tray_compact = true\n").unwrap();
    let mut config = Config::load(Some(&base)).unwrap();
    config.tray_compact = false;
    config.write_override(&base).unwrap();
    assert!(std::fs::read_to_string(dir.join("config.local.toml"))
        .unwrap()
        .contains("tray_compact = false"));
    config.tray_compact = true;
    config.write_override(&base).unwrap();
    let text = std::fs::read_to_string(dir.join("config.local.toml")).unwrap();
    assert!(!text.contains("tray_compact"), "{text}");
}

#[cfg(unix)]
#[test]
fn a_save_does_not_write_through_a_symlinked_base() {
    let dir = common::temp_dir("config-override-symlink");
    let managed = dir.join("managed.toml");
    std::fs::write(&managed, "tray_compact = true\n").unwrap();
    let base = dir.join("config.toml");
    std::os::unix::fs::symlink(&managed, &base).unwrap();
    let mut config = Config::load(Some(&base)).unwrap();
    config.tray_compact = false;
    config.write_override(&base).unwrap();
    assert_eq!(
        std::fs::read_to_string(&managed).unwrap(),
        "tray_compact = true\n"
    );
    assert!(std::fs::symlink_metadata(&base)
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(dir.join("config.local.toml").exists());
}

#[test]
fn without_a_base_the_override_holds_everything() {
    let dir = common::temp_dir("config-override-only");
    let base = dir.join("config.toml");
    let config = Config {
        tray_compact: true,
        ..Config::default()
    };
    config.write_override(&base).unwrap();
    assert!(!base.exists());
    let reloaded = Config::load_with_default(None, &base).unwrap();
    assert!(reloaded.tray_compact);
}
