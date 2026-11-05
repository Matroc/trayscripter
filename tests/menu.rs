use std::path::PathBuf;
use std::time::Duration;

use tray_icon::menu::MenuItemKind;
use trayscripter::menu::{self, ClickAction};
use trayscripter::metadata::Metadata;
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
        display_path: PathBuf::from(format!("/tmp/{name}.1m.sh")),
        bundle: None,
        root: PathBuf::from("/tmp"),
        interval: Some(Duration::from_secs(60)),
        metadata,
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
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    let prefix = state.plugin.fnv8();
    let items = built.menu.items();
    let labels: Vec<_> = items.iter().map(text).collect();
    assert_eq!(
        labels[0], "Item",
        "the first header line is the tray icon and stays out of the menu"
    );
    assert_eq!(labels[1], "[Submenu]");
    assert_eq!(labels[2], "A && B");
    assert_eq!(labels[3], "<predefined>");
    assert!(labels.contains(&"Refresh".to_string()));
    assert!(labels.iter().any(|l| l.contains("Disable p")));
    assert!(labels.iter().any(|l| l.contains("Last updated")));
    assert!(labels.iter().any(|l| l.contains("About Fixture")));
    assert!(built.actions.contains_key(&format!("{prefix}:about")));
    assert!(built.actions.contains_key("app:quit"));
    assert_eq!(find_app_submenu(&built).text(), "trayscripter");
    assert!(!built.actions.contains_key(&format!("{prefix}:quit")));

    assert!(
        !built.actions.contains_key(&format!("{prefix}:h0")),
        "the tray-icon line has no menu action"
    );
    match built.actions.get(&format!("{prefix}:0")) {
        Some(ClickAction::Item { params, .. }) => {
            assert_eq!(params.get("bash"), Some("/bin/true"));
        }
        other => panic!("unexpected item action: {other:?}"),
    }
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
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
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
    state.plugin.metadata.variables =
        vec![trayscripter::metadata::parse_variable(r#"string(NAME="World"): who"#).unwrap()];
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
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
    });
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    let labels: Vec<_> = built.menu.items().iter().map(text).collect();
    assert!(labels
        .iter()
        .any(|l| l.contains("Error: Plugin exited with status 3")));
    assert!(labels.iter().any(|l| l == "boom"));
}

/// Regression for N12: submenu parents keep their icon and non-empty label.
#[test]
fn symbol_only_submenu_keeps_a_label_and_icon() {
    let state = state("H\n---\n:gear: Parent\n-- Child");
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    let submenu = built
        .menu
        .items()
        .into_iter()
        .find_map(|kind| match kind {
            MenuItemKind::Submenu(submenu) if submenu.text() == "Parent" => Some(submenu),
            _ => None,
        })
        .unwrap();
    assert!(!submenu.text().is_empty());
}

#[test]
fn icon_wins_over_checkmark() {
    let state = state("H\n---\nItem :gear: | checked=true bash=/bin/true");
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    let item = built
        .menu
        .items()
        .into_iter()
        .find(|kind| text(kind).contains("Item"))
        .unwrap();
    assert!(matches!(item, MenuItemKind::Icon(_)));
}

#[test]
fn invalid_vars_file_is_surfaced_and_values_are_escaped() {
    let mut state = state("H\n---\nA | bash=/bin/true");
    let stem = std::env::temp_dir().join(format!("trayscripter-menu-vars-{}", std::process::id()));
    let entry = stem.with_extension("sh");
    state.plugin.entry = entry.clone();
    state.plugin.metadata.variables =
        vec![trayscripter::metadata::parse_variable(r#"string(NAME="World"): who"#).unwrap()];
    let vars = entry.with_file_name(format!(
        "{}.vars.json",
        entry.file_name().unwrap().to_string_lossy()
    ));
    std::fs::write(&vars, "not json").unwrap();
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    let variable_texts = |built: &trayscripter::menu::BuiltMenu| {
        built
            .menu
            .items()
            .into_iter()
            .find_map(|kind| match kind {
                MenuItemKind::Submenu(submenu) if submenu.text() == "Variables" => {
                    Some(submenu.items().iter().map(text).collect::<Vec<_>>())
                }
                _ => None,
            })
            .unwrap()
    };
    assert!(variable_texts(&built)
        .iter()
        .any(|label| label.contains("Vars file error")));
    std::fs::write(&vars, r#"{"NAME":"a&b"}"#).unwrap();
    let built = menu::build(
        0,
        std::slice::from_ref(&state),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    assert!(variable_texts(&built)
        .iter()
        .any(|label| label.contains("NAME = a&&b")));
    let _ = std::fs::remove_file(vars);
    let _ = std::fs::remove_file(entry);
}

/// The icon-only `trayscripter` submenu is found by what it contains.
fn find_app_submenu(built: &trayscripter::menu::BuiltMenu) -> tray_icon::menu::Submenu {
    fn walk(items: Vec<MenuItemKind>) -> Option<tray_icon::menu::Submenu> {
        for kind in items {
            if let MenuItemKind::Submenu(submenu) = kind {
                let labels: Vec<String> = submenu.items().iter().map(text).collect();
                if labels.iter().any(|label| label == "Refresh all") {
                    return Some(submenu);
                }
                if let Some(found) = walk(submenu.items()) {
                    return Some(found);
                }
            }
        }
        None
    }
    walk(built.menu.items()).expect("no trayscripter submenu")
}

/// Depth-first lookup: the `Plugins` submenu lives inside `trayscripter`.
fn find_submenu(built: &trayscripter::menu::BuiltMenu, title: &str) -> tray_icon::menu::Submenu {
    fn walk(items: Vec<MenuItemKind>, title: &str) -> Option<tray_icon::menu::Submenu> {
        for kind in items {
            if let MenuItemKind::Submenu(submenu) = kind {
                if submenu.text() == title {
                    return Some(submenu);
                }
                if let Some(found) = walk(submenu.items(), title) {
                    return Some(found);
                }
            }
        }
        None
    }
    walk(built.menu.items(), title).unwrap_or_else(|| panic!("no submenu {title:?}"))
}

#[test]
fn plugin_menu_offers_the_management_submenu() {
    let state = state("H\n---\nA | bash=/bin/true");
    let states = std::slice::from_ref(&state);
    let built = menu::build(0, states, &[], true, Theme::Light, 2.0).unwrap();
    let labels: Vec<_> = built.menu.items().iter().map(text).collect();
    assert!(
        labels.contains(&"[trayscripter]".to_string()),
        "the quit item is replaced by the trayscripter submenu: {labels:?}"
    );

    let app = find_app_submenu(&built);
    let texts: Vec<_> = app.items().iter().map(text).collect();
    assert_eq!(
        texts,
        [
            "Refresh all",
            "Settings",
            "[Plugins]",
            "<predefined>",
            "Quit trayscripter"
        ]
    );
    for id in ["app:refresh", "app:manage", "app:quit"] {
        assert!(built.actions.contains_key(id), "missing {id}");
    }
    assert!(matches!(
        built.actions.get("app:quit"),
        Some(ClickAction::Quit)
    ));
    assert!(matches!(
        built.actions.get("app:refresh"),
        Some(ClickAction::RefreshAll)
    ));

    // Without a control server the window entry is omitted.
    let built = menu::build(0, states, &[], false, Theme::Light, 2.0).unwrap();
    let app = find_app_submenu(&built);
    let texts: Vec<_> = app.items().iter().map(text).collect();
    assert!(!texts.contains(&"Settings".to_string()));
    assert!(!built.actions.contains_key("app:manage"));
}

#[test]
fn plugins_submenu_nests_refresh_and_disable_per_plugin() {
    let first = state("H\n---\nA | bash=/bin/true");
    let mut second = state("H2\n---\nB | bash=/bin/true");
    second.plugin.name = "other".into();
    let states = [first, second];
    let built = menu::build(0, &states, &[], false, Theme::Light, 2.0).unwrap();
    let plugins = find_submenu(&built, "Plugins");
    let titles: Vec<_> = plugins
        .items()
        .iter()
        .map(|kind| match kind {
            MenuItemKind::Submenu(submenu) => submenu.text(),
            other => text(other),
        })
        .collect();
    assert_eq!(titles, ["p", "other"]);

    let inner: Vec<_> = plugins
        .items()
        .into_iter()
        .map(|kind| match kind {
            MenuItemKind::Submenu(submenu) => Some(submenu),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()
        .unwrap();
    for (index, submenu) in inner.iter().enumerate() {
        let texts: Vec<_> = submenu.items().iter().map(text).collect();
        assert_eq!(texts[0], "Refresh");
        assert!(texts[1].starts_with("Disable "));
        // No time-dependent rows: they would force periodic menu replacement,
        // and a replaced menu closes while it is open.
        assert_eq!(texts.len(), 2, "{texts:?}");
        assert!(built.actions.contains_key(&format!("app:refresh:{index}")));
        assert!(built.actions.contains_key(&format!("app:disable:{index}")));
        // No recursion: the app items are not repeated inside their own list.
        assert!(!texts.iter().any(|text| text == "Refresh all"), "{texts:?}");
    }

    // The app tray menu carries the same items at the top level.
    let app = menu::build_app_menu(&states, &[], false).unwrap();
    let texts: Vec<_> = app.menu.items().iter().map(text).collect();
    assert_eq!(
        texts,
        [
            "trayscripter",
            "<predefined>",
            "Refresh all",
            "[Plugins]",
            "<predefined>",
            "Quit trayscripter",
        ]
    );
    assert!(app.actions.contains_key("app:quit"));
    assert!(app.actions.contains_key("app:refresh:1"));
}

#[test]
fn disabled_plugins_get_an_enable_entry() {
    let state = state("H\n---\nA | bash=/bin/true");
    let states = std::slice::from_ref(&state);
    let disabled = vec![trayscripter::plugin::DisabledPlugin {
        name: "sleepy".into(),
        path: PathBuf::from("/tmp/sleepy.1m.sh.disabled"),
    }];
    let built = menu::build(0, states, &disabled, false, Theme::Light, 2.0).unwrap();

    let plugins = find_submenu(&built, "Plugins");
    let texts: Vec<_> = plugins.items().iter().map(text).collect();
    assert_eq!(
        texts,
        ["[p]", "<predefined>", "Enable sleepy"],
        "enabled plugins keep their submenu and disabled ones get an enable row"
    );
    assert!(matches!(
        built
            .actions
            .get("app:enable:/tmp/sleepy.1m.sh.disabled"),
        Some(ClickAction::EnablePlugin { path }) if path == &PathBuf::from("/tmp/sleepy.1m.sh.disabled")
    ));

    // A profile with only disabled plugins still exposes them.
    let built = menu::build_app_menu(&[], &disabled, false).unwrap();
    let plugins = find_submenu(&built, "Plugins");
    let texts: Vec<_> = plugins.items().iter().map(text).collect();
    assert_eq!(texts, ["Enable sleepy"]);
}

/// SwiftBar keeps the tray-icon line and the header separator out of the
/// dropdown; only really existing body/built-in items are listed.
#[test]
fn first_header_line_and_header_separator_are_not_menu_items() {
    let single = state("Icon only\n---\nFirst body");
    let built = menu::build(
        0,
        std::slice::from_ref(&single),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    let labels: Vec<_> = built.menu.items().iter().map(text).collect();
    assert_eq!(labels[0], "First body", "{labels:?}");
    assert_eq!(labels[1], "<predefined>", "only the built-in separator");
    assert!(!labels.iter().any(|label| label == "Icon only"));

    // Additional header lines are the cycling states and stay selectable.
    let multi = state("State A\nState B\n---\nBody");
    let built = menu::build(
        0,
        std::slice::from_ref(&multi),
        &[],
        false,
        Theme::Light,
        2.0,
    )
    .unwrap();
    let labels: Vec<_> = built.menu.items().iter().map(text).collect();
    assert_eq!(labels[0], "State B", "{labels:?}");
    assert_eq!(labels[1], "Body");
    assert!(!labels.iter().any(|label| label == "State A"));
}

#[test]
fn menu_signature_tracks_rendered_content_only() {
    let original = state("H\n---\nA | bash=/bin/true");
    let states = std::slice::from_ref(&original);
    let signature =
        |states: &[PluginState]| menu::plugin_menu_signature(0, states, &[], false, Theme::Light);
    let baseline = signature(states);
    assert_eq!(baseline, signature(states), "stable for equal content");

    let changed = state("H\n---\nB | bash=/bin/true");
    assert_ne!(baseline, signature(std::slice::from_ref(&changed)));

    // Rebuilding the same state yields the same signature.
    let rebuilt = state("H\n---\nA | bash=/bin/true");
    assert_eq!(baseline, signature(std::slice::from_ref(&rebuilt)));

    // Disabled entries are part of every menu, so they change the signature.
    let disabled = vec![trayscripter::plugin::DisabledPlugin {
        name: "sleepy".into(),
        path: PathBuf::from("/tmp/sleepy.1m.sh.disabled"),
    }];
    let with_disabled = menu::plugin_menu_signature(0, states, &disabled, false, Theme::Light);
    assert_ne!(baseline, with_disabled);
}
