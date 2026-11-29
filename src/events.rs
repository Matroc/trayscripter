//! The application's one event queue, behind a trait.
//!
//! Everything that hands work back to the run loop holds a [`Shared`] sink
//! instead of tao's proxy, so code that today can only run inside an event loop
//! can be driven by a sink that records what it was given. Only `app`'s binary
//! path knows tao.
//!
//! `send_event` reports `false` when the loop is gone, which is what an
//! `EventLoopProxy`'s error meant before: the sender stops.

use std::sync::Arc;

use std::sync::mpsc;

use crate::control::{ControlRequest, ControlResponse};
use crate::runner;
use crate::scheduler::RefreshReason;
use crate::tray;

/// Where an event goes: the run loop, or a recorder in a test.
pub trait Sink: Send + Sync {
    /// Hand `event` to the loop; `false` when it is gone.
    fn send_event(&self, event: UserEvent) -> bool;
}

/// The sink every surface shares. Cloneable, so the tray, the hotkeys and the
/// control server each hold their own reference to the same queue.
pub type Shared = Arc<dyn Sink>;

pub enum UserEvent {
    /// An activated menu entry, by action id.
    Menu(String),
    Tray(tray::Event),
    /// A global `shortcut=` chord was pressed; the payload is the hotkey id.
    Hotkey(u32),
    /// A shortcut pressed on a Wayland session: the portal names the chord it
    /// was asked for, and the binding belongs to the user.
    PortalShortcut(String),
    RunDone {
        /// Plugin id: a `reload_plugins` between spawn and completion can
        /// change every index in `states`.
        plugin: crate::plugin::PluginId,
        result: runner::RunResult,
        reason: RefreshReason,
        seq: u64,
    },
    StreamFrame {
        plugin: crate::plugin::PluginId,
        seq: u64,
        frame: String,
        truncated: bool,
        /// Reason the stream was started; a stream keeps it for every frame.
        reason: RefreshReason,
    },
    StreamEnded {
        plugin: crate::plugin::PluginId,
        seq: u64,
        status: Option<i32>,
        stderr: String,
        cancelled: bool,
    },
    Refresh {
        plugin: crate::plugin::PluginId,
        reason: RefreshReason,
    },
    Tick,
    /// `webview=true` asked for an embedded document window.
    OpenWebView {
        plugin: crate::plugin::PluginId,
        request: crate::webview::DocumentRequest,
    },
    /// A menu process died without showing its menu, after its own retry.
    MenuProcessFailed {
        plugin: crate::plugin::PluginId,
    },
    /// A menu process ended on its own: the page closed itself (a row, Escape)
    /// or the compositor destroyed its window. Either way the menu is gone and
    /// the next click must be able to open a new one.
    MenuProcessEnded {
        plugin: crate::plugin::PluginId,
    },
    /// A message from an open menu's page.
    WebviewIpc {
        plugin: crate::plugin::PluginId,
        message: String,
    },
    /// A document page finished loading; its `zoom` script is applied then.
    WebviewZoom {
        plugin: crate::plugin::PluginId,
    },
    Control {
        request: ControlRequest,
        reply: mpsc::Sender<ControlResponse>,
    },
    /// A `trayscripter://` command a menu row named in `href`, run here so it
    /// needs neither the OS opener nor a registered handler.
    Scheme {
        url: String,
    },
    /// A deferred scheme command finished; its message goes to the log.
    SchemeApplied {
        outcome: Result<String, String>,
        /// Whether a plugin set may have changed and must be rediscovered.
        reload: bool,
    },
    /// A downloaded `setephemeralplugin?src=` script arrived.
    SchemeDownloaded {
        name: String,
        body: Vec<u8>,
        exit_after: Option<u64>,
    },
    /// What a confirmation was waiting for arrived, or the fetch failed: the
    /// package's own root name when the source carried one, and its files.
    ConfirmationReady {
        id: u64,
        outcome: Result<(Option<String>, Vec<crate::package::StagedFile>), String>,
    },
}
