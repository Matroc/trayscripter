use std::fs;
use std::io::Write;
use std::path::Path;

pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        let result = builder.create(path);
        if result.is_ok() {
            warn_if_not_private(path);
        }
        result
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(path)
    }
}

/// An existing directory keeps its mode; tokens, scripts and logs live under
/// these paths, so a group- or world-writable one is worth a warning.
#[cfg(not(unix))]
pub fn warn_if_not_private(path: &Path) {
    let _ = path;
}

/// An existing directory keeps its mode; tokens, scripts and logs live under
/// these paths, so one another user can *write* into is worth a warning: that
/// is what lets them plant a script this process runs or replace the endpoint
/// file. A directory that is merely readable — the 755 an older version left,
/// or the 700 `~/Library/Application Support` itself — cannot be influenced.
#[cfg(unix)]
pub fn warn_if_not_private(path: &Path) {
    use std::os::unix::fs::MetadataExt;
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    if !metadata.is_dir() {
        return;
    }
    let unsafe_bits = metadata.mode() & 0o022;
    let owned = metadata.uid() == unsafe { libc::geteuid() };
    if unsafe_bits != 0 || !owned {
        log::warn!(
            "{} is not a private directory (mode {:o}); another user may influence its contents",
            path.display(),
            metadata.mode() & 0o777
        );
    }
}

/// Write a private file, refusing to follow a symlink that is already there:
/// these paths are predictable, and a same-user process could point one at a
/// file it wants truncated.
pub fn write_private(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    if let Ok(metadata) = fs::symlink_metadata(path) {
        if metadata.file_type().is_symlink() {
            return Err(std::io::Error::other(format!(
                "{} is a symlink; refusing to write through it",
                path.display()
            )));
        }
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
        // O_NOFOLLOW closes the race between the check above and the open.
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    file.write_all(contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Replace `target` with `contents` atomically: a private temporary file in the
/// same directory, then a rename over the target.
///
/// The temporary name carries the process and a counter, so two writers in one
/// directory never share it.
pub fn replace_private(target: &Path, contents: &[u8]) -> std::io::Result<()> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let name = target
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let tmp = target.with_file_name(format!(
        ".{name}.{}-{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    write_private(&tmp, contents)?;
    match fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Write a file that is meant to be executed, and only by its owner: created
/// with mode 0700 and never through a symlink.
pub fn write_private_executable(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    if let Ok(metadata) = fs::symlink_metadata(path) {
        if metadata.file_type().is_symlink() {
            return Err(std::io::Error::other(format!(
                "{} is a symlink; refusing to write through it",
                path.display()
            )));
        }
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o700);
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(path)?;
    file.write_all(contents)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// The permissions these paths are created with, and the symlink refusal that
/// keeps a predictable file name from becoming a write into someone's file.
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    fn temp(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("trayscripter-fsutil-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A directory this process creates is private, and one that already exists
    /// keeps the mode its owner chose (only a warning is logged).
    #[test]
    fn a_created_directory_is_private() {
        let root = temp("dir");
        create_private_dir(&root).expect("the directory is created");
        let mode = std::fs::metadata(&root).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o700, "only the owner may write or read it");
        // An existing 755 directory is left alone, not re-chmoded.
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        create_private_dir(&root).expect("an existing directory is accepted");
        let mode = std::fs::metadata(&root).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o755, "the owner's mode is respected");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A private file is written owner-only and replaced whole; a symlink at
    /// the same name is refused rather than followed.
    #[test]
    fn a_private_file_refuses_a_symlink() {
        let root = temp("file");
        std::fs::create_dir_all(&root).unwrap();
        let target = root.join("real");
        write_private(&target, b"one").expect("the first write");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "one");
        let mode = std::fs::metadata(&target).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600, "only the owner may read it");
        write_private(&target, b"two").expect("the replacement");
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "two",
            "no tail is left"
        );

        let victim = root.join("victim");
        std::fs::write(&victim, b"keep me").unwrap();
        let link = root.join("link");
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        assert!(
            write_private(&link, b"overwritten").is_err(),
            "a symlink is refused"
        );
        assert_eq!(
            std::fs::read_to_string(&victim).unwrap(),
            "keep me",
            "the file the link pointed at is untouched"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
