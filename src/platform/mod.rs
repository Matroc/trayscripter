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

pub use imp::default_environment_command;
pub use imp::default_plugin_dir;
pub use imp::default_presentation_command;
pub use imp::default_presentation_script;
#[cfg(all(unix, not(target_os = "macos")))]
pub use imp::display_env;
pub use imp::open_url;
pub use imp::os_version;

/// The default environment body: a POSIX shell script, which is what every
/// environment that can run a plugin reads.
pub fn default_environment_script() -> String {
    "#!/bin/sh\nexec {shebang} {script} {args}\n".to_string()
}

/// Path of the central application log file.
pub fn log_file_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Library")
            .join("Logs")
            .join("trayscripter")
            .join("trayscripter.log")
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        dirs::state_dir()
            .or_else(dirs::data_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("trayscripter")
            .join("trayscripter.log")
    }
    #[cfg(windows)]
    {
        data_root()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("trayscripter")
            .join("logs")
            .join("trayscripter.log")
    }
}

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
