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

pub mod seams;

pub use imp::default_environment_command;
pub use imp::default_environment_path;
pub use imp::default_plugin_dir;
pub use imp::default_presentation_command;
pub use imp::default_presentation_script;
#[cfg(all(unix, not(target_os = "macos")))]
pub use imp::display_env;
pub use imp::os_version;

/// The desktop's own notification service, prepared for posting.
pub fn notifier() -> &'static dyn seams::Notifier {
    &NOTIFIER
}

/// Run at login through the platform's own mechanism.
pub fn autostart() -> &'static dyn seams::Autostart {
    &AUTOSTART
}

/// The desktop's opener for a URL or a path.
pub fn opener() -> &'static dyn seams::Opener {
    &OPENER
}

/// The system's global-shortcut registration, when this session has one.
pub fn hotkeys(
    notify: impl Fn(&str) + Send + Sync + 'static,
) -> Option<Box<dyn seams::HotkeyHost>> {
    crate::hotkey::Registry::new(notify)
        .map_err(|e| log::warn!("global hotkeys unavailable: {e}"))
        .ok()
        .map(|registry| Box::new(registry) as Box<dyn seams::HotkeyHost>)
}

/// The desktop's file and directory chooser.
pub fn picker() -> &'static dyn seams::FilePicker {
    &PICKER
}

static NOTIFIER: DesktopNotifier = DesktopNotifier;
static AUTOSTART: DesktopAutostart = DesktopAutostart;
static OPENER: DesktopOpener = DesktopOpener;
static PICKER: DesktopPicker = DesktopPicker;

/// The notification service this build posts through.
struct DesktopNotifier;

impl seams::Notifier for DesktopNotifier {
    fn prepare(&self) {
        crate::notify::prepare();
    }

    fn send(&self, notification: &crate::url::Notification) -> Result<(), String> {
        crate::notify::send(notification)
    }
}

/// Login items and autostart entries.
struct DesktopAutostart;

impl seams::Autostart for DesktopAutostart {
    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        crate::autostart::set_enabled(enabled)
    }
}

/// The platform's own URL opener.
struct DesktopOpener;

impl seams::Opener for DesktopOpener {
    fn open_url(&self, url: &str) -> Result<(), String> {
        imp::open_url(url)
    }
}

/// The platform's own chooser. On Linux it is the XDG desktop portal, so the
/// dialog is KDE's or GNOME's own and needs no GSettings schema of ours.
struct DesktopPicker;

impl seams::FilePicker for DesktopPicker {
    fn pick_file(&self, title: &str, filters: &[&str]) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if !filters.is_empty() {
            dialog = dialog.add_filter("Plugins and packages", filters);
        }
        let started = std::time::Instant::now();
        chooser(dialog.pick_file(), started)
    }

    fn pick_directory(&self, title: &str) -> Option<PathBuf> {
        let dialog = rfd::FileDialog::new()
            .set_title(title)
            .set_directory(crate::platform::default_plugin_dir());
        let started = std::time::Instant::now();
        chooser(dialog.pick_folder(), started)
    }
}

/// Report what the chooser did. Returning faster than a dialog can be drawn
/// means none opened at all — not a cancellation, and the person needs to know
/// why, because the field they were pointing at is still empty.
fn chooser(picked: Option<PathBuf>, started: std::time::Instant) -> Option<PathBuf> {
    match &picked {
        Some(path) => log::info!("chooser returned {}", path.display()),
        None if started.elapsed() < std::time::Duration::from_secs(1) => {
            // Linux asks the XDG portal first and falls back to `zenity`; the
            // other platforms ask the desktop's own API, which either answers
            // or is not there.
            #[cfg(target_os = "linux")]
            log::warn!(
                "no chooser opened: the XDG desktop portal is not running and zenity is not installed, so type the path in the field instead"
            );
            #[cfg(not(target_os = "linux"))]
            log::warn!("no chooser opened; type the path in the field instead");
        }
        None => log::info!("chooser cancelled"),
    }
    picked
}

/// The default environment body: a POSIX shell script, which is what every
/// environment that can run a plugin reads.
pub fn default_environment_script() -> String {
    "#!/bin/sh\nexec {shebang} {plugin} {args}\n".to_string()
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

/// Why the tray cannot start here, when the session offers nowhere to draw it.
///
/// `tao` aborts inside GTK with a library message when neither variable is set,
/// which is what a tray started from `ssh`, a container or a cron job meets.
/// Only the environment counts: `display_env` discovers sockets for *child*
/// processes, and this process cannot borrow that discovery for its own toolkit.
pub fn display_refusal(wayland: Option<&str>, x11: Option<&str>) -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    {
        let named = |value: Option<&str>| value.is_some_and(|value| !value.trim().is_empty());
        if named(wayland) || named(x11) {
            return None;
        }
        Some(
            "no display: set WAYLAND_DISPLAY or DISPLAY, or start trayscripter from the desktop session that owns the tray",
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (wayland, x11);
        None
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::display_refusal;

    /// A tray needs a display, and the sentence names the two variables that
    /// give it one: `tao` otherwise aborts inside GTK with a library message.
    #[test]
    fn a_missing_display_is_refused_by_name() {
        let message = display_refusal(None, None).expect("no display is a refusal");
        assert!(message.contains("WAYLAND_DISPLAY"), "{message}");
        assert!(message.contains("DISPLAY"), "{message}");
        // A variable that is set to nothing is not a display.
        assert!(display_refusal(Some(""), Some("  ")).is_some());
        // Either one is enough.
        assert!(display_refusal(Some("wayland-0"), None).is_none());
        assert!(display_refusal(None, Some(":0")).is_none());
        assert!(display_refusal(Some("wayland-0"), Some(":0")).is_none());
    }
}
