//! The Linux tray item, owned directly through `ksni`.
//!
//! `tray-icon`'s Linux backend cannot express `ItemIsMenu` (its constant is
//! fixed at `false`), so a StatusNotifier host only ever opened the menu on its
//! own gesture, and it publishes a single pixmap for the host to stretch. This
//! item is the item itself: it declares that it is a menu — a left click opens
//! the menu, as on the other platforms this app runs on — republishes the icon
//! at several sizes so the host can pick sharp one, and reports the moment the
//! host is about to show the menu, which is when the app refreshes and rebuilds
//! it.

use std::sync::{Arc, Mutex};

use ksni::blocking::TrayMethods;
use ksni::menu::{CheckmarkItem, StandardItem, SubMenu};
use ksni::{Icon, MenuItem as SniItem, Status, ToolTip};

use super::{Button, ButtonState, ClickEvent, Event, Menu, MenuEntrySpec, MenuItemSpec};

/// What the item shows. The app replaces it through [`Item::update`].
#[derive(Clone, Default)]
pub struct View {
    icons: Vec<Icon>,
    title: String,
    tooltip: String,
    visible: bool,
    menu: Menu,
}

impl View {
    pub fn with_icons(mut self, icons: Vec<Icon>) -> Self {
        self.icons = icons;
        self
    }

    pub fn with_title(mut self, title: String) -> Self {
        self.title = title;
        self
    }

    pub fn with_tooltip(mut self, tooltip: String) -> Self {
        self.tooltip = tooltip;
        self
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn with_menu(mut self, menu: Menu) -> Self {
        self.menu = menu;
        self
    }

    pub fn set_icons(&mut self, icons: Vec<Icon>) {
        self.icons = icons;
    }

    pub fn set_title(&mut self, title: String) {
        self.title = title;
    }

    pub fn set_tooltip(&mut self, tooltip: String) {
        self.tooltip = tooltip;
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    pub fn set_menu(&mut self, menu: Menu) {
        self.menu = menu;
    }
}

/// The `ksni` tray: one per plugin tray, plus the app's own item.
struct Notify<const MENU_ON_LEFT: bool> {
    id: String,
    view: Arc<Mutex<View>>,
    events: Arc<dyn Fn(Event) + Send + Sync>,
    activate: Arc<dyn Fn(String) + Send + Sync>,
    /// When the last `menu_about_to_show` arrived. A host may send the signal
    /// twice for one click, and each delivery runs plugin code.
    last_open: Mutex<Option<std::time::Instant>>,
}

impl<const MENU_ON_LEFT: bool> ksni::Tray for Notify<MENU_ON_LEFT> {
    /// A left click opens the menu when the host owns it. Where the webview
    /// popup presents the menu instead, the item declares itself activatable
    /// so the click reaches [`ksni::Tray::activate`] with the icon's screen
    /// position, which is where the popup belongs.
    ///
    /// When the host owns the menu, the app hears about the open through
    /// [`ksni::Tray::menu_about_to_show`] and runs the header action and a
    /// `refreshOnOpen` there, exactly as clicking the icon does elsewhere.
    const MENU_ON_ACTIVATE: bool = MENU_ON_LEFT;

    fn id(&self) -> String {
        self.id.clone()
    }

    fn title(&self) -> String {
        self.view
            .lock()
            .map(|view| view.title.clone())
            .unwrap_or_default()
    }

    fn status(&self) -> Status {
        match self.view.lock() {
            Ok(view) if view.visible => Status::Active,
            _ => Status::Passive,
        }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.view
            .lock()
            .map(|view| view.icons.clone())
            .unwrap_or_default()
    }

    fn tool_tip(&self) -> ToolTip {
        let view = self.view.lock().ok();
        ToolTip {
            icon_pixmap: view
                .as_ref()
                .map(|view| view.icons.clone())
                .unwrap_or_default(),
            title: view
                .as_ref()
                .map(|view| view.title.clone())
                .unwrap_or_default(),
            description: view
                .as_ref()
                .map(|view| view.tooltip.clone())
                .unwrap_or_default(),
            ..ToolTip::default()
        }
    }

    fn menu(&self) -> Vec<SniItem<Self>> {
        let Ok(view) = self.view.lock() else {
            return Vec::new();
        };
        to_ksni(&view.menu.entries, &self.activate)
    }

    fn activate(&mut self, x: i32, y: i32) {
        // A host that ignores `ItemIsMenu` still gets the same event a click
        // produces, so the menu opens from our side.
        (self.events)(Event::Click(self.click(Button::Left, x, y)));
    }

    fn secondary_activate(&mut self, x: i32, y: i32) {
        (self.events)(Event::Click(self.click(Button::Middle, x, y)));
    }

    fn menu_about_to_show(&mut self) {
        // A host that announces the open twice for one click would run the
        // header action and a `refreshOnOpen` twice; the second delivery within
        // a click's span is the same event.
        const REPEAT_WINDOW: std::time::Duration = std::time::Duration::from_millis(250);
        if let Ok(mut last) = self.last_open.lock() {
            let now = std::time::Instant::now();
            if last.is_some_and(|previous| now.duration_since(previous) < REPEAT_WINDOW) {
                log::debug!("ignoring a repeated menu_about_to_show");
                return;
            }
            *last = Some(now);
        }
        (self.events)(Event::MenuOpened {
            id: self.id.clone(),
        });
    }
}

impl<const MENU_ON_LEFT: bool> Notify<MENU_ON_LEFT> {
    fn click(&self, button: Button, x: i32, y: i32) -> ClickEvent {
        ClickEvent {
            id: self.id.clone(),
            button,
            state: ButtonState::Up,
            x: f64::from(x),
            y: f64::from(y),
            rect: None,
        }
    }
}

/// What the tray module needs from a running item.
pub trait Handle: Send {
    fn update_view(&self, f: Box<dyn FnOnce(&mut View) + Send>);
    /// Unregister the item. Dropping a `ksni` handle alone leaves the item on
    /// the bus, so a replaced or removed tray would stay visible.
    fn shutdown(&self);
}

impl<const MENU_ON_LEFT: bool> Drop for Item<MENU_ON_LEFT> {
    fn drop(&mut self) {
        self.handle.shutdown().wait();
    }
}

/// One running item. `MENU_ON_LEFT` is fixed for the item's life, so switching
/// a plugin between a host menu and the webview popup replaces the item.
pub struct Item<const MENU_ON_LEFT: bool> {
    handle: ksni::blocking::Handle<Notify<MENU_ON_LEFT>>,
    view: Arc<Mutex<View>>,
}

impl<const MENU_ON_LEFT: bool> Item<MENU_ON_LEFT> {
    /// Start an item with what it shows from the first frame. `events` receives
    /// clicks and menu opens, `activate` the id of every activated entry.
    ///
    /// The view is complete before the item appears on the bus: a host that
    /// registers it without an icon logs `No icon name or pixmap given` and
    /// never draws it.
    pub fn spawn(
        id: &str,
        view: View,
        events: Arc<dyn Fn(Event) + Send + Sync>,
        activate: Arc<dyn Fn(String) + Send + Sync>,
    ) -> Result<Self, String> {
        let view = Arc::new(Mutex::new(view));
        let notify = Notify::<MENU_ON_LEFT> {
            id: id.to_string(),
            view: Arc::clone(&view),
            events,
            activate,
            last_open: Mutex::new(None),
        };
        let handle = notify
            .assume_sni_available(true)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(Self { handle, view })
    }
}

impl<const MENU_ON_LEFT: bool> Handle for Item<MENU_ON_LEFT> {
    fn update_view(&self, f: Box<dyn FnOnce(&mut View) + Send>) {
        let slot = std::sync::Mutex::new(Some(f));
        let applied = self
            .handle
            .update(|notify| {
                let Some(f) = slot.lock().ok().and_then(|mut slot| slot.take()) else {
                    return;
                };
                if let Ok(mut view) = notify.view.lock() {
                    f(&mut view);
                }
            })
            .is_some();
        if applied {
            return;
        }
        // The service is gone: the item is dead and the next update fails the
        // same way. Keep the local copy current so a restart republishes what
        // the app believes.
        if let Some(f) = slot.lock().ok().and_then(|mut slot| slot.take()) {
            if let Ok(mut view) = self.view.lock() {
                f(&mut view);
            }
        }
    }

    fn shutdown(&self) {
        self.handle.shutdown().wait();
    }
}

fn to_ksni<const MENU_ON_LEFT: bool>(
    entries: &[MenuEntrySpec],
    activate: &Arc<dyn Fn(String) + Send + Sync>,
) -> Vec<SniItem<Notify<MENU_ON_LEFT>>> {
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntrySpec::Separator => SniItem::Separator,
            MenuEntrySpec::Entry(entry) => to_item(entry, activate),
        })
        .collect()
}

fn to_item<const MENU_ON_LEFT: bool>(
    entry: &MenuItemSpec,
    activate: &Arc<dyn Fn(String) + Send + Sync>,
) -> SniItem<Notify<MENU_ON_LEFT>> {
    let callback = Arc::clone(activate);
    match &entry.children {
        Some(children) => SniItem::SubMenu(SubMenu {
            label: entry.label.clone(),
            enabled: entry.enabled,
            visible: true,
            icon_name: String::new(),
            icon_data: Vec::new(),
            shortcut: Vec::new(),
            disposition: ksni::menu::Disposition::Normal,
            submenu: to_ksni(children, activate),
        }),
        None if entry.checked => SniItem::Checkmark(CheckmarkItem {
            label: entry.label.clone(),
            enabled: entry.enabled,
            visible: true,
            checked: true,
            icon_name: String::new(),
            icon_data: Vec::new(),
            shortcut: entry.shortcut.clone(),
            disposition: ksni::menu::Disposition::Normal,
            activate: match &entry.id {
                Some(id) => {
                    let id = id.clone();
                    Box::new(move |_: &mut Notify<MENU_ON_LEFT>| callback(id.clone()))
                }
                None => Box::new(|_: &mut Notify<MENU_ON_LEFT>| {}),
            },
        }),
        None => SniItem::Standard(StandardItem {
            label: entry.label.clone(),
            enabled: entry.enabled,
            visible: true,
            icon_name: String::new(),
            icon_data: Vec::new(),
            shortcut: entry.shortcut.clone(),
            disposition: ksni::menu::Disposition::Normal,
            activate: match &entry.id {
                Some(id) => {
                    let id = id.clone();
                    Box::new(move |_: &mut Notify<MENU_ON_LEFT>| callback(id.clone()))
                }
                None => Box::new(|_: &mut Notify<MENU_ON_LEFT>| {}),
            },
        }),
    }
}

/// Convert RGBA pixmaps into `ksni`'s ARGB32, network byte order.
pub fn icons(images: &[(u32, u32, Vec<u8>)]) -> Vec<Icon> {
    images
        .iter()
        .map(|(width, height, rgba)| {
            let mut data = Vec::with_capacity(rgba.len());
            for pixel in rgba.as_chunks::<4>().0 {
                data.extend_from_slice(&[pixel[3], pixel[0], pixel[1], pixel[2]]);
            }
            Icon {
                width: *width as i32,
                height: *height as i32,
                data,
            }
        })
        .collect()
}
