use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::metadata::{self, Metadata};

#[derive(Debug, Clone)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub entry: PathBuf,
    pub bundle: Option<PathBuf>,
    pub root: PathBuf,
    pub interval: Option<Duration>,
    pub metadata: Metadata,
}

impl Plugin {
    pub fn vars_path(&self) -> PathBuf {
        metadata::variables_path(&self.entry, self.bundle.as_deref())
    }

    pub fn working_dir(&self) -> &Path {
        self.bundle
            .as_deref()
            .unwrap_or_else(|| self.entry.parent().unwrap_or_else(|| Path::new(".")))
    }

    pub fn fnv8(&self) -> String {
        format!("{:08x}", fnv1a64(self.id.as_bytes()) as u32)
    }
}

pub fn discover(config: &Config) -> Vec<Plugin> {
    let mut plugins = Vec::new();
    let mut seen = HashSet::new();
    for root in &config.plugin_dirs {
        let root = match root.canonicalize() {
            Ok(path) => path,
            Err(e) => {
                log::warn!("plugin directory {}: {e}", root.display());
                continue;
            }
        };
        let ignore = load_ignore(&root);
        seen.insert(root.clone());
        walk(&root, &root, &ignore, config, &mut seen, &mut plugins);
    }
    plugins.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    plugins
}

fn load_ignore(root: &Path) -> Vec<globset::GlobMatcher> {
    let path = root.join(".swiftbarignore");
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| match globset::Glob::new(line) {
            Ok(glob) => Some(glob.compile_matcher()),
            Err(e) => {
                log::warn!("invalid .swiftbarignore pattern {line:?}: {e}");
                None
            }
        })
        .collect()
}

fn walk(
    root: &Path,
    dir: &Path,
    ignore: &[globset::GlobMatcher],
    config: &Config,
    seen: &mut HashSet<PathBuf>,
    plugins: &mut Vec<Plugin>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        log::warn!("cannot read directory {}", dir.display());
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let relative_match = relative.to_string_lossy().replace('\\', "/");
        if ignore.iter().any(|glob| glob.is_match(&relative_match)) {
            continue;
        }
        let is_dir = path.is_dir();
        if is_dir {
            if name_str.ends_with(".swiftbar") {
                if let Some(plugin) = load_bundle(&path, root, config) {
                    if seen.insert(PathBuf::from(&plugin.id)) {
                        plugins.push(plugin);
                    }
                }
                continue;
            }
            let canonical = match path.canonicalize() {
                Ok(path) => path,
                Err(e) => {
                    log::warn!("cannot resolve {}: {e}", path.display());
                    continue;
                }
            };
            if !seen.insert(canonical.clone()) {
                continue;
            }
            walk(root, &canonical, ignore, config, seen, plugins);
            continue;
        }
        if name_str.ends_with(".vars.json")
            || name_str.ends_with(".off")
            || name_str.ends_with(".disabled")
        {
            continue;
        }
        if let Some(plugin) = load_file(&path, root, config) {
            if seen.insert(PathBuf::from(&plugin.id)) {
                plugins.push(plugin);
            }
        }
    }
}

fn load_file(path: &Path, root: &Path, config: &Config) -> Option<Plugin> {
    let is_symlink = fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    let canonical = path.canonicalize().ok()?;
    if !config.is_enabled(&canonical, path.strip_prefix(root).unwrap_or(path)) {
        return None;
    }
    #[cfg(unix)]
    if !is_symlink {
        prepare_executable(&canonical, config.auto_chmod);
    }
    #[cfg(not(unix))]
    let _ = is_symlink;
    build_plugin(canonical.clone(), None, root.to_path_buf(), canonical, path)
}

fn load_bundle(path: &Path, root: &Path, config: &Config) -> Option<Plugin> {
    let canonical = path.canonicalize().ok()?;
    if !config.is_enabled(&canonical, path.strip_prefix(root).unwrap_or(path)) {
        return None;
    }
    let mut candidates: Vec<PathBuf> = fs::read_dir(&canonical)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with('.') && n.starts_with("plugin.") && p.is_file())
        })
        .collect();
    candidates.sort();
    let Some(entry) = candidates.first() else {
        log::warn!("{}: bundle has no plugin.* entry", canonical.display());
        return None;
    };
    #[cfg(unix)]
    {
        let is_symlink = fs::symlink_metadata(entry)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false);
        if !is_symlink {
            prepare_executable(entry, config.auto_chmod);
        }
    }
    build_plugin(
        canonical.clone(),
        Some(canonical),
        root.to_path_buf(),
        entry.clone(),
        path,
    )
}

fn build_plugin(
    id_path: PathBuf,
    bundle: Option<PathBuf>,
    root: PathBuf,
    entry: PathBuf,
    display_path: &Path,
) -> Option<Plugin> {
    let script = fs::read(&entry)
        .map(|bytes| String::from_utf8_lossy(&bytes).to_string())
        .unwrap_or_default();
    let metadata = metadata::parse(&script);
    let name = display_path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .split('.')
        .next()
        .unwrap_or_default()
        .to_string();
    let interval = interval_from_name(&display_path.file_name()?.to_string_lossy());
    Some(Plugin {
        id: id_path.to_string_lossy().to_string(),
        name,
        entry,
        bundle,
        root,
        interval,
        metadata,
    })
}

#[cfg(unix)]
fn prepare_executable(path: &Path, auto_chmod: bool) {
    use std::os::unix::fs::PermissionsExt;
    if !auto_chmod {
        return;
    }
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return;
    };
    if metadata.file_type().is_symlink() {
        return;
    }
    if metadata.permissions().mode() & 0o111 != 0 {
        return;
    }
    let mut permissions = metadata.permissions();
    permissions.set_mode(0o755);
    if let Err(e) = fs::set_permissions(path, permissions) {
        log::warn!("cannot make {} executable: {e}", path.display());
    }
}

/// Parse the minimum interval from the dot-separated components after the first.
pub fn interval_from_name(name: &str) -> Option<Duration> {
    let mut minimum: Option<Duration> = None;
    for component in name.split('.').skip(1) {
        let Some(duration) = parse_interval_component(component) else {
            continue;
        };
        minimum = Some(match minimum {
            Some(current) => current.min(duration),
            None => duration,
        });
    }
    minimum
}

fn parse_interval_component(component: &str) -> Option<Duration> {
    let split = component
        .char_indices()
        .find(|(_, c)| !c.is_ascii_digit())
        .map(|(i, _)| i)?;
    let (number, unit) = component.split_at(split);
    let value: u64 = number.parse().ok()?;
    if value == 0 {
        return None;
    }
    let millis = match unit {
        "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return None,
    };
    value.checked_mul(millis).map(Duration::from_millis)
}

/// Load a single plugin path for one-shot CLI commands.
pub fn load_one(path: &Path, config: &Config) -> Result<Plugin> {
    let canonical = path
        .canonicalize()
        .with_context(|| format!("cannot resolve plugin path {}", path.display()))?;
    let metadata = fs::metadata(&canonical)
        .with_context(|| format!("cannot read plugin {}", canonical.display()))?;
    let root = path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    if !config.is_enabled(&canonical, path.strip_prefix(&root).unwrap_or(path)) {
        bail!("{}: disabled by configuration override", path.display());
    }
    if metadata.is_dir() {
        if !canonical
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".swiftbar"))
        {
            bail!("{}: not a .swiftbar bundle", canonical.display());
        }
        load_bundle(path, &root, config)
            .ok_or_else(|| anyhow::anyhow!("{}: cannot load bundle", canonical.display()))
    } else {
        load_file(path, &root, config)
            .ok_or_else(|| anyhow::anyhow!("{}: cannot load plugin", canonical.display()))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct StateFile {
    #[serde(default)]
    pub disabled: Vec<String>,
}

pub fn state_path() -> PathBuf {
    crate::platform::data_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("state.json")
}

pub fn load_state() -> StateFile {
    load_state_from(&state_path())
}

pub fn load_state_from(path: &Path) -> StateFile {
    let Ok(text) = fs::read_to_string(path) else {
        return StateFile::default();
    };
    match serde_json::from_str(&text) {
        Ok(state) => state,
        Err(e) => {
            log::warn!("{}: {e}", path.display());
            StateFile::default()
        }
    }
}

pub fn save_state(state: &StateFile) -> Result<()> {
    save_state_to(state, &state_path())
}

pub fn save_state_to(state: &StateFile, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        crate::fsutil::create_private_dir(parent)
            .with_context(|| format!("{}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(state)?;
    let tmp = path.with_file_name(".state.json.tmp");
    crate::fsutil::write_private(&tmp, text.as_bytes())
        .with_context(|| format!("{}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("{}", path.display()))
}

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Effective variables: metadata/environment defaults, then vars-file values.
pub fn effective_variables(plugin: &Plugin) -> BTreeMap<String, String> {
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    if !plugin.metadata.environment.is_empty() {
        values.extend(plugin.metadata.environment.clone());
    }
    for variable in &plugin.metadata.variables {
        values
            .entry(variable.name.clone())
            .or_insert_with(|| variable.default.clone());
    }
    match metadata::read_vars(&plugin.vars_path()) {
        Ok(map) => values.extend(metadata::vars_as_strings(&map)),
        Err(e) => log::warn!("{e}"),
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_take_the_minimum() {
        assert_eq!(interval_from_name("a.1m.sh"), Some(Duration::from_secs(60)));
        assert_eq!(
            interval_from_name("a.10s.5m.sh"),
            Some(Duration::from_secs(10))
        );
        assert_eq!(interval_from_name("a.sh"), None);
        assert_eq!(interval_from_name("a.0s.sh"), None);
        assert_eq!(
            interval_from_name("a.2h.swiftbar"),
            Some(Duration::from_secs(7200))
        );
    }

    #[test]
    fn fnv_hash_is_stable() {
        assert_eq!(fnv1a64(b"abc"), 0xe71fa2190541574b);
    }
}
