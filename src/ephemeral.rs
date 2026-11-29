//! Scripts a URL creates on demand, and the time they live.
//!
//! An ephemeral plugin is a shell script in a directory of its own. The tray
//! appends that directory to discovery for the run, so the file never enters
//! the configuration and disappears with the command that made it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub struct Store {
    /// `None` when the platform has no data directory: an ephemeral plugin
    /// then cannot be stored at all, which `set` reports.
    dir: Option<PathBuf>,
    /// When each plugin's lifetime ends, on the wall clock: a monotonic clock
    /// does not advance across a suspend on Linux, so an `exitafter` spanning
    /// one would outlive itself.
    expires: BTreeMap<String, SystemTime>,
}

impl Store {
    pub fn new() -> Self {
        let dir =
            crate::platform::data_root().map(|root| root.join("trayscripter").join("ephemeral"));
        Self {
            dir,
            expires: BTreeMap::new(),
        }
    }

    /// A store over an explicit directory, for a caller that owns the layout.
    pub fn with_dir(dir: PathBuf) -> Self {
        Self {
            dir: Some(dir),
            expires: BTreeMap::new(),
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Whether a plugin of this name already exists here.
    pub fn taken(&self, name: &str) -> bool {
        self.dir
            .as_deref()
            .is_some_and(|dir| dir.join(format!("{name}.sh")).exists())
    }

    /// The plugin a path names, when it is one of this store's.
    ///
    /// Compared against the canonical directory: discovery canonicalises the
    /// roots it walks, so a symlinked data directory would otherwise never
    /// match its own scripts.
    pub fn name_of(&self, path: &Path) -> Option<String> {
        let dir = self.dir.as_deref()?.canonicalize().ok()?;
        if path.parent()? != dir.as_path() {
            return None;
        }
        Some(path.file_stem()?.to_string_lossy().to_string())
    }

    /// Write or remove a plugin. An empty body removes it.
    pub fn set(&mut self, name: &str, body: &[u8], exit_after: Option<u64>) -> Result<(), String> {
        if !crate::url::valid_name(name) {
            return Err(format!("invalid ephemeral plugin name {name:?}"));
        }
        let Some(dir) = self.dir.clone() else {
            return Err("cannot store an ephemeral plugin: no data directory".to_string());
        };
        // Resolved before anything is written: a value nothing can represent
        // must not leave a plugin behind that never expires.
        let expiry = match exit_after {
            Some(seconds) => Some(
                SystemTime::now()
                    .checked_add(Duration::from_secs(seconds))
                    .ok_or_else(|| format!("exitafter {seconds} is too large"))?,
            ),
            None => None,
        };
        let path = dir.join(format!("{name}.sh"));
        if body.is_empty() {
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot remove {}: {e}", path.display())),
            }
            self.expires.remove(name);
            return Ok(());
        }
        let text = std::str::from_utf8(body)
            .map_err(|_| "ephemeral plugin content is not text".to_string())?;
        let mut script = String::new();
        if !text.starts_with("#!") {
            script.push_str("#!/bin/sh\n");
        }
        script.push_str(text);
        if !script.ends_with('\n') {
            script.push('\n');
        }
        crate::fsutil::create_private_dir(&dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        crate::fsutil::write_private(&path, script.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("cannot make {} executable: {e}", path.display()))?;
        }
        match expiry {
            Some(instant) => {
                self.expires.insert(name.to_string(), instant);
            }
            None => {
                self.expires.remove(name);
            }
        }
        Ok(())
    }

    /// Remove every plugin whose instant has passed, and name it.
    pub fn expired(&mut self) -> Vec<String> {
        let now = SystemTime::now();
        let gone: Vec<String> = self
            .expires
            .iter()
            .filter(|(_, instant)| **instant <= now)
            .map(|(name, _)| name.clone())
            .collect();
        for name in &gone {
            self.expires.remove(name);
            if let Some(dir) = &self.dir {
                let _ = std::fs::remove_file(dir.join(format!("{name}.sh")));
            }
        }
        gone
    }

    /// Remove the whole directory: the scripts belong to the run that made
    /// them, not to the next one.
    pub fn clear(&mut self) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        self.expires.clear();
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}
