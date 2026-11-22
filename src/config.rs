use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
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
    /// contain `{launcher}`; `{cwd}` is optional. An `osascript` line runs
    /// `presentation_script` as AppleScript.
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
    /// asking again. Compared case-insensitively.
    pub refresh_env_allowed: Vec<String>,
    pub overrides: Vec<Override>,
}

/// A named place a script runs: the environment pair and the pair its `bash=`
/// actions use. The first entry is the default and cannot be deleted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    #[serde(default)]
    pub name: String,
    /// The argv templates that start the body, separated by `;` and tried in
    /// order. Empty runs the launcher directly. `{stdin}` gives the body to the
    /// child on stdin instead of naming a file.
    #[serde(default = "crate::platform::default_environment_command")]
    pub command: String,
    /// The body that starts a plugin or a `bash=` action, as a template. It
    /// decides where the script runs: the local shell, MSYS2, WSL2, a
    /// container, a remote host.
    #[serde(default = "crate::platform::default_environment_script")]
    pub script: String,
    /// Directories prepended to a script process's `PATH`, separated by `;` on
    /// Windows and `:` elsewhere. Scripts written on Linux or macOS assume the
    /// usual Unix tools, which live in an MSYS2 or Git-for-Windows `usr\bin`;
    /// naming that directory here keeps it out of the tray's own `PATH`, where
    /// it would shadow Windows' `find.exe` and `sort.exe`.
    #[serde(default)]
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
            path: String::new(),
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

    /// Check every launch template: a placeholder that is unknown, misspelled
    /// or from the other layer is reported before a plugin runs.
    pub fn validate_templates(&self) -> Result<(), String> {
        use crate::exec::Context;
        // The first entry is the default, so it carries the reserved name and
        // the later ones must be usable as names.
        if self
            .environments
            .first()
            .is_some_and(|entry| !entry.is_default())
        {
            return Err(format!(
                "the first environment must be named {DEFAULT_ENVIRONMENT_NAME:?}"
            ));
        }
        for (index, entry) in self.environments.iter().enumerate().skip(1) {
            let name = entry.name.trim();
            if name.is_empty() {
                return Err("an environment needs a name".to_string());
            }
            if name.chars().count() > MAX_ENVIRONMENT_NAME {
                return Err(format!("an environment name is too long: {name}"));
            }
            if name.chars().any(char::is_control) {
                return Err(format!(
                    "an environment name must not contain control characters: {name:?}"
                ));
            }
            if entry.is_default() {
                return Err(format!(
                    "{DEFAULT_ENVIRONMENT_NAME:?} is a reserved environment name"
                ));
            }
            let earlier = &self.environments[..index];
            if earlier
                .iter()
                .any(|other| other.name.trim().eq_ignore_ascii_case(name))
            {
                return Err(format!("environment names must be unique: {name}"));
            }
        }
        for (name, text) in [
            ("presentation_command", &self.presentation_command),
            ("presentation_script", &self.presentation_script),
        ] {
            crate::exec::validate_in(text, Context::Presentation)
                .map_err(|e| format!("{name}: {e}"))?;
        }
        if !self.presentation_command.contains("{launcher}") {
            return Err("presentation_command must contain {launcher}".to_string());
        }
        for entry in &self.environments {
            for (field, text) in [
                ("command", &entry.command),
                ("script", &entry.script),
                ("action_command", &entry.action_command),
                ("action_script", &entry.action_script),
            ] {
                crate::exec::validate_in(text, Context::Environment)
                    .map_err(|e| format!("environment {:?}: {field}: {e}", entry.name))?;
            }
        }
        Ok(())
    }
}

/// `value` unless it is blank, in which case `fallback`.
fn non_empty<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.trim().is_empty() {
        fallback
    } else {
        value
    }
}

/// Validate and repair an environment's four templates: a bad command or body
/// becomes the platform default, a bad action template becomes empty (inherit).
fn repair_environment(
    label: &str,
    command: &mut String,
    script: &mut String,
    action_command: &mut String,
    action_script: &mut String,
) {
    let platform = Environment::default_entry();
    for (field, value, fallback) in [
        ("command", command, platform.command),
        ("script", script, platform.script),
        ("action_command", action_command, String::new()),
        ("action_script", action_script, String::new()),
    ] {
        if let Err(e) = crate::exec::validate_in(value, crate::exec::Context::Environment) {
            log::warn!("{label}: {field}: {e}; using {fallback:?}");
            *value = fallback;
        }
    }
}

/// The presentation pair, which is not per environment.
fn repair_presentation(label: &str, command: &mut String, script: &mut String) {
    let platform_command = crate::platform::default_presentation_command();
    let platform_script = crate::platform::default_presentation_script();
    if let Err(e) = crate::exec::validate_in(command, crate::exec::Context::Presentation) {
        log::warn!("{label}: presentation_command: {e}; using {platform_command:?}");
        *command = platform_command.clone();
    }
    if let Err(e) = crate::exec::validate_in(script, crate::exec::Context::Presentation) {
        log::warn!("{label}: presentation_script: {e}; using {platform_script:?}");
        *script = platform_script;
    }
    if !command.contains("{launcher}") {
        log::warn!(
            "{label}: presentation_command must contain {{launcher}}; using {platform_command:?}"
        );
        *command = platform_command;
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
            overrides: Vec::new(),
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
    compiled: Vec<(globset::GlobMatcher, Option<bool>)>,
}

impl Overrides {
    pub fn new(overrides: &[Override]) -> Self {
        let compiled = overrides
            .iter()
            .filter_map(|over| match globset::Glob::new(&over.path) {
                Ok(glob) => Some((glob.compile_matcher(), over.enabled)),
                Err(_) => None,
            })
            .collect();
        Self { compiled }
    }

    pub fn is_enabled(&self, canonical: &Path, relative: &Path) -> bool {
        let relative = relative.to_string_lossy().replace('\\', "/");
        let mut enabled = true;
        for (matcher, value) in &self.compiled {
            if matcher.is_match(canonical) || matcher.is_match(&relative) {
                if let Some(value) = value {
                    enabled = *value;
                }
            }
        }
        enabled
    }
}

impl Config {
    /// Load configuration. A missing explicit path is an error; a missing
    /// default path yields defaults.
    pub fn load(explicit: Option<&Path>) -> Result<Self> {
        let mut config = Self::load_raw(explicit)?;
        config.normalize();
        Ok(config)
    }

    /// Load with an explicit default path. Used by tests to avoid the user's
    /// real `config.toml`.
    pub fn load_with_default(explicit: Option<&Path>, default_path: &Path) -> Result<Self> {
        let mut config = Self::load_raw_with_default(explicit, default_path)?;
        config.normalize();
        Ok(config)
    }

    /// Load without normalisation so logging can be initialised first.
    pub fn load_raw(explicit: Option<&Path>) -> Result<Self> {
        Self::load_raw_with_default(explicit, &default_config_path())
    }

    fn load_raw_with_default(explicit: Option<&Path>, default_path: &Path) -> Result<Self> {
        let path = match explicit {
            Some(path) => path.to_path_buf(),
            None => default_path.to_path_buf(),
        };
        if !path.exists() {
            if explicit.is_some() {
                bail!("configuration file not found: {}", path.display());
            }
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read configuration file {}", path.display()))?;
        let document: toml::Value = toml::from_str(&text)
            .with_context(|| format!("invalid configuration file {}", path.display()))?;
        let config: Config = document
            .try_into()
            .with_context(|| format!("invalid configuration file {}", path.display()))?;
        Ok(config)
    }

    /// Write the configuration as TOML, replacing the file atomically.
    pub fn write_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            crate::fsutil::create_private_dir(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        let text = toml::to_string_pretty(self)?;
        let tmp = path.with_file_name(".config.toml.tmp");
        crate::fsutil::write_private(&tmp, text.as_bytes())
            .with_context(|| format!("cannot write {}", tmp.display()))?;
        std::fs::rename(&tmp, path).with_context(|| format!("cannot write {}", path.display()))
    }

    pub fn normalize(&mut self) {
        for dir in &mut self.plugin_dirs {
            *dir = expand_path(dir);
        }
        if self.plugin_dirs.is_empty() {
            self.plugin_dirs = vec![crate::platform::default_plugin_dir()];
        }
        if !self.settings_scale.is_finite() || self.settings_scale <= 0.0 {
            log::warn!(
                "settings_scale must be positive, got {}; using 1.0",
                self.settings_scale
            );
            self.settings_scale = 1.0;
        }
        if !self.menu_scale.is_finite() || self.menu_scale <= 0.0 {
            log::warn!(
                "menu_scale must be positive, got {}; using 1.0",
                self.menu_scale
            );
            self.menu_scale = 1.0;
        }
        if !self.tray_scale.is_finite() || self.tray_scale <= 0.0 {
            log::warn!(
                "tray_scale must be positive, got {}; using 1.0",
                self.tray_scale
            );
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
                log::warn!("environment {:?}: {reason}; ignored", entry.name);
                continue;
            }
            if kept
                .iter()
                .any(|other| other.name.eq_ignore_ascii_case(&entry.name))
            {
                log::warn!(
                    "environment {:?} appears more than once; keeping the first",
                    entry.name
                );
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
            log::warn!("no Default environment; added one");
        }
        if let Some(index) = kept.iter().position(Environment::is_default) {
            let entry = kept.remove(index);
            kept.insert(0, entry);
        }
        self.environments = kept;
        // A template with an unknown placeholder cannot run a plugin, so a bad
        // one falls back to the platform default instead of failing every run
        // with the same error.
        repair_presentation(
            DEFAULT_ENVIRONMENT_NAME,
            &mut self.presentation_command,
            &mut self.presentation_script,
        );
        for entry in &mut self.environments {
            repair_environment(
                &entry.name,
                &mut entry.command,
                &mut entry.script,
                &mut entry.action_command,
                &mut entry.action_script,
            );
        }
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
                log::warn!(
                    "plugin_environments: {key}: environment {value:?} does not exist; the default is used"
                );
                continue;
            }
            mappings.insert(key, value);
        }
        self.plugin_environments = mappings;
        if self.timeout_secs == 0 {
            log::warn!("timeout_secs must be positive; using 120");
            self.timeout_secs = 120;
        } else if self.timeout_secs > 86_400 {
            log::warn!("timeout_secs is too large; using 86400");
            self.timeout_secs = 86_400;
        }
        self.menu_shadow = self.menu_shadow.trim().to_ascii_lowercase();
        if !valid_menu_shadow(&self.menu_shadow) {
            log::warn!(
                "menu_shadow must be auto, on or off, got {:?}; using auto",
                self.menu_shadow
            );
            self.menu_shadow = "auto".to_string();
        }
        self.menu_backdrop = self.menu_backdrop.trim().to_ascii_lowercase();
        if !valid_menu_backdrop(&self.menu_backdrop) {
            log::warn!(
                "menu_backdrop must be auto, screenshot or transparent, got {:?}; using auto",
                self.menu_backdrop
            );
            self.menu_backdrop = "auto".to_string();
        }
        self.menu_surface = self.menu_surface.trim().to_ascii_lowercase();
        if !valid_menu_surface(&self.menu_surface) {
            log::warn!(
                "menu_surface must be auto, layer-shell, fullscreen or x11, got {:?}; using auto",
                self.menu_surface
            );
            self.menu_surface = "auto".to_string();
        }
        // The surfaces a rich menu can be drawn on are Linux concepts: layer
        // shell, fullscreen and X11 are what a compositor or an X server offer.
        // Elsewhere the menu is a window of its own and the choice means nothing.
        if self.menu_surface != "auto" && !cfg!(target_os = "linux") {
            log::warn!(
                "menu_surface = {:?} only applies to Linux; ignored on this platform",
                self.menu_surface
            );
        }
        self.menu_renderer = self.menu_renderer.trim().to_ascii_lowercase();
        if !valid_menu_renderer(&self.menu_renderer) {
            log::warn!(
                "menu_renderer must be auto, native or rich, got {:?}; using auto",
                self.menu_renderer
            );
            self.menu_renderer = "auto".to_string();
        }
        for over in &self.overrides {
            if let Err(e) = globset::Glob::new(&over.path) {
                log::warn!("invalid override glob {}: {e}; ignored", over.path);
            }
        }
        let access = self.url_access.trim().to_ascii_lowercase();
        if valid_url_access(&access) {
            self.url_access = access;
        } else {
            log::warn!(
                "url_access {:?} is not all, cli, internal or off; using off",
                self.url_access
            );
            self.url_access = "off".to_string();
        }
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
