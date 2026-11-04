use std::collections::HashMap;
use std::str::FromStr;
use std::time::Instant;

use tray_icon::menu::accelerator::Accelerator;
use tray_icon::menu::{CheckMenuItem, IconMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

use crate::model::{has_action, Item, MenuLine, Params};
use crate::scheduler::PluginState;
use crate::theme::Theme;

pub mod action;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickAction {
    Header { plugin: usize, index: usize },
    Item { plugin: usize, path: Vec<usize> },
    Refresh { plugin: usize },
    Toggle { plugin: usize },
    EditVars { plugin: usize },
    Quit,
}

pub struct BuiltMenu {
    pub menu: Menu,
    pub actions: HashMap<String, ClickAction>,
}

pub fn build(
    plugin_index: usize,
    state: &PluginState,
    theme: Theme,
    scale: f32,
    now: Instant,
) -> Result<BuiltMenu, String> {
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
        for (index, line) in output.header.iter().enumerate() {
            if !line.params.bool("dropdown", true) {
                continue;
            }
            let id = format!("{}:h{}", builder.prefix, index);
            let item = builder.line_item(line, &id, false);
            builder.actions.insert(
                id,
                ClickAction::Header {
                    plugin: plugin_index,
                    index,
                },
            );
            items.push(item);
        }
    }

    items.push(Box::new(PredefinedMenuItem::separator()));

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

    if !state.plugin.variables.is_empty() {
        let variables = crate::plugin::effective_variables(&state.plugin);
        let mut variable_items: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
        for variable in &state.plugin.variables {
            let value = variables
                .get(&variable.name)
                .cloned()
                .unwrap_or_else(|| variable.default.clone());
            variable_items.push(Box::new(MenuItem::new(
                format!("{} = {}", variable.name, value),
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
        items.push(Box::new(MenuItem::new(text, false, None)));
        if !error.detail.trim().is_empty() {
            let detail: String = error.detail.lines().take(3).collect::<Vec<_>>().join(" ");
            let detail = if detail.chars().count() > 200 {
                detail.chars().take(200).collect::<String>() + "\u{2026}"
            } else {
                detail
            };
            items.push(Box::new(MenuItem::new(detail, false, None)));
        }
    }

    let metadata = &state.plugin.metadata;
    if metadata.has_about() && !metadata.hide_about {
        let title = if metadata.title.is_empty() {
            state.plugin.name.clone()
        } else {
            metadata.title.clone()
        };
        items.push(Box::new(PredefinedMenuItem::about(
            Some(&format!("About {title}")),
            None,
        )));
    }

    if !metadata.hide_disable_plugin {
        let id = format!("{}:toggle", builder.prefix);
        builder.actions.insert(
            id.clone(),
            ClickAction::Toggle {
                plugin: plugin_index,
            },
        );
        let label = if state.enabled {
            format!("Disable {}", state.plugin.name)
        } else {
            format!("Enable {}", state.plugin.name)
        };
        items.push(Box::new(MenuItem::with_id(id, label, true, None)));
    }

    if !metadata.hide_last_updated {
        let age = state
            .last_updated
            .map(|updated| now.saturating_duration_since(updated))
            .map(format_age)
            .unwrap_or_else(|| "never".to_string());
        items.push(Box::new(MenuItem::new(
            format!("Last updated {age}"),
            false,
            None,
        )));
    }

    let quit_id = format!("{}:quit", builder.prefix);
    builder.actions.insert(quit_id.clone(), ClickAction::Quit);
    items.push(Box::new(MenuItem::with_id(
        quit_id,
        "Quit trayscripter",
        true,
        None,
    )));

    let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
        items.iter().map(|item| item.as_ref()).collect();
    menu.append_items(&refs).map_err(|e| format!("menu: {e}"))?;

    Ok(BuiltMenu {
        menu,
        actions: builder.actions,
    })
}

fn format_age(duration: std::time::Duration) -> String {
    let secs = duration.as_secs();
    if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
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
            let text = escape_text(&item.line.title, true);
            let enabled = !item.line.params.bool("disabled", false);
            let mut child_refs: Vec<Box<dyn tray_icon::menu::IsMenuItem>> = Vec::new();
            for (index, child) in item.children.iter().enumerate() {
                let mut child_path = path.to_vec();
                child_path.push(index);
                child_refs.push(self.item(child, &child_path));
            }
            let refs: Vec<&dyn tray_icon::menu::IsMenuItem> =
                child_refs.iter().map(|item| item.as_ref()).collect();
            if let Ok(submenu) = Submenu::with_id_and_items(id, text, enabled, &refs) {
                return Box::new(submenu);
            }
            return Box::new(PredefinedMenuItem::separator());
        }

        if has_action(&item.line.params) {
            self.actions.insert(
                id.clone(),
                ClickAction::Item {
                    plugin: self.plugin_index,
                    path: path.to_vec(),
                },
            );
        }
        self.line_item(&item.line, &id, false)
    }

    fn line_item(
        &self,
        line: &MenuLine,
        id: &str,
        force_disabled: bool,
    ) -> Box<dyn tray_icon::menu::IsMenuItem> {
        let params = &line.params;
        let icon = self.icon(line, params);
        let text = escape_text(&line.title, icon.is_some());
        let enabled = !force_disabled && !params.bool("disabled", false) && has_action(params);
        let accelerator = accelerator(params);

        if params.bool("checked", false) {
            return Box::new(CheckMenuItem::with_id(id, text, enabled, true, accelerator));
        }
        if let Some(icon) = icon {
            return Box::new(IconMenuItem::with_id(
                id,
                text,
                enabled,
                Some(icon),
                accelerator,
            ));
        }
        Box::new(MenuItem::with_id(id, text, enabled, accelerator))
    }

    fn icon(&self, line: &MenuLine, params: &Params) -> Option<tray_icon::menu::Icon> {
        let template = params.get("templateimage");
        let image_value = template.or_else(|| params.get("image"));
        if let Some(value) = image_value {
            if let Ok(image) = crate::icons::decode_image(
                value,
                self.theme,
                self.theme.text_color(),
                template.is_some(),
                Some((self.icon_size, self.icon_size)),
            ) {
                let (width, height) = image.dimensions();
                if let Ok(icon) = tray_icon::menu::Icon::from_rgba(image.into_raw(), width, height)
                {
                    return Some(icon);
                }
            }
        }
        let name = line.icon.as_deref()?;
        let image = crate::icons::symbol_image(name, self.icon_size as f32, self.theme)?;
        let (width, height) = image.dimensions();
        tray_icon::menu::Icon::from_rgba(image.into_raw(), width, height).ok()
    }
}

fn escape_text(text: &str, has_icon: bool) -> String {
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
    fn ages_are_human_readable() {
        use std::time::Duration;
        assert_eq!(format_age(Duration::from_secs(5)), "5s ago");
        assert_eq!(format_age(Duration::from_secs(65)), "1m ago");
        assert_eq!(format_age(Duration::from_secs(7200)), "2h ago");
        assert_eq!(format_age(Duration::from_secs(172_800)), "2d ago");
    }
}
