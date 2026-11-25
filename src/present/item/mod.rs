//! The tray items: one per plugin, and the app's own.
//!
//! The app talks to an item through [`Item`] and creates them through
//! [`ItemHost`], so which toolkit owns an item is the backend's business. This
//! module owns the vocabulary; `trayicon.rs` and `sni.rs` own the items, and
//! [`items`] is the one place that chooses between them.

use crate::menu;
use crate::scheduler::PluginState;
use crate::theme::Theme;
use crate::tray::{Activate, Presentation, Sink};

// The two backends, one per platform family: `tray-icon`'s `NSStatusItem` /
// `Shell_NotifyIcon` item, and the Linux `StatusNotifierItem` this process owns.
#[cfg(not(target_os = "linux"))]
pub(crate) mod trayicon;

/// One tray item: a plugin's, or the app's.
pub(crate) trait Item {
    /// Screen rect of the icon, where the platform reports one. A
    /// StatusNotifier item does not.
    fn rect(&self) -> Option<crate::tray::Rect>;
    fn visible(&self) -> bool;
    fn set_visible(&self, visible: bool);
    /// Ask the platform to show the menu now, where the app presents menus.
    /// A StatusNotifier host opens the menu itself, so nothing calls this there.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    fn show_menu(&self);
    /// Publish `menu`, or withdraw it where the webview popup presents it.
    fn set_menu(&self, menu: Option<menu::BuiltMenu>);
    /// Whether a click opens the menu, where the platform lets us choose.
    fn set_click_policy(&self, left: bool, right: bool);
    /// Draw the plugin's current state into the item.
    fn update(&self, state: &PluginState, theme: Theme, scale: f32, compact: bool);
}

/// What an item is created from: the plugin's state, the drawing scale, how the
/// item presents itself, and the sinks it reports through.
pub(crate) struct ItemRequest<'a> {
    pub state: &'a PluginState,
    pub theme: Theme,
    pub scale: f32,
    pub presentation: Presentation,
    pub events: &'a Sink,
    pub activate: &'a Activate,
}

/// Creates the items this platform's toolkit owns.
pub(crate) trait ItemHost {
    fn create(&mut self, request: ItemRequest<'_>, menu: menu::BuiltMenu) -> Option<Box<dyn Item>>;

    fn create_app(
        &mut self,
        theme: Theme,
        scale: f32,
        menu: menu::BuiltMenu,
        events: &Sink,
        activate: &Activate,
    ) -> Option<Box<dyn Item>>;
}

/// The item host of this build.
pub(crate) fn items() -> PlatformItems {
    PlatformItems
}

#[cfg(not(target_os = "linux"))]
pub(crate) use trayicon::Items as PlatformItems;

#[cfg(target_os = "linux")]
mod sni;

#[cfg(target_os = "linux")]
pub(crate) use sni::Items as PlatformItems;
