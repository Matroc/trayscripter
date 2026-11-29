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

/// A private home for one test: `HOME` and every XDG variable point inside it,
/// so the binary writes nothing into the developer's own home.
pub fn private_home(name: &str) -> PathBuf {
    let root = temp_dir(name);
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    home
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

/// The address of a private session bus started for this test binary, also
/// exported as `DBUS_SESSION_BUS_ADDRESS`.
///
/// A real `dbus-daemon`, so a test does not depend on whatever bus the machine
/// running the suite happens to have. A distribution daemon reads
/// `/etc/dbus-1/session.conf` for `--session`; a build with no sysconfdir — the
/// Nix package — has no such file, so the `session.conf` beside the binary is
/// named instead. The two are alternatives: a daemon given both refuses.
pub fn session_bus_address() -> String {
    let output = start_bus(None).expect("dbus-daemon must run for this test");
    let output = if output.status.success() {
        output
    } else {
        let config = session_config().expect("dbus-daemon ships session.conf");
        start_bus(Some(&config)).expect("dbus-daemon must run for this test")
    };
    let address = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_else(|| {
            panic!(
                "dbus-daemon prints an address; it said: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )
        })
        .trim()
        .to_string();
    // Safety: written before any test thread calls into the notifier and never
    // changed afterwards.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", &address) };
    address
}

/// One attempt at a private session bus, printing its address and pid.
fn start_bus(config: Option<&Path>) -> std::io::Result<std::process::Output> {
    let mut command = std::process::Command::new("dbus-daemon");
    match config {
        Some(config) => command.arg(format!("--config-file={}", config.display())),
        None => command.arg("--session"),
    };
    command
        .args(["--fork", "--print-address=1", "--print-pid=1"])
        .output()
}

/// `<prefix>/bin/dbus-daemon` ships `<prefix>/share/dbus-1/session.conf`.
fn session_config() -> Option<PathBuf> {
    let found = std::process::Command::new("sh")
        .args(["-c", "command -v dbus-daemon"])
        .output()
        .ok()?;
    if !found.status.success() {
        return None;
    }
    let binary = PathBuf::from(String::from_utf8_lossy(&found.stdout).trim().to_string());
    let prefix = binary.parent()?.parent()?;
    let config = prefix.join("share/dbus-1/session.conf");
    config.is_file().then_some(config)
}
