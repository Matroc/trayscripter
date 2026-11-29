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

/// A recorder in place of the toolkit: what each item was told, for a test that
/// drives `Presentation` with no session and no status-notifier host.
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod fake {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Everything one item was told to do.
    #[derive(Debug, Default)]
    pub struct ItemState {
        pub visible: bool,
        pub installed: usize,
        pub withdrawn: usize,
        pub click_policy: Option<(bool, bool)>,
        pub updates: usize,
        /// The row the item would draw: the same `tray::row_for` the real
        /// backends use, so a test reads the text and picture, not a blank.
        pub text: Option<String>,
        pub has_picture: bool,
    }

    pub type Shared = Arc<Mutex<ItemState>>;

    pub struct FakeItem {
        state: Shared,
    }

    impl Item for FakeItem {
        fn rect(&self) -> Option<crate::tray::Rect> {
            None
        }

        fn visible(&self) -> bool {
            self.state
                .lock()
                .map(|state| state.visible)
                .unwrap_or(false)
        }

        fn set_visible(&self, visible: bool) {
            if let Ok(mut state) = self.state.lock() {
                state.visible = visible;
            }
        }

        fn show_menu(&self) {}

        fn set_menu(&self, menu: Option<menu::BuiltMenu>) {
            if let Ok(mut state) = self.state.lock() {
                if menu.is_some() {
                    state.installed += 1;
                } else {
                    state.withdrawn += 1;
                }
            }
        }

        fn set_click_policy(&self, left: bool, right: bool) {
            if let Ok(mut state) = self.state.lock() {
                state.click_policy = Some((left, right));
            }
        }

        fn update(&self, state: &PluginState, theme: Theme, scale: f32, compact: bool) {
            let row = state
                .current_header()
                .map(|line| crate::tray::row_for(line, state, theme, scale, compact));
            if let Ok(mut record) = self.state.lock() {
                record.updates += 1;
                record.text = row.as_ref().map(|row| row.text.label.clone());
                record.has_picture = row.as_ref().is_some_and(|row| row.picture.is_some());
                // The real backends show an item only while it has something to
                // draw; the recorder keeps that rule.
                record.visible = row.is_some();
            }
        }
    }

    /// Every item the presentation created, in creation order.
    #[derive(Default)]
    pub struct Log {
        pub items: Vec<Shared>,
        pub app: Option<Shared>,
    }

    /// An `ItemHost` that records instead of drawing.
    #[derive(Default, Clone)]
    pub struct FakeHost {
        pub log: std::sync::Arc<Mutex<Log>>,
    }

    impl FakeHost {
        fn record(&self) -> Shared {
            let state: Shared = Arc::default();
            if let Ok(mut log) = self.log.lock() {
                log.items.push(Arc::clone(&state));
            }
            state
        }
    }

    impl ItemHost for FakeHost {
        fn create(
            &mut self,
            _request: ItemRequest<'_>,
            _menu: menu::BuiltMenu,
        ) -> Option<Box<dyn Item>> {
            Some(Box::new(FakeItem {
                state: self.record(),
            }))
        }

        fn create_app(
            &mut self,
            _theme: Theme,
            _scale: f32,
            _menu: menu::BuiltMenu,
            _events: &Sink,
            _activate: &Activate,
        ) -> Option<Box<dyn Item>> {
            let state: Shared = Arc::default();
            if let Ok(mut log) = self.log.lock() {
                log.app = Some(Arc::clone(&state));
            }
            Some(Box::new(FakeItem { state }))
        }
    }
}
