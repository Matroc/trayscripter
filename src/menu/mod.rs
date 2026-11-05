use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::str::FromStr;

use tray_icon::menu::accelerator::Accelerator;
use tray_icon::menu::{CheckMenuItem, IconMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

use crate::model::{has_action, Item, MenuLine, Params};
use crate::plugin::DisabledPlugin;
use crate::scheduler::PluginState;
use crate::theme::Theme;

pub mod action;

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
    Quit,
}

pub struct BuiltMenu {
    pub menu: Menu,
    pub actions: HashMap<String, ClickAction>,
}

/// Items every `trayscripter` menu carries: Refresh all, the configuration
/// window entry, one submenu per plugin and Quit.
///
/// The app tray shows them at the top level; every plugin menu nests them in a
/// `trayscripter` submenu so the management actions are reachable from any
/// tray icon.
fn trayscripter_items(
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
    actions: &mut HashMap<String, ClickAction>,
) -> Vec<Box<dyn tray_icon::menu::IsMenuItem>> {
    let mut items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();

    let refresh_id = "app:refresh".to_string();
    actions.insert(refresh_id.clone(), ClickAction::RefreshAll);
    items.push(Box::new(MenuItem::with_id(
        refresh_id,
        "Refresh all",
        true,
        None,
    )));

    if control_available {
        let manage_id = "app:manage".to_string();
        actions.insert(manage_id.clone(), ClickAction::Manage);
        items.push(Box::new(MenuItem::with_id(
            manage_id, "Settings", true, None,
        )));
    }

    let mut plugin_items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
    for (index, state) in states.iter().enumerate() {
        let mut entries: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();

        let refresh_id = format!("app:refresh:{index}");
        actions.insert(refresh_id.clone(), ClickAction::Refresh { plugin: index });
        entries.push(Box::new(MenuItem::with_id(
            refresh_id, "Refresh", true, None,
        )));

        if !state.plugin.metadata.hide_disable_plugin {
            let disable_id = format!("app:disable:{index}");
            actions.insert(
                disable_id.clone(),
                ClickAction::DisablePlugin { plugin: index },
            );
            entries.push(Box::new(MenuItem::with_id(
                disable_id,
                escape_text(&format!("Disable {}", state.plugin.name), false),
                true,
                None,
            )));
        }

        let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
            entries.iter().map(|item| item.as_ref()).collect();
        match Submenu::with_items(escape_text(&state.plugin.name, false), true, &refs) {
            Ok(submenu) => plugin_items.push(Box::new(submenu)),
            Err(e) => log::warn!("cannot build plugin submenu: {e}"),
        }
    }
    if !disabled.is_empty() {
        if !plugin_items.is_empty() {
            plugin_items.push(Box::new(PredefinedMenuItem::separator()));
        }
        for plugin in disabled {
            let id = format!("app:enable:{}", plugin.path.to_string_lossy());
            actions.insert(
                id.clone(),
                ClickAction::EnablePlugin {
                    path: plugin.path.clone(),
                },
            );
            plugin_items.push(Box::new(MenuItem::with_id(
                id,
                escape_text(&format!("Enable {}", plugin.name), false),
                true,
                None,
            )));
        }
    }
    if plugin_items.is_empty() {
        plugin_items.push(Box::new(MenuItem::new("No plugins found", false, None)));
    }
    let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
        plugin_items.iter().map(|item| item.as_ref()).collect();
    match Submenu::with_items("Plugins", true, &refs) {
        Ok(submenu) => items.push(Box::new(submenu)),
        Err(e) => log::warn!("cannot build Plugins submenu: {e}"),
    }

    items.push(Box::new(PredefinedMenuItem::separator()));

    let quit_id = "app:quit".to_string();
    actions.insert(quit_id.clone(), ClickAction::Quit);
    items.push(Box::new(MenuItem::with_id(
        quit_id,
        "Quit trayscripter",
        true,
        None,
    )));

    items
}

/// Menu of the app-level tray: a title row plus the `trayscripter` items.
pub fn build_app_menu(
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
) -> Result<BuiltMenu, String> {
    let mut actions = HashMap::new();
    let mut items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
    items.push(Box::new(MenuItem::new("trayscripter", false, None)));
    items.push(Box::new(PredefinedMenuItem::separator()));
    items.extend(trayscripter_items(
        states,
        disabled,
        control_available,
        &mut actions,
    ));
    let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
        items.iter().map(|item| item.as_ref()).collect();
    let menu = Menu::new();
    menu.append_items(&refs)
        .map_err(|e| format!("app menu: {e}"))?;
    Ok(BuiltMenu { menu, actions })
}

pub fn build(
    plugin_index: usize,
    states: &[PluginState],
    disabled: &[DisabledPlugin],
    control_available: bool,
    theme: Theme,
    scale: f32,
) -> Result<BuiltMenu, String> {
    let state = states
        .get(plugin_index)
        .ok_or_else(|| format!("plugin index {plugin_index} is out of range"))?;
    let mut builder = Builder {
        plugin_index,
        theme,
        actions: HashMap::new(),
        prefix: state.plugin.fnv8(),
        icon_size: (18.0 * scale).round().max(1.0) as u32,
    };
    let menu = Menu::new();
    let mut items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();

    if let Some(output) = &state.output {
        // The first line is the tray icon (SwiftBar keeps it out of the menu);
        // later lines are the cycling states and stay selectable.
        for (index, line) in output.header.iter().enumerate().skip(1) {
            if !line.params.bool("dropdown", true) {
                continue;
            }
            let id = format!("{}:h{}", builder.prefix, index);
            let item = builder.line_item(line, &id);
            builder.actions.insert(
                id,
                ClickAction::Header {
                    plugin: plugin_index,
                    index,
                    params: line.params.clone(),
                },
            );
            items.push(item);
        }
    }

    if let Some(output) = &state.output {
        for (index, item) in output.body.iter().enumerate() {
            let path = vec![index];
            items.push(builder.item(item, &path));
        }
    }

    items.push(Box::new(PredefinedMenuItem::separator()));

    let refresh_id = format!("{}:refresh", builder.prefix);
    builder.actions.insert(
        refresh_id.clone(),
        ClickAction::Refresh {
            plugin: plugin_index,
        },
    );
    items.push(Box::new(MenuItem::with_id(
        refresh_id, "Refresh", true, None,
    )));

    if !state.plugin.metadata.variables.is_empty() {
        let variables = crate::plugin::effective_variables(&state.plugin);
        let mut variable_items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
        if let Err(e) = crate::metadata::read_vars(&state.plugin.vars_path()) {
            variable_items.push(Box::new(MenuItem::new(
                escape_text(&format!("Vars file error: {e}"), false),
                false,
                None,
            )));
        }
        for variable in &state.plugin.metadata.variables {
            let value = variables
                .get(&variable.name)
                .cloned()
                .unwrap_or_else(|| variable.default.clone());
            variable_items.push(Box::new(MenuItem::new(
                escape_text(&format!("{} = {}", variable.name, value), false),
                false,
                None,
            )));
        }
        let edit_id = format!("{}:edit-vars", builder.prefix);
        builder.actions.insert(
            edit_id.clone(),
            ClickAction::EditVars {
                plugin: plugin_index,
            },
        );
        variable_items.push(Box::new(MenuItem::with_id(
            edit_id,
            "Edit variables file",
            true,
            None,
        )));
        let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
            variable_items.iter().map(|item| item.as_ref()).collect();
        let submenu = Submenu::with_items("Variables", true, &refs)
            .map_err(|e| format!("Variables submenu: {e}"))?;
        items.push(Box::new(submenu));
    }

    if let Some(error) = &state.error {
        let mut text = format!("Error: {}", error.message);
        if text.chars().count() > 120 {
            text = text.chars().take(120).collect::<String>() + "\u{2026}";
        }
        items.push(Box::new(MenuItem::new(
            escape_text(&text, false),
            false,
            None,
        )));
        if !error.detail.trim().is_empty() {
            let detail: String = error.detail.lines().take(3).collect::<Vec<_>>().join(" ");
            let detail = if detail.chars().count() > 200 {
                detail.chars().take(200).collect::<String>() + "\u{2026}"
            } else {
                detail
            };
            items.push(Box::new(MenuItem::new(
                escape_text(&detail, false),
                false,
                None,
            )));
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
        items.push(Box::new(MenuItem::with_id(
            id,
            escape_text(&format!("About {title}"), false),
            true,
            None,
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
        let label = format!("Disable {}", state.plugin.name);
        items.push(Box::new(MenuItem::with_id(
            id,
            escape_text(&label, false),
            true,
            None,
        )));
    }

    if !metadata.hide_last_updated {
        items.push(Box::new(MenuItem::new(
            format!("Last updated {}", last_updated_text(state)),
            false,
            None,
        )));
    }

    let app_items = trayscripter_items(states, disabled, control_available, &mut builder.actions);
    let app_refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
        app_items.iter().map(|item| item.as_ref()).collect();
    match Submenu::with_items("trayscripter", true, &app_refs) {
        Ok(submenu) => items.push(Box::new(submenu)),
        Err(e) => log::warn!("cannot build trayscripter submenu: {e}"),
    }

    let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
        items.iter().map(|item| item.as_ref()).collect();
    menu.append_items(&refs).map_err(|e| format!("menu: {e}"))?;

    Ok(BuiltMenu {
        menu,
        actions: builder.actions,
    })
}

fn hash_line(line: &MenuLine, hasher: &mut DefaultHasher) {
    line.title.hash(hasher);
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
        for (key, value) in crate::plugin::effective_variables(&state.plugin) {
            key.hash(&mut hasher);
            value.hash(&mut hasher);
        }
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

struct Builder {
    plugin_index: usize,
    theme: Theme,
    actions: HashMap<String, ClickAction>,
    prefix: String,
    icon_size: u32,
}

impl Builder {
    fn item(&mut self, item: &Item, path: &[usize]) -> Box<dyn tray_icon::menu::IsMenuItem> {
        if item.separator {
            return Box::new(PredefinedMenuItem::separator());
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
            let icon = self.icon(&item.line, &item.line.params);
            let mut text = escape_text(&item.line.title, icon.is_some());
            if text.is_empty() {
                text = " ".to_string();
            }
            let enabled = !item.line.params.bool("disabled", false);
            let mut child_refs: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
            for (index, child) in item.children.iter().enumerate() {
                let mut child_path = path.to_vec();
                child_path.push(index);
                child_refs.push(self.item(child, &child_path));
            }
            let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
                child_refs.iter().map(|item| item.as_ref()).collect();
            match Submenu::with_id_and_items(id, text, enabled, &refs) {
                Ok(submenu) => {
                    if let Some(icon) = icon {
                        submenu.set_icon(Some(icon));
                    }
                    return Box::new(submenu);
                }
                Err(e) => {
                    log::warn!("cannot build submenu: {e}");
                    return Box::new(PredefinedMenuItem::separator());
                }
            }
        }

        if has_action(&item.line.params) {
            self.actions.insert(
                id.clone(),
                ClickAction::Item {
                    plugin: self.plugin_index,
                    path: path.to_vec(),
                    params: item.line.params.clone(),
                },
            );
        }
        self.line_item(&item.line, &id)
    }

    fn line_item(&self, line: &MenuLine, id: &str) -> Box<dyn tray_icon::menu::IsMenuItem> {
        let params = &line.params;
        let icon = self.icon(line, params);
        let text = escape_text(&line.title, icon.is_some());
        let enabled = !params.bool("disabled", false) && has_action(params);
        let accelerator = accelerator(params);

        if let Some(icon) = icon {
            return Box::new(IconMenuItem::with_id(
                id,
                text,
                enabled,
                Some(icon),
                accelerator,
            ));
        }
        if params.bool("checked", false) {
            return Box::new(CheckMenuItem::with_id(id, text, enabled, true, accelerator));
        }
        Box::new(MenuItem::with_id(id, text, enabled, accelerator))
    }

    fn icon(&self, line: &MenuLine, params: &Params) -> Option<tray_icon::menu::Icon> {
        let template = params.get("templateimage");
        let image_value = template.or_else(|| params.get("image"));
        if let Some(value) = image_value {
            match crate::icons::decode_image(
                value,
                self.theme,
                self.theme.text_color(),
                template.is_some(),
                Some((self.icon_size, self.icon_size)),
            ) {
                Ok(image) => {
                    let (width, height) = image.dimensions();
                    match tray_icon::menu::Icon::from_rgba(image.into_raw(), width, height) {
                        Ok(icon) => return Some(icon),
                        Err(e) => log::warn!("cannot create menu icon: {e}"),
                    }
                }
                Err(e) => log::warn!("cannot decode menu image: {e}"),
            }
        }
        let name = line.icon.as_deref()?;
        let image = crate::icons::symbol_image_filled(
            name,
            line.icon_filled,
            self.icon_size as f32,
            self.theme,
        )?;
        let (width, height) = image.dimensions();
        tray_icon::menu::Icon::from_rgba(image.into_raw(), width, height).ok()
    }
}

pub(crate) fn escape_text(text: &str, has_icon: bool) -> String {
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
    Accelerator::from_str(&text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_ampersands() {
        assert_eq!(escape_text("A & B", false), "A && B");
        assert_eq!(escape_text("", false), " ");
        assert_eq!(escape_text("", true), "");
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
            crate::plugin::Plugin {
                id: "/tmp/p.1m.sh".into(),
                name: "p".into(),
                entry: std::path::PathBuf::from("/tmp/p.1m.sh"),
                display_path: std::path::PathBuf::from("/tmp/p.1m.sh"),
                bundle: None,
                root: std::path::PathBuf::from("/tmp"),
                interval: None,
                metadata: crate::metadata::Metadata::default(),
            },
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
        assert_eq!(
            local,
            format_stamp(utc.to_offset(time::UtcOffset::from_hms(0, 0, 0).unwrap()))
        );
        // Two hours east of UTC the stamp differs from the UTC one by exactly
        // that offset.
        let east = format_stamp(utc.to_offset(time::UtcOffset::from_hms(2, 0, 0).unwrap()));
        assert_eq!(east, "00:13:20");
        assert_eq!(last_updated_text(&state), local);
    }
}
