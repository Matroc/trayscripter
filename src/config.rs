use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub plugin_dirs: Vec<PathBuf>,
    pub timeout_secs: u64,
    pub auto_chmod: bool,
    pub log_level: String,
    pub tray_scale: f32,
    pub shell: String,
    pub windows_bash: String,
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
            shell: String::new(),
            windows_bash: String::new(),
            overrides: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Override {
    pub path: String,
    pub enabled: Option<bool>,
}

impl Config {
    /// Load configuration. A missing explicit path is an error; a missing
    /// default path yields defaults.
    pub fn load(explicit: Option<&Path>) -> Result<Self> {
        let path = match explicit {
            Some(path) => path.to_path_buf(),
            None => default_config_path(),
        };
        if !path.exists() {
            if explicit.is_some() {
                bail!("configuration file not found: {}", path.display());
            }
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read configuration file {}", path.display()))?;
        let mut config: Config = toml::from_str(&text)
            .with_context(|| format!("invalid configuration file {}", path.display()))?;
        config.normalize();
        Ok(config)
    }

    pub fn normalize(&mut self) {
        for dir in &mut self.plugin_dirs {
            *dir = expand_path(dir);
        }
        if self.plugin_dirs.is_empty() {
            self.plugin_dirs = vec![crate::platform::default_plugin_dir()];
        }
        if !self.tray_scale.is_finite() || self.tray_scale <= 0.0 {
            log::warn!(
                "tray_scale must be positive, got {}; using 1.0",
                self.tray_scale
            );
            self.tray_scale = 1.0;
        }
        if self.timeout_secs == 0 {
            log::warn!("timeout_secs must be positive; using 120");
            self.timeout_secs = 120;
        }
    }

    /// Apply `--plugin-dir` overrides.
    pub fn set_plugin_dirs(&mut self, dirs: Vec<PathBuf>) {
        if !dirs.is_empty() {
            self.plugin_dirs = dirs.into_iter().map(|p| expand_path(&p)).collect();
        }
    }

    pub fn is_enabled(&self, canonical: &Path, relative: &Path) -> bool {
        let mut enabled = true;
        for over in &self.overrides {
            let Ok(matcher) = globset::Glob::new(&over.path) else {
                log::warn!("invalid override glob: {}", over.path);
                continue;
            };
            let matcher = matcher.compile_matcher();
            let relative = relative.to_string_lossy().replace('\\', "/");
            if matcher.is_match(canonical) || matcher.is_match(&relative) {
                if let Some(value) = over.enabled {
                    enabled = value;
                }
            }
        }
        enabled
    }
}

pub fn default_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("config.toml")
}

/// Expand a leading `~/` or `$HOME/`.
pub fn expand_path(path: &Path) -> PathBuf {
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
        assert!(!c.is_enabled(Path::new("/p/a/x.off.sh"), Path::new("a/x.off.sh")));
        assert!(c.is_enabled(Path::new("/p/a/x.sh"), Path::new("a/x.sh")));
    }
}
