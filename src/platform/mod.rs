use std::path::PathBuf;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "unix.rs"]
mod imp;

#[cfg(windows)]
#[path = "windows.rs"]
mod imp;

pub use imp::default_plugin_dir;
pub use imp::open_url;
pub use imp::os_version;

/// Writable application-data root. Windows uses LocalAppData; other
/// platforms use `dirs::data_dir`.
pub fn data_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        dirs::data_local_dir()
    }
    #[cfg(not(windows))]
    {
        dirs::data_dir()
    }
}

#[cfg(windows)]
pub use imp::find_executable;

/// Hide console windows for helper processes started from the GUI subsystem.
pub fn hide_console(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}
