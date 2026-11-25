//! The Linux item: a `StatusNotifierItem` this process owns.
//!
//! Everything a StatusNotifier host requires lives in this file — the item
//! respawn on a menu-owner change, the placeholder view that keeps a silent
//! plugin registrable, the pixmaps — so `tray/mod.rs` holds policy alone and
//! the engine item lives beside this one.

use super::{Item, ItemHost, ItemRequest};
use crate::menu;
use crate::scheduler::PluginState;
use crate::theme::Theme;
use crate::tray::{sni, tooltip, Activate, Presentation, Rect, Sink};
use std::sync::Arc;

/// The item host of a Linux build.
pub(crate) struct Items;

impl ItemHost for Items {
    fn create(&mut self, request: ItemRequest<'_>, menu: menu::BuiltMenu) -> Option<Box<dyn Item>> {
        create(
            request.state,
            request.theme,
            request.scale,
            request.presentation,
            menu,
            request.events,
            request.activate,
        )
        .map(|item| Box::new(item) as Box<dyn Item>)
    }

    fn create_app(
        &mut self,
        theme: Theme,
        scale: f32,
        menu: menu::BuiltMenu,
        events: &Sink,
        activate: &Activate,
    ) -> Option<Box<dyn Item>> {
        create_app(theme, scale, menu, events, activate).map(|item| Box::new(item) as Box<dyn Item>)
    }
}

/// One item of a plugin or of the app.
pub(crate) struct Tray {
    inner: Inner,
    /// What the item is doing, kept in step by [`Tray::set_visible`]: the
    /// sentinel decision reads it, and a flag that only the creator wrote would
    /// describe the moment of creation forever.
    visible: std::cell::Cell<bool>,
}

struct Inner {
    id: String,
    /// True when the host presents the menu, false when the webview popup
    /// does; the item declares itself accordingly and is replaced on a change.
    host_menu: std::cell::Cell<bool>,
    item: std::cell::RefCell<Box<dyn sni::Handle>>,
    /// The last view pushed to the item. A respawn starts from it instead of
    /// from an empty view: a host that registers an item with no pixmap may
    /// never draw that item, even once the icon arrives.
    view: std::cell::RefCell<sni::View>,
    events: Sink,
    activate: Activate,
}

impl Inner {
    fn spawn(
        id: &str,
        host_menu: bool,
        view: sni::View,
        events: &Sink,
        activate: &Activate,
    ) -> Result<Self, String> {
        Ok(Self {
            id: id.to_string(),
            host_menu: std::cell::Cell::new(host_menu),
            item: std::cell::RefCell::new(spawn_item(
                id,
                host_menu,
                view.clone(),
                Arc::clone(events),
                Arc::clone(activate),
            )?),
            view: std::cell::RefCell::new(view),
            events: Arc::clone(events),
            activate: Arc::clone(activate),
        })
    }

    /// Replace the item when the menu's owner changed, because that decision is
    /// compiled into the item's `ItemIsMenu`.
    fn ensure_owner(&self, host_menu: bool) {
        if self.host_menu.get() == host_menu {
            return;
        }
        self.host_menu.set(host_menu);
        // The respawned item starts from what the old one showed: registering an
        // item with no pixmap is the case that leaves it undrawn for good.
        let view = self.view.borrow().clone();
        match spawn_item(
            &self.id,
            host_menu,
            view,
            Arc::clone(&self.events),
            Arc::clone(&self.activate),
        ) {
            Ok(item) => {
                self.item.replace(item);
                log::debug!("tray item of {} respawned for its new menu owner", self.id);
            }
            Err(e) => log::warn!("cannot respawn the tray item of {}: {e}", self.id),
        }
    }

    /// Apply a change to the view: to this copy first, then to the live item,
    /// so a respawn can start from what the item was showing.
    fn update(&self, f: impl Fn(&mut sni::View) + Send + Sync + 'static) {
        if let Ok(mut view) = self.view.try_borrow_mut() {
            f(&mut view);
        }
        self.item.borrow().update_view(Box::new(f));
    }

    fn set_tooltip(&self, text: &str) {
        let text = text.to_string();
        self.update(move |view| view.set_tooltip(text.clone()));
    }
}

fn spawn_item(
    id: &str,
    host_menu: bool,
    view: sni::View,
    events: Sink,
    activate: Activate,
) -> Result<Box<dyn sni::Handle>, String> {
    Ok(if host_menu {
        Box::new(sni::Item::<true>::spawn(id, view, events, activate)?)
    } else {
        Box::new(sni::Item::<false>::spawn(id, view, events, activate)?)
    })
}

impl Item for Tray {
    /// A StatusNotifier item reports no screen rect.
    fn rect(&self) -> Option<Rect> {
        let _ = &self.inner;
        None
    }

    fn visible(&self) -> bool {
        self.visible.get()
    }

    fn set_visible(&self, visible: bool) {
        self.visible.set(visible);
        self.inner.update(move |view| view.set_visible(visible));
    }

    /// A StatusNotifier host opens the menu itself, so the app never asks.
    fn show_menu(&self) {}

    /// Publish `menu`, or withdraw it where the webview popup presents it.
    fn set_menu(&self, menu: Option<menu::BuiltMenu>) {
        // Who presents the menu is compiled into the item's `ItemIsMenu`, so a
        // change of owner replaces the item.
        self.inner.ensure_owner(menu.is_some());
        let entries = menu.map(|built| built.menu).unwrap_or_default();
        self.inner
            .update(move |view| view.set_menu(entries.clone()));
    }

    /// A StatusNotifier item always opens its menu on a left click.
    fn set_click_policy(&self, _left: bool, _right: bool) {}

    fn update(&self, state: &PluginState, theme: Theme, scale: f32, compact: bool) {
        update(self, state, theme, scale, compact);
    }
}

/// Create a plugin's item.
pub(crate) fn create(
    state: &PluginState,
    theme: Theme,
    scale: f32,
    presentation: Presentation,
    menu: menu::BuiltMenu,
    events: &Sink,
    activate: &Activate,
) -> Option<Tray> {
    let view = initial_view(
        state,
        theme,
        scale,
        presentation.attach_menu.then_some(menu.menu),
    );
    let inner = match Inner::spawn(
        &state.plugin.id,
        presentation.attach_menu,
        view,
        events,
        activate,
    ) {
        Ok(inner) => inner,
        Err(e) => {
            log::error!("cannot create tray icon for {}: {e}", state.plugin.name());
            return None;
        }
    };
    // The first update corrects this from the plugin's actual content.
    Some(Tray {
        inner,
        visible: std::cell::Cell::new(true),
    })
}

/// Draw a plugin's current state into the item.
pub(crate) fn update(tray: &Tray, state: &PluginState, theme: Theme, scale: f32, _compact: bool) {
    // A plugin that cannot run has nothing to say in the tray: its item is
    // hidden rather than turned into an error glyph, so a session whose plugins
    // all fail shows the app icon and nothing else. The failure is reported in
    // the `trayscripter → Plugins` menu and in the configuration window, where
    // it can be acted on.
    if state.error().is_some() {
        tray.set_visible(false);
        return;
    }
    let Some(line) = state.current_header() else {
        tray.set_visible(false);
        return;
    };
    let view = crate::tray::row_for(line, state, theme, scale, true);
    if !crate::tray::render::has_visible_content(&view) {
        tray.set_visible(false);
        return;
    }
    // Linux is always compact: the panel draws one bitmap and no label.
    let images = crate::tray::render::compact_pixmaps(&view, theme, scale);
    if images.is_empty() {
        tray.set_visible(false);
        return;
    }
    let icons = sni::icons(&images);
    tray.inner.update(move |view| {
        view.set_icons(icons.clone());
        view.set_title(String::new());
    });
    tray.inner.set_tooltip(&tooltip(state));
    tray.set_visible(true);
}

/// Create the app's own item.
pub(crate) fn create_app(
    theme: Theme,
    scale: f32,
    menu: menu::BuiltMenu,
    events: &Sink,
    activate: &Activate,
) -> Option<Tray> {
    // The app tray is identified by the app icon alone; text would widen it
    // next to the plugin icons it sits beside.
    let mut line = crate::model::MenuLine::plain("");
    line.icon = Some(crate::appicon::SYMBOL.to_string());
    let view = crate::present::row(
        &line,
        &crate::present::tray_context(
            theme,
            scale,
            None,
            (22.0 * scale).round().max(1.0) as u32,
            "trayscripter",
        ),
    );
    let view = sni::View::default()
        .with_icons(sni::icons(&crate::tray::render::compact_pixmaps(
            &view, theme, scale,
        )))
        .with_title("trayscripter".to_string())
        .with_tooltip("trayscripter".to_string())
        .with_visible(true)
        .with_menu(menu.menu);
    let inner = match Inner::spawn("trayscripter:app", true, view, events, activate) {
        Ok(inner) => inner,
        Err(e) => {
            log::error!("cannot create application tray icon: {e}");
            return None;
        }
    };
    Some(Tray {
        inner,
        visible: std::cell::Cell::new(true),
    })
}

/// What a plugin's item shows the moment it registers: a host that finds no
/// icon when the item appears logs `No icon name or pixmap given` and never
/// draws it, so the first view is never empty.
fn initial_view(
    state: &PluginState,
    theme: Theme,
    scale: f32,
    menu: Option<crate::tray::Menu>,
) -> sni::View {
    let images = match state.current_header().filter(|_| state.error().is_none()) {
        Some(line) => {
            let view = crate::tray::row_for(line, state, theme, scale, true);
            crate::tray::render::compact_pixmaps(&view, theme, scale)
        }
        // A failed or silent plugin has nothing to show: the placeholder below
        // keeps the item registrable, and `update` keeps it invisible until a
        // run succeeds.
        None => Vec::new(),
    };
    // A host that registers an item without any pixmap logs
    // `No icon name or pixmap given` and never draws it, even after the icon
    // arrives, so a placeholder keeps the item registrable while a plugin has
    // not produced a header yet.
    let icons = if images.is_empty() {
        sni::icons(&[(1, 1, vec![0, 0, 0, 0])])
    } else {
        sni::icons(&images)
    };
    sni::View::default()
        .with_icons(icons)
        .with_tooltip(tooltip(state))
        .with_visible(!images.is_empty())
        .with_menu(menu.unwrap_or_default())
}
