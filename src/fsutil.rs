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

/// Write a private file, refusing to follow a symlink that is already there:
/// these paths are predictable, and a same-user process could point one at a
/// file it wants truncated.
/// An existing directory keeps its mode; tokens, scripts and logs live under
/// these paths, so a group- or world-writable one is worth a warning.
#[cfg(not(unix))]
pub fn warn_if_not_private(path: &Path) {
    let _ = path;
}

/// An existing directory keeps its mode; tokens, scripts and logs live under
/// these paths, so a group- or world-writable one is worth a warning.
#[cfg(unix)]
pub fn warn_if_not_private(path: &Path) {
    use std::os::unix::fs::MetadataExt;
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    if !metadata.is_dir() {
        return;
    }
    let unsafe_bits = metadata.mode() & 0o077;
    let owned = metadata.uid() == unsafe { libc::geteuid() };
    if unsafe_bits != 0 || !owned {
        log::warn!(
            "{} is not a private directory (mode {:o}); another user may influence its contents",
            path.display(),
            metadata.mode() & 0o777
        );
    }
}

pub fn write_private(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    write_private_inner(path, contents, false)
}

/// Like `write_private`, but fails with `AlreadyExists` when the path exists.
/// Used for single-instance registrations.
pub fn create_private(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    write_private_inner(path, contents, true)
}

fn write_private_inner(path: &Path, contents: &[u8], exclusive: bool) -> std::io::Result<()> {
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
    options
        .write(true)
        .create(true)
        .truncate(true)
        .create_new(exclusive);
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
