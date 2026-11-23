//! The Linux item: a `StatusNotifierItem` this process owns.
//!
//! The body lives in `crate::tray`; this backend is the seam it will move
//! behind, so the call sites above it are already written against the trait.

use super::{Item, ItemHost, ItemRequest};
use crate::menu;
use crate::scheduler::PluginState;
use crate::theme::Theme;
use crate::tray::{Activate, Sink, Tray};

pub(crate) struct Items;

impl Item for Tray {
    /// A StatusNotifier item reports no screen rect.
    fn rect(&self) -> Option<crate::tray::Rect> {
        Tray::rect(self)
    }

    fn visible(&self) -> bool {
        Tray::visible(self)
    }

    fn set_visible(&self, visible: bool) {
        Tray::set_visible(self, visible);
    }

    fn show_menu(&self) {
        Tray::show_menu(self);
    }

    fn set_menu(&self, menu: Option<menu::BuiltMenu>) {
        Tray::set_menu(self, menu);
    }

    fn set_click_policy(&self, left: bool, right: bool) {
        Tray::set_click_policy(self, left, right);
    }

    fn update(&self, state: &PluginState, theme: Theme, scale: f32, compact: bool) {
        crate::tray::update(self, state, theme, scale, compact);
    }
}

impl ItemHost for Items {
    fn create(&mut self, request: ItemRequest<'_>, menu: menu::BuiltMenu) -> Option<Box<dyn Item>> {
        crate::tray::create(
            request.state,
            request.theme,
            request.scale,
            request.presentation,
            menu,
            request.events,
            request.activate,
        )
        .map(|tray| Box::new(tray) as Box<dyn Item>)
    }

    fn create_app(
        &mut self,
        theme: Theme,
        scale: f32,
        menu: menu::BuiltMenu,
        events: &Sink,
        activate: &Activate,
    ) -> Option<Box<dyn Item>> {
        crate::tray::create_app(theme, scale, menu, events, activate)
            .map(|tray| Box::new(tray) as Box<dyn Item>)
    }
}
