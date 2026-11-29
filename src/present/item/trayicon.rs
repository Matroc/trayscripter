//! The engine item: a `tray-icon` handle, on macOS and Windows.
//!
//! Everything platform-specific about it lives in this file — the builder's
//! menu flags, the templated icon on macOS, the title only a menu bar has — so
//! `tray/mod.rs` holds policy alone and the Linux item lives beside this one.

use super::{Item, ItemHost, ItemRequest};
use crate::menu;
#[cfg(target_os = "macos")]
use crate::present::RowView;
use crate::scheduler::PluginState;
use crate::theme::Theme;
use crate::tray::{
    tooltip, Activate, Button, ButtonState, ClickEvent, Event, Presentation, Rect, Sink,
    PRESENT_MENUS_OURSELVES,
};

/// The item host of a macOS or Windows build.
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
    icon: tray_icon::TrayIcon,
    /// What the item is doing, kept in step by [`Tray::set_visible`]: the
    /// sentinel decision reads it, and a flag that only the creator wrote would
    /// describe the moment of creation for ever.
    visible: std::cell::Cell<bool>,
}

impl Item for Tray {
    fn rect(&self) -> Option<Rect> {
        self.icon.rect().map(|rect| Rect {
            x: rect.position.x,
            y: rect.position.y,
            width: f64::from(rect.size.width),
            height: f64::from(rect.size.height),
        })
    }

    fn visible(&self) -> bool {
        self.visible.get()
    }

    fn set_visible(&self, visible: bool) {
        self.visible.set(visible);
        let _ = self.icon.set_visible(visible);
    }

    fn show_menu(&self) {
        self.icon.show_menu();
    }

    fn set_menu(&self, menu: Option<menu::BuiltMenu>) {
        match menu {
            Some(built) => self.icon.set_menu(Some(Box::new(built.menu))),
            None => self.icon.set_menu(None),
        }
    }

    fn set_click_policy(&self, left: bool, right: bool) {
        self.icon.set_show_menu_on_left_click(left);
        self.icon.set_show_menu_on_right_click(right);
    }

    fn update(&self, state: &PluginState, theme: Theme, scale: f32, compact: bool) {
        update(self, state, theme, scale, compact);
    }
}

impl Tray {
    fn set_tooltip(&self, text: &str) {
        let _ = self.icon.set_tooltip(Some(text));
    }
}

/// Create a plugin's item.
pub(crate) fn create(
    state: &PluginState,
    theme: Theme,
    scale: f32,
    presentation: Presentation,
    menu: menu::BuiltMenu,
    _events: &Sink,
    _activate: &Activate,
) -> Option<Tray> {
    let Presentation {
        compact,
        attach_menu,
    } = presentation;
    let mut builder = tray_icon::TrayIconBuilder::new()
        .with_id(state.plugin.id.clone())
        .with_tooltip(tooltip(state));
    if attach_menu {
        builder = builder.with_menu(Box::new(menu.menu));
    }
    if let Ok(placeholder) = tray_icon::Icon::from_rgba(vec![0, 0, 0, 0], 1, 1) {
        builder = builder.with_icon(placeholder);
    }
    builder = builder
        .with_menu_on_left_click(!PRESENT_MENUS_OURSELVES)
        .with_menu_on_right_click(!PRESENT_MENUS_OURSELVES);

    if let Some(line) = state.current_header() {
        let view = crate::tray::row_for(line, state, theme, scale, compact);
        if compact {
            if let Some((icon, templated)) = crate::tray::render::compact_icon(&view, theme, scale)
            {
                builder = with_icon(builder, Some(icon), templated);
            }
        } else {
            #[cfg(target_os = "macos")]
            {
                let (icon, template) = icon_for(&view, theme, scale);
                builder = with_icon(builder, icon, template);
                if let Some(title) = title_for(&view) {
                    builder = builder.with_title(title);
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        builder = builder.with_autosave_name(state.plugin.id.fnv8());
    }

    // A failing plugin is not shown at all: the item appears when a run
    // succeeds (`update` decides again on every run).
    let visible = state.error().is_none() && shows_something(state, theme, scale, compact);
    match builder.build() {
        Ok(icon) => {
            let tray = Tray {
                icon,
                visible: std::cell::Cell::new(visible),
            };
            if !visible {
                tray.set_visible(false);
            }
            Some(tray)
        }
        Err(e) => {
            log::error!("cannot create tray icon for {}: {e}", state.plugin.name());
            None
        }
    }
}

/// Whether the row a plugin shows has anything for this item to draw.
fn shows_something(state: &PluginState, theme: Theme, scale: f32, compact: bool) -> bool {
    let Some(line) = state.current_header() else {
        return false;
    };
    let view = crate::tray::row_for(line, state, theme, scale, compact);
    if compact {
        return crate::tray::render::compact_image(&view, theme, scale).is_some();
    }
    #[cfg(target_os = "macos")]
    {
        shows_title_or_icon(&view, theme, scale)
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::tray::render::compact_image(&view, theme, scale).is_some()
    }
}

#[cfg(target_os = "macos")]
fn shows_title_or_icon(view: &RowView, theme: Theme, scale: f32) -> bool {
    title_for(view).is_some() || icon_for(view, theme, scale).0.is_some()
}

/// A templated icon where the platform has one; a plain icon elsewhere. An item
/// with no icon keeps the placeholder it was built with.
fn with_icon(
    builder: tray_icon::TrayIconBuilder,
    icon: Option<tray_icon::Icon>,
    templated: bool,
) -> tray_icon::TrayIconBuilder {
    let Some(icon) = icon else {
        return builder;
    };
    #[cfg(target_os = "macos")]
    {
        if templated {
            builder.with_icon_templated(icon)
        } else {
            builder.with_icon(icon)
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = templated;
        builder.with_icon(icon)
    }
}

/// Draw a plugin's current state into the item.
pub(crate) fn update(tray: &Tray, state: &PluginState, theme: Theme, scale: f32, compact: bool) {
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
    let view = crate::tray::row_for(line, state, theme, scale, compact);
    if !crate::tray::render::has_visible_content(&view) {
        tray.set_visible(false);
        return;
    }
    if compact {
        let Some((icon, templated)) = crate::tray::render::compact_icon(&view, theme, scale) else {
            tray.set_visible(false);
            return;
        };
        #[cfg(target_os = "macos")]
        {
            if templated {
                let _ = tray.icon.set_icon_templated(Some(icon));
            } else {
                let _ = tray.icon.set_icon(Some(icon));
            }
            // A compact item has no title: the text is in the menu's first row
            // and in the tooltip.
            tray.icon.set_title(None::<&str>);
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = templated;
            let _ = tray.icon.set_icon(Some(icon));
        }
    } else {
        #[cfg(target_os = "macos")]
        {
            let (icon, template) = icon_for(&view, theme, scale);
            let title = title_for(&view);
            if icon.is_none() && title.is_none() {
                tray.set_visible(false);
                return;
            }
            if template {
                let _ = tray.icon.set_icon_templated(icon);
            } else {
                let _ = tray.icon.set_icon(icon);
            }
            tray.icon.set_title(title);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = &view;
    }
    tray.set_tooltip(&tooltip(state));
    tray.set_visible(true);
}

/// Create the app's own item.
pub(crate) fn create_app(
    theme: Theme,
    scale: f32,
    menu: menu::BuiltMenu,
    _events: &Sink,
    _activate: &Activate,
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
    let mut builder = tray_icon::TrayIconBuilder::new()
        .with_id("trayscripter:app")
        .with_tooltip("trayscripter")
        .with_menu_on_left_click(!PRESENT_MENUS_OURSELVES)
        .with_menu_on_right_click(!PRESENT_MENUS_OURSELVES)
        .with_menu(Box::new(menu.menu));

    #[cfg(target_os = "macos")]
    {
        let (icon, template) = icon_for(&view, theme, scale);
        builder = with_icon(builder, icon, template);
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let Some((icon, _)) = crate::tray::render::compact_icon(&view, theme, scale) {
            builder = builder.with_icon(icon);
        }
    }

    match builder.build() {
        Ok(icon) => Some(Tray {
            icon,
            visible: std::cell::Cell::new(true),
        }),
        Err(e) => {
            log::error!("cannot create application tray icon: {e}");
            None
        }
    }
}

/// Translate a platform event into the event the app handles, when it is one.
///
/// Hover, enter and leave carry no action: reporting them as a `MenuOpened`
/// the app then discards costs one event-loop message per mouse move.
pub(crate) fn convert(event: tray_icon::TrayIconEvent) -> Option<Event> {
    let tray_icon::TrayIconEvent::Click {
        id,
        button,
        button_state,
        position,
        rect,
        ..
    } = event
    else {
        return None;
    };
    Some(Event::Click(ClickEvent {
        id: id.0,
        button: match button {
            tray_icon::MouseButton::Left => Button::Left,
            tray_icon::MouseButton::Right => Button::Right,
            tray_icon::MouseButton::Middle => Button::Middle,
        },
        state: match button_state {
            tray_icon::MouseButtonState::Up => ButtonState::Up,
            tray_icon::MouseButtonState::Down => ButtonState::Down,
        },
        x: position.x,
        y: position.y,
        rect: Some(Rect {
            x: rect.position.x,
            y: rect.position.y,
            width: f64::from(rect.size.width),
            height: f64::from(rect.size.height),
        }),
    }))
}

/// The title a menu-bar item shows; only macOS has one.
#[cfg(target_os = "macos")]
fn title_for(view: &RowView) -> Option<String> {
    let text = view.text.label.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The icon for a non-compact macOS item.
#[cfg(target_os = "macos")]
fn icon_for(view: &RowView, theme: Theme, scale: f32) -> (Option<tray_icon::Icon>, bool) {
    match &view.picture {
        Some(crate::present::Picture::Raster {
            image, template, ..
        }) => {
            let (width, height) = image.dimensions();
            let icon = tray_icon::Icon::from_rgba(image.clone().into_raw(), width, height).ok();
            (icon, *template)
        }
        Some(crate::present::Picture::Symbol { name, filled, .. }) => {
            let image = crate::icons::symbol_image_filled(name, *filled, 18.0 * scale, theme);
            let icon = image.and_then(|image| {
                let (width, height) = image.dimensions();
                tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()
            });
            (icon, true)
        }
        Some(crate::present::Picture::Svg { .. }) => {
            log::debug!("svg icon is drawn by the rich menu only");
            (None, true)
        }
        None => (None, true),
    }
}
