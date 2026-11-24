//! Writing what an install produced: one script, or a package's files.
//!
//! The installer owns the plugin directories and the write, so a menu row, a
//! confirmation and the command line all put files down the same way.

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::package::StagedFile;
use crate::plugin;
use crate::url::PluginSources;

/// Where this run's plugin directories are, and what an install writes.
#[derive(Clone)]
pub struct Installer {
    config: Config,
}

impl Installer {
    pub fn new(config: &Config) -> Self {
        Self {
            config: config.clone(),
        }
    }

    /// Follow the configuration, whose directories may have changed.
    pub fn refresh(&mut self, config: &Config) {
        self.config = config.clone();
    }

    /// The directory an install writes into.
    pub fn dir(&self) -> Option<&Path> {
        self.config.plugin_dirs.first().map(PathBuf::as_path)
    }

    /// Whether a file of this name is already there.
    pub fn taken(&self, name: &str) -> bool {
        self.dir().is_some_and(|dir| dir.join(name).exists())
    }

    /// Stage what a source names: the package's own root name when it had one,
    /// and the files themselves.
    pub fn fetch(
        &self,
        name: &str,
        sources: &PluginSources,
    ) -> Result<(Option<String>, Vec<StagedFile>), String> {
        fetch_package(name, sources)
    }

    /// Install what an `addplugin` row or CLI command names, without a prompt.
    ///
    /// A menu row and the command line name code the reader chose deliberately,
    /// so the files are written under the same rules the prompted path uses: one
    /// script, or a staged package.
    pub fn add(&self, name: Option<&str>, sources: &PluginSources) -> Result<PathBuf, String> {
        install_plugin(&self.config, &self.config.plugin_dirs, name, sources)
    }

    /// Write fetched files under `name`: one script, or every file of a package.
    pub fn install(
        &self,
        name: &str,
        files: &[StagedFile],
        single: bool,
        replace: bool,
    ) -> Result<PathBuf, String> {
        let dir = self
            .dir()
            .ok_or_else(|| "installing needs a plugin directory".to_string())?;
        if single {
            let bytes = files
                .first()
                .map(|file| file.bytes.as_slice())
                .unwrap_or(&[]);
            if !plugin::staged_is_plugin(name, bytes) {
                return Err(format!(
                    "{name} would not be discovered: a plugin here is named .sh, or starts with a #! line"
                ));
            }
            write_plugin(dir, name, bytes, replace).map_err(|e| e.to_string())
        } else {
            crate::package::write_package(dir, name, files, replace).map_err(|e| e.to_string())
        }
    }
}

/// A name a plugin file may carry: one this platform accepts, and not one
/// discovery reads as a sidecar.
pub fn file_name_ok(name: &str) -> bool {
    crate::url::valid_name(name)
        && !name.ends_with(".vars.json")
        && !name.ends_with(".off")
        && !name.ends_with(".disabled")
}

/// The script writer, for a test that exercises its staging rules directly.
#[cfg(test)]
pub fn write_for_test(
    dir: &Path,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<PathBuf, String> {
    write_plugin(dir, name, bytes, replace)
}

/// Whether a request writes one script rather than a package.
pub fn is_one_script(sources: &PluginSources) -> bool {
    installs_one_script(sources)
}

/// Whether a request writes one script or a package: an inline body or a bare
/// script URL is one file, while an archive or a list of files is a package —
/// even when the archive happens to hold a single `plugin.sh`.
fn installs_one_script(sources: &PluginSources) -> bool {
    match sources {
        crate::url::PluginSources::Single(crate::url::PluginSource::Content(_)) => true,
        crate::url::PluginSources::Single(crate::url::PluginSource::Url(src)) => {
            !crate::package::is_zip_source(src)
        }
        crate::url::PluginSources::Files(_) => false,
    }
}

/// What an `addplugin` request installs: the package's own root name when it
/// had one, and the files themselves.
fn fetch_package(
    name: &str,
    sources: &PluginSources,
) -> Result<(Option<String>, Vec<StagedFile>), String> {
    use crate::package::{MAX_FILE_BYTES, MAX_TOTAL_BYTES};
    use crate::url::PluginSource;
    if let Some(text) = sources.content() {
        return Ok((
            None,
            vec![StagedFile {
                path: std::path::PathBuf::from(name),
                bytes: text.as_bytes().to_vec(),
            }],
        ));
    }
    match sources {
        PluginSources::Single(PluginSource::Url(src)) => {
            if crate::package::is_zip_source(src) {
                let bytes = crate::url::download_with_limit(src, MAX_TOTAL_BYTES)
                    .map_err(|e| e.to_string())?;
                let package = crate::package::stage_zip(&bytes).map_err(|e| e.to_string())?;
                Ok((package.root, package.files))
            } else {
                let bytes = crate::url::download(src).map_err(|e| e.to_string())?;
                Ok((
                    None,
                    vec![StagedFile {
                        path: std::path::PathBuf::from(crate::url::name_from_url(src)),
                        bytes,
                    }],
                ))
            }
        }
        PluginSources::Files(urls) => {
            let mut files = Vec::with_capacity(urls.len());
            for src in urls {
                let bytes = crate::url::download_with_limit(src, MAX_FILE_BYTES)
                    .map_err(|e| e.to_string())?;
                files.push(StagedFile {
                    path: std::path::PathBuf::from(crate::url::name_from_url(src)),
                    bytes,
                });
            }
            Ok((None, files))
        }
        PluginSources::Single(PluginSource::Content(_)) => {
            Err("addplugin carried content the fetch path does not read".to_string())
        }
    }
}

/// Write a plugin script into `dir`, staging it beside its target.
///
/// The file is written under a dot name and renamed into place: discovery
/// skips dot names, the rename is atomic on the destination filesystem, and the
/// mode that makes a script executable survives it. `replace` says whether an
/// existing file at `name` is replaced; it is decided by the caller, which has
/// seen what the reader was told.
fn write_plugin(
    dir: &std::path::Path,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<PathBuf, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    if !file_name_ok(name) {
        return Err(format!("invalid plugin name {name:?}"));
    }
    // Claiming a name is a check followed by a rename, so only one installer
    // may be between them at a time.
    let _installing = crate::package::install_lock();
    let target = dir.join(name);
    if target.exists() {
        if !replace {
            return Err(format!("plugin already exists: {}", target.display()));
        }
        // `rename` replaces a file on Unix but not on Windows.
        let _ = std::fs::remove_file(&target);
    }
    static STAGE: AtomicU64 = AtomicU64::new(0);
    let staged = dir.join(format!(
        ".download-{}-{}.tmp",
        std::process::id(),
        STAGE.fetch_add(1, Ordering::Relaxed)
    ));
    let written = crate::fsutil::write_private(&staged, bytes).and_then(|()| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o700))?;
        }
        std::fs::rename(&staged, &target)
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("cannot stage {name}: {e}"));
    }
    Ok(target)
}

/// Install what an `addplugin` row or CLI command names, without a prompt.
///
/// A menu row and the command line name code the reader chose deliberately, so
/// the files are written under the same rules the prompted path uses: one
/// script, or a staged package.
fn install_plugin(
    config: &Config,
    dirs: &[PathBuf],
    name: Option<&str>,
    sources: &PluginSources,
) -> Result<PathBuf, String> {
    let dir = dirs
        .first()
        .cloned()
        .ok_or_else(|| "addplugin needs a plugin directory".to_string())?;
    plugin::ensure_plugin_dirs(config);
    // Content is written under the name it carries; a package's own root wins
    // over the name a URL implies.
    let derived = name
        .map(str::to_string)
        .or_else(|| {
            sources.urls().first().map(|src| {
                if crate::package::is_zip_source(src) {
                    crate::package::package_name_for(src)
                } else {
                    crate::url::name_from_url(src)
                }
            })
        })
        .unwrap_or_else(|| "plugin.1m.sh".to_string());
    let (root, files) = fetch_package(&derived, sources)?;
    let name = name.map(str::to_string).or_else(|| {
        root.as_deref()
            .map(|root| root.strip_suffix(".swiftbar").unwrap_or(root).to_string())
            .filter(|root| crate::package::valid_package_name(root))
    });
    let name = name.unwrap_or(derived);
    if installs_one_script(sources) {
        let bytes = files
            .first()
            .map(|file| file.bytes.as_slice())
            .unwrap_or(&[]);
        if !plugin::staged_is_plugin(&name, bytes) {
            return Err(format!(
                "{name} would not be discovered: a plugin here is named .sh, or starts with a #! line"
            ));
        }
        write_plugin(&dir, &name, bytes, false).map_err(|e| e.to_string())
    } else {
        crate::package::write_package(&dir, &name, &files, false).map_err(|e| e.to_string())
    }
}
