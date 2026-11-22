use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
#[cfg(not(target_os = "linux"))]
use std::str::FromStr;

#[cfg(not(target_os = "linux"))]
use tray_icon::menu::accelerator::Accelerator;
#[cfg(not(target_os = "linux"))]
use tray_icon::menu::{CheckMenuItem, IconMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

/// On Linux the menu is built from the entries themselves, so the accelerator
/// stays the `key=` text it was parsed from.
#[cfg(target_os = "linux")]
pub type Accelerator = String;

use crate::model::{has_action, Item, MenuLine, Params};
use crate::plugin::DisabledPlugin;
use crate::scheduler::PluginState;
use crate::theme::Theme;

pub mod action;
pub mod html;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickAction {
    Header {
        plugin: usize,
        index: usize,
        params: Params,
    },
    Item {
        plugin: usize,
        path: Vec<usize>,
        params: Params,
    },
    Refresh {
        plugin: usize,
    },
    RefreshAll,
    DisablePlugin {
        plugin: usize,
    },
    Manage,
    EnablePlugin {
        path: std::path::PathBuf,
    },
    EditVars {
        plugin: usize,
    },
    About {
        plugin: usize,
    },
    /// Open the configuration window at this plugin's diagnostics.
    Diagnostics {
        plugin: usize,
    },
    /// Open the configuration window on this plugin's page.
    PluginSettings {
        plugin: usize,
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
        MenuNode::Entry(entry) => entry.style.rich || is_svg(entry.icon.as_ref()),
        MenuNode::Submenu(submenu) => {
            submenu.style.rich
                || is_svg(submenu.icon.as_ref())
                || nodes_need_rich(&submenu.children)
        }
        MenuNode::Separator => false,
    })
}

/// Whether a row's picture is SVG source, which only the rich renderer embeds.
fn is_svg(icon: Option<&EntryImage>) -> bool {
    matches!(icon, Some(EntryImage::Svg { .. }))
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

/// Styling a row carries for the rich renderer. Native menus ignore it.
#[derive(Debug, Clone, Default)]
pub struct EntryStyle {
    pub spans: Vec<crate::model::Span>,
    pub color: Option<String>,
    pub font: Option<String>,
    pub size: Option<f32>,
    pub badge: Option<String>,
    pub tooltip: Option<String>,
    pub sfcolor: Option<String>,
    /// Colour for inline symbol *i+1* (`sfcolor1`, `sfcolor2`, …).
    pub sfcolor_inline: Vec<Option<String>>,
    /// `key=` as the row displays it. Native menus hand a parsed `Accelerator`
    /// to `muda` instead; that type has no cross-platform text form.
    pub shortcut: Option<String>,
    /// The same chord in the spelling the rich renderer matches key events
    /// against (`ctrl+alt+k`): modifiers in one order, the key lowercased.
    pub shortcut_chord: Option<String>,
    /// The line's leading symbol, when it has one and no `image=` overrides it:
    /// the webview draws it as a mask so `sfcolor` can tint it.
    pub symbol: Option<(String, bool)>,
    /// `sfconfig` colours, in order: the symbol is painted with a vertical
    /// gradient of them.
    pub symbol_palette: Vec<String>,
    /// `sfvalue`, 0.0..=1.0: how much of the symbol the gradient fills.
    pub symbol_variable: Option<f32>,
    /// `sfconfig` `scale`: a multiplier for the symbol's size.
    pub symbol_scale: Option<f32>,
    /// `sfsize`, in pixels: the size the line asked the leading symbol to be.
    pub icon_px: Option<f32>,
    /// `alternate=true`: the row shows only while Option/Alt is held, and hides
    /// the row above it.
    pub alternate: bool,
    /// `fold=true`: a submenu whose children expand in place.
    pub fold: bool,
    /// `alwaysVisible=true`: accepted, with no native meaning.
    pub always_visible: bool,
    /// True when any rich parameter is present; drives `needs_rich`.
    pub rich: bool,
}

/// A `key=` chord in the spelling the page matches key events against.
///
/// The page builds the same string from a `keydown` event, so the modifiers are
/// written in one fixed order (`shift`, `ctrl`, `alt`, `cmd`) and the key is
/// lowercased. A chord with an unknown modifier, or without a key, has no
/// page-side form and is left to the native renderer.
fn page_chord(key: &str) -> Option<String> {
    let mut pieces: Vec<&str> = key
        .split('+')
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .collect();
    let key = pieces.pop()?;
    let mut modifiers = Vec::new();
    for piece in pieces {
        let modifier = match piece.to_ascii_lowercase().as_str() {
            "cmd" | "command" | "super" | "meta" => "cmd",
            "ctrl" | "control" => "ctrl",
            "alt" | "option" => "alt",
            "shift" => "shift",
            _ => return None,
        };
        if !modifiers.contains(&modifier) {
            modifiers.push(modifier);
        }
    }
    let mut parts: Vec<String> = ["shift", "ctrl", "alt", "cmd"]
        .into_iter()
        .filter(|name| modifiers.contains(name))
        .map(str::to_string)
        .collect();
    parts.push(key.to_ascii_lowercase());
    Some(parts.join("+"))
}

/// The parts of an `sfconfig` value this renderer uses.
#[derive(Debug, Default, Clone, PartialEq)]
struct SfConfig {
    /// Colours for the symbol's gradient, already checked as CSS colours.
    colors: Vec<String>,
    /// `small`, `medium` or `large`, as a size multiplier.
    scale: Option<f32>,
}

/// Decode an `sfconfig` parameter: base64 over a JSON object.
///
/// The payload is plugin output, so everything in it is treated as a hint: a
/// value that does not decode, does not parse, or holds a colour that is not a
/// colour is dropped instead of reaching the page.
fn decode_sfconfig(value: &str) -> Result<SfConfig, String> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(value.trim())
        .map_err(|e| format!("cannot decode base64: {e}"))?;
    let json: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|e| format!("cannot parse JSON: {e}"))?;
    let mut configuration = SfConfig::default();
    if let Some(colors) = json.get("colors").and_then(|value| value.as_array()) {
        for colour in colors {
            if let Some(colour) = colour.as_str().and_then(crate::menu::html::css_color) {
                configuration.colors.push(colour);
            }
        }
    }
    if let Some(scale) = json.get("scale").and_then(|value| value.as_str()) {
        configuration.scale = match scale.trim().to_ascii_lowercase().as_str() {
            // The factor sizes the icon box, so it reads as a size change next
            // to the row's text: `large` was 1.25 at first, which inked only a
            // few pixels wider than the default box and looked unchanged.
            "small" => Some(0.75),
            "medium" => Some(1.0),
            "large" => Some(1.5),
            other => {
                log::debug!("sfconfig scale {other:?} is not small, medium or large");
                None
            }
        };
    }
    for ignored in ["renderingMode", "weight"] {
        if json.get(ignored).is_some() {
            log::debug!("sfconfig {ignored} is ignored");
        }
    }
    Ok(configuration)
}

#[derive(Clone)]
pub struct MenuEntry {
    /// `None` for a row that only displays text.
    pub id: Option<String>,
    pub text: String,
    pub enabled: bool,
    pub checked: bool,
    pub icon: Option<EntryImage>,
    /// The pixel box `width=`/`height=` asked for, when the line gave both.
    pub icon_box: Option<(u32, u32)>,
    pub accelerator: Option<Accelerator>,
    pub style: EntryStyle,
}

/// A row's picture: a raster, or SVG source the rich renderer embeds itself.
#[derive(Clone)]
pub enum EntryImage {
    Raster(image::RgbaImage),
    Svg { source: Vec<u8>, size: (u32, u32) },
}

impl std::fmt::Debug for EntryImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Raster(image) => write!(f, "Raster({:?})", image.dimensions()),
            Self::Svg { source, size } => write!(f, "Svg({size:?}, {} bytes)", source.len()),
        }
    }
}

impl EntryImage {
    /// The image a native menu can carry: an SVG has no bitmap form here.
    pub fn raster(&self) -> Option<&image::RgbaImage> {
        match self {
            Self::Raster(image) => Some(image),
            Self::Svg { .. } => None,
        }
    }
}

#[derive(Clone)]
pub struct MenuSubmenu {
    pub id: Option<String>,
    pub text: String,
    pub enabled: bool,
    pub icon: Option<EntryImage>,
    /// The pixel box `width=`/`height=` asked for, when the line gave both.
    pub icon_box: Option<(u32, u32)>,
    pub children: Vec<MenuNode>,
    pub style: EntryStyle,
}

impl MenuEntry {
    /// A plain, non-actionable row.
    fn label(text: impl Into<String>) -> Self {
        Self {
            id: None,
            text: text.into(),
            enabled: false,
            checked: false,
            icon: None,
            icon_box: None,
            accelerator: None,
            style: EntryStyle::default(),
        }
    }

    /// An actionable row.
    fn action(id: String, text: impl Into<String>) -> Self {
        Self {
            id: Some(id),
            text: text.into(),
            enabled: true,
            checked: false,
            icon: None,
            icon_box: None,
            accelerator: None,
            style: EntryStyle::default(),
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
fn status_icon(state: &PluginState, icon_px: f32) -> Option<EntryImage> {
    const ERROR: [u8; 3] = [0xe5, 0x48, 0x4d];
    const WARNING: [u8; 3] = [0xd9, 0x9e, 0x2b];
    let (name, colour) = if state.error.is_some() {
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
    crate::icons::resolved_image(resolved, icon_px, colour).map(EntryImage::Raster)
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
        actions.insert(refresh_id.clone(), ClickAction::Refresh { plugin: index });
        entries.push(MenuNode::Entry(MenuEntry::action(refresh_id, "Refresh")));

        if control_available {
            let settings_id = format!("app:settings:{index}");
            actions.insert(
                settings_id.clone(),
                ClickAction::PluginSettings { plugin: index },
            );
            entries.push(MenuNode::Entry(MenuEntry::action(settings_id, "Settings…")));
        }

        if !state.plugin.metadata.hide_disable_plugin {
            let disable_id = format!("app:disable:{index}");
            actions.insert(
                disable_id.clone(),
                ClickAction::DisablePlugin { plugin: index },
            );
            entries.push(MenuNode::Entry(MenuEntry::action(
                disable_id,
                format!("Disable {}", state.plugin.name),
            )));
        }

        plugin_items.push(MenuNode::Submenu(MenuSubmenu {
            id: None,
            text: state.plugin.name.clone(),
            enabled: true,
            icon: status_icon(state, icon_px),
            icon_box: None,
            style: EntryStyle::default(),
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
        text: "Plugins".to_string(),
        enabled: true,
        icon: None,
        icon_box: None,
        style: EntryStyle::default(),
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
        plugin_index,
        plugin_id: state.plugin.id.clone(),
        plugin_name: state.plugin.name.clone(),
        theme,
        actions: HashMap::new(),
        shortcuts: BTreeMap::new(),
        prefix: state.plugin.fnv8(),
        icon_size: (18.0 * scale).round().max(1.0) as u32,
        asset_dir: Some(state.plugin.working_dir().to_path_buf()),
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

    if let Some(output) = &state.output {
        // The first line is the tray icon (SwiftBar keeps it out of the menu);
        // later lines are the cycling states and stay selectable. The icon line
        // still gets an action so a `shortcut=` on it has something to run.
        for (index, line) in output.header.iter().enumerate() {
            if index > 0 && !line.params.bool("dropdown", true) {
                continue;
            }
            let id = format!("{}:h{}", builder.prefix, index);
            // A compact item shows at most one character of the text, so the
            // line it stands for is repeated at the top of the menu — but only
            // when the item does not already show all of it.
            let entry = (index > 0 || !crate::tray::render::text_shown(line, compact))
                .then(|| builder.entry(line, &id));
            builder.shortcut(
                &line.params,
                id.clone(),
                plugin_label(&state.plugin.name, &line.title),
            );
            builder.actions.insert(
                id,
                ClickAction::Header {
                    plugin: plugin_index,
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
                    plugin: plugin_index,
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
            plugin: plugin_index,
        },
    );
    nodes.push(MenuNode::Entry(MenuEntry::action(refresh_id, "Refresh")));

    if !state.plugin.metadata.variables.is_empty() {
        let variables = crate::plugin::effective_variables(&state.plugin);
        let mut children: Vec<MenuNode> = Vec::new();
        if let Err(e) = crate::metadata::read_vars(&state.plugin.vars_path()) {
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
                plugin: plugin_index,
            },
        );
        children.push(MenuNode::Entry(MenuEntry::action(
            edit_id,
            "Edit variables…",
        )));
        nodes.push(MenuNode::Submenu(MenuSubmenu {
            id: None,
            text: "Variables".to_string(),
            enabled: true,
            icon: None,
            icon_box: None,
            style: EntryStyle::default(),
            children,
        }));
    }

    if let Some(error) = &state.error {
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
            state.plugin.name.clone()
        } else {
            metadata.title.clone()
        };
        let id = format!("{}:about", builder.prefix);
        builder.actions.insert(
            id.clone(),
            ClickAction::About {
                plugin: plugin_index,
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
                plugin: plugin_index,
            },
        );
        nodes.push(MenuNode::Entry(MenuEntry::action(
            id,
            format!("Disable {}", state.plugin.name),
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
        text: "trayscripter".to_string(),
        enabled: true,
        icon: None,
        icon_box: None,
        style: EntryStyle::default(),
        children: app_items,
    }));

    Ok(MenuModel {
        nodes,
        actions: builder.actions,
        shortcuts: builder.shortcuts,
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
    let items = to_native_nodes(&model.nodes)?;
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
            label: entry.text.clone(),
            enabled: entry.enabled,
            checked: entry.checked,
            shortcut: shortcut_keys(entry.style.shortcut.as_deref()),
            children: None,
            id: entry.id.clone(),
        }),
        MenuNode::Submenu(submenu) => MenuEntrySpec::Entry(MenuItemSpec {
            label: submenu.text.clone(),
            enabled: submenu.enabled,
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
) -> Result<Vec<Box<dyn tray_icon::menu::IsMenuItem>>, String> {
    nodes.iter().map(to_native_node).collect()
}

#[cfg(not(target_os = "linux"))]
fn to_native_node(node: &MenuNode) -> Result<Box<dyn tray_icon::menu::IsMenuItem>, String> {
    match node {
        MenuNode::Separator => Ok(Box::new(PredefinedMenuItem::separator())),
        MenuNode::Entry(entry) => {
            // An SVG row has no bitmap form here, so the native menu shows no
            // icon for it; the text still carries the row.
            let icon = match entry
                .icon
                .as_ref()
                .and_then(crate::menu::EntryImage::raster)
            {
                Some(image) => Some(native_icon(image)?),
                None => None,
            };
            // `muda` reads `&&` as a literal `&`; the model holds the text as
            // the plugin wrote it.
            let text = muda_text(&entry.text, icon.is_some());
            let Some(id) = &entry.id else {
                if icon.is_some() {
                    return Err("an icon entry needs an id".to_string());
                }
                return Ok(Box::new(MenuItem::new(
                    &text,
                    entry.enabled,
                    entry.accelerator,
                )));
            };
            if let Some(icon) = icon {
                return Ok(Box::new(IconMenuItem::with_id(
                    id,
                    &text,
                    entry.enabled,
                    Some(icon),
                    entry.accelerator,
                )));
            }
            if entry.checked {
                return Ok(Box::new(CheckMenuItem::with_id(
                    id,
                    &text,
                    entry.enabled,
                    true,
                    entry.accelerator,
                )));
            }
            Ok(Box::new(MenuItem::with_id(
                id,
                &text,
                entry.enabled,
                entry.accelerator,
            )))
        }
        MenuNode::Submenu(submenu) => {
            let children = to_native_nodes(&submenu.children)?;
            let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
                children.iter().map(|item| item.as_ref()).collect();
            let text = muda_text(&submenu.text, submenu.icon.is_some());
            let native = match &submenu.id {
                Some(id) => Submenu::with_id_and_items(id, &text, submenu.enabled, &refs),
                None => Submenu::with_items(&text, submenu.enabled, &refs),
            }
            .map_err(|e| format!("submenu: {e}"))?;
            if let Some(image) = submenu
                .icon
                .as_ref()
                .and_then(crate::menu::EntryImage::raster)
            {
                native.set_icon(Some(native_icon(image)?));
            }
            Ok(Box::new(native))
        }
    }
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
    scale: f32,
) -> Result<BuiltMenu, String> {
    to_native(app_model(states, disabled, control_available, scale))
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
        state.plugin.name.hash(&mut hasher);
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
        crate::metadata::read_vars(&state.plugin.vars_path())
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
        match &state.error {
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
        state.plugin.name.hash(&mut hasher);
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

struct Builder {
    plugin_index: usize,
    /// The plugin's id, so a warning lands in its own log view.
    plugin_id: String,
    /// The plugin's name, for the text a shortcut shows when it asks the
    /// desktop for a key.
    plugin_name: String,
    theme: Theme,
    actions: HashMap<String, ClickAction>,
    shortcuts: BTreeMap<String, crate::hotkey::Shortcut>,
    prefix: String,
    icon_size: u32,
    /// The directory a relative `image=` resolves against: the plugin's working
    /// directory.
    asset_dir: Option<std::path::PathBuf>,
}

impl Builder {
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
            let (icon, icon_box) = self.icon(&item.line, &item.line.params);
            let text = item.line.title.clone();
            let enabled = !item.line.params.bool("disabled", false);
            let mut children: Vec<MenuNode> = Vec::new();
            for (index, child) in item.children.iter().enumerate() {
                let mut child_path = path.to_vec();
                child_path.push(index);
                children.push(self.node(child, &child_path, actionable && enabled));
            }
            return MenuNode::Submenu(MenuSubmenu {
                id: Some(id),
                text,
                enabled,
                icon,
                icon_box,
                children,
                style: self.style(&item.line),
            });
        }

        if has_action(&item.line.params) {
            if actionable && !item.line.params.bool("disabled", false) {
                self.shortcut(
                    &item.line.params,
                    id.clone(),
                    plugin_label(&self.plugin_name, &item.line.title),
                );
            }
            self.actions.insert(
                id.clone(),
                ClickAction::Item {
                    plugin: self.plugin_index,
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
        let params = &line.params;
        let (icon, icon_box) = self.icon(line, params);
        MenuEntry {
            id: Some(id.to_string()),
            text: line.title.clone(),
            enabled: !params.bool("disabled", false) && has_action(params),
            checked: params.bool("checked", false),
            icon,
            icon_box,
            accelerator: accelerator(params),
            style: self.style(line),
        }
    }

    /// The styling a row carries for the webview renderer.
    fn style(&self, line: &MenuLine) -> EntryStyle {
        let params = &line.params;
        let sfcolor = params.get("sfcolor").map(str::to_string);
        let sfcolor_inline: Vec<Option<String>> = line
            .inline
            .iter()
            .enumerate()
            .map(|(index, _)| {
                params
                    .get(&format!("sfcolor{}", index + 1))
                    .map(str::to_string)
            })
            .collect();
        let color = params.get("color").map(str::to_string);
        let font = params.get("font").map(str::to_string);
        let size = params.f32("size");
        let badge = params.get("badge").map(str::to_string);
        let tooltip = params.get("tooltip").map(str::to_string);
        let shortcut = params
            .get("key")
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_string);
        let shortcut_chord = params.get("key").and_then(page_chord);
        let has_image = params.get("image").is_some() || params.get("templateimage").is_some();
        // An `sfimage` name resolves to the bundled glyph the rich renderer
        // masks, so `sfcolor` and the palette paint it like a `:symbol:` span.
        let symbol = if has_image {
            None
        } else if let Some(value) = params.get("sfimage") {
            crate::icons::sf_symbol(value)
                .map(|resolved| (resolved.icon.to_string(), resolved.filled))
        } else {
            line.icon.clone().map(|name| (name, line.icon_filled))
        };
        let icon_px = self.icon_px(params);
        let alternate = params.bool("alternate", false);
        let fold = params.bool("fold", false);
        let always_visible = params.bool("alwaysvisible", false);
        let mut symbol_palette = Vec::new();
        let mut symbol_scale = None;
        if let Some(value) = params.get("sfconfig") {
            match decode_sfconfig(value) {
                Ok(configuration) => {
                    symbol_palette = configuration.colors;
                    symbol_scale = configuration.scale;
                }
                // The output parser already reports a malformed payload as a
                // diagnostic; here it simply leaves the symbol unpainted.
                Err(e) => log::debug!("sfconfig ignored: {e}"),
            }
        }
        let symbol_variable = params.get("sfvalue").and_then(|value| {
            match value.trim().parse::<f32>() {
                // A fraction outside 0..=1 has no meaning for a mask.
                Ok(number) if number.is_finite() => Some(number.clamp(0.0, 1.0)),
                // Reported as a diagnostic by the parser.
                _ => None,
            }
        });
        if params.get("droptypes").is_some() {
            warn_once(format!("droptypes-row:{}", self.plugin_id), || {
                crate::logging::plugin_log(
                    &self.plugin_id,
                    log::Level::Warn,
                    format_args!("droptypes is a metadata tag, not a row parameter"),
                )
            });
        }
        // A value this renderer would drop must not choose the renderer: a
        // malformed `color=` (an unterminated quote swallows the rest of the
        // line, for instance) used to make a plain menu rich for no visible
        // reason.
        let usable_colour = |value: Option<&str>| {
            value.is_some_and(|value| html::theme_value(value, self.theme).is_some())
        };
        let rich = usable_colour(color.as_deref())
            || usable_colour(sfcolor.as_deref())
            || sfcolor_inline
                .iter()
                .any(|value| usable_colour(value.as_deref()))
            || font
                .as_deref()
                .is_some_and(|value| html::css_font_family(value).is_some())
            || size.is_some()
            || badge.is_some()
            || tooltip.is_some()
            || alternate
            || fold
            || !symbol_palette.is_empty()
            || symbol_variable.is_some()
            || params.bool("md", false)
            || params.bool("ansi", false);
        EntryStyle {
            spans: line.spans.clone(),
            color,
            font,
            size,
            badge,
            tooltip,
            sfcolor,
            sfcolor_inline,
            shortcut,
            shortcut_chord,
            symbol,
            symbol_palette,
            symbol_variable,
            symbol_scale,
            icon_px,
            alternate,
            fold,
            always_visible,
            rich,
        }
    }

    /// The row's picture and the box it asked for.
    ///
    /// `templateimage` wins over `image`, which wins over `sfimage`, which wins
    /// over the `:symbol:` span. `width=` and `height=` together name the box;
    /// otherwise a raster is decoded at the tray's icon size and a symbol is
    /// rasterised at `sfsize` or that size.
    fn icon(&self, line: &MenuLine, params: &Params) -> (Option<EntryImage>, Option<(u32, u32)>) {
        let icon_box = image_box(params);
        let template = params.get("templateimage");
        let image_value = template.or_else(|| params.get("image"));
        if let Some(value) = image_value {
            let size = icon_box.or(Some((self.icon_size, self.icon_size)));
            match crate::icons::load_entry_image(
                value,
                self.asset_dir.as_deref(),
                self.theme,
                self.theme.text_color(),
                template.is_some(),
                size,
            ) {
                Ok(image) => return (Some(image), icon_box),
                Err(e) => log::warn!("cannot decode menu image: {e}"),
            }
        }
        if let Some(value) = params.get("sfimage") {
            let px = self.icon_px(params).unwrap_or(self.icon_size as f32);
            if let Some(resolved) = crate::icons::sf_symbol(value) {
                let colour = self.theme.text_color();
                if let Some(image) = crate::icons::resolved_image(resolved, px, colour) {
                    return (Some(EntryImage::Raster(image)), icon_box);
                }
            }
        }
        let Some(name) = line.icon.as_deref() else {
            return (None, None);
        };
        let image = crate::icons::symbol_image_filled(
            name,
            line.icon_filled,
            self.icon_size as f32,
            self.theme,
        );
        (image.map(EntryImage::Raster), icon_box)
    }

    /// `sfsize`, in pixels: a positive number, else nothing.
    fn icon_px(&self, params: &Params) -> Option<f32> {
        params
            .get("sfsize")
            .and_then(|value| value.trim().parse::<f32>().ok())
            .filter(|px| px.is_finite() && *px > 0.0)
    }
}

/// The pixel box a line asks for: `width` and `height` together, each a whole
/// number of pixels from 1 to 1024.
fn image_box(params: &Params) -> Option<(u32, u32)> {
    let number = |key: &str| -> Option<u32> {
        params
            .get(key)?
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 1.0 && *value <= 1024.0)
            .map(|value| value.round() as u32)
    };
    Some((number("width")?, number("height")?))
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

fn accelerator(params: &Params) -> Option<Accelerator> {
    let raw = params.get("key")?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut pieces = raw.split('+').collect::<Vec<_>>();
    if pieces.is_empty() {
        return None;
    }
    let key = pieces.pop()?;
    if key.is_empty() {
        return None;
    }
    let mut modifiers = Vec::new();
    for modifier in pieces {
        let modifier = match modifier.trim().to_ascii_lowercase().as_str() {
            "cmd" | "command" | "super" => "meta",
            "ctrl" | "control" => "control",
            "alt" | "option" => "alt",
            "shift" => "shift",
            _ => return None,
        };
        if !modifiers.contains(&modifier) {
            modifiers.push(modifier);
        }
    }
    let key = if key.len() == 1 {
        key.to_ascii_uppercase()
    } else {
        key.to_ascii_lowercase()
    };
    let text = if modifiers.is_empty() {
        key
    } else {
        format!("{}+{}", modifiers.join("+"), key)
    };
    #[cfg(not(target_os = "linux"))]
    {
        Accelerator::from_str(&text).ok()
    }
    // The StatusNotifier menu takes the accelerator in pieces, so the
    // normalised text is carried as it is.
    #[cfg(target_os = "linux")]
    {
        Some(text)
    }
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
    fn accelerators_validate_modifiers_and_keys() {
        let mut params = Params::new();
        params.insert("key", "ctrl+shift+k");
        assert!(accelerator(&params).is_some());
        params.insert("key", "f24");
        assert!(accelerator(&params).is_some());
        params.insert("key", "hyper+k");
        assert!(accelerator(&params).is_none());
        params.insert("shortcut", "ctrl+k");
        assert!(accelerator(&params).is_none());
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
