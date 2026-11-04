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
fn discovers_files_bundles_and_nested_dirs() {
    let root = common::temp_dir("discovery-basic");
    common::write(&root.join("a.1m.sh"), "#!/bin/sh\necho A\n");
    common::write(&root.join("b.10s.sh"), "#!/bin/sh\necho B\n");
    common::write(&root.join("c.2h.swiftbar/plugin.sh"), "#!/bin/sh\necho C\n");
    common::write(&root.join("sub/g.5m.sh"), "#!/bin/sh\necho G\n");
    common::write(&root.join("d.off"), "#!/bin/sh\necho D\n");
    common::write(&root.join("e.disabled"), "#!/bin/sh\necho E\n");
    common::write(&root.join("f.vars.json"), "{}");
    common::write(&root.join(".hidden.sh"), "#!/bin/sh\necho H\n");

    let plugins = discover(&root);
    let names: Vec<_> = plugins.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c", "g"]);
    assert!(plugins.iter().all(|p| !p.id.ends_with(".off")));
    assert_eq!(
        plugins[0].interval,
        Some(std::time::Duration::from_secs(60))
    );
    assert_eq!(
        plugins[1].interval,
        Some(std::time::Duration::from_secs(10))
    );
    assert_eq!(
        plugins[2].interval,
        Some(std::time::Duration::from_secs(7200))
    );
    assert!(plugins[2].bundle.is_some());
    assert!(plugins[2].entry.ends_with("plugin.sh"));
}

#[test]
fn no_interval_means_no_scheduled_run() {
    let root = common::temp_dir("discovery-no-interval");
    common::write(&root.join("plain.sh"), "#!/bin/sh\necho P\n");
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].interval, None);
}

#[test]
fn swiftbarignore_skips_patterns_and_subtrees() {
    let root = common::temp_dir("discovery-ignore");
    common::write(&root.join("keep.1m.sh"), "#!/bin/sh\necho K\n");
    common::write(&root.join("skip.1m.sh"), "#!/bin/sh\necho S\n");
    common::write(&root.join("sub/inner.sh"), "#!/bin/sh\necho I\n");
    common::write(&root.join(".swiftbarignore"), "skip.1m.sh\nsub/*\n");
    let plugins = discover(&root);
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins[0].name, "keep");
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
    assert_eq!(plugins[0].name, "a");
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
    let names: Vec<_> = discover(&root).into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["alpha", "Zed"]);
}
