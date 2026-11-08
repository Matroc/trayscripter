use tray_icon::{TrayIcon, TrayIconBuilder};

use crate::model::MenuLine;
use crate::scheduler::PluginState;
use crate::theme::Theme;

pub mod render;

/// True where the platform cannot tell us that a menu was clicked before it
/// presents that menu (macOS, Windows): the app then presents menus itself
/// (`TrayIcon::show_menu`), which is what makes lazy menu updates possible.
/// Linux hosts own presentation, so its menus are installed eagerly.
pub const PRESENT_MENUS_OURSELVES: bool = cfg!(any(target_os = "macos", windows));

pub struct Tray {
    pub icon: TrayIcon,
    pub visible: bool,
}

impl Tray {
    /// Screen rect of the icon, where the platform reports one. The
    /// StatusNotifier backend on Linux reports none.
    pub fn rect(&self) -> Option<tray_icon::Rect> {
        self.icon.rect()
    }
}

/// Create a plugin's tray icon.
///
/// `attach_menu` is false where the webview popup replaces the native menu: the
/// host then has nothing to show and leaves the click to us.
pub fn create(
    state: &PluginState,
    theme: Theme,
    scale: f32,
    attach_menu: bool,
    menu: tray_icon::menu::Menu,
) -> Option<Tray> {
    let mut builder = TrayIconBuilder::new()
        .with_id(state.plugin.id.clone())
        .with_tooltip(tooltip(state));
    if attach_menu {
        builder = builder.with_menu(Box::new(menu));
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
            if !visible {
                let _ = icon.set_visible(false);
            }
            Some(Tray { icon, visible })
        }
        Err(e) => {
            log::error!("cannot create tray icon for {}: {e}", state.plugin.name);
            None
        }
    }
}

pub fn update(tray: &mut Tray, state: &PluginState, theme: Theme, scale: f32) {
    let error = state.error.is_some();
    if error {
        let icon = crate::icons::symbol_image("warning", 18.0 * scale, theme).and_then(|image| {
            let (width, height) = image.dimensions();
            tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()
        });
        if let Some(icon) = icon {
            #[cfg(target_os = "macos")]
            {
                let _ = tray.icon.set_icon_templated(Some(icon));
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = tray.icon.set_icon(Some(icon));
            }
        }
        #[cfg(target_os = "macos")]
        {
            tray.icon.set_title(None::<&str>);
        }
        let _ = tray
            .icon
            .set_tooltip(Some(format!("{}: error", state.plugin.name)));
        tray.visible = true;
        let _ = tray.icon.set_visible(true);
        return;
    }

    let Some(line) = state.current_header() else {
        tray.visible = false;
        let _ = tray.icon.set_visible(false);
        return;
    };
    if !render::has_visible_content(line) {
        tray.visible = false;
        let _ = tray.icon.set_visible(false);
        return;
    }
    #[cfg(target_os = "macos")]
    let (icon, template) = icon_for(line, theme, scale);

    #[cfg(target_os = "macos")]
    {
        if icon.is_none() && title_for(line).is_none() {
            tray.visible = false;
            let _ = tray.icon.set_visible(false);
            return;
        }
        if template {
            let _ = tray.icon.set_icon_templated(icon);
        } else {
            let _ = tray.icon.set_icon(icon);
        }
        tray.icon.set_title(title_for(line));
    }
    #[cfg(not(target_os = "macos"))]
    {
        match crate::tray::render::pixmap(line, theme, scale) {
            Some(icon) => {
                let _ = tray.icon.set_icon(Some(icon));
            }
            None => {
                tray.visible = false;
                let _ = tray.icon.set_visible(false);
                return;
            }
        }
    }
    let _ = tray.icon.set_tooltip(Some(tooltip(state)));
    tray.visible = true;
    let _ = tray.icon.set_visible(true);
}

pub fn create_app(theme: Theme, scale: f32, menu: tray_icon::menu::Menu) -> Option<Tray> {
    // The app tray is identified by the gear alone; text would widen it next
    // to the plugin icons it sits beside.
    let mut line = MenuLine::plain("");
    line.icon = Some("gear".into());
    let mut builder = TrayIconBuilder::new()
        .with_id("trayscripter:app")
        .with_tooltip("trayscripter")
        .with_menu_on_left_click(!PRESENT_MENUS_OURSELVES)
        .with_menu_on_right_click(!PRESENT_MENUS_OURSELVES)
        .with_menu(Box::new(menu));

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
            icon,
            visible: true,
        }),
        Err(e) => {
            log::error!("cannot create application tray icon: {e}");
            None
        }
    }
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
