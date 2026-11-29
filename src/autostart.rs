//! Starting the tray with the desktop session.
//!
//! Every platform has its own mechanism — an XDG autostart entry, a LaunchAgent
//! or a per-user `Run` value — and each one is a file or a key this app owns.
//! `set_enabled` is the only entry point: it writes or removes that entry so the
//! setting and the session agree.

#[cfg(not(windows))]
use std::path::Path;

/// The marker that says an autostart entry is this app's to remove.
#[cfg(all(unix, not(target_os = "macos")))]
const MARKER: &str = "X-Trayscripter-Managed=true";

/// Make the session-autostart entry match `enabled`. Idempotent: enabling
/// rewrites the entry (so a moved executable is picked up), disabling removes
/// only a file this app wrote.
#[cfg(not(windows))]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let path = path().ok_or_else(|| "cannot locate the autostart directory".to_string())?;
    set_enabled_at(enabled, &path)
}

/// The entry's location, or `None` when the platform has no directory for it.
#[cfg(all(unix, not(target_os = "macos")))]
fn path() -> Option<std::path::PathBuf> {
    dirs::config_dir().map(|config| config.join("autostart").join("trayscripter.desktop"))
}

#[cfg(target_os = "macos")]
fn path() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|home| home.join("Library/LaunchAgents/com.trayscripter.app.plist"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn contents(exe: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=trayscripter\n\
         Comment=Start the trayscripter tray when the desktop session starts\n\
         Exec=\"{exe}\"\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n\
         {MARKER}\n"
    )
}

#[cfg(target_os = "macos")]
fn contents(exe: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>Label</key><string>com.trayscripter.app</string>\n\
         <key>ProgramArguments</key><array><string>{}</string></array>\n\
         <key>RunAtLoad</key><true/>\n\
         </dict></plist>\n",
        xml_escape(exe)
    )
}

/// The three characters XML needs escaped inside a text node.
#[cfg(target_os = "macos")]
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Whether `text` is an entry this app wrote, and may therefore delete.
#[cfg(all(unix, not(target_os = "macos")))]
fn is_ours(text: &str) -> bool {
    text.contains(MARKER)
}

#[cfg(target_os = "macos")]
fn is_ours(text: &str) -> bool {
    text.contains("com.trayscripter.app")
}

/// Write or remove the entry at `path`. `false` removes only a file whose
/// content carries this app's marker, so a hand-written file of the same name
/// is left alone.
#[cfg(not(windows))]
fn set_enabled_at(enabled: bool, path: &Path) -> Result<(), String> {
    if enabled {
        // A file a package manager owns is a symlink into its own store, and
        // the session reads that entry. Writing here would replace the link
        // with a copy that goes stale on the next update.
        let managed =
            std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink());
        if managed {
            log::info!(
                "the autostart entry at {} is managed outside trayscripter; leaving it alone",
                path.display()
            );
            return Ok(());
        }
        let exe = std::env::current_exe()
            .and_then(|path| path.canonicalize())
            .map_err(|e| format!("cannot find the executable: {e}"))?;
        let exe = exe.to_string_lossy();
        if exe.contains('"') {
            return Err("the executable path contains a quote".to_string());
        }
        // An ordinary configuration directory: `create_private_dir` would warn
        // that `~/.config/autostart` is not private, which is the session's
        // business, not this app's.
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        crate::fsutil::write_private(path, contents(&exe).as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        log::info!("enabled running at startup: {}", path.display());
        return Ok(());
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    if !is_ours(&text) {
        log::debug!("{} was not written by this app; left alone", path.display());
        return Ok(());
    }
    std::fs::remove_file(path).map_err(|e| format!("cannot remove {}: {e}", path.display()))?;
    log::info!("disabled running at startup");
    Ok(())
}

/// The per-user `Run` key the session reads at sign-in.
#[cfg(windows)]
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE: &str = "trayscripter";

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    // Plain, not canonicalised: `canonicalize` answers with an extended-length
    // `\\?\C:\…` path, and a registry command line does not accept that form.
    let exe = std::env::current_exe().map_err(|e| format!("cannot find the executable: {e}"))?;
    let exe = exe.to_string_lossy();
    if exe.contains('"') {
        return Err("the executable path contains a quote".to_string());
    }
    if enabled {
        let data = format!("\"{exe}\"");
        let status = reg(&[
            "add", RUN_KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &data, "/f",
        ])?;
        if !status.success() {
            return Err(format!("reg exited with {status}"));
        }
        log::info!("enabled running at startup");
        return Ok(());
    }
    // A value that is not there is already what the caller asked for.
    if !reg(&["query", RUN_KEY, "/v", VALUE])?.success() {
        return Ok(());
    }
    let status = reg(&["delete", RUN_KEY, "/v", VALUE, "/f"])?;
    if !status.success() {
        return Err(format!("reg exited with {status}"));
    }
    log::info!("disabled running at startup");
    Ok(())
}

/// The `Run` value is a file's worth of state, so `reg` exits tell the caller
/// what happened while its own console noise goes nowhere.
#[cfg(windows)]
fn reg(args: &[&str]) -> Result<std::process::ExitStatus, String> {
    let mut command = std::process::Command::new("reg");
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::platform::hide_console(&mut command);
    command.status().map_err(|e| format!("cannot run reg: {e}"))
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::set_enabled_at;
    use std::path::PathBuf;

    fn scratch(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-autostart-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        dir.join("trayscripter.desktop")
    }

    /// Enabling is idempotent and names the executable that ran it, so a moved
    /// or upgraded binary is what the next session starts.
    #[test]
    fn the_autostart_entry_is_written_and_removed() {
        let path = scratch("round-trip");
        set_enabled_at(true, &path).unwrap();
        set_enabled_at(true, &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let exe = std::env::current_exe()
            .and_then(|path| path.canonicalize())
            .unwrap();
        assert!(text.contains(&exe.to_string_lossy().to_string()), "{text}");
        set_enabled_at(false, &path).unwrap();
        set_enabled_at(false, &path).unwrap();
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Only a file this app wrote is deleted: another program may use the same
    /// name, and its session entry is not ours to remove.
    #[test]
    fn a_foreign_autostart_file_is_left_alone() {
        let path = scratch("foreign");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "[Desktop Entry]\nExec=/bin/true\n").unwrap();
        set_enabled_at(false, &path).unwrap();
        assert!(path.exists());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// A home-manager module publishes the entry as a store symlink. Enabling
    /// must not replace the link with a copy: the module owns the file.
    #[cfg(unix)]
    #[test]
    fn a_symlinked_autostart_entry_is_left_alone() {
        let path = scratch("symlink");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let target = path.parent().unwrap().join("managed.desktop");
        std::fs::write(&target, "[Desktop Entry]\nExec=/bin/managed\n").unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        set_enabled_at(true, &path).unwrap();
        assert!(
            std::fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_symlink(),
            "the link is still a link"
        );
        assert_eq!(std::fs::read_link(&path).unwrap(), target);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
