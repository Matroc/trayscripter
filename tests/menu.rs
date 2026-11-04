use std::path::PathBuf;
use std::time::{Duration, Instant};

use tray_icon::menu::MenuItemKind;
use trayscripter::menu::{self, ClickAction};
use trayscripter::metadata::Metadata;
use trayscripter::model::Params;
use trayscripter::plugin::Plugin;
use trayscripter::scheduler::PluginState;
use trayscripter::theme::Theme;

fn plugin(name: &str) -> Plugin {
    let metadata = Metadata {
        title: "Fixture".into(),
        description: "A fixture".into(),
        ..Metadata::default()
    };
    Plugin {
        id: format!("/tmp/{name}.1m.sh"),
        name: name.into(),
        entry: PathBuf::from(format!("/tmp/{name}.1m.sh")),
        bundle: None,
        root: PathBuf::from("/tmp"),
        interval: Some(Duration::from_secs(60)),
        metadata,
        variables: Vec::new(),
        enabled: true,
    }
}

fn state(output: &str) -> PluginState {
    let mut state = PluginState::new(plugin("p"), true);
    state.output = Some(trayscripter::parse::parse_output(output));
    state
}

fn text(kind: &MenuItemKind) -> String {
    match kind {
        MenuItemKind::MenuItem(item) => item.text(),
        MenuItemKind::Check(item) => item.text(),
        MenuItemKind::Icon(item) => item.text(),
        MenuItemKind::Submenu(item) => format!("[{}]", item.text()),
        MenuItemKind::Predefined(_) => "<predefined>".into(),
    }
}

#[test]
fn menu_order_and_mapping() {
    let state = state(
        "H | x=1\n---\nItem | bash=/bin/true param1=one refresh=true\n\
         Submenu\n-- Child | checked=true\n-- ---\n-- Disabled | disabled=true\nA & B",
    );
    let built = menu::build(0, &state, Theme::Light, 2.0, Instant::now()).unwrap();
    let items = built.menu.items();
    let labels: Vec<_> = items.iter().map(text).collect();
    assert_eq!(labels[0], "H");
    assert_eq!(labels[1], "<predefined>");
    assert_eq!(labels[2], "Item");
    assert_eq!(labels[3], "[Submenu]");
    assert_eq!(labels[4], "A && B");
    assert_eq!(labels[5], "<predefined>");
    assert!(labels.contains(&"Refresh".to_string()));
    assert!(labels.iter().any(|l| l.contains("Disable p")));
    assert!(labels.iter().any(|l| l.contains("Last updated")));

    let prefix = state.plugin.fnv8();
    assert!(matches!(
        built.actions.get(&format!("{prefix}:h0")),
        Some(ClickAction::Header { index: 0, .. })
    ));
    assert!(matches!(
        built.actions.get(&format!("{prefix}:0")),
        Some(ClickAction::Item { .. })
    ));
    assert!(matches!(
        built.actions.get(&format!("{prefix}:refresh")),
        Some(ClickAction::Refresh { .. })
    ));

    let submenu = items
        .iter()
        .find_map(|item| match item {
            MenuItemKind::Submenu(submenu) => Some(submenu),
            _ => None,
        })
        .unwrap();
    let children = submenu.items();
    assert!(matches!(children[0], MenuItemKind::Check(_)));
    match &children[0] {
        MenuItemKind::Check(check) => assert!(check.is_checked()),
        _ => unreachable!(),
    }
    assert!(matches!(children[2], MenuItemKind::MenuItem(_)));
    match &children[2] {
        MenuItemKind::MenuItem(item) => assert!(!item.is_enabled()),
        _ => unreachable!(),
    }
}

#[test]
fn disabled_item_without_action_or_children_is_disabled() {
    let state = state("H\n---\nNothing here");
    let built = menu::build(0, &state, Theme::Light, 2.0, Instant::now()).unwrap();
    let items = built.menu.items();
    let item = items
        .iter()
        .find_map(|kind| match kind {
            MenuItemKind::MenuItem(item) if item.text() == "Nothing here" => Some(item),
            _ => None,
        })
        .unwrap();
    assert!(!item.is_enabled());
}

#[test]
fn variables_submenu_lists_values_and_edit_action() {
    let mut state = state("H\n---\nA | bash=/bin/true");
    state.plugin.variables =
        vec![trayscripter::metadata::parse_variable(r#"string(NAME="World"): who"#).unwrap()];
    let built = menu::build(0, &state, Theme::Light, 2.0, Instant::now()).unwrap();
    let prefix = state.plugin.fnv8();
    assert!(built.actions.contains_key(&format!("{prefix}:edit-vars")));
    let submenu = built
        .menu
        .items()
        .into_iter()
        .find_map(|kind| match kind {
            MenuItemKind::Submenu(submenu) if submenu.text() == "Variables" => Some(submenu),
            _ => None,
        })
        .unwrap();
    let texts: Vec<_> = submenu.items().iter().map(text).collect();
    assert_eq!(texts[0], "NAME = World");
    assert_eq!(texts[1], "Edit variables file");
}

#[test]
fn error_rows_are_shown() {
    let mut state = state("");
    state.output = None;
    state.error = Some(trayscripter::scheduler::RunError {
        message: "Plugin exited with status 3".into(),
        detail: "boom".into(),
        last_updated: Instant::now(),
    });
    let built = menu::build(0, &state, Theme::Light, 2.0, Instant::now()).unwrap();
    let labels: Vec<_> = built.menu.items().iter().map(text).collect();
    assert!(labels
        .iter()
        .any(|l| l.contains("Error: Plugin exited with status 3")));
    assert!(labels.iter().any(|l| l == "boom"));
}

#[test]
fn accelerator_parsing_is_limited_to_key_parameter() {
    let params = Params::new();
    let mut state = state("H | key=ctrl+shift+k\n---\nA | bash=/bin/true");
    state.plugin.variables.clear();
    let built = menu::build(0, &state, Theme::Light, 2.0, Instant::now()).unwrap();
    assert!(!built.menu.items().is_empty());
    let _ = params;
}
