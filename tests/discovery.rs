mod common;

use std::path::Path;

use trayscripter::config::Config;
use trayscripter::plugin::{self, Plugin};

fn discover(root: &Path) -> Vec<Plugin> {
    let config = Config {
        plugin_dirs: vec![root.to_path_buf()],
        ..Config::default()
    };
    plugin::discover(&config)
}

#[test]
fn discovers_files_bundles_and_ignores_directories() {
    let root = common::temp_dir("discovery-basic");
    common::write(&root.join("a.1m.sh"), "#!/bin/sh\necho A\n");
    common::write(&root.join("b.10s.sh"), "#!/bin/sh\necho B\n");
    common::write(&root.join("c.2h.swiftbar/plugin.sh"), "#!/bin/sh\necho C\n");
    // A directory without a package entry is assets, not plugins: this is what
    // keeps an `assets/` or `tools/` folder out of the tray.
    common::write(&root.join("sub/g.5m.sh"), "#!/bin/sh\necho G\n");
    common::write(&root.join("d.off"), "#!/bin/sh\necho D\n");
    common::write(&root.join("e.disabled"), "#!/bin/sh\necho E\n");
    common::write(&root.join("f.vars.json"), "{}");
    common::write(&root.join(".hidden.sh"), "#!/bin/sh\necho H\n");

    let plugins = discover(&root);
    let names: Vec<_> = plugins.iter().map(|p| p.name().to_string()).collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert!(plugins.iter().all(|p| !p.id.ends_with(".off")));
    assert_eq!(
        plugins[0].interval(),
        Some(std::time::Duration::from_secs(60))
    );
    assert_eq!(
        plugins[1].interval(),
        Some(std::time::Duration::from_secs(10))
    );
    assert_eq!(
        plugins[2].interval(),
        Some(std::time::Duration::from_secs(7200))
    );
    assert!(plugins[2].bundle.is_some());
    assert!(plugins[2].entry().ends_with("plugin.sh"));
}

#[test]
fn no_interval_means_no_scheduled_run() {
    let root = common::temp_dir("discovery-no-interval");
    common::write(&root.join("plain.sh"), "#!/bin/sh\necho P\n");
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].interval(), None);
}

#[test]
fn swiftbarignore_skips_root_entries() {
    let root = common::temp_dir("discovery-ignore");
    common::write(&root.join("keep.1m.sh"), "#!/bin/sh\necho K\n");
    common::write(&root.join("skip.1m.sh"), "#!/bin/sh\necho S\n");
    common::write(&root.join(".swiftbarignore"), "skip.1m.sh\n");
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].name(), "keep");
}

#[test]
fn bundles_without_entry_are_skipped() {
    let root = common::temp_dir("discovery-empty-bundle");
    std::fs::create_dir_all(root.join("empty.1m.swiftbar")).unwrap();
    assert!(discover(&root).is_empty());
}

#[cfg(unix)]
#[test]
fn symlink_cycles_are_broken_and_targets_deduplicated() {
    use std::os::unix::fs::symlink;
    let root = common::temp_dir("discovery-symlink");
    common::write(&root.join("a.1m.sh"), "#!/bin/sh\necho A\n");
    symlink(&root, root.join("loop")).unwrap();
    symlink(root.join("a.1m.sh"), root.join("alias.1m.sh")).unwrap();
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].name(), "a");
}

/// Regression for N1/F01: one-shot loads must not chmod a symlink target.
#[cfg(unix)]
#[test]
fn symlinked_plugin_does_not_chmod_its_target() {
    use std::os::unix::fs::PermissionsExt;
    let base = common::temp_dir("discovery-symlink-mode");
    let root = base.join("plugins");
    std::fs::create_dir_all(&root).unwrap();
    let secret = base.join("secret");
    common::write_raw(&secret, "#!/bin/sh\necho secret\n");
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&secret, root.join("p.1m.sh")).unwrap();
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
    let loaded = plugin::load_one(&root.join("p.1m.sh"), &Config::default()).unwrap();
    assert_eq!(loaded.name(), "p");
    let mode = std::fs::metadata(&secret).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn one_shot_load_reports_configuration_disables() {
    let root = common::temp_dir("discovery-load-disabled");
    common::write(&root.join("off.1m.sh"), "#!/bin/sh\necho off\n");
    let config = Config {
        plugin_dirs: vec![root.clone()],
        overrides: vec![trayscripter::config::Override {
            path: "off.1m.sh".into(),
            enabled: Some(false),
        }],
        ..Config::default()
    };
    let error = plugin::load_one(&root.join("off.1m.sh"), &config).unwrap_err();
    assert!(error
        .to_string()
        .contains("disabled by configuration override"));
}

#[test]
fn metadata_and_variable_suffix_are_not_plugins() {
    let root = common::temp_dir("discovery-suffix");
    common::write(&root.join("p.1m.sh"), "#!/bin/sh\necho P\n");
    common::write(&root.join("p.1m.sh.vars.json"), "{}");
    common::write(&root.join("q.swiftbar.vars.json"), "{}");
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
}

#[test]
fn name_is_first_dot_component_and_order_is_case_insensitive() {
    let root = common::temp_dir("discovery-order");
    common::write(&root.join("Zed.1m.sh"), "#!/bin/sh\necho Z\n");
    common::write(&root.join("alpha.1m.sh"), "#!/bin/sh\necho A\n");
    let names: Vec<_> = discover(&root)
        .into_iter()
        .map(|p| p.name().to_string())
        .collect();
    assert_eq!(names, ["alpha", "Zed"]);
}

#[test]
fn a_nested_root_is_listed_once_with_its_own_ignore() {
    let parent = common::temp_dir("discovery-nested-roots");
    let nested = parent.join("plugins");
    common::write_raw(&nested.join("blocked.1m.sh.disabled"), "#!/bin/sh\n");
    common::write_raw(&nested.join("kept.1m.sh.disabled"), "#!/bin/sh\n");
    // The nested directory is a second root here, so its entries are found —
    // and found once, even though the outer root also contains it.
    common::write_raw(&parent.join(".swiftbarignore"), "plugins/*\n");
    let config = Config {
        plugin_dirs: vec![parent.clone(), nested.clone()],
        ..Config::default()
    };
    let names: Vec<_> = plugin::discover_disabled(&config)
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["blocked", "kept"]);
}

/// Regression: a FIFO named like a plugin must be skipped, not opened.
///
/// `open` on a FIFO blocks until a writer appears, and discovery runs on the UI
/// thread, so one such file used to freeze the tray at startup with no log line.
/// The metadata guard is the same one vars files already had.
#[cfg(unix)]
#[test]
fn a_fifo_in_a_plugin_directory_is_skipped() {
    use std::os::unix::fs::FileTypeExt;
    let dir = common::temp_dir("discovery-fifo");
    common::write(&dir.join("real.1m.sh"), "#!/bin/sh\necho ok\n");
    let fifo = dir.join("fifo.1m.sh");
    let c_path = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    assert!(std::fs::symlink_metadata(&fifo)
        .unwrap()
        .file_type()
        .is_fifo());

    let config = common::config_for(&dir);
    let plugins = trayscripter::plugin::discover(&config);
    assert_eq!(plugins.len(), 1, "the FIFO must not become a plugin");
    assert!(plugins[0].entry().ends_with("real.1m.sh"));
    let _ = std::fs::remove_file(&fifo);
}

/// A package is a directory holding `plugin.*`; the filename interval reads the
/// same with or without the `.swiftbar` suffix.
#[test]
fn a_plain_directory_with_a_plugin_entry_is_one_package() {
    let root = common::temp_dir("discovery-package");
    common::write(&root.join("weather.5m/plugin.sh"), "#!/bin/sh\necho W\n");
    common::write(
        &root.join("weather.swiftbar/plugin.sh"),
        "#!/bin/sh\necho W\n",
    );
    common::write(
        &root.join("weather.5m.swiftbar/plugin.sh"),
        "#!/bin/sh\necho W\n",
    );

    let plugins = discover(&root);
    let mut described: Vec<(String, Option<u64>)> = plugins
        .iter()
        .map(|plugin| {
            (
                plugin.name().to_string(),
                plugin.interval().map(|interval| interval.as_secs()),
            )
        })
        .collect();
    described.sort();
    assert_eq!(
        described,
        [
            // The suffix is optional, so `weather.swiftbar` is the same package
            // as `weather.5m.swiftbar` without an interval in its name.
            ("weather".to_string(), None),
            ("weather".to_string(), Some(300)),
            ("weather".to_string(), Some(300)),
        ],
        "every directory is one plugin named weather"
    );
    assert!(
        plugins
            .iter()
            .all(|plugin| plugin.entry().file_name().unwrap() == "plugin.sh"),
        "the entry is the package's own script"
    );
}

/// A directory with no `plugin.*` is an asset store: discovery does not enter
/// it, so a helper script inside one never becomes a tray item.
#[test]
fn a_directory_without_a_plugin_entry_is_not_scanned() {
    let root = common::temp_dir("discovery-plain-dir");
    common::write(&root.join("tools/inner.1m.sh"), "#!/bin/sh\necho I\n");
    common::write(
        &root.join("assets/dot.png"),
        "not a picture, still an asset\n",
    );
    assert!(discover(&root).is_empty());
}

/// A package directory renames like a file: the interval lives in its name and
/// the `.swiftbar` suffix is kept only where it already was.
#[test]
fn a_package_directory_is_renamed_by_its_name_interval_and_suffix() {
    let root = common::temp_dir("lifecycle-package-rename");
    common::write(
        &root.join("weather.5m.swiftbar/plugin.sh"),
        "#!/bin/sh\necho W\n",
    );
    common::write(&root.join("plain.1h/plugin.sh"), "#!/bin/sh\necho P\n");
    let dirs: Vec<std::path::PathBuf> = vec![root.clone()];

    let target = plugin::apply_edit(
        &root.join("weather.5m.swiftbar"),
        "weather",
        "15m",
        true,
        &dirs,
    )
    .unwrap();
    assert_eq!(target, root.join("weather.15m.swiftbar"));
    assert!(target.join("plugin.sh").is_file());

    let target = plugin::apply_edit(&root.join("plain.1h"), "plain", "2h", true, &dirs).unwrap();
    assert_eq!(target, root.join("plain.2h"), "no suffix was added");

    let target = plugin::apply_edit(&root.join("plain.2h"), "plain", "2h", false, &dirs).unwrap();
    assert_eq!(target, root.join("plain.2h.disabled"));
    assert!(target.join("plugin.sh").is_file());
}

/// The variables file is derived from the entry's name, so a rename has to move
/// it: leaving it behind loses every value the reader saved, and the plugin it
/// now belongs to would start from defaults.
#[test]
fn a_rename_moves_the_variables_file() {
    let root = common::temp_dir("lifecycle-rename-vars");
    let entry = root.join("weather.5m.sh");
    common::write(&entry, "#!/bin/sh\necho W\n");
    common::write(
        &root.join("weather.5m.sh.vars.json"),
        "{\"CITY\": \"Berlin\"}\n",
    );
    let dirs: Vec<std::path::PathBuf> = vec![root.clone()];
    let target = plugin::apply_edit(&entry, "weather", "15m", true, &dirs).unwrap();
    assert_eq!(target, root.join("weather.15m.sh"));
    assert!(
        !root.join("weather.5m.sh.vars.json").exists(),
        "the old sidecar went with it"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("weather.15m.sh.vars.json")).unwrap(),
        "{\"CITY\": \"Berlin\"}\n"
    );
}

/// What a plugin directory holds besides plugins is an asset: a picture a row
/// draws, a document, a lockfile, a helper script. None of them may become a
/// tray item, which is what a wholesale copy of a demo tree showed.
#[test]
fn assets_in_the_plugin_directory_are_not_plugins() {
    let root = common::temp_dir("discovery-assets");
    common::write(&root.join("chart.1m.sh"), "#!/bin/sh\necho chart\n");
    common::write_raw(&root.join("graph.png"), "PNG but not a picture\n");
    // An executable asset is still an asset: the extension and the shebang
    // decide, and neither says plugin.
    common::write(&root.join("live.png"), "PNG but not a picture\n");
    common::write(&root.join("url-links.html"), "<html></html>\n");
    common::write(&root.join("notes.md"), "# notes\n");
    // Written without the executable bit: a file with no extension is a plugin
    // only when it is executable, which is the compiled-plugin case.
    common::write_raw(&root.join("LICENSE"), "MIT\n");
    common::write(&root.join("data.json"), "{}\n");
    common::write(&root.join("quiet.js"), "console.log('no shebang')\n");
    common::write(&root.join("assets/dot.png"), "PNG but not a picture\n");
    common::write(&root.join("tools/add-me.1m.sh"), "#!/bin/sh\necho helper\n");

    let plugins = discover(&root);
    assert_eq!(
        plugins
            .iter()
            .map(|p| p.name().to_string())
            .collect::<Vec<_>>(),
        ["chart"],
        "only the declared plugin is a plugin"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // `auto_chmod` must not touch what discovery did not accept, or the
        // next pass would see an executable file and think again.
        let mode = std::fs::metadata(root.join("graph.png"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0, "an asset stays as it was written");
    }
}

/// The interpreter a script names is the declaration that counts, whatever the
/// extension is — and an interval-only name (`error.1m`) is still a plugin.
#[test]
fn a_shebang_makes_a_file_a_plugin_whatever_its_extension() {
    let root = common::temp_dir("discovery-shebang");
    common::write(
        &root.join("status.py"),
        "#!/usr/bin/env python3\nprint('ok')\n",
    );
    common::write(&root.join("error.1m"), "#!/bin/sh\necho broken\n");
    common::write(&root.join("no-extension"), "#!/bin/sh\necho plain\n");
    common::write(&root.join("quiet.js"), "console.log('no shebang')\n");
    // AppleScript is recognised the same way, by its interpreter line: no
    // macOS-only extension is needed, and a bare `.applescript` file is an asset.
    common::write(
        &root.join("talk.applescript"),
        "#!/usr/bin/osascript\ndisplay dialog\n",
    );
    common::write(&root.join("bare.applescript"), "display dialog\n");

    let names: Vec<_> = discover(&root)
        .into_iter()
        .map(|plugin| plugin.name().to_string())
        .collect();
    assert_eq!(names, ["error", "no-extension", "status", "talk"]);
}

/// A compiled or deliberately unnamed plugin has no extension and no shebang, so
/// the executable bit is the only thing left to go on.
#[cfg(unix)]
#[test]
fn an_executable_file_without_an_extension_is_a_plugin() {
    use std::os::unix::fs::PermissionsExt;
    let root = common::temp_dir("discovery-extensionless");
    common::write_raw(&root.join("compiled"), "\x7fELF not really\n");
    std::fs::set_permissions(
        root.join("compiled"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    common::write_raw(&root.join("notes"), "just text\n");

    let names: Vec<_> = discover(&root)
        .into_iter()
        .map(|plugin| plugin.name().to_string())
        .collect();
    assert_eq!(names, ["compiled"]);
}

/// A shell script that lost its executable bit is still a plugin, and discovery
/// is what makes it runnable.
#[cfg(unix)]
#[test]
fn a_shell_script_without_the_executable_bit_still_loads() {
    use std::os::unix::fs::PermissionsExt;
    let root = common::temp_dir("discovery-not-executable");
    common::write_raw(&root.join("dropped.5m.sh"), "#!/bin/sh\necho dropped\n");
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
    let mode = std::fs::metadata(plugins[0].entry())
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(
        mode & 0o111,
        0,
        "discovery made the accepted plugin runnable"
    );
}

/// The disabled list is the mirror of the same rule: a renamed asset is not a
/// plugin waiting to come back, and a renamed plugin is.
#[test]
fn a_disabled_asset_is_not_listed_as_a_plugin() {
    let root = common::temp_dir("discovery-disabled-assets");
    common::write_raw(&root.join("weather.5m.sh.disabled"), "#!/bin/sh\n");
    common::write_raw(&root.join("notes.md.disabled"), "# notes\n");
    common::write_raw(&root.join("sub/nested.sh.disabled"), "#!/bin/sh\n");
    let config = Config {
        plugin_dirs: vec![root.clone()],
        ..Config::default()
    };
    let names: Vec<_> = plugin::discover_disabled(&config)
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(names, ["weather"]);
}

/// Copy a directory tree, keeping the mode of each file.
fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// The report this rule answers: copying the whole manual demo tree into the
/// plugin folder used to put its pictures, its HTML page and its helper scripts
/// in the tray as failing plugins. Only the demo scripts at the top are plugins;
/// `assets/` (which `images.1m.sh` reads) and `tools/` are assets.
#[test]
fn a_copied_demo_tree_shows_only_its_plugins() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/manual");
    let root = common::temp_dir("discovery-manual-copy");
    copy_tree(&source, &root);

    let names: Vec<String> = discover(&root)
        .into_iter()
        .map(|plugin| plugin.name().to_string())
        .collect();
    assert_eq!(
        names,
        [
            "actions",
            "cron",
            "error",
            "failing",
            "images",
            "overview",
            "params",
            "scheme",
            "stream",
            "styled",
            "variables",
        ]
    );
    // The picture a demo row draws is still readable where it sits.
    assert!(root.join("assets/line-chart.svg").is_file());
}
