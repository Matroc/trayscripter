//! Turning bytes and directories into an installable plugin package.
//!
//! A package is a directory holding a `plugin.*` entry, so installing one is
//! writing a tree rather than a file. Everything that decides what a tree
//! contains lives here — the caps, the path rule, the archive and directory
//! readers, and the staged write — so the URL path, the menu path and the
//! configuration page all install by the same rules.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::confirm::FileKind;

/// Most files one package may contain.
/// Why a package could not be staged or installed.
///
/// One variant per sentence the settings page shows; the text is unchanged.
#[derive(Debug)]
pub enum InstallError {
    /// The archive or the directory is larger than the limits allow, or holds
    /// too many files.
    Limit(String),
    /// The archive cannot be read as a zip.
    Archive(String),
    /// A path inside the archive, or a name typed by the user, is not one.
    Path(String),
    /// A file could not be read.
    Read {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    /// A plugin with that name is already installed.
    NameTaken(std::path::PathBuf),
    /// Writing the staged package into the plugin directory failed.
    Move(String),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Limit(message) | Self::Archive(message) | Self::Path(message) => {
                f.write_str(message)
            }
            Self::Read { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::NameTaken(path) => write!(f, "plugin already exists: {}", path.display()),
            Self::Move(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for InstallError {}

pub const MAX_FILES: usize = 256;
/// Most bytes one file may carry.
pub const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;
/// Most bytes one package may carry.
pub const MAX_TOTAL_BYTES: usize = 32 * 1024 * 1024;

/// Claiming a package name is a check followed by a rename, so only one install
/// may sit between them at a time. The process holds at most one prompt, but a
/// menu row's `addplugin` writes without a prompt.
static INSTALL: Mutex<()> = Mutex::new(());

/// Serialise installs. A poisoned lock is taken anyway: the guard protects a
/// check-then-rename, and a panic elsewhere must not disable installing.
pub(crate) fn install_lock() -> std::sync::MutexGuard<'static, ()> {
    INSTALL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One file of a plugin that is about to be installed, at a package-relative
/// path.
#[derive(Debug)]
pub struct StagedFile {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
}

/// What a zip or a directory describes: its files, and the name its own root
/// carried (`weather.1h.swiftbar` → `weather.1h`), when it had one.
#[derive(Debug)]
pub struct StagedPackage {
    pub root: Option<String>,
    pub files: Vec<StagedFile>,
}

/// A package directory name: no separators, no traversal, no leading dot.
pub fn valid_package_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && !name.contains(['/', '\\', '\0'])
        && !name.contains("..")
        && !crate::url::is_reserved_device_name(name)
        && name.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(character, '.' | '_' | '(' | ')' | '+' | '-' | ' ')
        })
}

/// The extensions a single-file plugin is written with.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "sh", "bash", "zsh", "py", "rb", "js", "ts", "mjs", "pl", "php", "swift",
];

/// Whether `src` names a zip archive: the last path segment ends in `.zip`,
/// after any query or fragment.
pub fn is_zip_source(src: &str) -> bool {
    let path = src.split(['?', '#']).next().unwrap_or(src);
    path.rsplit('/')
        .next()
        .is_some_and(|segment| segment.to_ascii_lowercase().ends_with(".zip"))
}

/// The package name a source URL implies: last segment, minus a known plugin
/// extension.
pub fn package_name_for(src: &str) -> String {
    let name = crate::url::name_from_url(src);
    let stem = SCRIPT_EXTENSIONS
        .iter()
        .find_map(|extension| name.strip_suffix(&format!(".{extension}")))
        .unwrap_or(&name);
    if valid_package_name(stem) {
        stem.to_string()
    } else {
        "plugin".to_string()
    }
}

/// Read a zip archive into a package: the root may be the archive root or one
/// directory inside it that holds `plugin.*`.
pub fn stage_zip(bytes: &[u8]) -> Result<StagedPackage, InstallError> {
    if bytes.len() > MAX_TOTAL_BYTES {
        return Err(InstallError::Limit(format!(
            "the archive is larger than {} MiB",
            MAX_TOTAL_BYTES / (1024 * 1024)
        )));
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| InstallError::Archive(format!("the archive cannot be read: {e}")))?;
    if archive.len() > MAX_FILES {
        return Err(InstallError::Limit(format!(
            "the archive holds more than {MAX_FILES} files"
        )));
    }
    let mut files: Vec<StagedFile> = Vec::new();
    let mut total = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| InstallError::Archive(format!("the archive cannot be read: {e}")))?;
        let raw = entry
            .name()
            .map_err(|e| InstallError::Archive(format!("the archive cannot be read: {e}")))?
            .to_string();
        let path = archive_path(&raw)?;
        if entry.is_dir() || is_archive_junk(&path) {
            continue;
        }
        // A symbolic link would be written as its target's text and then read
        // as a script, which is not what the prompt showed.
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(InstallError::Archive(
                "the archive has a symbolic link".to_string(),
            ));
        }
        // `entry.size()` is the size the archive declares, which an attacker
        // writes to whatever it likes. Read through a cap one byte past the
        // file limit and judge the bytes that actually arrive.
        let mut content = Vec::new();
        let mut reader = std::io::Read::take(&mut entry, MAX_FILE_BYTES as u64 + 1);
        std::io::Read::read_to_end(&mut reader, &mut content).map_err(|source| {
            InstallError::Read {
                path: path.clone(),
                source,
            }
        })?;
        if content.len() > MAX_FILE_BYTES {
            return Err(InstallError::Limit(format!(
                "the archive entry {} expands beyond {} MiB",
                path.display(),
                MAX_FILE_BYTES / (1024 * 1024)
            )));
        }
        total = total.saturating_add(content.len());
        if total > MAX_TOTAL_BYTES {
            return Err(InstallError::Limit(format!(
                "the archive is larger than {} MiB",
                MAX_TOTAL_BYTES / (1024 * 1024)
            )));
        }
        files.push(StagedFile {
            path,
            bytes: content,
        });
    }
    let (root, files) = strip_archive_root(files)?;
    Ok(StagedPackage { root, files })
}

/// Normalise one archive entry's name and apply the path rule.
fn archive_path(raw: &str) -> Result<PathBuf, InstallError> {
    let escaped =
        || InstallError::Path("the archive has a path that escapes the package".to_string());
    let name = raw.replace('\\', "/");
    if name.is_empty() || name.starts_with('/') {
        return Err(escaped());
    }
    let drive = name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && name.as_bytes().get(1) == Some(&b':');
    if drive {
        return Err(escaped());
    }
    let parts: Vec<&str> = name.split('/').filter(|part| !part.is_empty()).collect();
    if parts.is_empty() || parts.iter().any(|part| *part == ".." || *part == ".") {
        return Err(escaped());
    }
    let mut path = PathBuf::new();
    for part in parts {
        path.push(part);
    }
    Ok(path)
}

/// The entries an archive carries that are not part of the package: the resource
/// forks a Finder-made zip adds, and the desktop's own files.
fn is_archive_junk(path: &Path) -> bool {
    path.components()
        .any(|component| component.as_os_str() == "__MACOSX")
        || path.file_name().is_some_and(|name| name == ".DS_Store")
}

/// A path a directory walk skips: the hidden names this program never installs,
/// and the same archive junk.
fn is_ignored(path: &Path) -> bool {
    is_archive_junk(path)
        || path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'))
}

/// Whether a package-relative path is a `plugin.*` entry.
fn is_entry(path: &Path) -> bool {
    path.parent()
        .is_none_or(|parent| parent.as_os_str().is_empty())
        && path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with("plugin."))
}

/// Decide which directory of an archive is the package, and strip it.
fn strip_archive_root(
    files: Vec<StagedFile>,
) -> Result<(Option<String>, Vec<StagedFile>), InstallError> {
    let files: Vec<StagedFile> = files
        .into_iter()
        .filter(|file| !is_archive_junk(&file.path))
        .collect();
    if files.iter().any(|file| is_entry(&file.path)) {
        return Ok((None, files));
    }
    let mut roots: Vec<String> = files
        .iter()
        .filter_map(|file| file.path.components().next())
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    roots.dedup();
    let Some(root) = roots.first().filter(|_| roots.len() == 1).cloned() else {
        return Err(InstallError::Archive(
            "the archive has no plugin.* entry".to_string(),
        ));
    };
    let stripped: Vec<StagedFile> = files
        .into_iter()
        .map(|file| StagedFile {
            path: file
                .path
                .strip_prefix(&root)
                .unwrap_or(&file.path)
                .to_path_buf(),
            bytes: file.bytes,
        })
        .collect();
    if !stripped.iter().any(|file| is_entry(&file.path)) {
        return Err(InstallError::Archive(
            "the archive has no plugin.* entry".to_string(),
        ));
    }
    Ok((Some(root), stripped))
}

/// Read a directory on disk into a package.
pub fn stage_dir(dir: &Path) -> Result<StagedPackage, InstallError> {
    if !crate::plugin::is_bundle_dir(dir) {
        return Err(InstallError::Archive(
            "the directory has no plugin.* entry".to_string(),
        ));
    }
    let mut files = Vec::new();
    let mut total = 0usize;
    collect_dir(dir, dir, 0, &mut total, &mut files)?;
    Ok(StagedPackage {
        root: dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()),
        files,
    })
}

/// Walk `dir`, collecting every regular file under its package-relative path.
fn collect_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    total: &mut usize,
    files: &mut Vec<StagedFile>,
) -> Result<(), InstallError> {
    if depth >= 8 {
        return Err(InstallError::Limit(
            "the directory is nested too deeply".to_string(),
        ));
    }
    let entries = std::fs::read_dir(dir).map_err(|source| InstallError::Read {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let relative = path.strip_prefix(root).unwrap_or(&path);
        if is_ignored(relative) {
            continue;
        }
        if path.is_dir() {
            collect_dir(root, &path, depth + 1, total, files)?;
            continue;
        }
        if !path.is_file() {
            log::warn!("{}: not a regular file; skipped", path.display());
            continue;
        }
        let metadata = std::fs::metadata(&path).map_err(|source| InstallError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        if metadata.len() > MAX_FILE_BYTES as u64 {
            return Err(InstallError::Limit(format!(
                "{} is larger than {} MiB",
                relative.display(),
                MAX_FILE_BYTES / (1024 * 1024)
            )));
        }
        *total = total.saturating_add(metadata.len() as usize);
        if *total > MAX_TOTAL_BYTES {
            return Err(InstallError::Limit(format!(
                "the package is larger than {} MiB",
                MAX_TOTAL_BYTES / (1024 * 1024)
            )));
        }
        let bytes = std::fs::read(&path).map_err(|source| InstallError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        files.push(StagedFile {
            path: relative.to_path_buf(),
            bytes,
        });
        if files.len() > MAX_FILES {
            return Err(InstallError::Limit(format!(
                "the package holds more than {MAX_FILES} files"
            )));
        }
    }
    Ok(())
}

/// Read whatever a file picker returned: a `.zip`, a directory, or one script.
pub fn stage_path(path: &Path) -> Result<StagedPackage, InstallError> {
    if path.is_dir() {
        return stage_dir(path);
    }
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = if is_zip_source(&name) {
        let metadata = std::fs::metadata(path).map_err(|source| InstallError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        if metadata.len() > MAX_TOTAL_BYTES as u64 {
            return Err(InstallError::Limit(format!(
                "the archive is larger than {} MiB",
                MAX_TOTAL_BYTES / (1024 * 1024)
            )));
        }
        let bytes = std::fs::read(path).map_err(|source| InstallError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        return stage_zip(&bytes);
    } else {
        let metadata = std::fs::metadata(path).map_err(|source| InstallError::Read {
            path: path.to_path_buf(),
            source,
        })?;
        if metadata.len() > crate::url::MAX_PLUGIN_BYTES as u64 {
            return Err(InstallError::Limit(format!(
                "the file is larger than {} bytes",
                crate::url::MAX_PLUGIN_BYTES
            )));
        }
        std::fs::read(path).map_err(|source| InstallError::Read {
            path: path.to_path_buf(),
            source,
        })?
    };
    Ok(StagedPackage {
        root: None,
        files: vec![StagedFile {
            path: PathBuf::from(name),
            bytes,
        }],
    })
}

/// What kind of file this is, for the prompt: text it can show, a picture it
/// can draw, or something it can only name.
pub fn kind_of(path: &Path, bytes: &[u8]) -> FileKind {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "ico" | "svg"
    ) {
        return FileKind::Image;
    }
    let text_like = match std::str::from_utf8(bytes) {
        Ok(text) => text
            .chars()
            .all(|character| !character.is_control() || matches!(character, '\t' | '\n' | '\r')),
        Err(_) => false,
    };
    if text_like {
        FileKind::Text
    } else {
        FileKind::Binary
    }
}

/// Write `files` as a package directory `dir/name`, staged beside the target.
///
/// A failure leaves nothing behind: the staging directory is removed and the
/// sentence is returned, because a half-written package is a plugin that runs
/// whenever discovery next looks.
pub fn write_package(
    dir: &Path,
    name: &str,
    files: &[StagedFile],
    replace: bool,
) -> Result<PathBuf, InstallError> {
    if !valid_package_name(name) {
        return Err(InstallError::Path(format!("invalid package name {name:?}")));
    }
    if files.is_empty() {
        return Err(InstallError::Path("the package has no files".to_string()));
    }
    crate::fsutil::create_private_dir(dir)
        .map_err(|e| InstallError::Move(format!("cannot create {}: {e}", dir.display())))?;
    let _installing = install_lock();
    let target = dir.join(name);
    if target.exists() && !replace {
        return Err(InstallError::NameTaken(target.clone()));
    }
    static STAGE: AtomicU64 = AtomicU64::new(0);
    let staging = dir.join(format!(
        ".download-{}-{}.tmp",
        std::process::id(),
        STAGE.fetch_add(1, Ordering::Relaxed)
    ));
    let written = (|| -> std::io::Result<()> {
        crate::fsutil::create_private_dir(&staging)?;
        for file in files {
            let path = staging.join(&file.path);
            if let Some(parent) = path.parent() {
                crate::fsutil::create_private_dir(parent)?;
            }
            crate::fsutil::write_private(&path, &file.bytes)?;
        }
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(InstallError::Move(format!("cannot stage {name}: {e}")));
    }
    // `rename` does not replace a directory, so an accepted replacement is
    // removed first: the reader has seen that it will be replaced.
    if target.exists() {
        let removed = if target.is_dir() {
            std::fs::remove_dir_all(&target)
        } else {
            std::fs::remove_file(&target)
        };
        if let Err(e) = removed {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(InstallError::Move(format!(
                "cannot replace {}: {e}",
                target.display()
            )));
        }
    }
    if let Err(e) = std::fs::rename(&staging, &target) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(InstallError::Move(format!("cannot install {name}: {e}")));
    }
    if let Some(entry) = crate::plugin::bundle_entry(&target) {
        crate::plugin::prepare_executable(&entry, true);
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_names_reject_traversal_and_separators() {
        assert!(valid_package_name("weather.1h"));
        assert!(valid_package_name("My Plugin (2)+x_y"));
        for name in ["", ".hidden", "a/b", "a\\b", "..", "a..b", "a\0b"] {
            assert!(!valid_package_name(name), "{name:?} must be refused");
        }
    }

    #[test]
    fn a_source_url_names_the_package() {
        assert_eq!(
            package_name_for("https://example.com/weather.sh"),
            "weather"
        );
        // The last segment is what names it, and a known plugin extension goes.
        assert_eq!(
            package_name_for("https://example.com/dir/status.1m.py"),
            "status.1m"
        );
        assert_eq!(package_name_for("https://example.com/fx.zip"), "fx.zip");
    }

    #[test]
    fn zip_sources_are_recognised() {
        assert!(is_zip_source("https://example.com/fx.zip"));
        assert!(is_zip_source("https://example.com/fx.ZIP?x=1#y"));
        assert!(!is_zip_source("https://example.com/fx/zip"));
        assert!(!is_zip_source("https://example.com/plugin.sh"));
    }

    #[test]
    fn file_kinds_come_from_the_extension_then_the_bytes() {
        assert_eq!(kind_of(Path::new("map.svg"), b"<svg/>"), FileKind::Image);
        assert_eq!(
            kind_of(Path::new("plugin.sh"), b"#!/bin/sh\necho hi\n"),
            FileKind::Text
        );
        assert_eq!(
            kind_of(Path::new("blob.bin"), &[0u8, 1, 2, 3]),
            FileKind::Binary
        );
    }
}
