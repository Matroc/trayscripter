use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::metadata::{self, Metadata};

pub mod id;
pub mod paths;

pub use id::PluginId;
pub use paths::PluginPaths;

#[derive(Debug, Clone)]
pub struct Plugin {
    pub id: PluginId,
    /// Every path and name part this plugin has, derived once at discovery.
    pub paths: PluginPaths,
    pub bundle: Option<PathBuf>,
    pub metadata: Metadata,
}

impl Plugin {
    /// The name a user knows the plugin by. A read view of [`PluginPaths`], so
    /// a caller cannot hold a second copy that drifts.
    pub fn name(&self) -> &str {
        &self.paths.name
    }

    pub fn entry(&self) -> &Path {
        &self.paths.entry
    }

    pub fn display_path(&self) -> &Path {
        &self.paths.display
    }

    pub fn root(&self) -> &Path {
        &self.paths.root
    }

    pub fn interval(&self) -> Option<Duration> {
        self.paths.interval
    }

    pub fn working_dir(&self) -> &Path {
        self.bundle
            .as_deref()
            .unwrap_or_else(|| self.paths.entry.parent().unwrap_or_else(|| Path::new(".")))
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

/// The extension a plugin may carry instead of declaring itself with a shebang.
///
/// Anything else in a plugin directory is an asset: a picture a row draws, a
/// document, a lockfile. The list is one entry on purpose — every other
/// language declares its interpreter in a shebang, which is also what makes it
/// runnable, and a longer list adds nothing but false positives (`graph.js`,
/// `notes.md`). AppleScript is no exception: an `osascript` script starts with
/// `#!/usr/bin/osascript` and is found that way, so no macOS-only extension is
/// needed to recognise it.
const PLUGIN_EXTENSIONS: &[&str] = &["sh"];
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

/// The bytes read from a file to see whether it starts with `#!`.
const SHEBANG_BYTES: u64 = 3;

/// Whether `contents` starts with a shebang, so its first line names the
/// interpreter that runs it.
///
/// Three bytes, not a line: what a plugin's first line says is read where it is
/// needed (`runner.rs`), and discovery only has to tell a script from a PNG.
fn has_shebang(contents: &Path) -> bool {
    use std::io::Read;
    let Ok(file) = fs::File::open(contents) else {
        return false;
    };
    let mut head = Vec::new();
    if file.take(SHEBANG_BYTES).read_to_end(&mut head).is_err() {
        return false;
    }
    head.starts_with(b"#!")
}

/// Whether `path` carries an executable bit, which is what a plugin with no
/// extension has to rely on. Windows has no such bit, so nothing is inferred
/// there.
#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    let _ = path;
    false
}

/// The extension of `name`, lower-cased.
fn extension_of(name: &Path) -> Option<String> {
    name.extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .filter(|extension| !extension.is_empty())
}

/// Whether a file with the name `name` and the contents at `contents` is a
/// plugin rather than an asset.
///
/// Three declarations count, and they are the ones a host can act on: a shell
/// or AppleScript extension, a shebang naming the interpreter, and — for a
/// compiled plugin or one named without an extension — the executable bit.
/// `name` and `contents` differ only for a `.disabled` file, whose real name is
/// the stripped one.
fn is_plugin_file(name: &Path, contents: &Path) -> bool {
    match extension_of(name) {
        Some(extension) => PLUGIN_EXTENSIONS.contains(&extension.as_str()) || has_shebang(contents),
        None => has_shebang(contents) || is_executable(contents),
    }
}

/// Whether an install would be discovered, from the name and bytes that are not
/// on disk yet.
///
/// The same rule as `is_plugin_file`, with one difference: the installer always
/// writes an executable file, so a name without an extension is accepted here
/// where discovery would have to read the bit.
pub fn staged_is_plugin(name: &str, bytes: &[u8]) -> bool {
    match extension_of(Path::new(name)) {
        Some(extension) => {
            PLUGIN_EXTENSIONS.contains(&extension.as_str()) || bytes.starts_with(b"#!")
        }
        None => true,
    }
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
        scan_root(&discovery, &root, &mut seen, &mut plugins);
    }
    plugins.sort_by(|a, b| {
        a.name()
            .to_lowercase()
            .cmp(&b.name().to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    plugins
}

/// Largest `.swiftbarignore` parsed. It is re-read on every discovery pass, so
/// an oversized file must not allocate every five seconds.
const MAX_IGNORE_BYTES: usize = 64 * 1024;

fn load_ignore(root: &Path) -> Vec<crate::glob::Glob> {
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
        .filter_map(|line| match crate::glob::Glob::new(line) {
            Ok(glob) => Some(glob),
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
    ignore: &'a [crate::glob::Glob],
    config: &'a Config,
    overrides: &'a crate::config::Overrides,
}

/// Scan one plugin directory.
///
/// The directory holds plugins and nothing else: a package directory (one with
/// `plugin.*`) is a plugin, a file whose name declares it (see
/// `is_plugin_file`) is a plugin, and everything else — a picture a row draws, a
/// helper script, a folder of assets, a document — is left alone. Walking into
/// plain directories is what turned an `assets/` folder and a `tools/` folder
/// into a tray full of failing items, and no reference host scans deeper than
/// the folder it was pointed at.
fn scan_root(
    discovery: &Discovery<'_>,
    root: &Path,
    seen: &mut HashSet<PathBuf>,
    plugins: &mut Vec<Plugin>,
) {
    let Ok(entries) = fs::read_dir(root) else {
        log::warn!("cannot read directory {}", root.display());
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
        if name_str.ends_with(".disabled") {
            continue;
        }
        let path = entry.path();
        let relative_match = name_str.replace('\\', "/");
        if discovery
            .ignore
            .iter()
            .any(|glob| glob.is_match_str(&relative_match))
        {
            continue;
        }
        if path.is_dir() {
            if name_str.ends_with(".swiftbar") || is_bundle_dir(&path) {
                if let Some(plugin) = load_bundle(&path, discovery) {
                    if seen.insert(PathBuf::from(plugin.id.as_str())) {
                        plugins.push(plugin);
                    }
                }
            } else {
                log::debug!(
                    "{}: a directory without a plugin.* entry; kept as assets",
                    path.display()
                );
            }
            continue;
        }
        if name_str.ends_with(".vars.json") || name_str.ends_with(".off") {
            continue;
        }
        // A FIFO would block `open` until a writer appears — discovery runs on
        // the UI thread — a socket never holds output, and a device file has no
        // business here. `is_file` follows symlinks, as discovery does.
        if !path.is_file() {
            log::warn!("{}: not a regular file; skipped", path.display());
            continue;
        }
        if !is_plugin_file(&path, &path) {
            log::debug!(
                "{}: not a plugin; kept as an asset outside the tray",
                path.display()
            );
            continue;
        }
        if let Some(plugin) = load_file(&path, discovery) {
            if seen.insert(PathBuf::from(plugin.id.as_str())) {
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
    let Some(entry) = bundle_entry(&canonical) else {
        log::warn!("{}: bundle has no plugin.* entry", canonical.display());
        return None;
    };
    let is_symlink = fs::symlink_metadata(&entry)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false);
    if !is_symlink {
        prepare_executable(&entry, discovery.config.auto_chmod);
    }
    build_plugin(
        canonical.clone(),
        Some(canonical),
        root.to_path_buf(),
        entry,
        path,
    )
}

/// The script a package directory runs: its lexicographically first non-hidden
/// `plugin.*` regular file.
pub(crate) fn bundle_entry(dir: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| !name.starts_with('.') && name.starts_with("plugin."))
                && path.is_file()
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

/// Whether `path` is a package directory: a directory holding a `plugin.*`
/// entry. The `.swiftbar` suffix is optional, so a directory SwiftBar would
/// call a package is one here with or without it.
pub(crate) fn is_bundle_dir(path: &Path) -> bool {
    path.is_dir() && bundle_entry(path).is_some()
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
    let id = PluginId::from_path(&id_path);
    let paths = PluginPaths::new(
        &id,
        entry,
        display_path.to_path_buf(),
        root,
        bundle.as_deref(),
        &metadata,
    );
    Some(Plugin {
        id,
        paths,
        bundle,
        metadata,
    })
}

#[cfg(unix)]
pub(crate) fn prepare_executable(path: &Path, auto_chmod: bool) {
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
pub(crate) fn prepare_executable(path: &Path, auto_chmod: bool) {
    let _ = (path, auto_chmod);
}

/// A plugin with default metadata, for tests that only need the identity.
#[cfg(test)]
pub(crate) fn fixture_plugin(id: &str, root: &Path, interval: Option<Duration>) -> Plugin {
    let entry = PathBuf::from(id);
    let id = PluginId::from_path(&entry);
    let metadata = crate::metadata::Metadata::default();
    let mut paths = PluginPaths::new(
        &id,
        entry.clone(),
        entry,
        root.to_path_buf(),
        None,
        &metadata,
    );
    paths.interval = interval;
    Plugin {
        id,
        paths,
        bundle: None,
        metadata,
    }
}

/// Parse the minimum interval from the dot-separated components after the first.
pub(crate) fn interval_from_name(name: &str) -> Option<Duration> {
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

/// Why a plugin's file could not be read, renamed, or shown as source.
///
/// One variant per sentence the settings page shows; the text is unchanged.
#[derive(Debug)]
pub enum PluginError {
    /// The file could not be read at all.
    Read {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    /// The file is not text, so there is no source to show.
    NotText(std::path::PathBuf),
    /// A name the edit form offered is not a file name.
    InvalidName(String),
    /// An interval the edit form offered is not one of the accepted spellings.
    InvalidInterval(String),
    /// A plugin with that name is already there.
    Exists(std::path::PathBuf),
    /// The rename itself failed.
    Rename(String),
}

impl std::fmt::Display for PluginError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::NotText(path) => write!(f, "{} is not text", path.display()),
            Self::InvalidName(name) => write!(f, "invalid plugin name {name:?}"),
            Self::InvalidInterval(interval) => write!(
                f,
                "invalid interval {interval:?}: use 500ms, 30s, 1m, 1h or 1d"
            ),
            Self::Exists(path) => write!(f, "plugin already exists: {}", path.display()),
            Self::Rename(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for PluginError {}

/// The plugin's own source text, for the Source tab.
///
/// Bounded like the metadata read, and only text: a binary plugin has no source
/// to show and is reported instead.
pub fn source_text(path: &Path, limit: usize) -> Result<(String, bool), PluginError> {
    let (bytes, truncated) = read_capped(path, limit).ok_or_else(|| PluginError::Read {
        path: path.to_path_buf(),
        source: std::io::Error::other("no readable bytes"),
    })?;
    let text = String::from_utf8(bytes).map_err(|_| PluginError::NotText(path.to_path_buf()))?;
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
/// The directory name a package carries: the name, its interval, an optional
/// `.swiftbar` suffix, and `.disabled` when it is switched off.
fn package_name(name: &str, interval: &str, swiftbar: bool, enabled: bool) -> String {
    let mut target = name.to_string();
    if !interval.is_empty() {
        target.push('.');
        target.push_str(interval);
    }
    if swiftbar {
        target.push_str(".swiftbar");
    }
    if !enabled {
        target.push_str(".disabled");
    }
    target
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
) -> Result<PathBuf, PluginError> {
    ensure_inside(path, plugin_dirs, "modify")
        .map_err(|e| PluginError::Rename(format!("{e:#}")))?;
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
        return Err(PluginError::InvalidName(name.to_string()));
    }
    let interval = interval.trim();
    if !interval.is_empty() && parse_interval_component(interval).is_none() {
        return Err(PluginError::InvalidInterval(interval.to_string()));
    }
    let file = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut stem = file.clone();
    if let Some(stripped) = stem.strip_suffix(".disabled") {
        stem = stripped.to_string();
    }
    let target_name = if path.is_dir() {
        // A package's name is its directory name: the interval lives in the
        // name, and the `.swiftbar` suffix stays only where it already was.
        package_name(name, interval, stem.ends_with(".swiftbar"), enabled)
    } else {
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
        target_name
    };
    let target = path.with_file_name(&target_name);
    if target == path {
        return Ok(path.to_path_buf());
    }
    if target.exists() {
        return Err(PluginError::Exists(target.clone()));
    }
    // The variables file is derived from the name, so it has to move with it:
    // leaving it behind silently loses the values the reader saved.
    let old_vars = crate::metadata::variables_path(path, None);
    let new_vars = crate::metadata::variables_path(&target, None);
    let moved_vars = if old_vars.is_file() && old_vars != new_vars {
        if new_vars.exists() {
            return Err(PluginError::Exists(new_vars));
        }
        std::fs::rename(&old_vars, &new_vars).map_err(|e| {
            PluginError::Rename(format!(
                "cannot rename {} to {}: {e}",
                old_vars.display(),
                new_vars.display()
            ))
        })?;
        true
    } else {
        false
    };
    if let Err(e) = std::fs::rename(path, &target) {
        // Put the variables file back: the entry did not move, so neither may
        // its sidecar.
        if moved_vars {
            let _ = std::fs::rename(&new_vars, &old_vars);
        }
        return Err(PluginError::Rename(format!(
            "cannot rename {} to {}: {e}",
            path.display(),
            target.display()
        )));
    }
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
        if !is_bundle_dir(&canonical) {
            bail!("{}: not a plugin directory", canonical.display());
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
pub(crate) fn is_inside(path: &Path, plugin_dirs: &[PathBuf]) -> bool {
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
    for root in &config.plugin_dirs {
        let Some(root) = canonical_root(root) else {
            continue;
        };
        // The same one level `discover` reads, so the two lists agree: a file is
        // listed when its name (with the suffix removed) is a plugin name, and a
        // directory only when it is a package.
        let ignore = load_ignore(&root);
        scan_disabled(&root, &ignore, &mut disabled);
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

/// Collect the `.disabled` entries of one plugin directory.
fn scan_disabled(root: &Path, ignore: &[crate::glob::Glob], disabled: &mut Vec<DisabledPlugin>) {
    let Ok(entries) = fs::read_dir(root) else {
        log::warn!("cannot read directory {}", root.display());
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
        let relative_match = name_str.replace('\\', "/");
        if ignore.iter().any(|glob| glob.is_match_str(&relative_match)) {
            continue;
        }
        let Some(stripped) = name_str.strip_suffix(".disabled") else {
            continue;
        };
        let path = entry.path();
        // A disabled directory is a plugin only when it carries a package entry,
        // and a disabled file only when the name it would have back is a plugin
        // name: an asset renamed by accident is not a plugin waiting to return.
        let named = Path::new(stripped);
        let is_plugin = if path.is_dir() {
            is_bundle_dir(&path)
        } else {
            is_plugin_file(named, &path)
        };
        if !is_plugin {
            log::debug!("{}: not a disabled plugin", path.display());
            continue;
        }
        let name = stripped.split('.').next().unwrap_or_default().to_string();
        let name_part = name_parts(named).0;
        disabled.push(DisabledPlugin {
            name,
            name_part,
            path,
        });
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

pub(crate) fn fnv1a64(bytes: &[u8]) -> u64 {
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
    match metadata::read_vars(&plugin.paths.vars) {
        Ok(map) => values.extend(metadata::vars_as_strings(&map)),
        Err(e) => warn_vars_error_once(plugin, &e),
    }
    values
}

#[cfg(test)]
mod tests {
    use super::staged_is_plugin;

    /// An install that discovery would ignore must be refused rather than
    /// reported as added: a `.md` or a shebang-less `.js` is an asset, and the
    /// window would show a success line for a plugin that never appears.
    #[test]
    fn an_install_is_a_plugin_only_when_its_name_says_so() {
        assert!(staged_is_plugin("status.1m.sh", b"echo hi\n"));
        assert!(staged_is_plugin(
            "talk.applescript",
            b"#!/usr/bin/osascript\ndisplay dialog\n"
        ));
        assert!(!staged_is_plugin("bare.applescript", b"display dialog\n"));
        assert!(staged_is_plugin("status.py", b"#!/usr/bin/env python3\n"));
        assert!(staged_is_plugin("compiled", b"\x7fELF"));
        assert!(!staged_is_plugin("notes.md", b"# notes\n"));
        assert!(!staged_is_plugin("quiet.js", b"console.log(1)\n"));
    }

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

/// The name a plugin is known by, and the interval its file name encodes: an
/// environment mapping is keyed on the first, the schedule on the second, and
/// both are read from a file name a user can edit.
#[cfg(test)]
mod name_tests {
    use super::name_parts;
    use std::path::Path;

    #[test]
    fn the_interval_is_the_last_component_that_is_one() {
        assert_eq!(
            name_parts(Path::new("/p/weather.1m.sh")),
            ("weather".to_string(), "1m".to_string())
        );
        // No extension: the interval is the last component.
        assert_eq!(
            name_parts(Path::new("/p/error.1m")),
            ("error".to_string(), "1m".to_string())
        );
        // Dots inside the name belong to the name.
        assert_eq!(
            name_parts(Path::new("/p/my.weather.5m.sh")),
            ("my.weather".to_string(), "5m".to_string())
        );
        // Several intervals: the shortest wins, and none stays in the name.
        assert_eq!(
            name_parts(Path::new("/p/x.1m.5s.sh")),
            ("x".to_string(), "5s".to_string())
        );
        // A disabled plugin is the plugin it would be when enabled.
        assert_eq!(
            name_parts(Path::new("/p/weather.1m.sh.disabled")),
            ("weather".to_string(), "1m".to_string())
        );
        // No interval at all.
        assert_eq!(
            name_parts(Path::new("/p/plain.sh")),
            ("plain".to_string(), String::new())
        );
    }
}
