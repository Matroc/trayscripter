mod common;

use std::path::Path;

use trayscripter::config::Config;
use trayscripter::plugin::{self, DisabledPlugin};

fn config(roots: &[&Path]) -> Config {
    Config {
        plugin_dirs: roots.iter().map(|root| root.to_path_buf()).collect(),
        ..Config::default()
    }
}

fn names(disabled: &[DisabledPlugin]) -> Vec<String> {
    disabled.iter().map(|entry| entry.name.clone()).collect()
}

#[test]
fn add_copies_into_the_managed_directory() {
    let managed = common::temp_dir("lifecycle-managed");
    let elsewhere = common::temp_dir("lifecycle-source");
    let source = elsewhere.join("new.5m.sh");
    common::write(&source, "#!/bin/sh\necho hi\n");

    let config = config(&[&managed]);
    let target = plugin::add_plugin(&source, &config.plugin_dirs, true).unwrap();
    assert_eq!(target, managed.join("new.5m.sh"));
    assert!(target.is_file());
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "#!/bin/sh\necho hi\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&target).unwrap().permissions().mode() & 0o111;
        assert_ne!(mode, 0, "the copy must be executable");
    }
    let discovered = plugin::discover(&config);
    assert_eq!(discovered.len(), 1);
    assert_eq!(discovered[0].name, "new");
}

#[test]
fn add_never_overwrites_an_existing_name() {
    let managed = common::temp_dir("lifecycle-collision");
    common::write(&managed.join("dup.1m.sh"), "#!/bin/sh\necho one\n");
    let elsewhere = common::temp_dir("lifecycle-collision-source");
    let source = elsewhere.join("dup.1m.sh");
    common::write(&source, "#!/bin/sh\necho two\n");

    let config = config(&[&managed]);
    let error = plugin::add_plugin(&source, &config.plugin_dirs, true).unwrap_err();
    assert!(
        error.to_string().contains("plugin already exists"),
        "{error}"
    );
    assert_eq!(
        std::fs::read_to_string(managed.join("dup.1m.sh")).unwrap(),
        "#!/bin/sh\necho one\n"
    );
}

#[test]
fn add_returns_the_source_when_it_is_already_managed() {
    let managed = common::temp_dir("lifecycle-already-managed");
    let source = managed.join("inside.1m.sh");
    common::write(&source, "#!/bin/sh\necho hi\n");

    let config = config(&[&managed]);
    let target = plugin::add_plugin(&source, &config.plugin_dirs, true).unwrap();
    assert_eq!(target, source.canonicalize().unwrap());
    assert_eq!(std::fs::read_dir(&managed).unwrap().count(), 1);
}

#[test]
fn add_rejects_directories_and_ignored_names() {
    let managed = common::temp_dir("lifecycle-reject");
    let elsewhere = common::temp_dir("lifecycle-reject-source");
    let config = config(&[&managed]);

    let directory = elsewhere.join("bundle.swiftbar");
    std::fs::create_dir_all(&directory).unwrap();
    assert!(plugin::add_plugin(&directory, &config.plugin_dirs, true).is_err());

    for name in ["a.vars.json", "b.off", "c.disabled"] {
        let source = elsewhere.join(name);
        common::write(&source, "#!/bin/sh\n");
        assert!(
            plugin::add_plugin(&source, &config.plugin_dirs, true).is_err(),
            "{name} must be rejected"
        );
    }
}

#[test]
fn disable_and_enable_rename_exactly_one_suffix() {
    let managed = common::temp_dir("lifecycle-disable");
    let file = managed.join("a.1m.sh");
    common::write(&file, "#!/bin/sh\necho A\n");
    let bundle = managed.join("b.2h.swiftbar");
    common::write(&bundle.join("plugin.sh"), "#!/bin/sh\necho B\n");

    let config = config(&[&managed]);
    let disabled_file = plugin::disable_plugin(&file, &config.plugin_dirs).unwrap();
    assert_eq!(disabled_file, managed.join("a.1m.sh.disabled"));
    assert!(!file.exists());
    let disabled_bundle = plugin::disable_plugin(&bundle, &config.plugin_dirs).unwrap();
    assert_eq!(disabled_bundle, managed.join("b.2h.swiftbar.disabled"));

    assert!(plugin::discover(&config).is_empty());
    let mut disabled = plugin::discover_disabled(&config);
    disabled.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(names(&disabled), ["a", "b"]);

    assert_eq!(
        plugin::enable_plugin(&disabled_file, &config.plugin_dirs).unwrap(),
        file
    );
    assert!(file.is_file());
    assert_eq!(
        plugin::enable_plugin(&disabled_bundle, &config.plugin_dirs).unwrap(),
        bundle
    );
    assert_eq!(plugin::discover(&config).len(), 2);
    assert!(plugin::discover_disabled(&config).is_empty());
}

#[test]
fn disable_refuses_an_existing_disabled_target() {
    let managed = common::temp_dir("lifecycle-disable-collision");
    let file = managed.join("a.1m.sh");
    common::write(&file, "#!/bin/sh\n");
    common::write(&managed.join("a.1m.sh.disabled"), "#!/bin/sh\n");

    let config = config(&[&managed]);
    let error = plugin::disable_plugin(&file, &config.plugin_dirs).unwrap_err();
    assert!(error.to_string().contains("already exists"), "{error}");
}

#[test]
fn enable_requires_the_disabled_suffix() {
    let managed = common::temp_dir("lifecycle-enable-suffix");
    let file = managed.join("a.1m.sh");
    common::write(&file, "#!/bin/sh\n");
    let config = config(&[&managed]);
    assert!(plugin::enable_plugin(&file, &config.plugin_dirs).is_err());
}

#[test]
fn remove_deletes_files_and_bundles() {
    let managed = common::temp_dir("lifecycle-remove");
    let file = managed.join("a.1m.sh");
    common::write(&file, "#!/bin/sh\n");
    let bundle = managed.join("b.2h.swiftbar");
    common::write(&bundle.join("plugin.sh"), "#!/bin/sh\n");

    let config = config(&[&managed]);
    plugin::remove_plugin(&file, &config.plugin_dirs).unwrap();
    assert!(!file.exists());
    plugin::remove_plugin(&bundle, &config.plugin_dirs).unwrap();
    assert!(!bundle.exists());
}

#[test]
fn remove_refuses_paths_outside_the_plugin_directories() {
    let managed = common::temp_dir("lifecycle-outside-managed");
    let outside = common::temp_dir("lifecycle-outside");
    let file = outside.join("victim.1m.sh");
    common::write(&file, "#!/bin/sh\n");

    let config = config(&[&managed]);
    let error = plugin::remove_plugin(&file, &config.plugin_dirs).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("refusing to delete outside the plugin directories"),
        "{error}"
    );
    assert!(file.exists());
    assert!(plugin::disable_plugin(&file, &config.plugin_dirs).is_err());
}

#[test]
fn discover_disabled_walks_nested_directories_without_descending() {
    let managed = common::temp_dir("lifecycle-disabled-walk");
    common::write(&managed.join("top.1m.sh.disabled"), "#!/bin/sh\n");
    common::write(&managed.join("nested/deep.5m.sh.disabled"), "#!/bin/sh\n");
    common::write(
        &managed.join("nested/bundle.swiftbar.disabled/plugin.sh"),
        "#!/bin/sh\n",
    );
    common::write(
        &managed.join("nested/ignored.disabled/plugin.sh"),
        "#!/bin/sh\n",
    );
    common::write(
        &managed.join(".swiftbarignore"),
        "nested/ignored.disabled\n",
    );
    common::write(&managed.join("live.1m.sh"), "#!/bin/sh\n");

    let config = config(&[&managed]);
    let disabled = plugin::discover_disabled(&config);
    assert_eq!(names(&disabled), ["bundle", "deep", "top"]);
    assert!(plugin::discover(&config).iter().all(|p| p.name == "live"));
}

#[test]
fn legacy_state_entries_are_migrated_and_the_file_removed() {
    let managed = common::temp_dir("lifecycle-migration");
    let file = managed.join("old.1m.sh");
    common::write(&file, "#!/bin/sh\n");
    let state = managed.join("state.json");
    common::write_raw(
        &state,
        &format!(
            "{{\"disabled\":[\"{}\",\"{}\"]}}",
            file.display(),
            managed.join("missing.1m.sh").display()
        ),
    );

    let config = config(&[&managed]);
    plugin::migrate_legacy_disabled_at(&config, &state);
    assert!(!file.exists());
    assert!(managed.join("old.1m.sh.disabled").exists());
    assert!(!state.exists());
    assert_eq!(names(&plugin::discover_disabled(&config)), ["old"]);
}

#[test]
fn a_second_migration_is_a_no_op() {
    let managed = common::temp_dir("lifecycle-migration-idempotent");
    common::write(&managed.join("a.1m.sh"), "#!/bin/sh\n");
    let state = managed.join("state.json");
    let config = config(&[&managed]);
    plugin::migrate_legacy_disabled_at(&config, &state);
    plugin::migrate_legacy_disabled_at(&config, &state);
    assert!(managed.join("a.1m.sh").exists());
    // A file appearing later is still ignored, because the first start
    // consumed the migration.
    common::write_raw(
        &state,
        &format!(
            "{{\"disabled\":[\"{}\":}}",
            managed.join("a.1m.sh").display()
        )
        .replace("\":}", "\"]}"),
    );
    plugin::migrate_legacy_disabled_at(&config, &state);
    assert!(managed.join("a.1m.sh").exists());
}

#[test]
fn ensure_plugin_dirs_creates_missing_roots_privately() {
    let parent = common::temp_dir("lifecycle-ensure");
    let managed = parent.join("nested").join("Plugins");
    let second = parent.join("other");
    let config = config(&[&managed, &second]);

    assert!(!managed.exists());
    plugin::ensure_plugin_dirs(&config);
    assert!(managed.is_dir());
    assert!(second.is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&managed).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
    }

    // Idempotent: an existing directory is left alone and stays empty.
    plugin::ensure_plugin_dirs(&config);
    assert!(std::fs::read_dir(&managed).unwrap().next().is_none());
}

#[test]
fn a_missing_root_is_empty_rather_than_an_error() {
    let parent = common::temp_dir("lifecycle-missing-root");
    let missing = parent.join("does-not-exist");
    let config = config(&[&missing]);

    assert!(plugin::discover(&config).is_empty());
    assert!(plugin::discover_disabled(&config).is_empty());
    assert!(!missing.exists(), "discovery must not create directories");
}

/// Regression: a plugin is often a symlink into a dotfiles repository, where
/// the target's name carries no interval. Adding it must keep the picked name,
/// otherwise the copy silently loses its refresh timer.
#[cfg(unix)]
#[test]
fn add_keeps_the_picked_name_of_a_symlink() {
    let managed = common::temp_dir("lifecycle-symlink-managed");
    let elsewhere = common::temp_dir("lifecycle-symlink-source");
    let real = elsewhere.join("swiftbar-updates");
    common::write(&real, "#!/bin/sh\necho hi\n");
    let picked = elsewhere.join("dotfiles.30s.sh");
    std::os::unix::fs::symlink(&real, &picked).unwrap();

    let config = config(&[&managed]);
    let target = plugin::add_plugin(&picked, &config.plugin_dirs, true).unwrap();
    assert_eq!(target, managed.join("dotfiles.30s.sh"));
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "#!/bin/sh\necho hi\n"
    );
    let discovered = plugin::discover(&config);
    assert_eq!(discovered.len(), 1);
    assert_eq!(
        discovered[0].interval,
        Some(std::time::Duration::from_secs(30)),
        "the interval must survive the copy"
    );
}

/// Regression: discovery followed directory symlinks without a cycle guard, so
/// a self-referential link made every startup and every 5-second tick recurse
/// until the stack overflowed.
#[cfg(unix)]
#[test]
fn discover_disabled_stops_at_a_symlink_cycle() {
    let root = common::temp_dir("lifecycle-cycle");
    common::write(&root.join("live.1m.sh"), "#!/bin/sh\n");
    common::write(&root.join("off.1m.sh.disabled"), "#!/bin/sh\n");
    std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
    std::os::unix::fs::symlink(&root, root.join("loop2")).unwrap();

    let config = config(&[&root]);
    let disabled = plugin::discover_disabled(&config);
    assert_eq!(names(&disabled), ["off"], "must return, not recurse");
    assert_eq!(plugin::discover(&config).len(), 1);
}

/// Regression: `remove_plugin` accepted paths that escape the plugin root.
/// `..` components and the root itself must be refused, otherwise a request
/// with `<root>/x/..` recursively deleted the root.
#[cfg(unix)]
#[test]
fn removal_refuses_traversal_and_the_root_itself() {
    let root = common::temp_dir("lifecycle-traversal");
    let inside = root.join("nested");
    common::write(&inside.join("keep.1m.sh"), "#!/bin/sh\n");
    let config = config(&[&root]);
    let dirs = &config.plugin_dirs;

    for path in [
        root.join("nested").join(".."),
        root.join("missing").join("..").join(".."),
        root.clone(),
    ] {
        let error = plugin::remove_plugin(&path, dirs).unwrap_err();
        assert!(
            error.to_string().contains("refusing to"),
            "{path:?}: {error}"
        );
        assert!(root.is_dir(), "the root must survive {path:?}");
        assert!(inside.join("keep.1m.sh").is_file());
    }
    assert!(plugin::disable_plugin(&root.join("nested").join(".."), dirs).is_err());
}

/// The marker the one-shot migration writes is derived from the legacy state
/// path, so a re-created `state.json` cannot drive renames again.
#[test]
fn the_legacy_migration_marker_sits_beside_the_state_file() {
    let state = plugin::state_path();
    assert_eq!(
        plugin::migration_marker_path(),
        state.with_file_name("state-migrated")
    );
}

/// Regression: a `state.json` re-created after the migration must not drive
/// renames again, otherwise any plugin could disable its neighbours on the next
/// start.
#[test]
fn the_legacy_migration_runs_once() {
    let managed = common::temp_dir("lifecycle-migration-once");
    let victim = managed.join("victim.1m.sh");
    common::write(&victim, "#!/bin/sh\n");
    let state = managed.join("state.json");
    let contents = format!("{{\"disabled\":[\"{}\"]}}", victim.display());
    common::write_raw(&state, &contents);
    let config = config(&[&managed]);

    // First run consumes the list and leaves the marker.
    plugin::migrate_legacy_disabled_at(&config, &state);
    assert!(!victim.exists());
    assert!(managed.join("victim.1m.sh.disabled").exists());
    assert!(managed.join("state-migrated").exists());

    // A re-created file is ignored.
    common::write(&victim, "#!/bin/sh\n");
    common::write_raw(&state, &contents);
    plugin::migrate_legacy_disabled_at(&config, &state);
    assert!(victim.exists(), "the second run must not rename anything");
    assert!(state.exists(), "the second run must not consume the file");
}

/// Regression: a FIFO or device at `<entry>.vars.json` must be refused before a
/// read, which would block the event loop (FIFO) or read without bound.
#[cfg(unix)]
#[test]
fn non_regular_vars_files_are_refused() {
    use std::os::unix::fs::FileTypeExt;
    let dir = common::temp_dir("lifecycle-fifo-vars");
    let vars = dir.join("p.1m.sh.vars.json");
    let c_path = std::ffi::CString::new(vars.to_string_lossy().as_bytes()).unwrap();
    // A FIFO blocks in `open` without a writer, so it must never be opened.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0);
    assert!(std::fs::symlink_metadata(&vars)
        .unwrap()
        .file_type()
        .is_fifo());
    let error = trayscripter::metadata::read_vars(&vars).unwrap_err();
    assert!(error.contains("not a regular file"), "{error}");
    let _ = std::fs::remove_file(&vars);
}

/// Regression: an oversized `.swiftbarignore` is read up to a cap, and the cut
/// must not leave a partial glob that hides files the author never excluded.
#[test]
fn a_truncated_ignore_file_drops_its_partial_line() {
    const MAX: usize = 64 * 1024;
    let root = common::temp_dir("lifecycle-ignore-truncated");
    common::write(&root.join("visible.1m.sh"), "#!/bin/sh\n");

    // One long comment line, then the cap lands on the first byte of a pattern:
    // the truncated text would parse as `*`.
    let text = format!("{}*.1m.sh\n", "#".repeat(MAX - 1));
    common::write_raw(&root.join(".swiftbarignore"), &text);
    let config = config(&[&root]);
    assert_eq!(
        plugin::discover(&config).len(),
        1,
        "a truncated pattern must not be applied"
    );

    // Same with complete comment lines before the cut.
    let mut text = "#\n".repeat((MAX - 4) / 2);
    while text.len() < MAX - 1 {
        text.push('#');
    }
    text.push_str("*.1m.sh\n");
    common::write_raw(&root.join(".swiftbarignore"), &text);
    assert_eq!(plugin::discover(&config).len(), 1);
}
