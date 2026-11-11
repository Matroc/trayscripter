use std::path::{Path, PathBuf};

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
    /// Scale of the rich menu popups, so a HiDPI session can make the rich
    /// menu match the tray icons.
    pub menu_scale: f32,
    /// Scale of the configuration page itself. A preference, kept here so all
    /// scales are edited and saved together.
    pub settings_scale: f32,
    pub always_show_app_tray: bool,
    pub shell: String,
    pub windows_bash: String,
    /// Command template used for `terminal=true` actions. Must contain
    /// `{script}`; `{cwd}` is optional.
    pub terminal: String,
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
    /// Open the webview developer tools in embedded webviews.
    pub webview_devtools: bool,
    /// True when `terminal` came from the platform default rather than the
    /// configuration file.
    #[serde(skip)]
    pub terminal_defaulted: bool,
    pub overrides: Vec<Override>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            plugin_dirs: vec![crate::platform::default_plugin_dir()],
            timeout_secs: 120,
            auto_chmod: true,
            log_level: "info".to_string(),
            tray_scale: 1.0,
            menu_scale: 1.0,
            settings_scale: 1.0,
            always_show_app_tray: false,
            shell: String::new(),
            windows_bash: String::new(),
            terminal: crate::platform::default_terminal_command(),
            menu_renderer: "auto".to_string(),
            menu_backdrop: "auto".to_string(),
            menu_surface: "auto".to_string(),
            webview_devtools: false,
            terminal_defaulted: true,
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
        let terminal_absent = document.get("terminal").is_none();
        let mut config: Config = document
            .try_into()
            .with_context(|| format!("invalid configuration file {}", path.display()))?;
        config.terminal_defaulted = terminal_absent || config.terminal.trim().is_empty();
        if config.terminal_defaulted {
            config.terminal = crate::platform::default_terminal_command();
        }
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
        if self.terminal.trim().is_empty() {
            self.terminal = crate::platform::default_terminal_command();
            self.terminal_defaulted = true;
        }
        if self.timeout_secs == 0 {
            log::warn!("timeout_secs must be positive; using 120");
            self.timeout_secs = 120;
        } else if self.timeout_secs > 86_400 {
            log::warn!("timeout_secs is too large; using 86400");
            self.timeout_secs = 86_400;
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
    }

    /// Apply `--plugin-dir` overrides.
    pub fn set_plugin_dirs(&mut self, dirs: Vec<PathBuf>) {
        if !dirs.is_empty() {
            self.plugin_dirs = dirs.into_iter().map(|p| expand_path(&p)).collect();
        }
    }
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

pub fn valid_menu_renderer(renderer: &str) -> bool {
    matches!(
        renderer.trim().to_ascii_lowercase().as_str(),
        "auto" | "native" | "rich"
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
