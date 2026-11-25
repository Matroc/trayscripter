use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
#[cfg(not(target_os = "linux"))]
use std::str::FromStr;

#[cfg(not(target_os = "linux"))]
use tray_icon::menu::accelerator::Accelerator;
#[cfg(not(target_os = "linux"))]
use tray_icon::menu::{CheckMenuItem, IconMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

use crate::model::{has_action, Item, MenuLine, Params};
use crate::plugin::DisabledPlugin;
use crate::present::{Picture, RowView};
use crate::scheduler::PluginState;
use crate::theme::Theme;

pub mod action;
pub mod html;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickAction {
    Header {
        plugin: crate::plugin::PluginId,
        index: usize,
        params: Params,
    },
    Item {
        plugin: crate::plugin::PluginId,
        path: Vec<usize>,
        params: Params,
    },
    Refresh {
        plugin: crate::plugin::PluginId,
    },
    RefreshAll,
    DisablePlugin {
        plugin: crate::plugin::PluginId,
    },
    Manage,
    EnablePlugin {
        path: std::path::PathBuf,
    },
    EditVars {
        plugin: crate::plugin::PluginId,
    },
    About {
        plugin: crate::plugin::PluginId,
    },
    /// Open the configuration window at this plugin's diagnostics.
    Diagnostics {
        plugin: crate::plugin::PluginId,
    },
    /// Open the configuration window on this plugin's page.
    PluginSettings {
        plugin: crate::plugin::PluginId,
    },
    Quit,
}

#[cfg(not(target_os = "linux"))]
pub(crate) struct BuiltMenu {
    pub menu: Menu,
    pub actions: HashMap<String, ClickAction>,
}

/// The same menu on Linux: entries for the StatusNotifier item to publish.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Default)]
pub(crate) struct BuiltMenu {
    pub menu: crate::tray::Menu,
    pub actions: HashMap<String, ClickAction>,
}

/// One rendered menu before any native widget exists.
///
/// `muda` may only create menus on the main thread on macOS, so the decision of
/// what the menu contains lives here as plain data: tests can build a model on
/// any thread of any platform, and `to_native` turns it into widgets on the
/// main thread.
#[derive(Clone)]
pub struct MenuModel {
    pub nodes: Vec<MenuNode>,
    pub actions: HashMap<String, ClickAction>,
    /// `shortcut=` values of this menu, mapped to the item they trigger.
    pub shortcuts: BTreeMap<String, crate::hotkey::Shortcut>,
    /// The theme the rows were resolved for, so a native presenter can
    /// rasterise a symbol in the same colour.
    pub theme: Theme,
    /// The device scale the rows were resolved for.
    pub scale: f32,
}

#[derive(Clone)]
pub enum MenuNode {
    Entry(MenuEntry),
    Separator,
    Submenu(MenuSubmenu),
}

impl MenuModel {
    /// True when any row or submenu needs the webview renderer.
    pub fn needs_rich(&self) -> bool {
        nodes_need_rich(&self.nodes)
    }
}

fn nodes_need_rich(nodes: &[MenuNode]) -> bool {
    nodes.iter().any(|node| match node {
        MenuNode::Entry(entry) => row_needs_rich(&entry.view),
        MenuNode::Submenu(submenu) => {
            row_needs_rich(&submenu.view) || nodes_need_rich(&submenu.children)
        }
        MenuNode::Separator => false,
    })
}

/// Whether a row carries something only a page can draw: its own styling, or a
/// picture with no bitmap form.
fn row_needs_rich(view: &RowView) -> bool {
    view.rich || view.picture.as_ref().is_some_and(Picture::is_svg)
}

/// Which renderer draws a menu, and why.
///
/// `setting` is the configured `menu_renderer`, `unavailable` carries the
/// session's reason for lacking the rich renderer (if it does), `rich_failed`
/// and `native_failed` whether that renderer has already failed for this
/// plugin, and `needs_rich` whether the menu carries styling only the rich
/// renderer draws.
///
/// Each renderer is tried once: a failure moves to the other one, and a
/// failure of both ends the attempts instead of bouncing between them.
pub fn renderer_choice(
    setting: &str,
    unavailable: Option<&'static str>,
    rich_failed: bool,
    native_failed: bool,
    needs_rich: bool,
) -> (bool, &'static str) {
    if rich_failed && native_failed {
        return (false, "neither renderer worked here before");
    }
    if rich_failed {
        return (false, "the rich menu failed here before, so native is used");
    }
    // A renderer that failed here outranks the setting: a menu that opens with
    // the other renderer beats a menu that cannot open at all, and the reason
    // says which happened.
    if native_failed {
        return (
            true,
            "the native menu failed here before, so the rich one is used",
        );
    }
    if setting == "native" {
        return (false, "the Menu renderer is set to native");
    }
    if let Some(reason) = unavailable {
        return (false, reason);
    }
    if setting == "rich" {
        return (true, "the Menu renderer is set to rich");
    }
    if needs_rich {
        (true, "the menu uses styling only the rich renderer draws")
    } else {
        (false, "the menu is plain text, so native is enough")
    }
}

/// One menu row: the id an activation reports, and what every renderer draws.
#[derive(Clone)]
pub struct MenuEntry {
    /// `None` for a row that only displays text.
    pub id: Option<String>,
    pub view: RowView,
}

/// One submenu: the id an activation reports, its row, and its children.
#[derive(Clone)]
pub struct MenuSubmenu {
    pub id: Option<String>,
    pub view: RowView,
    pub children: Vec<MenuNode>,
}

impl MenuEntry {
    /// A plain, non-actionable row.
    fn label(text: impl Into<String>) -> Self {
        Self {
            id: None,
            view: RowView::label(text),
        }
    }

    /// An actionable row.
    fn action(id: String, text: impl Into<String>) -> Self {
        Self {
            id: Some(id),
            view: RowView::action(text),
        }
    }
}

/// Items every `trayscripter` menu carries: Refresh all, the configuration
/// window entry, one submenu per plugin and Quit.
///
/// The app tray shows them at the top level; every plugin menu nests them in a
/// `trayscripter` submenu so the management actions are reachable from any
/// tray icon.
/// The glyph and colour of a plugin's state in the management menu: an error
/// for a run that failed, a warning for output the parser had to correct.
fn status_picture(state: &PluginState, icon_px: f32) -> Option<Picture> {
    const ERROR: [u8; 3] = [0xe5, 0x48, 0x4d];
    const WARNING: [u8; 3] = [0xd9, 0x9e, 0x2b];
    let (name, colour) = if state.error().is_some() {
        ("x-circle", ERROR)
    } else if state
        .output
        .as_ref()
        .is_some_and(|output| !output.diagnostics.is_empty())
    {
        ("warning-circle", WARNING)
    } else {
        return None;
    };
    let resolved = crate::icons::resolve(name)?;
    crate::icons::resolved_image(resolved, icon_px, colour).map(|image| Picture::Raster {
        image,
        icon_box: None,
        template: false,
    })
}

fn trayscripter_items(
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
    icon_px: f32,
    actions: &mut HashMap<String, ClickAction>,
) -> Vec<MenuNode> {
    let mut items = Vec::new();

    actions.insert("app:refresh".to_string(), ClickAction::RefreshAll);
    items.push(MenuNode::Entry(MenuEntry::action(
        "app:refresh".to_string(),
        "Refresh all",
    )));

    if control_available {
        actions.insert("app:manage".to_string(), ClickAction::Manage);
        items.push(MenuNode::Entry(MenuEntry::action(
            "app:manage".to_string(),
            "Settings",
        )));
    }

    let mut plugin_items: Vec<MenuNode> = Vec::new();
    for (index, state) in states.iter().enumerate() {
        let mut entries: Vec<MenuNode> = Vec::new();

        let refresh_id = format!("app:refresh:{index}");
        actions.insert(
            refresh_id.clone(),
            ClickAction::Refresh {
                plugin: states[index].plugin.id.clone(),
            },
        );
        entries.push(MenuNode::Entry(MenuEntry::action(refresh_id, "Refresh")));

        if control_available {
            let settings_id = format!("app:settings:{index}");
            actions.insert(
                settings_id.clone(),
                ClickAction::PluginSettings {
                    plugin: state.plugin.id.clone(),
                },
            );
            entries.push(MenuNode::Entry(MenuEntry::action(settings_id, "Settings…")));
        }

        if !state.plugin.metadata.hide_disable_plugin {
            let disable_id = format!("app:disable:{index}");
            actions.insert(
                disable_id.clone(),
                ClickAction::DisablePlugin {
                    plugin: state.plugin.id.clone(),
                },
            );
            entries.push(MenuNode::Entry(MenuEntry::action(
                disable_id,
                format!("Disable {}", state.plugin.name()),
            )));
        }

        let mut view = RowView::action(state.plugin.name().to_string());
        view.picture = status_picture(state, icon_px);
        plugin_items.push(MenuNode::Submenu(MenuSubmenu {
            id: None,
            view,
            children: entries,
        }));
    }
    if !disabled.is_empty() {
        if !plugin_items.is_empty() {
            plugin_items.push(MenuNode::Separator);
        }
        for plugin in disabled {
            let id = format!("app:enable:{}", plugin.path.to_string_lossy());
            actions.insert(
                id.clone(),
                ClickAction::EnablePlugin {
                    path: plugin.path.clone(),
                },
            );
            plugin_items.push(MenuNode::Entry(MenuEntry::action(
                id,
                format!("Enable {}", plugin.name),
            )));
        }
    }
    if plugin_items.is_empty() {
        plugin_items.push(MenuNode::Entry(MenuEntry::label("No plugins found")));
    }
    items.push(MenuNode::Submenu(MenuSubmenu {
        id: None,
        view: RowView::action("Plugins"),
        children: plugin_items,
    }));

    items.push(MenuNode::Separator);

    actions.insert("app:quit".to_string(), ClickAction::Quit);
    items.push(MenuNode::Entry(MenuEntry::action(
        "app:quit".to_string(),
        "Quit trayscripter",
    )));

    items
}

/// Model of the app-level tray menu: a title row plus the `trayscripter` items.
pub fn app_model(
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
    theme: Theme,
    scale: f32,
) -> MenuModel {
    let mut actions = HashMap::new();
    let mut nodes = vec![
        MenuNode::Entry(MenuEntry::label("trayscripter")),
        MenuNode::Separator,
    ];
    nodes.extend(trayscripter_items(
        states,
        disabled,
        control_available,
        (18.0 * scale).round().max(1.0),
        &mut actions,
    ));
    MenuModel {
        nodes,
        actions,
        shortcuts: BTreeMap::new(),
        theme,
        scale,
    }
}

/// Model of one plugin's menu.
///
/// `compact` says the tray item shows one glyph instead of the line's text, so
/// the text of the current header line belongs at the top of the menu.
pub fn model(
    plugin_index: usize,
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
    theme: Theme,
    scale: f32,
    compact: bool,
) -> Result<MenuModel, String> {
    let state = states
        .get(plugin_index)
        .ok_or_else(|| format!("plugin index {plugin_index} is out of range"))?;
    let mut builder = Builder {
        plugin_id: state.plugin.id.clone(),
        plugin_name: state.plugin.name(),
        actions: HashMap::new(),
        shortcuts: BTreeMap::new(),
        prefix: state.plugin.id.fnv8(),
        context: crate::present::ResolveContext {
            theme,
            scale,
            assets: Some(state.plugin.working_dir()),
            cache: crate::icons::cache::PictureCache::shared(),
            icon_size: (18.0 * scale).round().max(1.0) as u32,
            entry: true,
            plugin: &state.plugin.id,
        },
    };
    let mut nodes: Vec<MenuNode> = Vec::new();

    if !state.plugin.metadata.droptypes.is_empty() {
        warn_once(format!("droptypes:{}", state.plugin.id), || {
            crate::logging::plugin_log(
                &state.plugin.id,
                log::Level::Warn,
                format_args!("droptypes has no effect: this tray exposes no drop target"),
            )
        });
    }

    // A plugin whose environment cannot run anything says so where it would
    // otherwise say nothing: its own menu, at the top, disabled.
    if let Some(reason) = state.blocked() {
        let id = format!("{}:blocked", builder.prefix);
        let mut entry = MenuEntry::action(id, format!("not run: {reason}"));
        entry.view.enabled = false;
        nodes.push(MenuNode::Entry(entry));
    }

    if let Some(output) = &state.output {
        // The first line is the tray icon (SwiftBar keeps it out of the menu);
        // later lines are the cycling states and stay selectable. The icon line
        // still gets an action so a `shortcut=` on it has something to run.
        for (index, line) in output.header.iter().enumerate() {
            if index > 0 && !line.params.bool("dropdown", true) {
                continue;
            }
            let id = format!("{}:h{}", builder.prefix, index);
            let item = builder.entry(line, &id);
            // A compact item shows at most one character of the text, so the
            // line it stands for is repeated at the top of the menu — but only
            // when the item does not already show all of it.
            let entry = (index > 0 || !crate::tray::render::text_shown(&item.view, compact))
                .then_some(item);
            builder.shortcut(
                &line.params,
                id.clone(),
                plugin_label(state.plugin.name(), &line.title),
            );
            builder.actions.insert(
                id,
                ClickAction::Header {
                    plugin: builder.plugin_id.clone(),
                    index,
                    params: line.params.clone(),
                },
            );
            if let Some(entry) = entry {
                nodes.push(MenuNode::Entry(entry));
            }
        }
        if !output.diagnostics.is_empty() {
            let problems = output.diagnostics.len();
            let id = format!("{}:problems", builder.prefix);
            builder.actions.insert(
                id.clone(),
                ClickAction::Diagnostics {
                    plugin: builder.plugin_id.clone(),
                },
            );
            nodes.push(MenuNode::Entry(MenuEntry::action(
                id,
                format!(
                    "{problems} problem{} with this plugin",
                    if problems == 1 { "" } else { "s" }
                ),
            )));
        }
        for (index, item) in output.body.iter().enumerate() {
            nodes.push(builder.node(item, &[index], true));
        }
    }

    if !nodes.is_empty() {
        nodes.push(MenuNode::Separator);
    }

    let refresh_id = format!("{}:refresh", builder.prefix);
    builder.actions.insert(
        refresh_id.clone(),
        ClickAction::Refresh {
            plugin: builder.plugin_id.clone(),
        },
    );
    nodes.push(MenuNode::Entry(MenuEntry::action(refresh_id, "Refresh")));

    if !state.plugin.metadata.variables.is_empty() {
        let variables = crate::plugin::effective_variables(&state.plugin);
        let mut children: Vec<MenuNode> = Vec::new();
        if let Err(e) = crate::metadata::read_vars(&state.plugin.paths.vars.clone()) {
            children.push(MenuNode::Entry(MenuEntry::label(format!(
                "Vars file error: {e}"
            ))));
        }
        for variable in &state.plugin.metadata.variables {
            let value = variables
                .get(&variable.name)
                .cloned()
                .unwrap_or_else(|| variable.default.clone());
            children.push(MenuNode::Entry(MenuEntry::label(format!(
                "{} = {}",
                variable.name, value
            ))));
        }
        let edit_id = format!("{}:edit-vars", builder.prefix);
        builder.actions.insert(
            edit_id.clone(),
            ClickAction::EditVars {
                plugin: builder.plugin_id.clone(),
            },
        );
        children.push(MenuNode::Entry(MenuEntry::action(
            edit_id,
            "Edit variables…",
        )));
        nodes.push(MenuNode::Submenu(MenuSubmenu {
            id: None,
            view: RowView::action("Variables"),
            children,
        }));
    }

    if let Some(error) = state.error() {
        let mut text = format!("Error: {}", error.message);
        if text.chars().count() > 120 {
            text = text.chars().take(120).collect::<String>() + "\u{2026}";
        }
        nodes.push(MenuNode::Entry(MenuEntry::label(text.clone())));
        if !error.detail.trim().is_empty() {
            let detail: String = error.detail.lines().take(3).collect::<Vec<_>>().join(" ");
            let detail = if detail.chars().count() > 200 {
                detail.chars().take(200).collect::<String>() + "\u{2026}"
            } else {
                detail
            };
            nodes.push(MenuNode::Entry(MenuEntry::label(detail)));
        }
    }

    let metadata = &state.plugin.metadata;
    if metadata.has_about() && !metadata.hide_about {
        let title = if metadata.title.is_empty() {
            state.plugin.name().to_string()
        } else {
            metadata.title.clone()
        };
        let id = format!("{}:about", builder.prefix);
        builder.actions.insert(
            id.clone(),
            ClickAction::About {
                plugin: builder.plugin_id.clone(),
            },
        );
        nodes.push(MenuNode::Entry(MenuEntry::action(
            id,
            format!("About {title}"),
        )));
    }

    if !metadata.hide_disable_plugin {
        let id = format!("{}:toggle", builder.prefix);
        builder.actions.insert(
            id.clone(),
            ClickAction::DisablePlugin {
                plugin: builder.plugin_id.clone(),
            },
        );
        nodes.push(MenuNode::Entry(MenuEntry::action(
            id,
            format!("Disable {}", state.plugin.name()),
        )));
    }

    if !metadata.hide_last_updated {
        nodes.push(MenuNode::Entry(MenuEntry::label(format!(
            "Last updated {}",
            last_updated_text(state)
        ))));
    }

    let app_items = trayscripter_items(
        states,
        disabled,
        control_available,
        (18.0 * scale).round().max(1.0),
        &mut builder.actions,
    );
    nodes.push(MenuNode::Submenu(MenuSubmenu {
        id: None,
        view: RowView::action("trayscripter"),
        children: app_items,
    }));

    Ok(MenuModel {
        nodes,
        actions: builder.actions,
        shortcuts: builder.shortcuts,
        theme,
        scale,
    })
}

/// What a shortcut's description says in the portal's binding dialog: the
/// plugin it belongs to and the row that carries it.
fn plugin_label(plugin_name: &str, title: &str) -> String {
    let title = title.trim();
    if title.is_empty() {
        plugin_name.to_string()
    } else {
        format!("{plugin_name}: {title}")
    }
}

/// Create the native widgets for a model. Must run on the main thread.
#[cfg(not(target_os = "linux"))]
pub(crate) fn to_native(model: MenuModel) -> Result<BuiltMenu, String> {
    let menu = Menu::new();
    let items = to_native_nodes(&model.nodes, model.theme, model.scale)?;
    let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
        items.iter().map(|item| item.as_ref()).collect();
    menu.append_items(&refs).map_err(|e| format!("menu: {e}"))?;
    Ok(BuiltMenu {
        menu,
        actions: model.actions,
    })
}

/// Create the entries the StatusNotifier item publishes.
#[cfg(target_os = "linux")]
pub(crate) fn to_native(model: MenuModel) -> Result<BuiltMenu, String> {
    Ok(BuiltMenu {
        menu: crate::tray::Menu {
            entries: native_entry(&model.nodes),
        },
        actions: model.actions,
    })
}

#[cfg(target_os = "linux")]
fn native_entry(nodes: &[MenuNode]) -> Vec<crate::tray::MenuEntrySpec> {
    nodes.iter().map(native_node).collect()
}

#[cfg(target_os = "linux")]
fn native_node(node: &MenuNode) -> crate::tray::MenuEntrySpec {
    use crate::tray::{MenuEntrySpec, MenuItemSpec};

    match node {
        MenuNode::Separator => MenuEntrySpec::Separator,
        MenuNode::Entry(entry) => MenuEntrySpec::Entry(MenuItemSpec {
            label: entry.view.text.label.clone(),
            enabled: entry.view.enabled,
            checked: entry.view.checked,
            shortcut: shortcut_keys(display_accelerator(&entry.view)),
            children: None,
            id: entry.id.clone(),
        }),
        MenuNode::Submenu(submenu) => MenuEntrySpec::Entry(MenuItemSpec {
            label: submenu.view.text.label.clone(),
            enabled: submenu.view.enabled,
            checked: false,
            shortcut: Vec::new(),
            children: Some(native_entry(&submenu.children)),
            id: submenu.id.clone(),
        }),
    }
}

/// `key=ctrl+alt+t` as the StatusNotifier accelerator: one list of modifiers
/// and the key per chord.
#[cfg(target_os = "linux")]
fn shortcut_keys(text: Option<&str>) -> Vec<Vec<String>> {
    let Some(text) = text else {
        return Vec::new();
    };
    let mut chord = Vec::new();
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        let lower = part.to_ascii_lowercase();
        chord.push(match lower.as_str() {
            "ctrl" | "control" => "Control".to_string(),
            "alt" | "option" => "Alt".to_string(),
            "shift" => "Shift".to_string(),
            "cmd" | "command" | "super" | "meta" => "Super".to_string(),
            _ => part.to_uppercase(),
        });
    }
    if chord.is_empty() {
        Vec::new()
    } else {
        vec![chord]
    }
}

#[cfg(not(target_os = "linux"))]
fn to_native_nodes(
    nodes: &[MenuNode],
    theme: Theme,
    scale: f32,
) -> Result<Vec<Box<dyn tray_icon::menu::IsMenuItem>>, String> {
    nodes
        .iter()
        .map(|node| to_native_node(node, theme, scale))
        .collect()
}

#[cfg(not(target_os = "linux"))]
fn to_native_node(
    node: &MenuNode,
    theme: Theme,
    scale: f32,
) -> Result<Box<dyn tray_icon::menu::IsMenuItem>, String> {
    match node {
        MenuNode::Separator => Ok(Box::new(PredefinedMenuItem::separator())),
        MenuNode::Entry(entry) => {
            let icon = native_picture(entry.view.picture.as_ref(), theme, scale)?;
            // `muda` reads `&&` as a literal `&`; the model holds the text as
            // the plugin wrote it.
            let text = muda_text(&entry.view.text.label, icon.is_some());
            let accelerator = native_accelerator(&entry.view);
            let Some(id) = &entry.id else {
                if icon.is_some() {
                    return Err("an icon entry needs an id".to_string());
                }
                return Ok(Box::new(MenuItem::new(
                    &text,
                    entry.view.enabled,
                    accelerator,
                )));
            };
            if let Some(icon) = icon {
                return Ok(Box::new(IconMenuItem::with_id(
                    id,
                    &text,
                    entry.view.enabled,
                    Some(icon),
                    accelerator,
                )));
            }
            if entry.view.checked {
                return Ok(Box::new(CheckMenuItem::with_id(
                    id,
                    &text,
                    entry.view.enabled,
                    true,
                    accelerator,
                )));
            }
            Ok(Box::new(MenuItem::with_id(
                id,
                &text,
                entry.view.enabled,
                accelerator,
            )))
        }
        MenuNode::Submenu(submenu) => {
            let children = to_native_nodes(&submenu.children, theme, scale)?;
            let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
                children.iter().map(|item| item.as_ref()).collect();
            let icon = native_picture(submenu.view.picture.as_ref(), theme, scale)?;
            let text = muda_text(&submenu.view.text.label, icon.is_some());
            let native = match &submenu.id {
                Some(id) => Submenu::with_id_and_items(id, &text, submenu.view.enabled, &refs),
                None => Submenu::with_items(&text, submenu.view.enabled, &refs),
            }
            .map_err(|e| format!("submenu: {e}"))?;
            if let Some(image) = icon {
                native.set_icon(Some(image));
            }
            Ok(Box::new(native))
        }
    }
}

/// The engine's own bitmap for a row: an SVG has no native form here, and a
/// symbol is rasterised at the icon size a native menu draws.
#[cfg(not(target_os = "linux"))]
fn native_picture(
    picture: Option<&Picture>,
    theme: Theme,
    scale: f32,
) -> Result<Option<tray_icon::menu::Icon>, String> {
    let Some(picture) = picture else {
        return Ok(None);
    };
    match picture {
        Picture::Raster { image, .. } => Ok(Some(native_icon(image)?)),
        Picture::Svg { .. } => Ok(None),
        Picture::Symbol { name, filled, .. } => {
            let px = (18.0 * scale).round().max(1.0);
            crate::icons::symbol_image_filled(name, *filled, px, theme)
                .map(|image| native_icon(&image))
                .transpose()
        }
    }
}

/// A native accelerator, parsed from the display text the row carries.
#[cfg(not(target_os = "linux"))]
fn native_accelerator(view: &RowView) -> Option<Accelerator> {
    let display = view.accelerator.as_ref()?.display.as_str();
    FromStr::from_str(display).ok()
}

#[cfg(not(target_os = "linux"))]
fn native_icon(image: &image::RgbaImage) -> Result<tray_icon::menu::Icon, String> {
    let (width, height) = image.dimensions();
    tray_icon::menu::Icon::from_rgba(image.clone().into_raw(), width, height)
        .map_err(|e| format!("menu icon: {e}"))
}

/// Menu of the app-level tray: a title row plus the `trayscripter` items.
pub(crate) fn build_app_menu(
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
    theme: Theme,
    scale: f32,
) -> Result<BuiltMenu, String> {
    to_native(app_model(states, disabled, control_available, theme, scale))
}

fn hash_line(line: &MenuLine, hasher: &mut DefaultHasher) {
    line.title.hash(hasher);
    // Styling lives only in the spans: an ANSI colour or an emphasis change
    // flattens to the same title, and an open menu must still be repainted.
    line.spans.hash(hasher);
    line.icon.hash(hasher);
    line.icon_filled.hash(hasher);
    for (key, value) in line.params.iter() {
        key.hash(hasher);
        value.hash(hasher);
    }
    for symbol in &line.inline {
        symbol.index.hash(hasher);
        symbol.icon.hash(hasher);
        symbol.filled.hash(hasher);
    }
}

fn hash_item(item: &Item, hasher: &mut DefaultHasher) {
    item.separator.hash(hasher);
    hash_line(&item.line, hasher);
    item.children.len().hash(hasher);
    for child in &item.children {
        hash_item(child, hasher);
    }
}

/// Everything a plugin menu renders, so an identical rebuild can be skipped
/// instead of replacing (and closing) a menu that is currently open.
pub fn plugin_menu_signature(
    index: usize,
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
    theme: Theme,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    theme.is_dark().hash(&mut hasher);
    index.hash(&mut hasher);
    if let Some(state) = states.get(index) {
        state.plugin.name().hash(&mut hasher);
        state.plugin.metadata.title.hash(&mut hasher);
        state.plugin.metadata.has_about().hash(&mut hasher);
        state.plugin.metadata.hide_about.hash(&mut hasher);
        state.plugin.metadata.hide_disable_plugin.hash(&mut hasher);
        state.plugin.metadata.hide_last_updated.hash(&mut hasher);
        // Exactly the rows the Variables submenu renders: declared names and
        // their effective values, plus whether the vars file failed to parse.
        let values = crate::plugin::effective_variables(&state.plugin);
        state.plugin.metadata.variables.is_empty().hash(&mut hasher);
        for variable in &state.plugin.metadata.variables {
            variable.name.hash(&mut hasher);
            values
                .get(&variable.name)
                .unwrap_or(&variable.default)
                .hash(&mut hasher);
        }
        crate::metadata::read_vars(&state.plugin.paths.vars.clone())
            .is_err()
            .hash(&mut hasher);
        match &state.output {
            Some(output) => {
                output.header.len().hash(&mut hasher);
                for line in &output.header {
                    hash_line(line, &mut hasher);
                }
                output.body.len().hash(&mut hasher);
                for item in &output.body {
                    hash_item(item, &mut hasher);
                }
            }
            None => 0u8.hash(&mut hasher),
        }
        match state.error() {
            Some(error) => {
                error.message.hash(&mut hasher);
                error.detail.hash(&mut hasher);
            }
            None => 0u8.hash(&mut hasher),
        }
        last_updated_text(state).hash(&mut hasher);
    }
    states.len().hash(&mut hasher);
    for state in states {
        state.plugin.name().hash(&mut hasher);
    }
    for plugin in disabled {
        plugin.name.hash(&mut hasher);
        plugin.path.hash(&mut hasher);
    }
    control_available.hash(&mut hasher);
    hasher.finish()
}

/// Wall-clock time of the last finished run, in the user's timezone. An
/// absolute stamp stays true without a rebuild, unlike an age; the window shows
/// relative ages live.
fn last_updated_text(state: &PluginState) -> String {
    let Some(run) = &state.last_run else {
        return "never".to_string();
    };
    format_local(run.finished_ms)
}

fn format_local(epoch_ms: i64) -> String {
    let Ok(moment) = time::OffsetDateTime::from_unix_timestamp_nanos(epoch_ms as i128 * 1_000_000)
    else {
        return "unknown".to_string();
    };
    format_stamp(moment.to_offset(local_offset()))
}

/// The user's current UTC offset, or UTC when the system cannot report one.
fn local_offset() -> time::UtcOffset {
    time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC)
}

fn format_stamp(moment: time::OffsetDateTime) -> String {
    let Ok(format) = time::format_description::parse("[hour]:[minute]:[second]") else {
        return "unknown".to_string();
    };
    match moment.format(&format) {
        Ok(text) => text,
        Err(_) => "unknown".to_string(),
    }
}

/// Warnings that must appear once per plugin rather than once per rebuild: a
/// menu is rebuilt on every refresh, and a plugin must not flood its log.
fn warn_once(key: String, warning: impl FnOnce()) {
    static WARNED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    let Ok(mut warned) = WARNED.lock() else {
        return;
    };
    if warned.insert(key) {
        warning();
    }
}

struct Builder<'a> {
    /// The plugin this menu belongs to, which every action names.
    plugin_id: crate::plugin::PluginId,
    /// The plugin's name, for the text a shortcut shows when it asks the
    /// desktop for a key.
    plugin_name: &'a str,
    actions: HashMap<String, ClickAction>,
    shortcuts: BTreeMap<String, crate::hotkey::Shortcut>,
    prefix: String,
    context: crate::present::ResolveContext<'a>,
}

impl Builder<'_> {
    fn node(&mut self, item: &Item, path: &[usize], actionable: bool) -> MenuNode {
        if item.separator {
            return MenuNode::Separator;
        }
        let id = format!(
            "{}:{}",
            self.prefix,
            path.iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(".")
        );
        if !item.children.is_empty() {
            let view = crate::present::row(&item.line, &self.context.submenu());
            let enabled = view.enabled;
            let mut children: Vec<MenuNode> = Vec::new();
            for (index, child) in item.children.iter().enumerate() {
                let mut child_path = path.to_vec();
                child_path.push(index);
                children.push(self.node(child, &child_path, actionable && enabled));
            }
            return MenuNode::Submenu(MenuSubmenu {
                id: Some(id),
                view,
                children,
            });
        }

        if has_action(&item.line.params) {
            if actionable && !item.line.params.bool("disabled", false) {
                self.shortcut(
                    &item.line.params,
                    id.clone(),
                    plugin_label(self.plugin_name, &item.line.title),
                );
            }
            self.actions.insert(
                id.clone(),
                ClickAction::Item {
                    plugin: self.plugin_id.clone(),
                    path: path.to_vec(),
                    params: item.line.params.clone(),
                },
            );
        }
        MenuNode::Entry(self.entry(&item.line, &id))
    }

    /// Record the global shortcut a line declares, if any. Chords are stored
    /// canonically, so `CTRL+ALT+T` and `alt+ctrl+t` collide.
    fn shortcut(&mut self, params: &Params, id: String, description: String) {
        let Some(shortcut) = params.get("shortcut").map(crate::hotkey::normalize) else {
            return;
        };
        if shortcut.is_empty() {
            return;
        }
        let entry = crate::hotkey::Shortcut {
            action: id,
            description,
        };
        let action = entry.action.clone();
        if let Some(previous) = self.shortcuts.insert(shortcut.clone(), entry) {
            log::warn!(
                "duplicate shortcut {shortcut}: {action} replaces {}",
                previous.action
            );
        }
    }

    fn entry(&self, line: &MenuLine, id: &str) -> MenuEntry {
        MenuEntry {
            id: Some(id.to_string()),
            view: crate::present::row(line, &self.context.entry()),
        }
    }
}

/// The text as `muda` wants it: `&` doubled, and a space where a row would
/// otherwise be blank.
///
/// Widgets on macOS and Windows interpret `&&` as a literal `&`, so this belongs
/// at that boundary and nowhere else — `DBusMenu` labels and the rich page take
/// the text as the plugin wrote it.
#[cfg(not(target_os = "linux"))]
pub(crate) fn muda_text(text: &str, has_icon: bool) -> String {
    let escaped = text.replace('&', "&&");
    if escaped.is_empty() && !has_icon {
        " ".to_string()
    } else {
        escaped
    }
}

/// The accelerator a `key=` row carries, as the text the StatusNotifier host
/// wants.
#[cfg(target_os = "linux")]
fn display_accelerator(view: &RowView) -> Option<&str> {
    let accelerator = view.accelerator.as_ref()?;
    // A chord with an unknown modifier is text only: a host would either warn
    // about it or show a shortcut that does nothing.
    accelerator.chord.as_ref()?;
    Some(accelerator.display.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_renderer_decision_names_its_reason() {
        // Native is the setting, so nothing else is consulted.
        assert_eq!(
            renderer_choice("native", None, false, false, true),
            (false, "the Menu renderer is set to native")
        );
        // Rich is asked for and possible.
        assert_eq!(
            renderer_choice("rich", None, false, false, false),
            (true, "the Menu renderer is set to rich")
        );
        // Asking for rich cannot conjure a renderer this session lacks, and the
        // session's own reason is what the page shows.
        assert_eq!(
            renderer_choice("rich", Some("no layer shell"), false, false, true),
            (false, "no layer shell")
        );
        // Auto follows the menu, and a past failure outranks it.
        assert!(renderer_choice("auto", None, false, false, true).0);
        assert!(!renderer_choice("auto", None, false, false, false).0);
        // Each renderer is tried once, in both directions, and then it stops.
        assert_eq!(
            renderer_choice("auto", None, true, false, true),
            (false, "the rich menu failed here before, so native is used")
        );
        assert_eq!(
            renderer_choice("native", None, false, true, false),
            (
                true,
                "the native menu failed here before, so the rich one is used"
            )
        );
        assert_eq!(
            renderer_choice("auto", None, true, true, true),
            (false, "neither renderer worked here before")
        );
        assert_eq!(
            renderer_choice("auto", Some("no display"), false, false, true),
            (false, "no display")
        );
    }

    #[test]
    fn escapes_ampersands() {
        #[cfg(not(target_os = "linux"))]
        {
            assert_eq!(muda_text("A & B", false), "A && B");
            assert_eq!(muda_text("", false), " ");
            assert_eq!(muda_text("", true), "");
        }
    }

    #[test]
    fn last_updated_is_an_absolute_stamp() {
        let mut state = PluginState::new(
            crate::plugin::fixture_plugin("/tmp/p.1m.sh", std::path::Path::new("/tmp"), None),
            true,
        );
        assert_eq!(last_updated_text(&state), "never");
        state.last_run = Some(crate::scheduler::LastRun {
            reason: crate::scheduler::RefreshReason::Manual,
            status: Some(0),
            timed_out: false,
            stdout: String::new(),
            stderr: String::new(),
            stdout_truncated: false,
            finished_ms: 1_700_000_000_000,
        });
        // 1_700_000_000 is 2023-11-14T22:13:20Z. The stamp is rendered in the
        // system timezone, so it is derived from the same offset instead of
        // being hardcoded.
        let utc = time::OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap();
        let local = format_stamp(utc.to_offset(local_offset()));
        assert_eq!(local.len(), 8, "{local}");
        assert!(local.ends_with(|c: char| c.is_ascii_digit()));
        // Two hours east of UTC the stamp differs from the UTC one by exactly
        // that offset.
        let east = format_stamp(utc.to_offset(time::UtcOffset::from_hms(2, 0, 0).unwrap()));
        assert_eq!(east, "00:13:20");
        assert_eq!(last_updated_text(&state), local);
    }
}
