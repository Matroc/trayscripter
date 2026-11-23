//! The small platform seams: the operations that reach the desktop, behind one
//! trait each.
//!
//! A caller says what it needs (show this notification, write that file, ask
//! for a path) and never branches on the platform itself: the backend for the
//! running system is chosen in [`super`], where the `cfg` lives.

use std::path::PathBuf;

/// The desktop's own notification service.
pub trait Notifier: Send + Sync {
    /// Put the delegate in place before anything is posted, where the platform
    /// delivers a click only to a delegate that was already there.
    fn prepare(&self);

    /// Show one notification, or say why it could not be shown.
    fn send(&self, notification: &crate::url::Notification) -> Result<(), String>;
}

/// Run at login, through the platform's own mechanism.
pub trait Autostart {
    fn set_enabled(&self, enabled: bool) -> Result<(), String>;
}

/// Hand a URL or a path to the desktop's opener.
pub trait Opener {
    fn open_url(&self, url: &str) -> Result<(), String>;
}

/// The system's global-shortcut registration.
///
/// Not `Send`: the Windows manager owns a handle that is only valid on the
/// thread that created it, and the registry lives on the event loop's thread.
pub trait HotkeyHost {
    /// Make the registered chords exactly the ones in `wanted`.
    fn sync(&mut self, wanted: &std::collections::BTreeMap<String, crate::hotkey::Shortcut>);
    /// The action a registration id stands for.
    fn action_for(&self, id: u32) -> Option<String>;
    /// The action a chord stands for, in the spelling a portal reports.
    fn action_for_chord(&self, chord: &str) -> Option<String>;
}

/// The desktop's file and directory chooser.
pub trait FilePicker {
    /// The chosen file, or `None` when the dialog was cancelled.
    fn pick_file(&self, title: &str, filters: &[&str]) -> Option<PathBuf>;
    /// The chosen directory, or `None` when the dialog was cancelled.
    fn pick_directory(&self, title: &str) -> Option<PathBuf>;
}
