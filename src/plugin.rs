use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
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
    /// The path discovery traversed: what the user sees in the UI.
    pub display_path: PathBuf,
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

/// Resolve a configured plugin root for walking. A root that does not exist
/// yet holds no plugins, which is not an error: the default directory is
/// absent until the app creates it.
fn canonical_root(root: &Path) -> Option<PathBuf> {
    match root.canonicalize() {
        Ok(path) => Some(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            log::debug!("plugin directory {} does not exist", root.display());
            None
        }
        Err(e) => {
            log::warn!("plugin directory {}: {e}", root.display());
            None
        }
    }
}

/// Create every configured plugin directory. Called before discovery so the
/// default directory exists instead of being reported as missing.
pub fn ensure_plugin_dirs(config: &Config) {
    for dir in &config.plugin_dirs {
        if dir.is_dir() {
            crate::fsutil::warn_if_not_private(dir);
            continue;
        }
        match crate::fsutil::create_private_dir(dir) {
            Ok(()) => log::info!("created plugin directory {}", dir.display()),
            Err(e) => log::warn!("cannot create plugin directory {}: {e}", dir.display()),
        }
    }
}

/// Deepest directory nesting followed during discovery.
const MAX_WALK_DEPTH: usize = 64;
/// Bytes read from a plugin file to parse its metadata tags. Tags live in the
/// header comments; the rest of the file is never needed.
const MAX_PLUGIN_READ: usize = 256 * 1024;
/// Bound for the small JSON files the app parses (vars, legacy state).
const MAX_JSON_READ: u64 = 1024 * 1024;

/// Read at most `limit` bytes from a file, reporting whether it was cut.
fn read_capped(path: &Path, limit: usize) -> Option<(Vec<u8>, bool)> {
    use std::io::Read;
    // A FIFO would block `open` until a writer appears, and discovery runs on
    // the UI thread; only a regular file is a plugin. The check is on the
    // metadata, before the open, and it follows symlinks like the rest of
    // discovery does.
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        log::warn!("{}: not a regular file; skipped", path.display());
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let length = metadata.len();
    let mut buffer = Vec::new();
    file.take(limit as u64).read_to_end(&mut buffer).ok()?;
    Some((buffer, length as usize > limit))
}

pub fn discover(config: &Config) -> Vec<Plugin> {
    let mut plugins = Vec::new();
    let mut seen = HashSet::new();
    for root in &config.plugin_dirs {
        let root = match canonical_root(root) {
            Some(path) => path,
            None => continue,
        };
        let ignore = load_ignore(&root);
        seen.insert(root.clone());
        let discovery = Discovery {
            root: &root,
            ignore: &ignore,
            config,
            overrides: &crate::config::Overrides::new(&config.overrides),
        };
        walk(&discovery, &root, 0, &mut seen, &mut plugins);
    }
    plugins.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    plugins
}

/// Largest `.swiftbarignore` parsed. It is re-read on every discovery pass, so
/// an oversized file must not allocate every five seconds.
const MAX_IGNORE_BYTES: usize = 64 * 1024;

fn load_ignore(root: &Path) -> Vec<globset::GlobMatcher> {
    let path = root.join(".swiftbarignore");
    let Some((bytes, truncated)) = read_capped(&path, MAX_IGNORE_BYTES) else {
        return Vec::new();
    };
    if truncated {
        log::warn!(
            "{}: larger than {MAX_IGNORE_BYTES} bytes; the rest is ignored",
            path.display()
        );
    }
    let mut text = String::from_utf8_lossy(&bytes).to_string();
    if truncated {
        // A cut pattern is not a pattern: `*.` or `*` would hide files the
        // author never excluded.
        text = match text.rfind('\n') {
            Some(end) => text[..end].to_string(),
            None => String::new(),
        };
    }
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

/// What one discovery pass shares across the whole walk.
struct Discovery<'a> {
    root: &'a Path,
    ignore: &'a [globset::GlobMatcher],
    config: &'a Config,
    overrides: &'a crate::config::Overrides,
}

fn walk(
    discovery: &Discovery<'_>,
    dir: &Path,
    depth: usize,
    seen: &mut HashSet<PathBuf>,
    plugins: &mut Vec<Plugin>,
) {
    let root = discovery.root;
    let ignore = discovery.ignore;
    if depth >= MAX_WALK_DEPTH {
        log::warn!(
            "{}: directory nesting too deep; not descending",
            dir.display()
        );
        return;
    }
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
        if name_str.ends_with(".disabled") {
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
                if let Some(plugin) = load_bundle(&path, discovery) {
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
            walk(discovery, &canonical, depth + 1, seen, plugins);
            continue;
        }
        if name_str.ends_with(".vars.json") || name_str.ends_with(".off") {
            continue;
        }
        // Only a regular file is a plugin. A FIFO would block `open` until a
        // writer appears — discovery runs on the UI thread — a socket never holds
        // output, and a device file has no business here.
        let regular = std::fs::metadata(&path).is_ok_and(|metadata| metadata.is_file());
        if !regular {
            log::warn!("{}: not a regular file; skipped", path.display());
            continue;
        }
        if let Some(plugin) = load_file(&path, discovery) {
            if seen.insert(PathBuf::from(&plugin.id)) {
                plugins.push(plugin);
            }
        }
    }
}

fn load_file(path: &Path, discovery: &Discovery<'_>) -> Option<Plugin> {
    let root = discovery.root;
    let is_symlink = fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    let canonical = path.canonicalize().ok()?;
    if !discovery
        .overrides
        .is_enabled(&canonical, path.strip_prefix(root).unwrap_or(path))
    {
        return None;
    }
    if !is_symlink {
        prepare_executable(&canonical, discovery.config.auto_chmod);
    }
    build_plugin(canonical.clone(), None, root.to_path_buf(), canonical, path)
}

fn load_bundle(path: &Path, discovery: &Discovery<'_>) -> Option<Plugin> {
    let root = discovery.root;
    let canonical = path.canonicalize().ok()?;
    if !discovery
        .overrides
        .is_enabled(&canonical, path.strip_prefix(root).unwrap_or(path))
    {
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
    let is_symlink = fs::symlink_metadata(entry)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    if !is_symlink {
        prepare_executable(entry, discovery.config.auto_chmod);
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
    let script = match read_capped(&entry, MAX_PLUGIN_READ) {
        Some((bytes, truncated)) => {
            if truncated {
                log::warn!(
                    "{}: only the first {MAX_PLUGIN_READ} bytes are read for metadata",
                    entry.display()
                );
            }
            String::from_utf8_lossy(&bytes).to_string()
        }
        None => String::new(),
    };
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
        display_path: display_path.to_path_buf(),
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

/// Marking a plugin executable is a Unix concern: elsewhere the platform
/// decides how a script runs, so the flag is accepted and ignored.
#[cfg(not(unix))]
fn prepare_executable(path: &Path, auto_chmod: bool) {
    let _ = (path, auto_chmod);
}

/// A plugin with default metadata, for tests that only need the identity.
#[cfg(test)]
pub(crate) fn fixture_plugin(id: &str, root: &Path, interval: Option<Duration>) -> Plugin {
    let entry = PathBuf::from(id);
    Plugin {
        id: id.to_string(),
        name: entry
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| id.to_string()),
        entry: entry.clone(),
        display_path: entry,
        bundle: None,
        root: root.to_path_buf(),
        interval,
        metadata: crate::metadata::Metadata::default(),
    }
}

/// Parse the minimum interval from the dot-separated components after the first.
fn interval_from_name(name: &str) -> Option<Duration> {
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

/// The plugin's own source text, for the Source tab.
///
/// Bounded like the metadata read, and only text: a binary plugin has no source
/// to show and is reported instead.
pub fn source_text(path: &Path, limit: usize) -> Result<(String, bool), String> {
    let (bytes, truncated) =
        read_capped(path, limit).ok_or_else(|| format!("cannot read {}", path.display()))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{} is not text", path.display()))?;
    Ok((text, truncated))
}

/// The name and interval a plugin file name carries.
///
/// The schedule reads every interval component in the name; the window edits
/// one name and one interval, so all of them are stripped from the name and the
/// shortest (the one that schedules the plugin) is reported.
pub fn name_parts(display_path: &Path) -> (String, String) {
    let mut file = display_path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    if let Some(stripped) = file.strip_suffix(".disabled") {
        file = stripped.to_string();
    }
    let mut parts: Vec<&str> = file.split('.').collect();
    // The extension is the last component unless that component is an interval
    // (`error.1m` has an interval and no extension).
    if parts.len() > 1 && parse_interval_component(parts[parts.len() - 1]).is_none() {
        parts.pop();
    }
    let mut shortest: Option<Duration> = None;
    while parts.len() > 1 {
        let Some(duration) = parse_interval_component(parts[parts.len() - 1]) else {
            break;
        };
        shortest = Some(match shortest {
            Some(current) => current.min(duration),
            None => duration,
        });
        parts.pop();
    }
    let name = parts.join(".");
    let interval = shortest.map(format_interval_component).unwrap_or_default();
    (name, interval)
}

/// The key a plugin's environment mapping uses: the name part of its file name,
/// without interval components, extension or `.disabled` suffix.
pub fn environment_key(display_path: &Path) -> String {
    name_parts(display_path).0
}

/// The file-name spelling of an interval, as `parse_interval_component` reads it.
fn format_interval_component(duration: Duration) -> String {
    let millis = duration.as_millis().max(1) as u64;
    for (unit, size) in [
        ("d", 86_400_000u64),
        ("h", 3_600_000),
        ("m", 60_000),
        ("s", 1_000),
    ] {
        if millis.is_multiple_of(size) {
            return format!("{}{unit}", millis / size);
        }
    }
    format!("{millis}ms")
}

/// Rename a plugin to a new name, interval and enabled state.
///
/// The file name is the plugin's only storage: its name, its schedule and its
/// `.disabled` suffix all live there, so one rename expresses all three. The
/// extension is kept, and an existing file is never overwritten.
pub fn apply_edit(
    path: &Path,
    name: &str,
    interval: &str,
    enabled: bool,
    plugin_dirs: &[PathBuf],
) -> Result<PathBuf, String> {
    ensure_inside(path, plugin_dirs, "modify").map_err(|e| format!("{e:#}"))?;
    let name = name.trim();
    if name.is_empty()
        || name.starts_with('.')
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
        || name.ends_with(".vars.json")
        || name.ends_with(".off")
        || name.ends_with(".disabled")
    {
        return Err(format!("invalid plugin name {name:?}"));
    }
    let interval = interval.trim();
    if !interval.is_empty() && parse_interval_component(interval).is_none() {
        return Err(format!(
            "invalid interval {interval:?}: use 500ms, 30s, 1m, 1h or 1d"
        ));
    }
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut stem = file.clone();
    if let Some(stripped) = stem.strip_suffix(".disabled") {
        stem = stripped.to_string();
    }
    let extension = match stem.rfind('.') {
        Some(index) if index > 0 && parse_interval_component(&stem[index + 1..]).is_none() => {
            stem[index..].to_string()
        }
        _ => String::new(),
    };
    let mut target_name = if interval.is_empty() {
        format!("{name}{extension}")
    } else {
        format!("{name}.{interval}{extension}")
    };
    if !enabled {
        target_name.push_str(".disabled");
    }
    let target = path.with_file_name(&target_name);
    if target == path {
        return Ok(path.to_path_buf());
    }
    if target.exists() {
        return Err(format!("plugin already exists: {}", target.display()));
    }
    std::fs::rename(path, &target).map_err(|e| {
        format!(
            "cannot rename {} to {}: {e}",
            path.display(),
            target.display()
        )
    })?;
    Ok(target)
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
    let ignore = load_ignore(&root);
    let overrides = crate::config::Overrides::new(&config.overrides);
    let discovery = Discovery {
        root: &root,
        ignore: &ignore,
        config,
        overrides: &overrides,
    };
    if !overrides.is_enabled(&canonical, path.strip_prefix(&root).unwrap_or(path)) {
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
        load_bundle(path, &discovery)
            .ok_or_else(|| anyhow::anyhow!("{}: cannot load bundle", canonical.display()))
    } else {
        load_file(path, &discovery)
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

pub fn load_state_from(path: &Path) -> StateFile {
    let Some((bytes, truncated)) = read_capped(path, MAX_JSON_READ as usize) else {
        return StateFile::default();
    };
    if truncated {
        log::warn!(
            "{}: larger than {MAX_JSON_READ} bytes; ignoring the legacy state file",
            path.display()
        );
        return StateFile::default();
    }
    let text = String::from_utf8_lossy(&bytes).to_string();
    match serde_json::from_str(&text) {
        Ok(state) => state,
        Err(e) => {
            log::warn!("{}: {e}", path.display());
            StateFile::default()
        }
    }
}

/// A plugin file or bundle renamed to `<name>.disabled`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisabledPlugin {
    pub name: String,
    /// The name part of the file name, which is the key its environment
    /// mapping uses.
    pub name_part: String,
    pub path: PathBuf,
}

/// Add a plugin file to the managed plugin directory (the first configured
/// root). A file already inside a configured root is returned unchanged.
pub fn add_plugin(path: &Path, plugin_dirs: &[PathBuf], auto_chmod: bool) -> Result<PathBuf> {
    // Keep the name the user picked: the interval lives in it. Canonicalising
    // first would copy a symlink's target name and silently drop the timer.
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    if file_name.is_empty() {
        bail!("{}: not a plugin path", path.display());
    }
    let source = path
        .canonicalize()
        .with_context(|| format!("cannot resolve {}", path.display()))?;
    if !source.is_file() {
        bail!("{}: not a plugin file", path.display());
    }
    if file_name.ends_with(".vars.json")
        || file_name.ends_with(".off")
        || file_name.ends_with(".disabled")
    {
        bail!("{}: not a plugin file name", path.display());
    }
    if is_inside(&source, plugin_dirs) {
        return Ok(source);
    }
    let target_dir = plugin_dirs
        .first()
        .cloned()
        .unwrap_or_else(crate::platform::default_plugin_dir);
    crate::fsutil::create_private_dir(&target_dir)
        .with_context(|| format!("cannot create {}", target_dir.display()))?;
    let target = target_dir.join(&file_name);
    if target.exists() {
        bail!("plugin already exists: {}", target.display());
    }
    fs::copy(&source, &target)
        .with_context(|| format!("cannot copy {} to {}", source.display(), target.display()))?;
    prepare_executable(&target, auto_chmod);
    Ok(target)
}

/// Delete a plugin file or bundle. Refuses paths outside the configured roots.
pub fn remove_plugin(path: &Path, plugin_dirs: &[PathBuf]) -> Result<()> {
    ensure_inside(path, plugin_dirs, "delete")?;
    let metadata =
        fs::symlink_metadata(path).with_context(|| format!("cannot read {}", path.display()))?;
    if metadata.is_dir() {
        fs::remove_dir_all(path).with_context(|| format!("cannot delete {}", path.display()))?;
    } else {
        fs::remove_file(path).with_context(|| format!("cannot delete {}", path.display()))?;
    }
    Ok(())
}

/// Rename a plugin file or bundle to `<name>.disabled`.
pub fn disable_plugin(path: &Path, plugin_dirs: &[PathBuf]) -> Result<PathBuf> {
    ensure_inside(path, plugin_dirs, "modify")?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    if file_name.is_empty() {
        bail!("{}: not a plugin path", path.display());
    }
    if file_name.ends_with(".disabled") {
        bail!("{} is already disabled", path.display());
    }
    let target = path.with_file_name(format!("{file_name}.disabled"));
    if target.exists() {
        bail!("{} already exists", target.display());
    }
    fs::rename(path, &target)
        .with_context(|| format!("cannot rename {} to {}", path.display(), target.display()))?;
    Ok(target)
}

/// Strip exactly one `.disabled` suffix from a plugin path.
pub fn enable_plugin(path: &Path, plugin_dirs: &[PathBuf]) -> Result<PathBuf> {
    ensure_inside(path, plugin_dirs, "modify")?;
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let Some(stripped) = file_name.strip_suffix(".disabled") else {
        bail!("{} is not disabled", path.display());
    };
    if stripped.is_empty() {
        bail!("{}: not a plugin path", path.display());
    }
    let target = path.with_file_name(stripped);
    if target.exists() {
        bail!("{} already exists", target.display());
    }
    fs::rename(path, &target)
        .with_context(|| format!("cannot rename {} to {}", path.display(), target.display()))?;
    Ok(target)
}

/// True when `path` is inside one of the configured plugin roots.
fn is_inside(path: &Path, plugin_dirs: &[PathBuf]) -> bool {
    plugin_dirs.iter().any(|dir| {
        dir.canonicalize()
            .map(|root| path.starts_with(root))
            .unwrap_or(false)
    })
}

fn ensure_inside(path: &Path, plugin_dirs: &[PathBuf], action: &str) -> Result<()> {
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        bail!(
            "refusing to {action} a path containing '..': {}",
            path.display()
        );
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let canonical_parent = parent
        .canonicalize()
        .with_context(|| format!("cannot resolve {}", parent.display()))?;
    let Some(name) = path.file_name() else {
        bail!("refusing to {action} a directory root: {}", path.display());
    };
    let candidate = canonical_parent.join(name);
    // A configured root itself is not a plugin.
    if is_inside(&candidate, plugin_dirs)
        && !plugin_dirs
            .iter()
            .filter_map(|dir| dir.canonicalize().ok())
            .any(|root| root == candidate)
    {
        return Ok(());
    }
    if action == "delete" {
        bail!(
            "refusing to delete outside the plugin directories: {}",
            path.display()
        );
    }
    bail!(
        "refusing to modify a path outside the plugin directories: {}",
        path.display()
    );
}

/// Disabled plugins: files and bundles renamed with a `.disabled` suffix.
pub fn discover_disabled(config: &Config) -> Vec<DisabledPlugin> {
    let mut disabled = Vec::new();
    let mut visited = HashSet::new();
    for root in &config.plugin_dirs {
        let root = match canonical_root(root) {
            Some(path) => path,
            None => continue,
        };
        visited.insert(root.clone());
        // A nested root is walked too: it has its own `.swiftbarignore`, so the
        // outer pass may have filtered entries it allows. Duplicates are
        // removed below.
        let ignore = load_ignore(&root);
        walk_disabled(&root, &root, &ignore, 0, &mut visited, &mut disabled);
    }
    let mut seen_paths = HashSet::new();
    disabled.retain(|entry| seen_paths.insert(entry.path.clone()));
    disabled.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    disabled
}

/// Walking follows symlinks, so visited canonical directories and a depth cap
/// stop a directory loop from recursing until the stack overflows.
fn walk_disabled(
    root: &Path,
    dir: &Path,
    ignore: &[globset::GlobMatcher],
    depth: usize,
    visited: &mut HashSet<PathBuf>,
    disabled: &mut Vec<DisabledPlugin>,
) {
    if depth >= MAX_WALK_DEPTH {
        log::warn!(
            "{}: directory nesting too deep; not descending",
            dir.display()
        );
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        log::warn!("cannot read directory {}", dir.display());
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name());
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
        if let Some(stripped) = name_str.strip_suffix(".disabled") {
            let name = stripped.split('.').next().unwrap_or_default().to_string();
            let name_part = environment_key(&path);
            disabled.push(DisabledPlugin {
                name,
                name_part,
                path,
            });
            continue;
        }
        if path.is_dir() {
            if let Ok(canonical) = path.canonicalize() {
                if visited.insert(canonical.clone()) {
                    walk_disabled(root, &canonical, ignore, depth + 1, visited, disabled);
                }
            }
        }
    }
}

/// Marker written once the legacy state file has been consumed, so a file
/// re-created later cannot drive renames again.
pub fn migration_marker_path() -> PathBuf {
    state_path().with_file_name("state-migrated")
}

/// Rename plugins recorded as disabled in a legacy `state.json`, then remove
/// the file.
pub fn migrate_legacy_disabled(config: &Config) {
    migrate_legacy_disabled_at(config, &state_path());
}

/// Migration with an explicit state-file path, for tests. Runs once: the marker
/// beside the state file records that the legacy list has been consumed, so a
/// re-created file cannot rename plugins again.
pub fn migrate_legacy_disabled_at(config: &Config, path: &Path) {
    let marker = path.with_file_name("state-migrated");

    if marker.exists() {
        return;
    }
    if !path.exists() {
        // Nothing to migrate, but the list is consumed from here on: a file
        // re-created later must not rename plugins.
        if let Err(e) = crate::fsutil::write_private(&marker, b"migrated\n") {
            log::warn!("cannot write {}: {e}", marker.display());
        }
        return;
    }
    let state = load_state_from(path);
    for id in &state.disabled {
        let candidate = PathBuf::from(id);
        if !candidate.exists() {
            log::warn!("disabled plugin {id} no longer exists; dropping the entry");
            continue;
        }
        match disable_plugin(&candidate, &config.plugin_dirs) {
            Ok(target) => log::info!(
                "migrated disabled plugin {} to {}",
                candidate.display(),
                target.display()
            ),
            Err(e) => log::warn!("cannot migrate disabled plugin {id}: {e}"),
        }
    }
    match fs::remove_file(path) {
        Ok(()) => log::info!("removed legacy state file {}", path.display()),
        Err(e) => log::warn!("cannot remove {}: {e}", path.display()),
    }
    if let Err(e) = crate::fsutil::write_private(&marker, b"migrated\n") {
        log::warn!("cannot write {}: {e}", marker.display());
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Errors already reported, so a malformed vars file is not re-logged on every
/// snapshot and menu build.
static VARS_ERRORS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// Log an unrecoverable vars-file error once per plugin and message.
fn warn_vars_error_once(plugin: &Plugin, message: &str) {
    let key = format!("{}\u{0}{message}", plugin.id);
    let first = VARS_ERRORS
        .lock()
        .map(|mut seen| seen.insert(key))
        .unwrap_or(true);
    if first {
        log::warn!("{message}");
    }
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
        Err(e) => warn_vars_error_once(plugin, &e),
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

    /// The file name is the plugin's only storage: the window edits the name
    /// and the interval, and a save renames the file to both plus its state.
    #[test]
    fn a_file_name_round_trips_through_its_name_and_interval() {
        let parts = |name: &str| name_parts(Path::new(name));
        assert_eq!(parts("/p/error.1m.sh"), ("error".into(), "1m".into()));
        assert_eq!(parts("/p/vars.sh"), ("vars".into(), "".into()));
        assert_eq!(parts("/p/a.1m.30s.sh"), ("a".into(), "30s".into()));
        assert_eq!(
            parts("/p/demo.1h.sh.disabled"),
            ("demo".into(), "1h".into())
        );

        let dir = std::env::temp_dir().join(format!("trayscripter-edit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("demo.1m.sh");
        std::fs::write(&path, "#!/bin/sh\necho hi\n").unwrap();

        let roots = vec![dir.clone()];
        let target = apply_edit(&path, "renamed", "5m", false, &roots).expect("a rename");
        assert_eq!(target, dir.join("renamed.5m.sh.disabled"));
        assert!(target.exists());
        assert!(!path.exists());

        // Back to enabled with no interval.
        let back = apply_edit(&target, "renamed", "", true, &roots).expect("a second rename");
        assert_eq!(back, dir.join("renamed.sh"));
        assert!(back.exists());

        // A name or interval that is not one is refused, and nothing moves.
        assert!(apply_edit(&back, "../x", "", true, &roots).is_err());
        assert!(apply_edit(&back, "x", "soon", true, &roots).is_err());
        assert!(back.exists());

        // An existing target is never overwritten.
        std::fs::write(dir.join("taken.sh"), "x").unwrap();
        assert!(apply_edit(&back, "taken", "", true, &roots).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("taken.sh")).unwrap(), "x");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fnv_hash_is_stable() {
        assert_eq!(fnv1a64(b"abc"), 0xe71fa2190541574b);
    }
}
