//! The tray icon of one plugin, and the app's own tray icon.
//!
//! macOS and Windows go through `tray-icon`, which owns an `NSStatusItem` or a
//! `Shell_NotifyIcon` item and lets the app present the menu itself. Linux goes
//! through [`sni`], which owns the `StatusNotifierItem` directly, because the
//! item must declare itself a menu so a left click opens it, and the icon is
//! published in several sizes for the host to choose from.

use std::sync::Arc;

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
                x: f64::from(rect.position.x),
                y: f64::from(rect.position.y),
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

/// Create a plugin's tray icon.
///
/// `attach_menu` is false where the webview popup replaces the native menu: the
/// host then has nothing to show and leaves the click to us.
pub(crate) fn create(
    state: &PluginState,
    theme: Theme,
    scale: f32,
    attach_menu: bool,
    menu: crate::menu::BuiltMenu,
    events: &Sink,
    activate: &Activate,
) -> Option<Tray> {
    #[cfg(target_os = "linux")]
    {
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
            let (icon, is_template) = icon_for(line, theme, scale);
            #[cfg(not(target_os = "macos"))]
            let _ = is_template;
            if let Some(icon) = icon {
                #[cfg(target_os = "macos")]
                {
                    builder = if is_template {
                        builder.with_icon_templated(icon)
                    } else {
                        builder.with_icon(icon)
                    };
                }
                #[cfg(not(target_os = "macos"))]
                {
                    builder = builder.with_icon(icon);
                }
            }
            #[cfg(target_os = "macos")]
            {
                if let Some(title) = title_for(line) {
                    builder = builder.with_title(title);
                }
            }
        }

        #[cfg(target_os = "macos")]
        {
            builder = builder.with_autosave_name(state.plugin.fnv8());
        }

        let visible = state.error.is_some()
            || state.current_header().is_some_and(|line| {
                #[cfg(target_os = "macos")]
                {
                    title_for(line).is_some() || icon_for(line, theme, scale).0.is_some()
                }
                #[cfg(not(target_os = "macos"))]
                {
                    render::pixmap(line, theme, scale).is_some()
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

pub fn update(tray: &Tray, state: &PluginState, theme: Theme, scale: f32) {
    let error = state.error.is_some();
    if error {
        #[cfg(target_os = "linux")]
        {
            let images = crate::icons::symbol_image("warning", 18.0 * scale, theme)
                .map(|image| {
                    let (width, height) = image.dimensions();
                    vec![(width, height, into_raw(image))]
                })
                .unwrap_or_default();
            tray.inner.update(move |view| {
                view.set_icons(sni::icons(&images));
                view.set_title(String::new());
            });
        }
        #[cfg(not(target_os = "linux"))]
        {
            let icon =
                crate::icons::symbol_image("warning", 18.0 * scale, theme).and_then(|image| {
                    let (width, height) = image.dimensions();
                    tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()
                });
            if let Some(icon) = icon {
                #[cfg(target_os = "macos")]
                {
                    let _ = tray.inner.icon.set_icon_templated(Some(icon));
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let _ = tray.inner.icon.set_icon(Some(icon));
                }
            }
            #[cfg(target_os = "macos")]
            {
                tray.inner.icon.set_title(None::<&str>);
            }
        }
        tray.set_tooltip(&format!("{}: error", state.plugin.name));
        tray_set_visible(tray, true);
        return;
    }

    let Some(line) = state.current_header() else {
        tray_set_visible(tray, false);
        return;
    };
    if !render::has_visible_content(line) {
        tray_set_visible(tray, false);
        return;
    }

    #[cfg(target_os = "linux")]
    {
        let images = render::pixmaps(line, theme, scale);
        if images.is_empty() {
            tray_set_visible(tray, false);
            return;
        }
        let icons = sni::icons(&images);
        tray.inner.update(move |view| view.set_icons(icons.clone()));
        tray.set_tooltip(&tooltip(state));
        tray_set_visible(tray, true);
    }

    #[cfg(not(target_os = "linux"))]
    {
        #[cfg(target_os = "macos")]
        let (icon, template) = icon_for(line, theme, scale);
        #[cfg(target_os = "macos")]
        {
            if icon.is_none() && title_for(line).is_none() {
                tray_set_visible(tray, false);
                return;
            }
            if template {
                let _ = tray.inner.icon.set_icon_templated(icon);
            } else {
                let _ = tray.inner.icon.set_icon(icon);
            }
            tray.inner.icon.set_title(title_for(line));
        }
        #[cfg(not(target_os = "macos"))]
        {
            match render::pixmap(line, theme, scale) {
                Some(icon) => {
                    let _ = tray.inner.icon.set_icon(Some(icon));
                }
                None => {
                    tray_set_visible(tray, false);
                    return;
                }
            }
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
    // The app tray is identified by the gear alone; text would widen it next
    // to the plugin icons it sits beside.
    let mut line = MenuLine::plain("");
    line.icon = Some("gear".into());

    #[cfg(target_os = "linux")]
    {
        let view = sni::View::default()
            .with_icons(sni::icons(&render::pixmaps(&line, theme, scale)))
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
            let (icon, template) = icon_for(&line, theme, scale);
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
            if let Some(icon) = render::pixmap(&line, theme, scale) {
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

#[cfg(target_os = "linux")]
fn into_raw(image: image::RgbaImage) -> Vec<u8> {
    image.into_raw()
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
    let line = state.current_header();
    let images = match (&state.error, line) {
        (Some(_), _) => crate::icons::symbol_image("warning", 18.0 * scale, theme)
            .map(|image| {
                let (width, height) = image.dimensions();
                vec![(width, height, into_raw(image))]
            })
            .unwrap_or_default(),
        (None, Some(line)) => render::pixmaps(line, theme, scale),
        (None, None) => Vec::new(),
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
            x: f64::from(rect.position.x),
            y: f64::from(rect.position.y),
            width: f64::from(rect.size.width),
            height: f64::from(rect.size.height),
        }),
    })
}

pub fn tooltip(state: &PluginState) -> String {
    if let Some(header) = state.current_header() {
        if let Some(value) = header.params.get("tooltip") {
            if !value.is_empty() {
                return value.to_string();
            }
        }
    }
    if !state.plugin.metadata.title.is_empty() {
        return state.plugin.metadata.title.clone();
    }
    state.plugin.name.clone()
}

#[cfg(target_os = "macos")]
fn title_for(line: &MenuLine) -> Option<String> {
    let text = line.title.trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[cfg(not(target_os = "linux"))]
fn icon_for(line: &MenuLine, theme: Theme, scale: f32) -> (Option<tray_icon::Icon>, bool) {
    let template = line.params.get("templateimage");
    let image_value = template.or_else(|| line.params.get("image"));
    let size = (22.0 * scale).round().max(1.0) as u32;
    if let Some(value) = image_value {
        if let Ok(image) = crate::icons::decode_image(
            value,
            theme,
            theme.text_color(),
            template.is_some(),
            Some((size, size)),
        ) {
            if let Ok(icon) = tray_icon::Icon::from_rgba(image.into_raw(), size, size) {
                return (Some(icon), template.is_some());
            }
        }
    }
    let Some(name) = line.icon.as_deref() else {
        return (None, false);
    };
    let image = crate::icons::symbol_image_filled(name, line.icon_filled, 18.0 * scale, theme);
    let icon = image.and_then(|image| {
        let (width, height) = image.dimensions();
        tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()
    });
    (icon, true)
}
