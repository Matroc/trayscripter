#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path =
        std::env::temp_dir().join(format!("trayscripter-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

pub fn write_raw(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

pub fn write(path: &Path, content: &str) {
    write_raw(path, content);
    make_executable(path);
}

pub fn make_executable(path: &Path) {
    #[cfg(not(unix))]
    let _ = path;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(path, permissions).unwrap();
    }
}

use std::time::Duration;
use trayscripter::config::Config;
use trayscripter::metadata::Metadata;
use trayscripter::plugin::{self, Plugin};

/// Configuration rooted at one plugin directory.
pub fn config_for(root: &Path) -> Config {
    Config {
        plugin_dirs: vec![root.to_path_buf()],
        ..Config::default()
    }
}

/// Load a plugin fixture from `root`. The file must exist and be executable.
pub fn load(root: &Path, name: &str) -> Plugin {
    plugin::load_one(&root.join(name), &config_for(root)).unwrap()
}

/// A plugin with the given identity, root and interval, and default metadata.
pub fn plugin(id: &Path, name: &str, root: &Path, interval: Option<Duration>) -> Plugin {
    plugin_with(
        &id.to_string_lossy(),
        name,
        root,
        interval,
        Metadata::default(),
    )
}

/// The same, with the metadata a test wants to exercise.
pub fn plugin_with(
    id: &str,
    name: &str,
    root: &Path,
    interval: Option<Duration>,
    metadata: Metadata,
) -> Plugin {
    let entry = PathBuf::from(id);
    let id = trayscripter::plugin::PluginId::from_path(&entry);
    let mut paths = trayscripter::plugin::PluginPaths::new(
        &id,
        entry.clone(),
        entry,
        root.to_path_buf(),
        None,
        &metadata,
    );
    paths.name = name.to_string();
    paths.interval = interval;
    Plugin {
        id,
        paths,
        bundle: None,
        metadata,
    }
}
