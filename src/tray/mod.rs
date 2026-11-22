//! The tray icon of one plugin, and the app's own tray icon.
//!
//! macOS and Windows go through `tray-icon`, which owns an `NSStatusItem` or a
//! `Shell_NotifyIcon` item and lets the app present the menu itself. Linux goes
//! through [`sni`], which owns the `StatusNotifierItem` directly, because the
//! item must declare itself a menu so a left click opens it, and the icon is
//! published in several sizes for the host to choose from.

use std::sync::Arc;

use crate::config::Config;
use crate::model::MenuLine;
use crate::scheduler::PluginState;
use crate::theme::Theme;

pub mod render;
#[cfg(target_os = "linux")]
pub mod sni;

/// True where the platform cannot tell us that a menu was clicked before it
/// presents that menu (macOS, Windows): the app then presents menus itself,
/// which is what makes lazy menu updates possible. Linux hosts own
/// presentation, so its menus are installed eagerly.
pub const PRESENT_MENUS_OURSELVES: bool = cfg!(any(target_os = "macos", windows));

/// Which mouse button a tray event reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// Whether the button went down or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    Up,
    Down,
}

/// A screen rectangle of a tray icon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A click on a tray icon, in the coordinates the platform reports.
#[derive(Debug, Clone, PartialEq)]
pub struct ClickEvent {
    pub id: String,
    pub button: Button,
    pub state: ButtonState,
    pub x: f64,
    pub y: f64,
    pub rect: Option<Rect>,
}

/// What a tray icon reports to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Click(ClickEvent),
    /// The host is about to show the item's menu. Linux-only: its host opens
    /// the menu itself, so this is the moment a click would have happened.
    MenuOpened {
        id: String,
    },
}

/// Sink for tray events, wired to the app's event loop.
pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// Sink for activated menu entries: the action id of the clicked row.
pub type Activate = Arc<dyn Fn(String) + Send + Sync>;

/// A menu as the tray publishes it.
///
/// Linux needs the entries themselves: `ksni` builds the D-Bus menu from them.
/// The other platforms take `muda` widgets, which [`crate::menu::to_native`]
/// builds on the main thread.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Default)]
pub struct Menu {
    pub entries: Vec<MenuEntrySpec>,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
pub enum MenuEntrySpec {
    Separator,
    Entry(MenuItemSpec),
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
pub struct MenuItemSpec {
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
    /// `[["Control", "S"]]`, as the StatusNotifier menu spells accelerators.
    pub shortcut: Vec<Vec<String>>,
    /// Present for a submenu row: the entries of the submenu.
    pub children: Option<Vec<MenuEntrySpec>>,
    /// The action id to report when the row is activated; `None` for a row
    /// that only displays something.
    pub id: Option<String>,
}

/// The tray icon of one plugin or of the app.
pub struct Tray {
    inner: Inner,
    /// What the icon is doing, kept in step by [`Tray::set_visible`]: the
    /// sentinel decision reads it, and a flag that only the creator wrote would
    /// describe the moment of creation forever.
    visible: std::cell::Cell<bool>,
}

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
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
}

#[cfg(target_os = "linux")]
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

#[cfg(not(target_os = "linux"))]
struct Inner {
    icon: tray_icon::TrayIcon,
}

impl Tray {
    /// Screen rect of the icon, where the platform reports one. A
    /// StatusNotifier item does not.
    pub fn rect(&self) -> Option<Rect> {
        #[cfg(target_os = "linux")]
        {
            let _ = &self.inner;
            None
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.inner.icon.rect().map(|rect| Rect {
                x: rect.position.x,
                y: rect.position.y,
                width: f64::from(rect.size.width),
                height: f64::from(rect.size.height),
            })
        }
    }

    pub fn visible(&self) -> bool {
        self.visible.get()
    }

    pub fn set_visible(&self, visible: bool) {
        self.visible.set(visible);
        #[cfg(target_os = "linux")]
        {
            self.inner.update(move |view| view.set_visible(visible));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self.inner.icon.set_visible(visible);
        }
    }

    pub fn set_tooltip(&self, text: &str) {
        #[cfg(target_os = "linux")]
        {
            let text = text.to_string();
            self.inner
                .update(move |view| view.set_tooltip(text.clone()));
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = self.inner.icon.set_tooltip(Some(text));
        }
    }

    /// The status-bar title. macOS draws one; the other platforms put the text
    /// in the icon itself.
    #[cfg(target_os = "macos")]
    pub fn set_title(&self, title: Option<String>) {
        self.inner.icon.set_title(title);
    }

    /// Ask the platform to show the menu now, where the app presents menus.
    /// A StatusNotifier host opens the menu itself, so this does nothing there.
    pub fn show_menu(&self) {
        #[cfg(not(target_os = "linux"))]
        self.inner.icon.show_menu();
        #[cfg(target_os = "linux")]
        {
            let _ = &self.inner;
        }
    }

    /// Publish `menu`, or withdraw it where the webview popup presents it.
    pub(crate) fn set_menu(&self, menu: Option<crate::menu::BuiltMenu>) {
        #[cfg(target_os = "linux")]
        {
            // Who presents the menu is compiled into the item's `ItemIsMenu`,
            // so a change of owner replaces the item.
            self.inner.ensure_owner(menu.is_some());
            let entries = menu.map(|built| built.menu).unwrap_or_default();
            self.inner
                .update(move |view| view.set_menu(entries.clone()));
        }
        #[cfg(not(target_os = "linux"))]
        {
            match menu {
                Some(built) => {
                    self.inner.icon.set_menu(Some(Box::new(built.menu)));
                }
                None => self.inner.icon.set_menu(None),
            }
        }
    }

    /// Whether a click opens the menu, where the platform lets us choose.
    /// A StatusNotifier item always opens its menu on a left click.
    #[cfg(not(target_os = "linux"))]
    pub fn set_click_policy(&self, left: bool, right: bool) {
        self.inner.icon.set_show_menu_on_left_click(left);
        self.inner.icon.set_show_menu_on_right_click(right);
    }

    #[cfg(target_os = "linux")]
    pub fn set_click_policy(&self, _left: bool, _right: bool) {}
}

/// How a plugin's item presents itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Presentation {
    /// One glyph rather than a line of text (see [`compact_items`]).
    pub compact: bool,
    /// Whether the host is given the native menu: false where the webview popup
    /// replaces it, so the host has nothing to show and leaves the click to us.
    pub attach_menu: bool,
}

/// Create a plugin's tray icon.
pub(crate) fn create(
    state: &PluginState,
    theme: Theme,
    scale: f32,
    presentation: Presentation,
    menu: crate::menu::BuiltMenu,
    events: &Sink,
    activate: &Activate,
) -> Option<Tray> {
    let Presentation {
        compact,
        attach_menu,
    } = presentation;
    #[cfg(target_os = "linux")]
    {
        let _ = compact;
        let view = initial_view(state, theme, scale, attach_menu.then_some(menu.menu));
        let inner = match Inner::spawn(&state.plugin.id, attach_menu, view, events, activate) {
            Ok(inner) => inner,
            Err(e) => {
                log::error!("cannot create tray icon for {}: {e}", state.plugin.name);
                return None;
            }
        };
        // The first update corrects this from the plugin's actual content.
        Some(Tray {
            inner,
            visible: std::cell::Cell::new(true),
        })
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (events, activate);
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
            let view = row_for(line, state, theme, scale, compact);
            if compact {
                if let Some((icon, templated)) = render::compact_icon(&view, theme, scale) {
                    #[cfg(target_os = "macos")]
                    {
                        builder = if templated {
                            builder.with_icon_templated(icon)
                        } else {
                            builder.with_icon(icon)
                        };
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        let _ = templated;
                        builder = builder.with_icon(icon);
                    }
                }
            } else {
                #[cfg(target_os = "macos")]
                {
                    let (icon, template) = icon_for(&view, theme, scale);
                    if let Some(icon) = icon {
                        builder = if template {
                            builder.with_icon_templated(icon)
                        } else {
                            builder.with_icon(icon)
                        };
                    }
                    if let Some(title) = title_for(&view) {
                        builder = builder.with_title(title);
                    }
                }
                #[cfg(not(target_os = "macos"))]
                let _ = (&view, title_for(&view));
            }
        }

        #[cfg(target_os = "macos")]
        {
            builder = builder.with_autosave_name(state.plugin.fnv8());
        }

        // A failing plugin is not shown at all: the item appears when a run
        // succeeds (`update` decides again on every run).
        let visible = state.error.is_none()
            && state.current_header().is_some_and(|line| {
                let view = row_for(line, state, theme, scale, compact);
                if compact {
                    return render::compact_image(&view, theme, scale).is_some();
                }
                #[cfg(target_os = "macos")]
                {
                    title_for(&view).is_some() || icon_for(&view, theme, scale).0.is_some()
                }
                #[cfg(not(target_os = "macos"))]
                {
                    render::compact_image(&view, theme, scale).is_some()
                }
            });
        match builder.build() {
            Ok(icon) => {
                let tray = Tray {
                    inner: Inner { icon },
                    visible: std::cell::Cell::new(visible),
                };
                if !visible {
                    tray.set_visible(false);
                }
                Some(tray)
            }
            Err(e) => {
                log::error!("cannot create tray icon for {}: {e}", state.plugin.name);
                None
            }
        }
    }
}

pub fn update(tray: &Tray, state: &PluginState, theme: Theme, scale: f32, compact: bool) {
    // A plugin that cannot run has nothing to say in the tray: its item is
    // hidden rather than turned into an error glyph, so a session whose plugins
    // all fail shows the app icon and nothing else. The failure is reported in
    // the `trayscripter → Plugins` menu and in the configuration window, where
    // it can be acted on.
    if state.error.is_some() {
        tray_set_visible(tray, false);
        return;
    }
    let Some(line) = state.current_header() else {
        tray_set_visible(tray, false);
        return;
    };
    let view = row_for(line, state, theme, scale, compact);
    if !render::has_visible_content(&view) {
        tray_set_visible(tray, false);
        return;
    }

    #[cfg(target_os = "linux")]
    {
        // Linux is always compact: the panel draws one bitmap and no label.
        let _ = compact;
        let images = render::compact_pixmaps(&view, theme, scale);
        if images.is_empty() {
            tray_set_visible(tray, false);
            return;
        }
        let icons = sni::icons(&images);
        tray.inner.update(move |view| {
            view.set_icons(icons.clone());
            view.set_title(String::new());
        });
        tray.set_tooltip(&tooltip(state));
        tray_set_visible(tray, true);
    }

    #[cfg(not(target_os = "linux"))]
    {
        if compact {
            let Some((icon, templated)) = render::compact_icon(&view, theme, scale) else {
                tray_set_visible(tray, false);
                return;
            };
            #[cfg(target_os = "macos")]
            {
                if templated {
                    let _ = tray.inner.icon.set_icon_templated(Some(icon));
                } else {
                    let _ = tray.inner.icon.set_icon(Some(icon));
                }
                // A compact item has no title: the text is in the menu's first
                // row and in the tooltip.
                tray.inner.icon.set_title(None::<&str>);
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = templated;
                let _ = tray.inner.icon.set_icon(Some(icon));
            }
        } else {
            #[cfg(target_os = "macos")]
            {
                let (icon, template) = icon_for(&view, theme, scale);
                let title = title_for(&view);
                if icon.is_none() && title.is_none() {
                    tray_set_visible(tray, false);
                    return;
                }
                if template {
                    let _ = tray.inner.icon.set_icon_templated(icon);
                } else {
                    let _ = tray.inner.icon.set_icon(icon);
                }
                tray.inner.icon.set_title(title);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (&view, title_for(&view));
        }
        tray.set_tooltip(&tooltip(state));
        tray_set_visible(tray, true);
    }
}

fn tray_set_visible(tray: &Tray, visible: bool) {
    tray.set_visible(visible);
}

pub(crate) fn create_app(
    theme: Theme,
    scale: f32,
    menu: crate::menu::BuiltMenu,
    events: &Sink,
    activate: &Activate,
) -> Option<Tray> {
    // The app tray is identified by the app icon alone; text would widen it
    // next to the plugin icons it sits beside.
    let mut line = MenuLine::plain("");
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

    #[cfg(target_os = "linux")]
    {
        let view = sni::View::default()
            .with_icons(sni::icons(&render::compact_pixmaps(&view, theme, scale)))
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

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (events, activate);
        let mut builder = tray_icon::TrayIconBuilder::new()
            .with_id("trayscripter:app")
            .with_tooltip("trayscripter")
            .with_menu_on_left_click(!PRESENT_MENUS_OURSELVES)
            .with_menu_on_right_click(!PRESENT_MENUS_OURSELVES)
            .with_menu(Box::new(menu.menu));

        #[cfg(target_os = "macos")]
        {
            let (icon, template) = icon_for(&view, theme, scale);
            if let Some(icon) = icon {
                builder = if template {
                    builder.with_icon_templated(icon)
                } else {
                    builder.with_icon(icon)
                };
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            if let Some((icon, _)) = render::compact_icon(&view, theme, scale) {
                builder = builder.with_icon(icon);
            }
        }

        match builder.build() {
            Ok(icon) => Some(Tray {
                inner: Inner { icon },
                visible: std::cell::Cell::new(true),
            }),
            Err(e) => {
                log::error!("cannot create application tray icon: {e}");
                None
            }
        }
    }
}

/// What a plugin's item shows the moment it registers: a host that finds no
/// icon when the item appears logs `No icon name or pixmap given` and never
/// draws it, so the first view is never empty.
#[cfg(target_os = "linux")]
fn initial_view(
    state: &PluginState,
    theme: Theme,
    scale: f32,
    menu: Option<crate::tray::Menu>,
) -> sni::View {
    let images = match state.current_header().filter(|_| state.error.is_none()) {
        Some(line) => {
            let view = row_for(line, state, theme, scale, true);
            render::compact_pixmaps(&view, theme, scale)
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

/// Translate a platform click into the event the app handles.
#[cfg(not(target_os = "linux"))]
pub fn convert(event: tray_icon::TrayIconEvent) -> Event {
    let tray_icon::TrayIconEvent::Click {
        id,
        button,
        button_state,
        position,
        rect,
        ..
    } = event
    else {
        // Enter, move and leave carry no action; report them as a click the app
        // ignores rather than inventing one.
        return Event::MenuOpened { id: String::new() };
    };
    Event::Click(ClickEvent {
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
    })
}

/// Whether this platform's items are compact: one glyph, no text.
///
/// Windows and Linux give an item a single small bitmap and no label, where a
/// line of text is illegible, so they are always compact. A macOS menu-bar item
/// carries a title beside its icon, where text is legible, so it keeps that
/// unless the configuration asks for compact items.
pub fn compact_items(config: &Config) -> bool {
    !cfg!(target_os = "macos") || config.tray_compact
}

pub fn tooltip(state: &PluginState) -> String {
    if let Some(header) = state.current_header() {
        if let Some(value) = header.params.get("tooltip") {
            if !value.is_empty() {
                return tooltip_text(value);
            }
        }
        // A compact item shows one glyph, so the text of the line behind it has
        // nowhere else to be read. A script that sets its own tooltip knows what
        // it wants that-hover to say, so its text wins.
        let text = header.title.trim();
        if !text.is_empty() {
            return tooltip_text(text);
        }
    }
    if !state.plugin.metadata.title.is_empty() {
        return state.plugin.metadata.title.clone();
    }
    state.plugin.name.clone()
}

/// A tooltip the tray can hold.
///
/// `NOTIFYICONDATAW.szTip` is 128 UTF-16 units and `tray-icon` copies that many
/// and drops the rest without a word, so a longer tooltip is cut here, where the
/// reader gets an ellipsis instead of a sentence that stops in the middle.
fn tooltip_text(text: &str) -> String {
    #[cfg(target_os = "windows")]
    const LIMIT: usize = 127;
    #[cfg(not(target_os = "windows"))]
    const LIMIT: usize = usize::MAX;
    clip_to(text, LIMIT)
}

/// `text` cut to `limit` UTF-16 units, with an ellipsis when it was cut. The
/// ellipsis takes one of those units, so the result never exceeds `limit`.
fn clip_to(text: &str, limit: usize) -> String {
    let room = limit.saturating_sub(1);
    let mut units = 0;
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let size = ch.len_utf16();
        if units + size > room {
            break;
        }
        units += size;
        end = index + ch.len_utf8();
    }
    if end >= text.len() {
        return text.to_string();
    }
    let mut cut = text[..end].to_string();
    cut.push('\u{2026}');
    cut
}

#[cfg(target_os = "macos")]
fn title_for(view: &crate::present::RowView) -> Option<String> {
    let text = view.text.label.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The icon of an item that carries its title: macOS draws the symbol or the
/// image beside the text, and the text itself is native.
#[cfg(target_os = "macos")]
fn icon_for(
    view: &crate::present::RowView,
    theme: Theme,
    scale: f32,
) -> (Option<tray_icon::Icon>, bool) {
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

/// The row a plugin's tray item shows: resolved once, at the size the item
/// publishes, so every presenter of this item draws the same picture.
fn row_for(
    line: &MenuLine,
    state: &PluginState,
    theme: Theme,
    scale: f32,
    compact: bool,
) -> crate::present::RowView {
    // A compact item publishes one glyph in a 22-pixel slot; an item with a
    // title draws its picture beside the text in a smaller box.
    let slot = if compact {
        (22.0 * scale).round().max(1.0)
    } else {
        (15.0 * scale).round().max(1.0)
    } as u32;
    crate::present::row(
        line,
        &crate::present::tray_context(
            theme,
            scale,
            Some(state.plugin.working_dir()),
            slot,
            &state.plugin.id,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_output;

    fn state_with(output: &str) -> PluginState {
        let plugin = crate::plugin::fixture_plugin(
            "/tmp/tooltip-test.sh",
            std::path::Path::new("/tmp"),
            None,
        );
        let mut state = PluginState::new(plugin, true);
        state.output = Some(parse_output(output));
        state
    }

    /// A compact item shows one glyph, so the text of the line behind it is what
    /// a hover reads — unless the script says what the hover should say.
    #[test]
    fn the_tooltip_carries_the_line_unless_the_script_sets_one() {
        assert_eq!(tooltip(&state_with("Test\n---\nA")), "Test");
        assert_eq!(
            tooltip(&state_with("Test | tooltip=\"Everything is fine\"\n---\nA")),
            "Everything is fine"
        );
        // An icon-only line has no text to show, so the plugin's name stands in.
        assert_eq!(tooltip(&state_with(":gear:\n---\nA")), "tooltip-test");
    }

    /// A tooltip is cut where the tray can hold it, with an ellipsis, rather than
    /// mid-sentence by the platform: Windows' field is 128 UTF-16 units.
    #[test]
    fn a_tooltip_is_cut_to_what_the_tray_holds() {
        let long = "x".repeat(400);
        let cut = clip_to(&long, 127);
        assert_eq!(cut.chars().count(), 127, "{cut}");
        assert!(cut.ends_with('\u{2026}'));
        // A wide character is two units, and is never split.
        let wide = clip_to(&"\u{1F680}".repeat(10), 5);
        assert_eq!(wide, "\u{1F680}\u{1F680}\u{2026}");
        assert_eq!(tooltip_text("Test"), "Test");
    }

    /// The platform rule: only macOS has the choice, because only it has a label
    /// beside the icon.
    #[test]
    fn compact_items_follow_the_platform() {
        let plain = Config::default();
        let compact = Config {
            tray_compact: true,
            ..Config::default()
        };
        if cfg!(target_os = "macos") {
            assert!(!compact_items(&plain));
            assert!(compact_items(&compact));
        } else {
            assert!(compact_items(&plain));
            assert!(compact_items(&compact));
        }
    }
}
