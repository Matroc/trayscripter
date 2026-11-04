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

#[cfg(windows)]
pub use imp::find_executable;
