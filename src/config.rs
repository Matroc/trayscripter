use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub plugin_dirs: Vec<PathBuf>,
    pub timeout_secs: u64,
    pub auto_chmod: bool,
    pub log_level: String,
    pub tray_scale: f32,
    /// Draw one glyph per item instead of the item's text beside its icon.
    ///
    /// Only macOS has the choice: a menu-bar item carries its title natively, so
    /// text fits there. Windows and Linux give an item one small bitmap and no
    /// label, where text is illegible at 16–24 px, so they are always compact.
    pub tray_compact: bool,
    /// Scale of the rich menu popups, so a HiDPI session can make the rich
    /// menu match the tray icons.
    pub menu_scale: f32,
    /// Scale of the configuration page itself. A preference, kept here so all
    /// scales are edited and saved together.
    pub settings_scale: f32,
    pub always_show_app_tray: bool,
    /// Start the tray when the desktop session starts.
    pub run_at_startup: bool,
    /// Which `trayscripter://` sources may run a command: `all`, `cli`,
    /// `internal` or `off`. See `crate::url::Access`.
    pub url_access: String,
    /// Every environment, the default first. The page and the tray both rely on
    /// `environments[0]` after `normalize`.
    pub environments: Vec<Environment>,
    /// Plugin name part → environment name. A plugin with no entry runs in the
    /// default environment.
    pub plugin_environments: BTreeMap<String, String>,
    /// The host command that opens a window for a `terminal=true` action. Must
    /// name `{script}`, the body file written for that window; `{cwd}` is
    /// optional. An `osascript` line runs `presentation_script` as AppleScript.
    pub presentation_command: String,
    /// The body that window runs, as a template. `{run}` is the environment
    /// command line, so presentation wraps environment.
    pub presentation_script: String,
    /// Which renderer presents plugin menus: `auto` uses the webview popup
    /// where it is available and a menu needs it, `native` always uses the
    /// platform menu.
    pub menu_renderer: String,
    /// How a rich menu shows the desktop behind it: `auto`, `screenshot` or
    /// `transparent`.
    pub menu_backdrop: String,
    /// The surface a rich menu is drawn on: `auto` prefers the compositor's
    /// layer shell, then a fullscreen window, then X11; the named values force
    /// one of those.
    pub menu_surface: String,
    /// Whether a rich menu's panels cast a shadow: `auto` has one everywhere
    /// except macOS, whose transparent windows render a hairline at the edge of
    /// a faint shadow; `on` and `off` force one.
    pub menu_shadow: String,
    /// Hide the column a rich menu keeps for checkmarks and icons when nothing
    /// in that panel uses it. Off by default: the column is what lines a
    /// plugin's labels up with each other, and a menu that loses it looks
    /// flush against the panel edge.
    pub hide_empty_icon_column: bool,
    /// Open the webview developer tools in embedded webviews.
    pub webview_devtools: bool,
    /// Plugin names allowed to run `refreshplugin` variables from a URL without
    /// asking again. Read once, then migrated into `url_rules`, so a file
    /// written by this version never carries it again.
    #[serde(default, skip_serializing)]
    pub refresh_env_allowed: Vec<String>,
    /// Remembered answers for `trayscripter://` commands, one per plugin and
    /// request kind: the last matching rule wins.
    #[serde(default)]
    pub url_rules: Vec<crate::permission::Rule>,
    pub overrides: Vec<Override>,
    /// The errors a load found and could not repair. Not part of the file.
    #[serde(skip)]
    pub problems: Vec<Problem>,
}

/// A named place a script runs: the environment pair and the pair its `bash=`
/// actions use. The first entry is the default and cannot be deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    #[serde(default)]
    pub name: String,
    /// The argv templates that start the body file, separated by `;` and tried
    /// in order. `{script}` names that file; a template that omits it leaves
    /// the body unread, which the audit reports. Empty runs the body directly.
    #[serde(default = "crate::platform::default_environment_command")]
    pub command: String,
    /// The body that runs the plugin, as a template: it decides where the
    /// plugin runs — the local shell, MSYS2, WSL2, a container, a remote host.
    /// It names the plugin with `{plugin}`, its directory with `{plugin_dir}`,
    /// and its arguments with `{args}`.
    #[serde(default = "crate::platform::default_environment_script")]
    pub script: String,
    /// Directories prepended to a script process's `PATH`, separated by `;` on
    /// Windows and `:` elsewhere. Scripts written on Linux or macOS assume the
    /// usual Unix tools, which live in an MSYS2 or Git-for-Windows `usr\bin`;
    /// naming that directory here keeps it out of the tray's own `PATH`, where
    /// it would shadow Windows' `find.exe` and `sort.exe`.
    #[serde(default = "crate::platform::default_environment_path")]
    pub path: String,
    /// Variables exported on top of the built-in set.
    #[serde(default)]
    pub vars: Vec<EnvVar>,
    /// `bash=` actions reuse this environment's pair unless this is false.
    #[serde(default = "default_true")]
    pub action_uses_environment: bool,
    /// The action's own runner, used when `action_uses_environment` is false.
    /// Empty inherits `command`.
    #[serde(default)]
    pub action_command: String,
    /// The action's own body, used when `action_uses_environment` is false.
    /// Empty inherits `script`.
    #[serde(default)]
    pub action_script: String,
}

/// One variable an environment exports to every script it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvVar {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
}

/// The name the default environment carries, as `is_default` compares it.
const DEFAULT_ENVIRONMENT_NAME: &str = "Default";

/// The name rules an environment (other than the default) must satisfy.
const MAX_ENVIRONMENT_NAME: usize = 64;

/// The default entry of a configuration that has none at all.
///
/// Only a hand-built `Config` in a test can be in that state, so no caller has
/// to handle a missing environment.
static FALLBACK_ENVIRONMENT: LazyLock<Environment> = LazyLock::new(Environment::default_entry);

impl Environment {
    /// The environment a configuration starts with: the platform's own
    /// templates, named `Default`.
    pub fn default_entry() -> Self {
        Self {
            name: DEFAULT_ENVIRONMENT_NAME.to_string(),
            command: crate::platform::default_environment_command(),
            script: crate::platform::default_environment_script(),
            path: crate::platform::default_environment_path(),
            vars: Vec::new(),
            action_uses_environment: true,
            action_command: String::new(),
            action_script: String::new(),
        }
    }

    /// Whether this is the default entry (its name is reserved,
    /// case-insensitive).
    pub fn is_default(&self) -> bool {
        self.name.eq_ignore_ascii_case(DEFAULT_ENVIRONMENT_NAME)
    }
}

fn default_true() -> bool {
    true
}

/// Where one script runs: the argv templates that start the body, the body, and
/// the `PATH` prefix.
pub struct LaunchSpec<'a> {
    /// `command`: `;`-separated argv templates, tried in order.
    pub command: &'a str,
    /// `script`: the body that starts the script.
    pub body: &'a str,
    /// `path`: prepended to the child's `PATH`.
    pub path: &'a str,
}

impl LaunchSpec<'_> {
    /// The directories `path` names, in order; empty entries are dropped.
    pub fn dirs(&self) -> Vec<PathBuf> {
        self.dirs_with(if cfg!(windows) { ';' } else { ':' })
    }

    /// The same with `separator` named by the caller, so a test can pin both
    /// forms.
    pub fn dirs_with(&self, separator: char) -> Vec<PathBuf> {
        self.path
            .split(separator)
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(PathBuf::from)
            .collect()
    }
}

/// One environment as a launch reads it: its own pair, and the pair a `bash=`
/// action uses there.
pub struct EnvironmentSpec<'a> {
    pub script: LaunchSpec<'a>,
    pub action: LaunchSpec<'a>,
    /// Variables exported on top of the built-in set, in table order.
    pub vars: &'a [EnvVar],
}

impl Config {
    /// Whether a rich menu's panels paint a shadow here.
    ///
    /// `auto` is off on macOS: a transparent window there renders a hairline at
    /// the edge of a faint shadow, and no shadow formulation was found to avoid
    /// it.
    pub fn menu_shadow_enabled(&self) -> bool {
        match self.menu_shadow.as_str() {
            "on" => true,
            "off" => false,
            _ => !cfg!(target_os = "macos"),
        }
    }

    /// Which URL sources may run.
    pub fn url_access_level(&self) -> crate::url::Access {
        crate::url::Access::parse(&self.url_access)
    }

    /// The environment stored under `name`, matched case-insensitively.
    pub fn environment_named(&self, name: &str) -> Option<&Environment> {
        let name = name.trim();
        self.environments
            .iter()
            .find(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    /// The environment a script runs in: the named one, else the default.
    pub fn environment(&self, name: Option<&str>) -> EnvironmentSpec<'_> {
        let entry = name
            .and_then(|name| self.environment_named(name))
            .or_else(|| self.environments.iter().find(|entry| entry.is_default()))
            .or_else(|| self.environments.first())
            .unwrap_or(&FALLBACK_ENVIRONMENT);
        let script = LaunchSpec {
            command: &entry.command,
            body: &entry.script,
            path: &entry.path,
        };
        // An action keeps the environment's pair unless the entry gives it its
        // own; a blank field still inherits.
        let action = if entry.action_uses_environment {
            LaunchSpec {
                command: script.command,
                body: script.body,
                path: script.path,
            }
        } else {
            LaunchSpec {
                command: non_empty(&entry.action_command, script.command),
                body: non_empty(&entry.action_script, script.body),
                path: script.path,
            }
        };
        EnvironmentSpec {
            script,
            action,
            vars: &entry.vars,
        }
    }

    /// The first reason the environment a plugin would use cannot run
    /// anything, or `None` when it is sound.
    ///
    /// A plugin whose environment is broken is blocked rather than run: the
    /// entry stays in the file so the page can show it, and no run starts in
    /// it. A *missing* environment is not broken: that mapping falls back to
    /// `Default`, which is what a deleted entry means.
    pub fn environment_problem(&self, name: Option<&str>) -> Option<Problem> {
        let entry = name
            .and_then(|name| self.environment_named(name))
            .or_else(|| self.environments.iter().find(|entry| entry.is_default()))
            .or_else(|| self.environments.first())?;
        environment_errors(entry).into_iter().next()
    }

    /// The environment name a plugin's key was mapped to.
    pub fn plugin_environment(&self, key: &str) -> Option<&str> {
        let name = self.plugin_environments.get(key)?.trim();
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }

    /// Record a plugin's environment; `None` restores the default. Returns
    /// whether the mapping changed (a no-op write must not happen).
    pub fn set_plugin_environment(&mut self, key: &str, name: Option<&str>) -> bool {
        let wanted = name.map(str::trim).filter(|name| !name.is_empty());
        let current = self.plugin_environment(key);
        if current == wanted {
            return false;
        }
        match wanted {
            Some(name) => {
                self.plugin_environments
                    .insert(key.to_string(), name.to_string());
            }
            None => {
                self.plugin_environments.remove(key);
            }
        }
        true
    }

    /// Move a plugin's mapping after a rename. Returns whether one moved; a
    /// mapping already stored under `to` is overwritten.
    pub fn rename_plugin_environment(&mut self, from: &str, to: &str) -> bool {
        if from == to {
            return false;
        }
        match self.plugin_environments.remove(from) {
            Some(name) => {
                self.plugin_environments.insert(to.to_string(), name);
                true
            }
            None => false,
        }
    }

    /// Drop a plugin's mapping after it was removed. Returns whether one was
    /// dropped.
    pub fn forget_plugin_environment(&mut self, key: &str) -> bool {
        self.plugin_environments.remove(key).is_some()
    }
}

/// Apply `fresh` over `existing`, leaving every item that already says the
/// same thing untouched.
/// Merge an override document over a base one: tables merge key by key, and
/// everything else is replaced.
fn overlay(existing: &mut toml_edit::DocumentMut, over: &toml_edit::DocumentMut) {
    for (key, item) in over.iter() {
        match existing.get_mut(key) {
            Some(current) => overlay_item(current, item),
            None => {
                existing.insert(key, item.clone());
            }
        }
    }
}

fn overlay_item(existing: &mut toml_edit::Item, over: &toml_edit::Item) {
    match (existing, over) {
        (toml_edit::Item::Table(current), toml_edit::Item::Table(next)) => {
            for (key, item) in next.iter() {
                match current.get_mut(key) {
                    Some(current) => overlay_item(current, item),
                    None => {
                        current.insert(key, item.clone());
                    }
                }
            }
        }
        (existing, over) => *existing = over.clone(),
    }
}

/// What the override has to say: every table entry of `fresh` that differs
/// from `base`, key by key, and nothing else.
fn changed_table(out: &mut toml_edit::Table, base: &toml_edit::Table, fresh: &toml_edit::Table) {
    for (key, item) in fresh.iter() {
        match base.get(key) {
            Some(base_item) if items_equal(base_item, item) => {}
            Some(toml_edit::Item::Table(base_table)) => match item {
                toml_edit::Item::Table(fresh_table) => {
                    let mut table = toml_edit::Table::new();
                    changed_table(&mut table, base_table, fresh_table);
                    if !table.is_empty() {
                        out.insert(key, toml_edit::Item::Table(table));
                    }
                }
                _ => {
                    out.insert(key, item.clone());
                }
            },
            _ => {
                out.insert(key, item.clone());
            }
        }
    }
}

fn merge_document(existing: &mut toml_edit::DocumentMut, fresh: &toml_edit::DocumentMut) {
    for (key, item) in fresh.iter() {
        match existing.get_mut(key) {
            Some(current) => merge_item(current, item),
            None => {
                existing.insert(key, item.clone());
            }
        }
    }
}

/// Merge one item: the same text is kept as it is, a table merges key by key so
/// a setting outside the table keeps its own formatting, and an array of tables
/// is taken as a whole.
fn merge_item(existing: &mut toml_edit::Item, fresh: &toml_edit::Item) {
    if items_equal(existing, fresh) {
        return;
    }
    match (existing, fresh) {
        (toml_edit::Item::Table(current), toml_edit::Item::Table(next)) => {
            let stale: Vec<String> = current
                .iter()
                .map(|(key, _)| key.to_string())
                .filter(|key| next.get(key).is_none())
                .collect();
            for key in stale {
                current.remove(&key);
            }
            for (key, item) in next.iter() {
                match current.get_mut(key) {
                    Some(current) => merge_item(current, item),
                    None => {
                        current.insert(key, item.clone());
                    }
                }
            }
        }
        (toml_edit::Item::Value(current), toml_edit::Item::Value(next)) => {
            let mut next = next.clone();
            // A changed scalar keeps where it sat on its line.
            *next.decor_mut() = current.decor().clone();
            *current = next;
        }
        (existing, fresh) => *existing = fresh.clone(),
    }
}

/// Whether two items say the same thing, whatever shape they are written in:
/// `[plugin_environments]` and `plugin_environments = {}` are the same setting.
fn items_equal(a: &toml_edit::Item, b: &toml_edit::Item) -> bool {
    match (a.as_table_like(), b.as_table_like()) {
        (Some(left), Some(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(key, item)| right.get(key).is_some_and(|other| items_equal(item, other)))
        }
        _ => a.to_string().trim() == b.to_string().trim(),
    }
}

/// One thing wrong with a configuration.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Problem {
    /// The setting or entry it is about.
    pub key: String,
    /// The sentence the page shows.
    pub message: String,
}

/// What a configuration is wrong about, split by what can be done.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Audit {
    /// A value that can be replaced and still be sane; the load replaces it.
    pub errors: Vec<Problem>,
    /// A value the load replaces with the platform default.
    pub repairs: Vec<Problem>,
}

/// Every template of `entry` that cannot be rendered, with the layer it
/// belongs to in the key: these are errors, never repairs, because replacing a
/// template changes where the user's plugins run.
fn environment_errors(entry: &Environment) -> Vec<Problem> {
    let mut errors = Vec::new();
    for (field, text, context) in [
        ("command", &entry.command, crate::exec::Context::Command),
        ("script", &entry.script, crate::exec::Context::Body),
        (
            "action_command",
            &entry.action_command,
            crate::exec::Context::Command,
        ),
        (
            "action_script",
            &entry.action_script,
            crate::exec::Context::Body,
        ),
    ] {
        if let Err(e) = crate::exec::validate_in(text, context) {
            errors.push(Problem {
                key: format!("environments.{}.{field}", entry.name),
                message: format!("environment {:?}: {field}: {e}", entry.name),
            });
        }
    }
    errors
}

/// `value` unless it is blank, in which case `fallback`.
fn non_empty<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.trim().is_empty() {
        fallback
    } else {
        value
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            plugin_dirs: vec![crate::platform::default_plugin_dir()],
            timeout_secs: 120,
            auto_chmod: true,
            log_level: "info".to_string(),
            tray_scale: 1.0,
            tray_compact: false,
            menu_scale: 1.0,
            settings_scale: 1.0,
            always_show_app_tray: false,
            run_at_startup: false,
            url_access: "all".to_string(),
            environments: vec![Environment::default_entry()],
            plugin_environments: BTreeMap::new(),
            presentation_command: crate::platform::default_presentation_command(),
            presentation_script: crate::platform::default_presentation_script(),
            menu_renderer: "auto".to_string(),
            menu_backdrop: "auto".to_string(),
            menu_surface: "auto".to_string(),
            menu_shadow: "auto".to_string(),
            hide_empty_icon_column: false,
            webview_devtools: false,
            refresh_env_allowed: Vec::new(),
            url_rules: Vec::new(),
            overrides: Vec::new(),
            problems: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Override {
    pub path: String,
    pub enabled: Option<bool>,
}

/// Override globs compiled once per discovery pass, so walking a directory does
/// not rebuild a matcher for every file. A pattern that does not compile is
/// dropped here; `Config::normalize` reports it once when the configuration is
/// loaded.
pub struct Overrides {
    compiled: Vec<(crate::glob::Glob, Option<bool>)>,
}

impl Overrides {
    pub fn new(overrides: &[Override]) -> Self {
        let compiled = overrides
            .iter()
            .filter_map(|over| match crate::glob::Glob::new(&over.path) {
                Ok(glob) => Some((glob, over.enabled)),
                Err(_) => None,
            })
            .collect();
        Self { compiled }
    }

    pub fn is_enabled(&self, canonical: &Path, relative: &Path) -> bool {
        let relative = relative.to_string_lossy().replace('\\', "/");
        let mut enabled = true;
        for (matcher, value) in &self.compiled {
            if matcher.is_match(canonical) || matcher.is_match_str(&relative) {
                if let Some(value) = value {
                    enabled = *value;
                }
            }
        }
        enabled
    }
}

/// Why a configuration file could not be read, parsed or written.
///
/// The sentences are the ones a caller shows today; the variants are what the
/// tray acts on (a missing file it was told to load is not a broken one).
#[derive(Debug)]
pub enum ConfigError {
    /// An explicitly named file does not exist.
    NotFound(std::path::PathBuf),
    /// The file exists but cannot be read, or cannot be written.
    Io {
        what: &'static str,
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    /// The file is not valid TOML for this program.
    Parse {
        path: std::path::PathBuf,
        message: String,
    },
    /// The configuration cannot be turned back into TOML.
    Encode(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound(path) => {
                write!(f, "configuration file not found: {}", path.display())
            }
            Self::Io { what, path, source } => {
                write!(f, "{what} {}: {source}", path.display())
            }
            Self::Parse { path, message } => {
                write!(
                    f,
                    "invalid configuration file {}: {message}",
                    path.display()
                )
            }
            Self::Encode(message) => write!(f, "cannot encode the configuration: {message}"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Load configuration. A missing explicit path is an error; a missing
    /// default path yields defaults.
    pub fn load(explicit: Option<&Path>) -> Result<Self, ConfigError> {
        let mut config = Self::load_raw(explicit)?;
        config.normalize();
        Ok(config)
    }

    /// Load with an explicit default path. Used by tests to avoid the user's
    /// real `config.toml`.
    pub fn load_with_default(
        explicit: Option<&Path>,
        default_path: &Path,
    ) -> Result<Self, ConfigError> {
        let mut config = Self::load_raw_with_default(explicit, default_path)?;
        config.normalize();
        Ok(config)
    }

    /// Load without normalisation so logging can be initialised first.
    pub fn load_raw(explicit: Option<&Path>) -> Result<Self, ConfigError> {
        Self::load_raw_with_default(explicit, &default_config_path())
    }

    fn load_raw_with_default(
        explicit: Option<&Path>,
        default_path: &Path,
    ) -> Result<Self, ConfigError> {
        let path = match explicit {
            Some(path) => path.to_path_buf(),
            None => default_path.to_path_buf(),
        };
        // The base file is optional when it is the default one: a first run
        // has none. The local override is read either way, so a save next to a
        // base that a package manager owns still loads.
        let mut document = match std::fs::read_to_string(&path) {
            Ok(text) => text
                .parse::<toml_edit::DocumentMut>()
                .map_err(|e| ConfigError::Parse {
                    path: path.clone(),
                    message: e.to_string(),
                })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if explicit.is_some() {
                    return Err(ConfigError::NotFound(path.clone()));
                }
                toml_edit::DocumentMut::new()
            }
            Err(source) => {
                return Err(ConfigError::Io {
                    what: "cannot read configuration file",
                    path: path.clone(),
                    source,
                })
            }
        };
        let local = override_path(&path);
        match std::fs::read_to_string(&local) {
            Ok(text) => {
                let local_document =
                    text.parse::<toml_edit::DocumentMut>()
                        .map_err(|e| ConfigError::Parse {
                            path: local.clone(),
                            message: e.to_string(),
                        })?;
                overlay(&mut document, &local_document);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(source) => {
                return Err(ConfigError::Io {
                    what: "cannot read configuration file",
                    path: local,
                    source,
                })
            }
        }
        // A key this build does not read is reported by its full path and
        // ignored: a file written by a newer build, or one with a typo, still
        // loads with every key it does know. A value of the wrong type is
        // still an error.
        Self::from_document(document, &path)
    }

    /// Write the configuration, replacing the file atomically.
    ///
    /// An existing file is edited rather than regenerated: every setting whose
    /// value did not change keeps its text, its spacing and its comment, and
    /// the top comment block survives a save that touched one key. An entry of
    /// `[[environments]]` or `[[overrides]]` that changed is written fresh,
    /// because an array of tables has no identity to match entries by.
    pub fn write_to(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            crate::fsutil::create_private_dir(parent).map_err(|e| ConfigError::Io {
                what: "cannot create",
                path: parent.to_path_buf(),
                source: std::io::Error::other(e.to_string()),
            })?;
        }
        // The pretty form: tables as `[table]` sections and an array of tables
        // as `[[table]]` entries, which is what a reader edits by hand.
        let fresh = self.document()?;
        let mut document = match std::fs::read_to_string(path) {
            Ok(text) => text
                .parse::<toml_edit::DocumentMut>()
                .map_err(|e| ConfigError::Parse {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => toml_edit::DocumentMut::new(),
            Err(source) => {
                return Err(ConfigError::Io {
                    what: "cannot read configuration file",
                    path: path.to_path_buf(),
                    source,
                })
            }
        };
        merge_document(&mut document, &fresh);
        let text = document.to_string();
        // A configuration file may be a symlink into a dotfiles repository:
        // replace the file it names rather than the link with a private copy.
        let target = match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_symlink() => std::fs::canonicalize(path)
                .map_err(|source| ConfigError::Io {
                    what: "cannot resolve",
                    path: path.to_path_buf(),
                    source,
                })?,
            _ => path.to_path_buf(),
        };
        crate::fsutil::replace_private(&target, text.as_bytes()).map_err(|source| ConfigError::Io {
            what: "cannot write",
            path: target,
            source,
        })
    }

    /// Write a save to the local override next to the base configuration.
    ///
    /// The base file may be owned by a package manager, so it is never
    /// written: only the settings that differ from it go to
    /// `<stem>.local.toml`, which [`Config::load`] merges over it. The
    /// override is regenerated from the difference on every save, so it holds
    /// exactly what the user changed and a key set back to the base value
    /// disappears from it.
    pub fn write_override(&self, base: &Path) -> Result<(), ConfigError> {
        let path = override_path(base);
        let base_config = match base.exists() {
            true => Self::load_file_only(base)?,
            false => Self::default(),
        };
        let base_document = base_config.document()?;
        let fresh = self.document()?;
        for key in base_document.iter().map(|(key, _)| key) {
            if fresh.get(key).is_none() {
                log::warn!(
                    "cannot unset `{key}`: the base configuration sets it; write the value you want in {}",
                    path.display()
                );
            }
        }
        let mut changed = toml_edit::DocumentMut::new();
        changed_table(
            changed.as_table_mut(),
            base_document.as_table(),
            fresh.as_table(),
        );
        if let Some(parent) = path.parent() {
            crate::fsutil::create_private_dir(parent).map_err(|e| ConfigError::Io {
                what: "cannot create",
                path: parent.to_path_buf(),
                source: std::io::Error::other(e.to_string()),
            })?;
        }
        crate::fsutil::replace_private(&path, changed.to_string().as_bytes()).map_err(|source| {
            ConfigError::Io {
                what: "cannot write",
                path: path.clone(),
                source,
            }
        })
    }

    /// The base file alone, without its override: what a save compares
    /// against, so the override is never folded into itself.
    fn load_file_only(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            what: "cannot read configuration file",
            path: path.to_path_buf(),
            source,
        })?;
        let document = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|e| ConfigError::Parse {
                path: path.to_path_buf(),
                message: e.to_string(),
            })?;
        let mut config = Self::from_document(document, path)?;
        config.normalize();
        Ok(config)
    }

    fn from_document(document: toml_edit::DocumentMut, path: &Path) -> Result<Self, ConfigError> {
        serde_ignored::deserialize(toml_edit::de::Deserializer::from(document), |key| {
            log::warn!("ignoring unknown configuration key `{key}`")
        })
        .map_err(|e| ConfigError::Parse {
            path: path.to_path_buf(),
            message: e.to_string(),
        })
    }

    /// This configuration as the document a file holds, after the repairs a
    /// write applies: a value that exists only in an older shape — the
    /// single-kind URL allowance — must reach the file as the rule it means,
    /// not be dropped because the writer no longer has that field.
    fn document(&self) -> Result<toml_edit::DocumentMut, ConfigError> {
        let mut canonical = self.clone();
        let _ = canonical.repair();
        toml_edit::ser::to_string_pretty(&canonical)
            .map_err(|e| ConfigError::Encode(e.to_string()))?
            .parse::<toml_edit::DocumentMut>()
            .map_err(|e| ConfigError::Encode(e.to_string()))
    }

    /// Every problem this configuration has: what a load can repair, and what
    /// only the reader can.
    ///
    /// The repairs are the work [`Config::repair`] would do, run on a copy, so
    /// the page and the load cannot disagree about what is wrong. The errors
    /// are read first: a repair that drops an entry would otherwise hide why.
    pub fn audit(&self) -> Audit {
        let mut probe = self.clone();
        let errors = probe.errors();
        let repairs = probe.repair();
        Audit { errors, repairs }
    }

    /// Apply every repair, logging each one, and keep the errors that remain.
    pub fn normalize(&mut self) {
        let repairs = self.repair();
        for problem in &repairs {
            log::warn!("{}: {}", problem.key, problem.message);
        }
        self.problems = self.errors();
    }

    /// Replace what can be replaced, answering what was replaced.
    fn repair(&mut self) -> Vec<Problem> {
        let mut repairs: Vec<Problem> = Vec::new();
        for dir in &mut self.plugin_dirs {
            *dir = expand_path(dir);
        }
        if self.plugin_dirs.is_empty() {
            self.plugin_dirs = vec![crate::platform::default_plugin_dir()];
        }
        if !self.settings_scale.is_finite() || self.settings_scale <= 0.0 {
            repairs.push(Problem {
                key: "settings_scale".to_string(),
                message: format!("must be positive, got {}; using 1.0", self.settings_scale),
            });
            self.settings_scale = 1.0;
        }
        if !self.menu_scale.is_finite() || self.menu_scale <= 0.0 {
            repairs.push(Problem {
                key: "menu_scale".to_string(),
                message: format!("must be positive, got {}; using 1.0", self.menu_scale),
            });
            self.menu_scale = 1.0;
        }
        if !self.tray_scale.is_finite() || self.tray_scale <= 0.0 {
            repairs.push(Problem {
                key: "tray_scale".to_string(),
                message: format!("must be positive, got {}; using 1.0", self.tray_scale),
            });
            self.tray_scale = 1.0;
        }
        // An environment is named, so a name the page and the mapping can both
        // use is decided here: dropped entries and duplicates are reported, and
        // the default is first so `environments[0]` is what a plugin gets.
        let mut kept: Vec<Environment> = Vec::with_capacity(self.environments.len());
        for mut entry in std::mem::take(&mut self.environments) {
            entry.name = entry.name.trim().to_string();
            let problem = if entry.name.is_empty() {
                Some("it has no name")
            } else if entry.name.chars().count() > MAX_ENVIRONMENT_NAME {
                Some("the name is too long")
            } else if entry.name.chars().any(char::is_control) {
                Some("the name contains control characters")
            } else {
                None
            };
            if let Some(reason) = problem {
                repairs.push(Problem {
                    key: format!("environments.{}", entry.name),
                    message: format!("{reason}; ignored"),
                });
                continue;
            }
            if kept
                .iter()
                .any(|other| other.name.eq_ignore_ascii_case(&entry.name))
            {
                repairs.push(Problem {
                    key: format!("environments.{}", entry.name),
                    message: "appears more than once; keeping the first".to_string(),
                });
                continue;
            }
            kept.push(entry);
        }
        for entry in &mut kept {
            if entry.is_default() {
                entry.name = DEFAULT_ENVIRONMENT_NAME.to_string();
            }
        }
        // A variable with no name is a page row that was never filled in, so it
        // is dropped; a name that cannot be exported is kept so the launch
        // reports it instead of the typo disappearing from the table.
        for entry in &mut kept {
            let mut vars = Vec::with_capacity(entry.vars.len());
            for mut var in std::mem::take(&mut entry.vars) {
                var.name = var.name.trim().to_string();
                if var.name.is_empty() {
                    continue;
                }
                vars.push(var);
            }
            entry.vars = vars;
        }
        if !kept.iter().any(Environment::is_default) {
            kept.insert(0, Environment::default_entry());
            repairs.push(Problem {
                key: "environments".to_string(),
                message: "no Default environment; added one".to_string(),
            });
        }
        if let Some(index) = kept.iter().position(Environment::is_default) {
            let entry = kept.remove(index);
            kept.insert(0, entry);
        }
        self.environments = kept;
        // Templates are left as written: `audit` reports an unknown
        // placeholder as an error, and a broken environment runs nothing.
        // A mapping names an environment that has to exist: one that does not
        // is reported once and leaves the plugin in the default, and the
        // default itself is what an absent mapping means.
        let mut mappings = BTreeMap::new();
        for (key, value) in std::mem::take(&mut self.plugin_environments) {
            let key = key.trim().to_string();
            let value = value.trim().to_string();
            if key.is_empty()
                || value.is_empty()
                || value.eq_ignore_ascii_case(DEFAULT_ENVIRONMENT_NAME)
            {
                continue;
            }
            if self.environment_named(&value).is_none() {
                repairs.push(Problem {
                    key: format!("plugin_environments.{key}"),
                    message: format!("environment {value:?} does not exist; the default is used"),
                });
                continue;
            }
            mappings.insert(key, value);
        }
        self.plugin_environments = mappings;
        if self.timeout_secs == 0 {
            repairs.push(Problem {
                key: "timeout_secs".to_string(),
                message: "must be positive; using 120".to_string(),
            });
            self.timeout_secs = 120;
        } else if self.timeout_secs > 86_400 {
            repairs.push(Problem {
                key: "timeout_secs".to_string(),
                message: "is too large; using 86400".to_string(),
            });
            self.timeout_secs = 86_400;
        }
        Self::repair_choice(
            &mut self.menu_shadow,
            "menu_shadow",
            "auto, on or off",
            "auto",
            valid_menu_shadow,
            &mut repairs,
        );
        Self::repair_choice(
            &mut self.menu_backdrop,
            "menu_backdrop",
            "auto, screenshot or transparent",
            "auto",
            valid_menu_backdrop,
            &mut repairs,
        );
        Self::repair_choice(
            &mut self.menu_surface,
            "menu_surface",
            "auto, layer-shell, fullscreen or x11",
            "auto",
            valid_menu_surface,
            &mut repairs,
        );
        // The surfaces a rich menu can be drawn on are Linux concepts: layer
        // shell, fullscreen and X11 are what a compositor or an X server offer.
        // Elsewhere the menu is a window of its own and the choice means nothing.
        if self.menu_surface != "auto" && !cfg!(target_os = "linux") {
            repairs.push(Problem {
                key: "menu_surface".to_string(),
                message: format!(
                    "{:?} only applies to Linux; ignored on this platform",
                    self.menu_surface
                ),
            });
        }
        Self::repair_choice(
            &mut self.menu_renderer,
            "menu_renderer",
            "auto, native or rich",
            "auto",
            valid_menu_renderer,
            &mut repairs,
        );
        for over in &self.overrides {
            if let Err(e) = crate::glob::Glob::new(&over.path) {
                repairs.push(Problem {
                    key: "overrides".to_string(),
                    message: format!("invalid override glob {}: {e}; ignored", over.path),
                });
            }
        }
        // Remembered URL decisions. A name from the older single-kind list
        // becomes a rule for the kind it always meant, once; the list is not
        // written again.
        let allowed = std::mem::take(&mut self.refresh_env_allowed);
        for name in allowed {
            let Some(name) = crate::permission::Rule::clean_plugin(Some(&name)) else {
                continue;
            };
            let rule = crate::permission::Rule::new(
                crate::permission::RequestKind::RunWithVariables,
                Some(&name),
                crate::permission::Decision::Allow,
            );
            if !self.url_rules.contains(&rule) {
                self.url_rules.push(rule);
            }
        }
        let mut rules = Vec::with_capacity(self.url_rules.len().min(256));
        for rule in std::mem::take(&mut self.url_rules) {
            let kind = rule.kind.trim().to_ascii_lowercase();
            let decision = rule.decision.trim().to_ascii_lowercase();
            let plugin = match rule.plugin.as_deref() {
                None => None,
                Some(name) => match crate::permission::Rule::clean_plugin(Some(name)) {
                    Some(name) => Some(name),
                    None => {
                        repairs.push(Problem {
                            key: "url_rules".to_string(),
                            message: format!("a rule names an unusable plugin {name:?}; ignored"),
                        });
                        continue;
                    }
                },
            };
            if crate::permission::RequestKind::parse(&kind).is_none() {
                repairs.push(Problem {
                    key: "url_rules".to_string(),
                    message: format!("{kind:?} is not a request kind; rule ignored"),
                });
                continue;
            }
            if crate::permission::Decision::parse(&decision).is_none() {
                repairs.push(Problem {
                    key: "url_rules".to_string(),
                    message: format!("{decision:?} is not allow or deny; rule ignored"),
                });
                continue;
            }
            if rules.len() == 256 {
                repairs.push(Problem {
                    key: "url_rules".to_string(),
                    message: "more than 256 remembered answers; the rest are ignored".to_string(),
                });
                break;
            }
            rules.push(crate::permission::Rule {
                kind,
                plugin,
                decision,
            });
        }
        self.url_rules = rules;
        Self::repair_choice(
            &mut self.url_access,
            "url_access",
            "all, cli, internal or off",
            "off",
            valid_url_access,
            &mut repairs,
        );
        repairs
    }

    /// Normalise one enumerated setting: trim, lowercase, and replace a value
    /// outside `accepted` with `default`, reporting what was replaced.
    #[allow(clippy::too_many_arguments)]
    fn repair_choice(
        field: &mut String,
        key: &str,
        accepted: &str,
        default: &str,
        valid: impl Fn(&str) -> bool,
        repairs: &mut Vec<Problem>,
    ) {
        *field = field.trim().to_ascii_lowercase();
        if !valid(field) {
            repairs.push(Problem {
                key: key.to_string(),
                message: format!("must be {accepted}, got {:?}; using {default}", field),
            });
            *field = default.to_string();
        }
    }

    /// The problems a repair cannot fix: a template with an unknown
    /// placeholder, an environment name that cannot be used or is reserved,
    /// duplicate names, and a first entry that is not the default.
    fn errors(&self) -> Vec<Problem> {
        use crate::exec::Context;
        let mut errors = Vec::new();
        if self
            .environments
            .first()
            .is_some_and(|entry| !entry.is_default())
        {
            errors.push(Problem {
                key: "environments".to_string(),
                message: format!(
                    "the first environment must be named {DEFAULT_ENVIRONMENT_NAME:?}"
                ),
            });
        }
        for (index, entry) in self.environments.iter().enumerate().skip(1) {
            let name = entry.name.trim();
            if name.is_empty() {
                errors.push(Problem {
                    key: "environments".to_string(),
                    message: "an environment needs a name".to_string(),
                });
                continue;
            }
            if name.chars().count() > MAX_ENVIRONMENT_NAME {
                errors.push(Problem {
                    key: format!("environments.{name}"),
                    message: format!("an environment name is too long: {name}"),
                });
            }
            if name.chars().any(char::is_control) {
                errors.push(Problem {
                    key: format!("environments.{name}"),
                    message: format!(
                        "an environment name must not contain control characters: {name:?}"
                    ),
                });
            }
            if entry.is_default() {
                errors.push(Problem {
                    key: format!("environments.{name}"),
                    message: format!("{DEFAULT_ENVIRONMENT_NAME:?} is a reserved environment name"),
                });
            }
            if self.environments[..index]
                .iter()
                .any(|other| other.name.trim().eq_ignore_ascii_case(name))
            {
                errors.push(Problem {
                    key: format!("environments.{name}"),
                    message: format!("environment names must be unique: {name}"),
                });
            }
        }
        for (name, text, context) in [
            (
                "presentation_command",
                &self.presentation_command,
                Context::PresentationCommand,
            ),
            (
                "presentation_script",
                &self.presentation_script,
                Context::PresentationScript,
            ),
        ] {
            if let Err(e) = crate::exec::validate_in(text, context) {
                errors.push(Problem {
                    key: name.to_string(),
                    message: format!("{name}: {e}"),
                });
            }
        }
        if !self.presentation_command.contains("{script}") {
            errors.push(Problem {
                key: "presentation_command".to_string(),
                message: "presentation_command must name the body it opens: {script}".to_string(),
            });
        }
        for entry in &self.environments {
            errors.extend(environment_errors(entry));
        }
        errors
    }

    /// Apply `--plugin-dir` overrides.
    pub fn set_plugin_dirs(&mut self, dirs: Vec<PathBuf>) {
        if !dirs.is_empty() {
            self.plugin_dirs = dirs.into_iter().map(|p| expand_path(&p)).collect();
        }
    }
}

/// Whether `name` can be exported as an environment variable name: 1..=64
/// characters, an ASCII letter or `_` first, then letters, digits and `_`.
pub fn env_name_ok(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn valid_log_level(level: &str) -> bool {
    matches!(
        level.trim().to_ascii_lowercase().as_str(),
        "trace" | "debug" | "info" | "warn" | "error"
    )
}

pub fn valid_menu_backdrop(backdrop: &str) -> bool {
    matches!(
        backdrop.trim().to_ascii_lowercase().as_str(),
        "auto" | "screenshot" | "transparent"
    )
}

pub fn valid_menu_surface(surface: &str) -> bool {
    matches!(
        surface.trim().to_ascii_lowercase().as_str(),
        "auto" | "layer-shell" | "fullscreen" | "x11"
    )
}

/// Whether a rich menu's panels cast a shadow.
pub fn valid_menu_shadow(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "auto" | "on" | "off"
    )
}

pub fn valid_menu_renderer(renderer: &str) -> bool {
    matches!(
        renderer.trim().to_ascii_lowercase().as_str(),
        "auto" | "native" | "rich"
    )
}

/// Which `trayscripter://` sources a configuration allows.
pub fn valid_url_access(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "all" | "cli" | "internal" | "off"
    )
}

pub fn default_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("config.toml")
}

/// The local override a save writes, next to the base configuration:
/// `config.toml` → `config.local.toml`.
pub fn override_path(base: &Path) -> PathBuf {
    let stem = base
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config".to_string());
    base.with_file_name(format!("{stem}.local.toml"))
}

/// Expand a leading `~/` or `$HOME/`.
fn expand_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
    if let Some(rest) = text.strip_prefix("~/") {
        return home.join(rest);
    }
    if let Some(rest) = text.strip_prefix("$HOME/") {
        return home.join(rest);
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let c = Config::default();
        assert_eq!(c.timeout_secs, 120);
        assert!(c.auto_chmod);
        assert_eq!(c.tray_scale, 1.0);
        assert_eq!(c.plugin_dirs.len(), 1);
    }

    #[test]
    fn expands_home_forms() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(expand_path(Path::new("~/x")), home.join("x"));
        assert_eq!(expand_path(Path::new("$HOME/x")), home.join("x"));
        assert_eq!(expand_path(Path::new("/tmp/x")), PathBuf::from("/tmp/x"));
    }

    /// The single-kind list the page used to edit becomes rules for the kind it
    /// always meant — once, and without being written back.
    #[test]
    fn the_old_variable_allowance_migrates_into_rules() {
        let mut c = Config {
            refresh_env_allowed: vec!["Overview".to_string(), String::new()],
            ..Config::default()
        };
        c.normalize();
        assert!(c.refresh_env_allowed.is_empty());
        assert_eq!(
            c.url_rules,
            vec![crate::permission::Rule::new(
                crate::permission::RequestKind::RunWithVariables,
                Some("Overview"),
                crate::permission::Decision::Allow,
            )]
        );
        // Saved once, the old key is not written again.
        let written = toml_edit::ser::to_string_pretty(&c).expect("serialise");
        assert!(!written.contains("refresh_env_allowed"), "{written}");
        assert!(
            written.contains("kind = \"run_with_variables\""),
            "{written}"
        );
        // Running the repair twice does not duplicate the rule.
        c.normalize();
        assert_eq!(c.url_rules.len(), 1);
    }

    /// A hand-edited rule that cannot be used is dropped with a repair, not a
    /// startup failure.
    #[test]
    fn an_unusable_rule_is_dropped_with_a_repair() {
        let mut c = Config {
            url_rules: vec![
                crate::permission::Rule {
                    kind: "teleport".to_string(),
                    plugin: None,
                    decision: "allow".to_string(),
                },
                crate::permission::Rule {
                    kind: "run".to_string(),
                    plugin: Some("bad\u{7}name".to_string()),
                    decision: "allow".to_string(),
                },
                crate::permission::Rule {
                    kind: " Run ".to_string(),
                    plugin: Some(" overview ".to_string()),
                    decision: " DENY ".to_string(),
                },
            ],
            ..Config::default()
        };
        c.normalize();
        assert_eq!(
            c.url_rules,
            vec![crate::permission::Rule {
                kind: "run".to_string(),
                plugin: Some("overview".to_string()),
                decision: "deny".to_string(),
            }]
        );
    }

    #[test]
    fn invalid_scale_is_clamped() {
        let mut c = Config {
            tray_scale: -2.0,
            ..Config::default()
        };
        c.normalize();
        assert_eq!(c.tray_scale, 1.0);
    }

    #[test]
    fn overrides_match_absolute_and_relative() {
        let c = Config {
            overrides: vec![Override {
                path: "**/*.off.sh".into(),
                enabled: Some(false),
            }],
            ..Config::default()
        };
        let overrides = Overrides::new(&c.overrides);
        assert!(!overrides.is_enabled(Path::new("/p/a/x.off.sh"), Path::new("a/x.off.sh")));
        assert!(overrides.is_enabled(Path::new("/p/a/x.sh"), Path::new("a/x.sh")));
    }
}
