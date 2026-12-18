//! Where the configuration lives, and what the file holds.
//!
//! One owner for the loaded configuration and the path it came from, so a save
//! writes the same document it read and nothing else has to know how a
//! configuration reaches disk.

use std::path::{Path, PathBuf};

use crate::config::Config;

pub struct ConfigStore {
    path: PathBuf,
    /// The configuration this run uses: the file's values with the command-line
    /// plugin directory override applied.
    config: Config,
    /// Plugin directories as the file stores them, before the override.
    file_dirs: Vec<PathBuf>,
    /// Directories a `--plugin-dir` named: this run only, never the file.
    override_dirs: Vec<PathBuf>,
}

impl ConfigStore {
    pub fn new(
        config: Config,
        path: PathBuf,
        file_dirs: Vec<PathBuf>,
        override_dirs: Vec<PathBuf>,
    ) -> Self {
        Self {
            path,
            config,
            file_dirs,
            override_dirs,
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut Config {
        &mut self.config
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Plugin directories as stored in the configuration file.
    pub fn file_dirs(&self) -> &[PathBuf] {
        &self.file_dirs
    }

    /// The configuration as the file holds it: the command-line plugin
    /// directories are this run's and stay out of the document.
    pub fn file_config(&self) -> Config {
        let mut file_config = self.config.clone();
        file_config.plugin_dirs = self.file_dirs.clone();
        file_config
    }

    /// Write the in-memory configuration to the configured path.
    pub fn persist(&self) -> Result<(), String> {
        self.file_config()
            .write_override(&self.path)
            .map_err(|e| format!("{e:#}"))
    }

    /// Adopt a configuration and write it.
    ///
    /// The draft is audited first: a value the page must not write silently —
    /// a template with an unknown placeholder, a reserved or duplicated
    /// environment name — is refused with the audit's own sentences, and
    /// nothing touches the file. Repairs are applied on the way to disk and
    /// are the caller's to show.
    pub fn save(&mut self, mut next: Config) -> Result<crate::config::Audit, crate::config::Audit> {
        let audit = next.audit();
        if !audit.errors.is_empty() {
            return Err(audit);
        }
        next.normalize();
        if !crate::config::valid_log_level(&next.log_level) {
            return Err(crate::config::Audit {
                errors: vec![crate::config::Problem {
                    key: "log_level".to_string(),
                    message: format!(
                        "{:?} is not trace, debug, info, warn or error",
                        next.log_level
                    ),
                }],
                repairs: audit.repairs,
            });
        }

        next.write_override(&self.path)
            .map_err(|e| crate::config::Audit {
                errors: vec![crate::config::Problem {
                    key: self.path.display().to_string(),
                    message: format!("cannot write the configuration: {e:#}"),
                }],
                repairs: Vec::new(),
            })?;
        self.file_dirs = next.plugin_dirs.clone();
        self.config = next;
        self.config.set_plugin_dirs(self.override_dirs.clone());
        Ok(audit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "trayscripter-store-{label}-{}-{}.toml",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ))
    }

    /// The file holds the configured directories, not the ones this run was
    /// started with: a command-line override must not become permanent, and the
    /// run keeps using it after the save.
    #[test]
    fn a_save_keeps_the_command_line_directories_out_of_the_file() {
        let path = temp_path("dirs");
        let config = Config {
            plugin_dirs: vec![PathBuf::from("/configured")],
            ..Config::default()
        };
        let mut store = ConfigStore::new(
            config.clone(),
            path.clone(),
            config.plugin_dirs.clone(),
            vec![PathBuf::from("/override")],
        );
        store.config_mut().plugin_dirs = vec![PathBuf::from("/override")];
        store.save(config).unwrap();
        let text = std::fs::read_to_string(crate::config::override_path(&path)).unwrap();
        assert!(text.contains("/configured"), "{text}");
        assert!(!text.contains("/override"), "{text}");
        assert_eq!(
            store.config().plugin_dirs,
            vec![PathBuf::from("/override")],
            "the run keeps its override"
        );
        let _ = std::fs::remove_file(&path);
    }

    /// A draft the store refuses leaves the file as it was, so a rejected save
    /// cannot half-write a configuration.
    #[test]
    fn a_refused_save_leaves_the_file_alone() {
        let path = temp_path("refused");
        let mut store = ConfigStore::new(Config::default(), path.clone(), Vec::new(), Vec::new());
        store.persist().unwrap();
        let local = crate::config::override_path(&path);
        let before = std::fs::read_to_string(&local).unwrap();
        let broken = Config {
            log_level: "loud".to_string(),
            ..Config::default()
        };
        let audit = store.save(broken).unwrap_err();
        assert_eq!(audit.errors.len(), 1, "{audit:?}");
        assert_eq!(audit.errors[0].key, "log_level");
        assert_eq!(std::fs::read_to_string(&local).unwrap(), before);
        let _ = std::fs::remove_file(&path);
    }

    /// A save edits the document: a comment on a setting the save did not touch
    /// is still there, and so is the top block.
    #[test]
    fn a_save_keeps_the_comments_it_did_not_change() {
        let path = temp_path("comments");
        std::fs::write(
            &path,
            "# top comment, written by hand\nlog_level = \"info\" # beside the value\n\
             # about the scale below\ntray_scale = 1.0\n",
        )
        .unwrap();
        let mut store = ConfigStore::new(Config::default(), path.clone(), Vec::new(), Vec::new());
        let draft = Config {
            tray_scale: 1.5,
            ..Config::default()
        };
        store.save(draft).unwrap();
        let base = std::fs::read_to_string(&path).unwrap();
        assert!(base.contains("# top comment, written by hand"), "{base}");
        assert!(base.contains("# beside the value"), "{base}");
        assert!(base.contains("# about the scale below"), "{base}");
        let text = std::fs::read_to_string(crate::config::override_path(&path)).unwrap();
        assert!(text.contains("tray_scale = 1.5"), "{text}");
        assert!(
            !text.contains("log_level"),
            "an unchanged setting stays out of the override: {text}"
        );
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(crate::config::override_path(&path));
    }

    /// Saving the configuration a second time changes not one byte: a page
    /// that is opened and closed must not rewrite the reader's file, and a
    /// second save must not re-flow what the first wrote.
    #[test]
    fn an_unchanged_save_is_byte_identical() {
        let path = temp_path("identical");
        let mut store = ConfigStore::new(Config::default(), path.clone(), Vec::new(), Vec::new());
        store
            .save(Config {
                tray_scale: 1.5,
                ..Config::default()
            })
            .unwrap();
        let local = crate::config::override_path(&path);
        let first = std::fs::read_to_string(&local).unwrap();
        assert!(first.contains("tray_scale"), "{first}");
        store.save(store.file_config()).unwrap();
        assert_eq!(std::fs::read_to_string(&local).unwrap(), first);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&local);
    }
}
