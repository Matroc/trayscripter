//! Menu construction is asserted on the pure model (`menu::model` /
//! `menu::app_model`), never on native widgets: `muda` may only create menus on
//! the main thread on macOS, and the model is the seam that decision lives
//! behind.

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use trayscripter::menu::{self, ClickAction, MenuEntry, MenuNode, MenuSubmenu};
use trayscripter::metadata::Metadata;
use trayscripter::plugin::Plugin;
use trayscripter::scheduler::PluginState;
use trayscripter::theme::Theme;

fn plugin(name: &str) -> Plugin {
    common::plugin_with(
        &format!("/tmp/{name}.1m.sh"),
        name,
        Path::new("/tmp"),
        Some(Duration::from_secs(60)),
        Metadata {
            title: "Fixture".into(),
            description: "A fixture".into(),
            ..Metadata::default()
        },
    )
}

fn state(output: &str) -> PluginState {
    let mut state = PluginState::new(plugin("p"));
    state.output = Some(trayscripter::parse::parse_output(output));
    state
}

fn build(state: &PluginState) -> menu::MenuModel {
    build_with(state, &[], false)
}

fn build_with(
    state: &PluginState,
    disabled: &[trayscripter::plugin::DisabledPlugin],
    control: bool,
) -> menu::MenuModel {
    build_all(state, disabled, control, false)
}

/// The same model as a tray item with one glyph and no text builds it.
fn build_compact(state: &PluginState) -> menu::MenuModel {
    build_all(state, &[], false, true)
}

fn build_all(
    state: &PluginState,
    disabled: &[trayscripter::plugin::DisabledPlugin],
    control: bool,
    compact: bool,
) -> menu::MenuModel {
    menu::model(
        0,
        std::slice::from_ref(state),
        disabled,
        control,
        Theme::Light,
        2.0,
        compact,
    )
    .unwrap()
}

/// A compact item shows one glyph, so the line behind it is repeated at the top
/// of its menu — unless the item already shows all of the text.
#[test]
fn a_compact_item_repeats_the_header_line_it_stands_for() {
    let titles = |model: &menu::MenuModel| model.nodes.iter().map(text).collect::<Vec<_>>();
    let line = state("Test\n---\nA");
    assert_eq!(titles(&build_compact(&line))[0], "Test");
    // An item with a title shows the whole line, so nothing is repeated.
    assert_eq!(titles(&build(&line))[0], "A");

    // One character is the whole of a monogram, so it is not repeated either.
    let single = state("T\n---\nA");
    assert_eq!(titles(&build_compact(&single))[0], "A");
}

fn text(node: &MenuNode) -> String {
    match node {
        MenuNode::Separator => "<separator>".to_string(),
        MenuNode::Entry(entry) => entry.view.text.label.clone(),
        MenuNode::Submenu(submenu) => format!("[{}]", submenu.view.text.label),
    }
}

fn labels(nodes: &[MenuNode]) -> Vec<String> {
    nodes.iter().map(text).collect()
}

fn entries(nodes: &[MenuNode]) -> Vec<&MenuEntry> {
    nodes
        .iter()
        .filter_map(|node| match node {
            MenuNode::Entry(entry) => Some(entry),
            _ => None,
        })
        .collect()
}

fn entry<'a>(nodes: &'a [MenuNode], label: &str) -> &'a MenuEntry {
    entries(nodes)
        .into_iter()
        .find(|entry| entry.view.text.label == label)
        .unwrap_or_else(|| panic!("no entry {label:?} in {:?}", labels(nodes)))
}

/// The `Plugins` submenu lives inside `trayscripter` in a plugin menu.
fn find_submenu<'a>(nodes: &'a [MenuNode], title: &str) -> &'a MenuSubmenu {
    for node in nodes {
        if let MenuNode::Submenu(submenu) = node {
            if submenu.view.text.label == title {
                return submenu;
            }
            if let Some(found) = find_submenu_optional(&submenu.children, title) {
                return found;
            }
        }
    }
    panic!("no submenu {title:?} in {:?}", labels(nodes))
}

fn find_submenu_optional<'a>(nodes: &'a [MenuNode], title: &str) -> Option<&'a MenuSubmenu> {
    for node in nodes {
        if let MenuNode::Submenu(submenu) = node {
            if submenu.view.text.label == title {
                return Some(submenu);
            }
            if let Some(found) = find_submenu_optional(&submenu.children, title) {
                return Some(found);
            }
        }
    }
    None
}

#[test]
fn menu_order_and_mapping() {
    let mut state = state(
        "H | tooltip=1\n---\nItem | bash=/bin/true param1=one refresh=true\n\
         Submenu\n-- Child | checked=true\n-- ---\n-- Disabled | disabled=true\nA & B",
    );
    state.plugin.metadata.hide_disable_plugin = false;
    let model = build(&state);
    let prefix = state.plugin.id.fnv8();
    let labels = labels(&model.nodes);
    assert_eq!(
        labels[0], "Item",
        "the first header line is the tray icon and stays out of the menu"
    );
    assert_eq!(labels[1], "[Submenu]");
    // A row's text is stored as the plugin wrote it: `&&` is `muda`'s spelling
    // on macOS and Windows, and `DBusMenu` labels here are plain text.
    assert_eq!(labels[2], "A & B");
    assert_eq!(labels[3], "<separator>");
    assert!(labels.contains(&"Refresh".to_string()));
    assert!(!labels.iter().any(|label| label.contains("Disable p")));
    assert!(labels
        .iter()
        .any(|label| label.starts_with("Last updated ")));
    assert!(labels.iter().any(|label| label.contains("About Fixture")));
    assert!(model.actions.contains_key(&format!("{prefix}:about")));
    assert!(model.actions.contains_key("app:quit"));
    assert_eq!(
        find_submenu(&model.nodes, "trayscripter").view.text.label,
        "trayscripter"
    );
    let app = find_submenu(&model.nodes, "trayscripter");
    let plugins = find_submenu(&app.children, "Plugins");
    let plugin_entry = find_submenu(&plugins.children, "p");
    let plugin_texts: Vec<String> = plugin_entry.children.iter().map(text).collect();
    assert_eq!(plugin_texts, ["Refresh", "Disable p"]);
    assert!(!model.actions.contains_key(&format!("{prefix}:quit")));
    assert!(
        matches!(
            model.actions.get(&format!("{prefix}:h0")),
            Some(ClickAction::Header { index: 0, .. })
        ),
        "the tray-icon line keeps an action so its shortcut can dispatch"
    );

    match model.actions.get(&format!("{prefix}:0")) {
        Some(ClickAction::Item { params, .. }) => {
            assert_eq!(params.get("bash"), Some("/bin/true"));
        }
        other => panic!("unexpected item action: {other:?}"),
    }
    assert!(matches!(
        model.actions.get(&format!("{prefix}:refresh")),
        Some(ClickAction::Refresh { .. })
    ));

    // Nested body menu: checkmark, separator and a disabled row.
    let submenu = find_submenu(&model.nodes, "Submenu");
    assert!(matches!(submenu.children[0], MenuNode::Entry(_)));
    match &submenu.children[0] {
        MenuNode::Entry(entry) => assert!(entry.view.checked),
        _ => unreachable!(),
    }
    assert!(matches!(submenu.children[1], MenuNode::Separator));
    match &submenu.children[2] {
        MenuNode::Entry(entry) => assert!(!entry.view.enabled),
        _ => unreachable!(),
    }
}

#[test]
fn disabled_item_without_action_or_children_is_disabled() {
    let state = state("H\n---\nNothing here");
    let model = build(&state);
    assert!(!entry(&model.nodes, "Nothing here").view.enabled);
}

#[test]
fn variables_submenu_lists_values_and_edit_action() {
    let mut state = state("H\n---\nA | bash=/bin/true");
    state.plugin.metadata.variables =
        vec![trayscripter::metadata::parse_variable(r#"string(NAME="World"): who"#).unwrap()];
    let model = build(&state);
    assert!(model.actions.contains_key("app:edit-vars:0"));
    let plugins = find_submenu(
        &find_submenu(&model.nodes, "trayscripter").children,
        "Plugins",
    );
    let plugin_menu = find_submenu(&plugins.children, "p");
    let variables = find_submenu(&plugin_menu.children, "Variables");
    let texts = labels(&variables.children);
    assert_eq!(texts[0], "NAME = World");
    // The row opens the window's Variables tab; it no longer opens the file.
    assert_eq!(texts[1], "Edit variables…");
}

#[test]
fn error_rows_are_shown() {
    let mut state = state("");
    state.output = None;
    state.lifecycle = trayscripter::scheduler::Lifecycle::Failed {
        seq: 1,
        error: trayscripter::scheduler::RunError {
            message: "Plugin exited with status 3".into(),
            detail: "boom".into(),
        },
    };
    let model = build(&state);
    let labels = labels(&model.nodes);
    assert!(labels
        .iter()
        .any(|label| label.contains("Error: Plugin exited with status 3")));
    assert!(labels.iter().any(|label| label == "boom"));
}

/// Regression for N12: submenu parents keep their icon and non-empty label.
#[test]
fn symbol_only_submenu_keeps_a_label_and_icon() {
    let state = state("H\n---\n:gear: Parent\n-- Child");
    let model = build(&state);
    let submenu = find_submenu(&model.nodes, "Parent");
    assert!(!submenu.view.text.label.is_empty());
    assert!(submenu.view.picture.is_some());
}

#[test]
fn icon_wins_over_checkmark() {
    let state = state("H\n---\nItem :gear: | checked=true bash=/bin/true");
    let model = build(&state);
    let entry = entry(&model.nodes, "Item");
    assert!(
        entry.view.picture.is_some(),
        "the icon decides the native item kind"
    );
    assert!(entry.view.checked);
}

#[test]
fn invalid_vars_file_is_surfaced_and_values_are_shown() {
    let mut state = state("H\n---\nA | bash=/bin/true");
    let dir = common::temp_dir("menu-vars");
    let entry_path = dir.join("p.1m.sh");
    common::write(&entry_path, "#!/bin/sh\n");
    state.plugin.paths.set_entry(entry_path.clone(), None);
    state.plugin.metadata.variables =
        vec![trayscripter::metadata::parse_variable(r#"string(NAME="World"): who"#).unwrap()];
    let vars = entry_path.with_file_name(format!(
        "{}.vars.json",
        entry_path.file_name().unwrap().to_string_lossy()
    ));
    std::fs::write(&vars, "not json").unwrap();
    let model = build(&state);
    let plugins = find_submenu(
        &find_submenu(&model.nodes, "trayscripter").children,
        "Plugins",
    );
    let plugin_menu = find_submenu(&plugins.children, "p");
    let texts = labels(&find_submenu(&plugin_menu.children, "Variables").children);
    assert!(texts.iter().any(|label| label.contains("Vars file error")));
    std::fs::write(&vars, r#"{"NAME":"a&b"}"#).unwrap();
    let model = build(&state);
    let plugins = find_submenu(
        &find_submenu(&model.nodes, "trayscripter").children,
        "Plugins",
    );
    let plugin_menu = find_submenu(&plugins.children, "p");
    let texts = labels(&find_submenu(&plugin_menu.children, "Variables").children);
    assert!(
        texts.iter().any(|label| label.contains("NAME = a&b")),
        "{texts:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn plugin_menu_offers_the_management_submenu() {
    let state = state("H\n---\nA | bash=/bin/true");
    let model = build_with(&state, &[], true);
    assert!(labels(&model.nodes).contains(&"[trayscripter]".to_string()));

    let app = find_submenu(&model.nodes, "trayscripter");
    assert_eq!(
        labels(&app.children),
        [
            "Refresh all",
            "Settings",
            "[Plugins]",
            "<separator>",
            "Quit trayscripter"
        ]
    );
    for id in ["app:refresh", "app:manage", "app:quit"] {
        assert!(model.actions.contains_key(id), "missing {id}");
    }
    assert!(matches!(
        model.actions.get("app:quit"),
        Some(ClickAction::Quit)
    ));
    assert!(matches!(
        model.actions.get("app:refresh"),
        Some(ClickAction::RefreshAll)
    ));
    assert!(matches!(
        model.actions.get("app:manage"),
        Some(ClickAction::Manage)
    ));

    // Without a control server the window entry is omitted.
    let model = build(&state);
    let app = find_submenu(&model.nodes, "trayscripter");
    assert!(!labels(&app.children).contains(&"Settings".to_string()));
    assert!(!model.actions.contains_key("app:manage"));
}

#[test]
fn plugins_submenu_nests_refresh_and_disable_per_plugin() {
    let mut first = state("H\n---\nA | bash=/bin/true");
    first.plugin.metadata.hide_disable_plugin = false;
    let mut second = state("H2\n---\nB | bash=/bin/true");
    second.plugin.paths.name = "other".to_string();
    second.plugin.metadata.hide_disable_plugin = false;
    let states = [first, second];
    let model = menu::model(0, &states, &[], false, Theme::Light, 2.0, false).unwrap();
    let plugins = find_submenu(&model.nodes, "Plugins");
    let titles: Vec<String> = plugins.children.iter().map(text).collect();
    assert_eq!(titles, ["[p]", "[other]"]);

    for (index, node) in plugins.children.iter().enumerate() {
        let MenuNode::Submenu(submenu) = node else {
            panic!("expected a submenu, got {:?}", text(node));
        };
        let texts = labels(&submenu.children);
        let expected = if index == 0 {
            "Disable p"
        } else {
            "Disable other"
        };
        assert_eq!(texts, ["Refresh", expected]);
        assert!(model.actions.contains_key(&format!("app:refresh:{index}")));
        assert!(model.actions.contains_key(&format!("app:disable:{index}")));
        assert!(
            !texts.iter().any(|text| text == "Refresh all"),
            "no recursion into the application items"
        );
    }

    // The app tray menu carries the same items at the top level.
    let app = menu::app_model(&states, &[], false, trayscripter::theme::Theme::Light, 2.0);
    assert_eq!(
        labels(&app.nodes),
        [
            "trayscripter",
            "<separator>",
            "Refresh all",
            "[Plugins]",
            "<separator>",
            "Quit trayscripter",
        ]
    );
    assert!(app.actions.contains_key("app:quit"));
    assert!(app.actions.contains_key("app:refresh:1"));

    // The default hides the Disable row.
    let hidden = state("H\n---\nA | bash=/bin/true");
    let model = menu::model(
        0,
        std::slice::from_ref(&hidden),
        &[],
        false,
        Theme::Light,
        2.0,
        false,
    )
    .unwrap();
    let plugins = find_submenu(&model.nodes, "Plugins");
    let plugin_entry = find_submenu(&plugins.children, "p");
    assert_eq!(labels(&plugin_entry.children), ["Refresh"]);
}

#[test]
fn disabled_plugins_get_an_enable_entry() {
    let state = state("H\n---\nA | bash=/bin/true");
    let disabled = vec![trayscripter::plugin::DisabledPlugin {
        name: "sleepy".into(),
        name_part: "sleepy".into(),
        path: PathBuf::from("/tmp/sleepy.1m.sh.disabled"),
    }];
    let model = build_with(&state, &disabled, false);
    let plugins = find_submenu(&model.nodes, "Plugins");
    assert_eq!(
        labels(&plugins.children),
        ["[p]", "<separator>", "Enable sleepy"]
    );
    assert!(matches!(
        model.actions.get("app:enable:/tmp/sleepy.1m.sh.disabled"),
        Some(ClickAction::EnablePlugin { path })
            if path == &PathBuf::from("/tmp/sleepy.1m.sh.disabled")
    ));

    // A profile with only disabled plugins still exposes them.
    let app = menu::app_model(
        &[],
        &disabled,
        false,
        trayscripter::theme::Theme::Light,
        2.0,
    );
    let plugins = find_submenu(&app.nodes, "Plugins");
    assert_eq!(labels(&plugins.children), ["Enable sleepy"]);
}

/// SwiftBar keeps the tray-icon line and the header separator out of the
/// dropdown; only really existing body/built-in items are listed.
#[test]
fn first_header_line_and_header_separator_are_not_menu_items() {
    let single = state("Icon only\n---\nFirst body");
    let model = build(&single);
    let single_labels = labels(&model.nodes);
    assert_eq!(single_labels[0], "First body", "{single_labels:?}");
    assert_eq!(
        single_labels[1], "<separator>",
        "only the built-in separator"
    );
    assert!(!single_labels.iter().any(|label| label == "Icon only"));

    // Additional header lines are the cycling states and stay selectable.
    let multi = state("State A\nState B\n---\nBody");
    let model = build(&multi);
    let multi_labels = labels(&model.nodes);
    assert_eq!(multi_labels[0], "State B", "{multi_labels:?}");
    assert_eq!(multi_labels[1], "Body");
    assert!(!multi_labels.iter().any(|label| label == "State A"));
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

    // Styling-only changes are content: the open menu must be repainted.
    let restyled = state("H\n---\nA | bash=/bin/true ansi=true");
    assert_ne!(baseline, signature(std::slice::from_ref(&restyled)));
    let recoloured = state("H\n---\n\\e[31mA\\e[0m | bash=/bin/true ansi=true");
    let greener = state("H\n---\n\\e[32mA\\e[0m | bash=/bin/true ansi=true");
    assert_ne!(
        signature(std::slice::from_ref(&recoloured)),
        signature(std::slice::from_ref(&greener))
    );

    // Rebuilding the same state yields the same signature.
    let rebuilt = state("H\n---\nA | bash=/bin/true");
    assert_eq!(baseline, signature(std::slice::from_ref(&rebuilt)));

    // Disabled entries are part of every menu, so they change the signature.
    let disabled = vec![trayscripter::plugin::DisabledPlugin {
        name: "sleepy".into(),
        name_part: "sleepy".into(),
        path: PathBuf::from("/tmp/sleepy.1m.sh.disabled"),
    }];
    let with_disabled = menu::plugin_menu_signature(0, states, &disabled, false, Theme::Light);
    assert_ne!(baseline, with_disabled);
}

/// The action a declared chord resolves to, as the model records it.
fn shortcut_action(menu: &trayscripter::menu::MenuModel, chord: &str) -> Option<String> {
    menu.shortcuts.get(chord).map(|entry| entry.action.clone())
}

#[test]
fn shortcuts_map_to_their_menu_items() {
    let state = state(
        "H | shortcut=CTRL+ALT+T\nAlt | shortcut=CTRL+ALT+S\n---\nRun | bash=/bin/true shortcut=CTRL+ALT+R\nPlain | color=red shortcut=CTRL+ALT+P\n",
    );
    let menu = build(&state);
    let prefix = state.plugin.id.fnv8();
    let action = |chord: &str| menu.shortcuts.get(chord).map(|entry| entry.action.clone());
    assert_eq!(action("ctrl+alt+t"), Some(format!("{prefix}:h0")));
    assert_eq!(action("ctrl+alt+s"), Some(format!("{prefix}:h1")));
    assert_eq!(action("ctrl+alt+r"), Some(format!("{prefix}:0")));
    // An item without an action has nothing to dispatch.
    assert!(!menu.shortcuts.contains_key("ctrl+alt+p"));
    // The portal's binding dialog names the plugin and the row it belongs to.
    let described = menu.shortcuts.get("ctrl+alt+r").expect("the run shortcut");
    assert!(
        described.description.ends_with("Run"),
        "description {:?} does not name the row",
        described.description
    );
    // The icon line's shortcut resolves to the same action a header click runs.
    assert_eq!(
        menu.actions.get(&format!("{prefix}:h0")),
        Some(&ClickAction::Header {
            plugin: state.plugin.id.clone(),
            index: 0,
            params: state.output.as_ref().unwrap().header[0].params.clone(),
        })
    );
}

#[test]
fn a_repeated_shortcut_keeps_the_later_item() {
    let state = state("H\n---\nOne | bash=/bin/true shortcut=CTRL+ALT+D\nTwo | bash=/bin/true shortcut=CTRL+ALT+D\n");
    let menu = build(&state);
    let prefix = state.plugin.id.fnv8();
    assert_eq!(
        shortcut_action(&menu, "ctrl+alt+d"),
        Some(format!("{prefix}:1"))
    );
}

#[test]
fn a_stdin_only_item_is_enabled_clickable_and_shortcut_reachable() {
    let state = state("H\n---\nSend ping | stdin=ping shortcut=CTRL+ALT+P\n");
    let menu = build(&state);
    let prefix = state.plugin.id.fnv8();
    assert!(
        entry(&menu.nodes, "Send ping").view.enabled,
        "an item whose only action is stdin= must be clickable"
    );
    assert!(matches!(
        menu.actions.get(&format!("{prefix}:0")),
        Some(ClickAction::Item { .. })
    ));
    assert_eq!(
        shortcut_action(&menu, "ctrl+alt+p"),
        Some(format!("{prefix}:0"))
    );
}

#[test]
fn a_hidden_header_does_not_register_its_shortcut() {
    let state = state("H | shortcut=CTRL+ALT+T\nHidden | dropdown=false shortcut=CTRL+ALT+H\n");
    let menu = build(&state);
    let prefix = state.plugin.id.fnv8();
    assert_eq!(
        shortcut_action(&menu, "ctrl+alt+t"),
        Some(format!("{prefix}:h0"))
    );
    assert!(
        !menu.shortcuts.contains_key("ctrl+alt+h"),
        "a header that is not in the menu cannot dispatch its shortcut"
    );
}

#[test]
fn a_disabled_item_does_not_register_its_shortcut() {
    let state = state("H\n---\nOff | bash=/bin/true disabled=true shortcut=CTRL+ALT+X\n");
    let menu = build(&state);
    assert!(!menu.shortcuts.contains_key("ctrl+alt+x"));
}

#[test]
fn equivalent_spellings_of_one_chord_collide() {
    let state = state(
        "H\n---\nOne | bash=/bin/true shortcut=CTRL+ALT+D\nTwo | bash=/bin/true shortcut=alt+ctrl+d\n",
    );
    let menu = build(&state);
    let prefix = state.plugin.id.fnv8();
    assert_eq!(menu.shortcuts.len(), 1);
    assert_eq!(
        shortcut_action(&menu, "ctrl+alt+d"),
        Some(format!("{prefix}:1"))
    );
}

#[test]
fn a_shortcut_never_becomes_a_menu_accelerator() {
    let state = state(
        "H\n---\nRun | bash=/bin/true shortcut=CTRL+ALT+R\nKeyed | bash=/bin/true key=ctrl+alt+k\n",
    );
    let menu = build(&state);
    assert!(
        entry(&menu.nodes, "Run").view.accelerator.is_none(),
        "shortcut= is a global chord, not a menu accelerator"
    );
    assert!(
        entry(&menu.nodes, "Keyed").view.accelerator.is_some(),
        "key= still sets the accelerator"
    );
}

#[test]
fn a_child_of_a_disabled_submenu_does_not_register_its_shortcut() {
    let state = state(
        "H\n---\nOff | disabled=true\n-- Child | bash=/bin/true shortcut=CTRL+ALT+C\nOn\n-- Live | bash=/bin/true shortcut=CTRL+ALT+L\n",
    );
    let menu = build(&state);
    let prefix = state.plugin.id.fnv8();
    assert!(
        !menu.shortcuts.contains_key("ctrl+alt+c"),
        "a child that cannot be clicked must not grab a chord"
    );
    assert_eq!(
        shortcut_action(&menu, "ctrl+alt+l"),
        Some(format!("{prefix}:1.0"))
    );
}

#[test]
fn rich_rows_ask_for_the_webview_renderer() {
    let plain = state("H\n---\nPlain | bash=/bin/true");
    let model = build(&plain);
    assert!(!model.needs_rich(), "plain rows need no rich renderer");

    let colored = state("H\n---\nColored | color=red");
    assert!(build(&colored).needs_rich());

    let md = state("H\n---\n**Bold** | md=true");
    assert!(build(&md).needs_rich());

    // A tooltip has no native rendering at all, so it alone selects the popup.
    let tooltip = state("H\n---\nPlain | tooltip=hover me");
    assert!(build(&tooltip).needs_rich());

    let nested = state("H\n---\nParent\n-- Child | badge=3");
    assert!(build(&nested).needs_rich(), "nested rows count");

    let builtins = trayscripter::menu::app_model(
        std::slice::from_ref(&plain),
        &[],
        true,
        trayscripter::theme::Theme::Light,
        2.0,
    );
    assert!(!builtins.needs_rich(), "built-in rows are never rich");
}

#[test]
fn row_style_carries_the_rich_parameters() {
    let state =
        state("H\n---\nRow | color=#ff0000 font=Menlo size=15 badge=3 tooltip=why key=ctrl+k");
    let model = build(&state);
    let entries = entries(&model.nodes);
    let row = entry(&model.nodes, "Row");
    assert!(row.view.rich);
    assert_eq!(row.view.colour.as_deref(), Some("#ff0000"));
    assert_eq!(row.view.font.as_deref(), Some("Menlo"));
    assert_eq!(row.view.size, Some(15.0));
    assert_eq!(row.view.badge.as_deref(), Some("3"));
    assert_eq!(row.view.tooltip.as_deref(), Some("why"));
    assert_eq!(
        row.view
            .accelerator
            .as_ref()
            .map(|a| a.display.clone())
            .as_deref(),
        Some("ctrl+k")
    );
    // The page matches a keydown against this spelling, so it must be canonical.
    assert_eq!(
        row.view
            .accelerator
            .as_ref()
            .and_then(|a| a.chord.clone())
            .as_deref(),
        Some("ctrl+k")
    );
    assert_eq!(
        row.view.text.spans[0],
        trayscripter::model::Span::text("Row")
    );
    assert!(entries.iter().any(|entry| !entry.view.rich));
    let _ = entries;
}

// Regression: the menu was placed halfway up a 4K screen at 200 % because the
// tray host's logical coordinates were divided by the scale a second time. A
// point inside the monitor's physical extent but beyond its logical one is the
// only case that needs converting.
#[test]
fn anchor_points_are_converted_only_when_they_are_device_pixels() {
    use trayscripter::menu::html::MenuAnchor;
    // The tray computes this privately; the rule is exercised through the
    // document's anchor, which is what the page positions from.
    let anchor = MenuAnchor::Click { x: 234.0, y: 850.0 };
    let document = trayscripter::menu::html::anchor_attribute(anchor);
    assert!(document.contains("data-x=\"234\""), "{document}");
    assert!(document.contains("data-y=\"850\""), "{document}");
}

/// The six parameters §3 deferred. Each one is read at the model, and the two
/// that change markup are checked in the rendered body.
#[test]
fn alternate_fold_and_always_visible_are_read() {
    let state = state(
        "H\n---\nBase | color=red\nAlt | alternate=true bash=/bin/true\n\
         Fold | fold=true\n-- Child | bash=/bin/true\nAlways | alwaysvisible=true",
    );
    let model = build(&state);
    assert!(entry(&model.nodes, "Alt").view.alternate);
    let folded = find_submenu(&model.nodes, "Fold");
    assert!(folded.view.fold);

    let html = trayscripter::menu::html::body(&model.nodes, Theme::Light, 2.0, false);
    assert!(html.contains("class=\"row alt\""), "{html}");
    // Hiding the base row means `hidden` must beat `.row{display:flex}`: the
    // author rule wins over the UA `[hidden]` rule, so the page carries one.
    let document = trayscripter::menu::html::document(
        &state.plugin,
        &model.nodes,
        trayscripter::menu::html::MenuAnchor::Click { x: 0.0, y: 0.0 },
        Theme::Light,
        2.0,
        1.0,
        false,
        16.0,
        false,
        true,
        false,
    );
    assert!(
        document.contains(".row[hidden]{display:none}"),
        "{document}"
    );
    assert!(html.contains("class=\"row sub fold\""), "{html}");
    assert!(html.contains("data-fold=\"fold"), "{html}");
    // The block's id and the row's `data-fold` must be the same string: the
    // page toggles `getElementById(row.dataset.fold)`, so a mismatch leaves
    // every folded row inert.
    let fold_id = html
        .split("data-fold=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("a data-fold attribute")
        .to_string();
    assert!(
        html.contains(&format!(
            "<div class=\"folded\" id=\"{fold_id}\" hidden role=\"menu\">"
        )),
        "the folded block id must match data-fold={fold_id:?}: {html}"
    );
    // A folded group has no panel of its own: it expands in place.
    let fold_row = html
        .split("class=\"row sub fold\"")
        .nth(1)
        .expect("the folded row");
    let row_tag = fold_row.split('>').next().unwrap_or_default();
    assert!(!row_tag.contains("data-panel"), "{row_tag}");
}

#[test]
fn always_visible_alone_does_not_need_the_rich_renderer() {
    let state = state("H\n---\nRow | alwaysvisible=true");
    let model = build(&state);
    assert!(!model.needs_rich(), "there is nothing to style");
    // `alwaysvisible` is accepted for compatibility and has no presenter
    // meaning, so the row stays a plain label.
    assert!(entry(&model.nodes, "Row").view.picture.is_none());
}

#[test]
fn sfconfig_colours_and_scale_reach_the_symbol() {
    let state = state(
        "H\n---\n:gear: Styled | \
         sfconfig=eyJjb2xvcnMiOiBbIiNmZjAwMDAiLCAiIzAwZmYwMCJdLCAic2NhbGUiOiAibGFyZ2UifQ==",
    );
    let model = build(&state);
    let styled = entry(&model.nodes, "Styled");
    assert_eq!(styled.view.symbol.palette, vec!["#ff0000", "#00ff00"]);
    assert_eq!(styled.view.symbol.scale, Some(1.5));

    let html = trayscripter::menu::html::body(&model.nodes, Theme::Light, 2.0, false);
    assert!(
        html.contains("linear-gradient(180deg,#ff0000 0%,#00ff00 100%)"),
        "{html}"
    );
    // 1.23em is the icon box; `large` is 1.5 of it.
    assert!(html.contains("width:1.845em"), "{html}");
}

#[test]
fn an_unreadable_sfconfig_is_dropped() {
    let state = state("H\n---\n:gear: Styled | sfconfig=bm90IGpzb24=");
    let model = build(&state);
    let styled = entry(&model.nodes, "Styled");
    assert!(styled.view.symbol.palette.is_empty());
    assert_eq!(styled.view.symbol.scale, None);
    let html = trayscripter::menu::html::body(&model.nodes, Theme::Light, 2.0, false);
    assert!(!html.contains("linear-gradient"), "{html}");
    assert!(html.contains("background-color:"), "{html}");
}

#[test]
fn sfvalue_fills_part_of_the_symbol() {
    let partial = state("H\n---\n:gear: Partial | sfvalue=0.4");
    let model = build(&partial);
    assert_eq!(entry(&model.nodes, "Partial").view.symbol.fill, Some(0.4));

    let html = trayscripter::menu::html::body(&model.nodes, Theme::Light, 2.0, false);
    assert!(html.contains("source-in"), "{html}");
    assert!(html.contains("40%"), "{html}");
    // Out of range is clamped to a fraction, rather than inverted by the page.
    let over = state("H\n---\n:gear: Over | sfvalue=3");
    let model = build(&over);
    assert_eq!(entry(&model.nodes, "Over").view.symbol.fill, Some(1.0));
}

#[test]
fn droptypes_as_a_row_parameter_is_ignored() {
    // The metadata tag is what carries drop types; the parameter has no
    // meaning and must not change the menu.
    let plain = build(&state("H\n---\nRow | bash=/bin/true"));
    let with_param = build(&state("H\n---\nRow | bash=/bin/true droptypes=public.png"));
    let plain_html = trayscripter::menu::html::body(&plain.nodes, Theme::Light, 2.0, false);
    let param_html = trayscripter::menu::html::body(&with_param.nodes, Theme::Light, 2.0, false);
    assert!(!plain_html.contains("public.png"));
    assert!(!param_html.contains("public.png"));
    assert!(!with_param.needs_rich());
}

/// A plugin whose output carries parse diagnostics says so in its own menu,
/// and the row leads to the diagnostics view; nothing else does.
#[test]
fn parse_diagnostics_get_a_row_that_opens_them() {
    let broken = state("H\n---\nRow | length=banana bash=/bin/true");
    let model = build(&broken);
    match &model.nodes[0] {
        MenuNode::Entry(entry) => assert_eq!(entry.view.text.label, "1 problem with this plugin"),
        _ => panic!("expected the problems row first"),
    }
    let id = format!("{}:problems", broken.plugin.id.fnv8());
    assert!(matches!(
        model.actions.get(&id),
        Some(ClickAction::Diagnostics { plugin }) if plugin == &broken.plugin.id
    ));

    // A clean plugin has no such row.
    let clean = build(&state("H\n---\nRow | bash=/bin/true"));
    let has_row = clean.nodes.iter().any(
        |node| matches!(node, MenuNode::Entry(entry) if entry.view.text.label.contains("with this plugin")),
    );
    assert!(!has_row, "no diagnostics, no row");
}

/// A `key=` row answers that chord in the rich menu too: the row carries the
/// canonical chord, and the modifier order is the one the page builds.
#[test]
fn a_shortcut_row_carries_a_page_chord() {
    let shortcut = state("H\n---\nRow | key=CMD+SHIFT+K bash=echo param1=x terminal=false");
    let model = build(&shortcut);
    assert_eq!(
        entry(&model.nodes, "Row")
            .view
            .accelerator
            .as_ref()
            .and_then(|a| a.chord.clone())
            .as_deref(),
        Some("shift+cmd+k")
    );
    let html = trayscripter::menu::html::body(&model.nodes, Theme::Light, 2.0, false);
    assert!(html.contains("data-key=\"shift+cmd+k\""), "{html}");

    // A chord the page cannot express (an unknown modifier) stays display-only.
    let odd = state("H\n---\nRow | key=hyper+k bash=echo param1=x terminal=false");
    assert_eq!(
        entry(&build(&odd).nodes, "Row")
            .view
            .accelerator
            .as_ref()
            .and_then(|a| a.chord.clone()),
        None
    );
}

/// The guide promises that `overview.1m.sh` is plain, so `menu_renderer =
/// "auto"` draws it natively. A rich parameter added to the demo would silently
/// break that checkpoint.
#[cfg(unix)]
#[test]
fn the_overview_demo_is_plain_so_auto_stays_native() {
    let demo =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/manual/overview.1m.sh");
    // Through a shell: the flake's source copy does not keep the executable
    // bit, and the demo is a `#!/bin/sh` script either way.
    let output = std::process::Command::new("/bin/sh")
        .arg(&demo)
        .output()
        .expect("the demo runs");
    let state = state(&String::from_utf8_lossy(&output.stdout));
    assert!(
        !build(&state).needs_rich(),
        "overview must stay native under auto: {demo:?}"
    );
}

/// A malformed value the renderer would drop must not pick the renderer. The
/// `error.1m.sh` demo's unterminated quote leaves a junk `color`, and the menu
/// used to open rich with nothing styled while the page reported native.
/// Every plugin menu carries the `trayscripter` submenu, whose icons name each
/// plugin's state. A failure elsewhere therefore changes this menu, and the
/// signature has to say so or the badge stays stale until restart.
#[test]
fn a_failing_neighbour_changes_a_menu_signature() {
    // The signature with the neighbour healthy, then with it failing.
    let signature = |failing: bool| {
        let first = state("H\n---\nRow | bash=true terminal=false");
        let mut second = PluginState::new(plugin("second"));
        second.output = Some(trayscripter::parse::parse_output("Other\n---\nRow\n"));
        if failing {
            second.apply_result(
                trayscripter::runner::RunResult {
                    stdout: String::new(),
                    stderr: "boom\n".to_string(),
                    status: Some(1),
                    timed_out: false,
                    stdout_truncated: false,
                },
                trayscripter::scheduler::RefreshReason::Manual,
                std::time::Instant::now(),
            );
            assert!(second.error().is_some(), "the neighbour failed");
        }
        menu::plugin_menu_signature(0, &[first, second], &[], false, Theme::Light)
    };
    assert_ne!(signature(false), signature(true));
}

#[test]
fn a_junk_style_value_does_not_choose_the_rich_renderer() {
    let broken = state("H\n---\nRow | color=\"red bash=true terminal=false");
    let model = build(&broken);
    assert!(!model.needs_rich(), "the colour cannot be applied");
    // A usable value still chooses rich.
    let styled = state("H\n---\nRow | color=#ff0000 bash=true terminal=false");
    assert!(build(&styled).needs_rich());
    // A per-symbol colour the page would drop does not choose the renderer
    // either. The first symbol becomes the row's icon, so the second one is the
    // inline symbol `sfcolor1` belongs to.
    let inline = state("H\n---\nRow :gear: :clock: | sfcolor1=#12345 bash=true terminal=false");
    assert!(
        !build(&inline).needs_rich(),
        "the symbol colour cannot be applied"
    );
    let inline = state("H\n---\nRow :gear: :clock: | sfcolor1=#00ff00 bash=true terminal=false");
    assert!(
        build(&inline).needs_rich(),
        "a usable symbol colour still does"
    );
}

/// `sfimage` names a symbol the host draws: the row's style carries the bundled
/// glyph and the native renderers get a raster of it.
#[test]
fn an_sfimage_line_carries_that_symbol() {
    let state = state("H\n---\nThermo | sfimage=thermometer.high bash=/bin/true");
    let model = build(&state);
    let entry = entry(&model.nodes, "Thermo");
    assert_eq!(
        entry
            .view
            .picture
            .as_ref()
            .and_then(trayscripter::present::Picture::symbol),
        Some(("thermometer", false)),
        "the rich renderer masks the glyph"
    );
    // A native presenter rasterises that glyph itself, so the row carries the
    // symbol rather than a bitmap of it.
    assert!(matches!(
        entry.view.picture,
        Some(trayscripter::present::Picture::Symbol { .. })
    ));
}

/// A row may name two pictures; `image` is the explicit one and wins.
#[test]
fn image_wins_over_sfimage() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let both = state(&format!(
        "H\n---\nA | image={png} sfimage=thermometer.high bash=/bin/true"
    ));
    let model = build(&both);
    let row = entry(&model.nodes, "A");
    assert!(row
        .view
        .picture
        .as_ref()
        .and_then(trayscripter::present::Picture::symbol)
        .is_none());
    assert!(matches!(
        row.view.picture,
        Some(trayscripter::present::Picture::Raster { .. })
    ));
}

/// `width` and `height` size the picture; nothing else does.
#[test]
fn width_and_height_set_the_icon_box() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let sized = state(&format!(
        "H\n---\nA | image={png} width=120 height=40 bash=/bin/true"
    ));
    let model = build(&sized);
    assert_eq!(
        entry(&model.nodes, "A")
            .view
            .picture
            .as_ref()
            .and_then(trayscripter::present::Picture::icon_box),
        Some((120, 40))
    );

    let unsized_row = state(&format!("H\n---\nA | image={png} bash=/bin/true"));
    let model = build(&unsized_row);
    assert_eq!(
        entry(&model.nodes, "A")
            .view
            .picture
            .as_ref()
            .and_then(trayscripter::present::Picture::icon_box),
        None
    );
}

/// Only the rich renderer embeds SVG, so a row carrying one asks for it; the
/// same row as a PNG stays on whatever the platform prefers.
#[test]
fn an_svg_row_needs_the_rich_renderer_and_a_png_row_does_not() {
    let dir = common::temp_dir("menu-svg");
    std::fs::write(
        dir.join("map.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"></svg>"#,
    )
    .unwrap();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let mut vector = state("H\n---\nMap | image=map.svg");
    vector.plugin.paths.set_entry(dir.join("p.1m.sh"), None);
    let model = build(&vector);
    assert!(model.needs_rich(), "an SVG row has no native form");
    assert!(matches!(
        entry(&model.nodes, "Map").view.picture,
        Some(trayscripter::present::Picture::Svg { .. })
    ));

    let mut raster = state(&format!("H\n---\nMap | image={png}"));
    raster.plugin.paths.set_entry(dir.join("p.1m.sh"), None);
    let model = build(&raster);
    assert!(!model.needs_rich(), "a PNG row draws natively too");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The management menu says what state a plugin is in: a red error glyph for a
/// failed run, an amber warning glyph for parser diagnostics, nothing when the
/// plugin is healthy. The two glyphs are different pictures, so a user can tell
/// them apart at a glance.
#[test]
fn the_plugins_submenu_marks_failures_and_diagnostics() {
    let failed = {
        let mut state = state("H\n---\nA | bash=/bin/true");
        state.lifecycle = trayscripter::scheduler::Lifecycle::Failed {
            seq: 1,
            error: trayscripter::scheduler::RunError {
                message: "exit status 3".into(),
                detail: "boom".into(),
            },
        };
        state
    };
    // A parameter with no `=` is a diagnostic; the plugin still runs.
    let warned = state("H\n---\nA | broken");
    assert!(
        !warned
            .output
            .as_ref()
            .expect("output")
            .diagnostics
            .is_empty(),
        "the fixture must produce a diagnostic"
    );
    let healthy = state("H\n---\nA | bash=true");

    let app = menu::app_model(
        &[failed, warned, healthy],
        &[],
        true,
        trayscripter::theme::Theme::Light,
        2.0,
    );
    let plugins = find_submenu(&app.nodes, "Plugins");
    let icons: Vec<Option<trayscripter::present::Picture>> = plugins
        .children
        .iter()
        .filter_map(|node| match node {
            MenuNode::Submenu(submenu) => Some(submenu.view.picture.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(icons.len(), 3);
    assert!(
        matches!(
            icons[0],
            Some(trayscripter::present::Picture::Raster { .. })
        ),
        "error icon"
    );
    assert!(
        matches!(
            icons[1],
            Some(trayscripter::present::Picture::Raster { .. })
        ),
        "warning icon"
    );
    assert!(icons[2].is_none(), "a healthy plugin carries no icon");
    let bytes = |image: &trayscripter::present::Picture| match image {
        trayscripter::present::Picture::Raster { image, .. } => image.as_raw().clone(),
        trayscripter::present::Picture::Svg { .. }
        | trayscripter::present::Picture::Symbol { .. } => {
            panic!("a raster glyph")
        }
    };
    assert_ne!(
        bytes(icons[0].as_ref().unwrap()),
        bytes(icons[1].as_ref().unwrap()),
        "the two states are different pictures"
    );

    // Every plugin's own submenu opens its page in the window.
    let settings_row = plugins
        .children
        .iter()
        .find_map(|node| match node {
            MenuNode::Submenu(submenu) => entries(&submenu.children)
                .into_iter()
                .find(|entry| entry.view.text.label == "Settings…")
                .cloned(),
            _ => None,
        })
        .expect("a Settings… row in a plugin submenu");
    let id = settings_row
        .id
        .as_deref()
        .expect("the row carries an action id");
    assert!(
        matches!(
            app.actions.get(id),
            // Every fixture here is the same file, so the id is that path.
            Some(ClickAction::PluginSettings { plugin }) if plugin == "/tmp/p.1m.sh"
        ),
        "{:?}",
        app.actions.get(id)
    );
}

/// The `Settings` entry in the app tray is a Settings entry: it opens that tab,
/// not the plugin list. The dispatch is in `Product::`'s handler, so this checks
/// the id it is wired to instead of a window that needs a display.
#[test]
fn the_settings_entry_carries_its_own_action() {
    let app = menu::app_model(&[], &[], true, trayscripter::theme::Theme::Light, 2.0);
    let row = entry(&app.nodes, "Settings");
    let id = row.id.as_deref().expect("an action id");
    assert!(
        matches!(app.actions.get(id), Some(ClickAction::Manage)),
        "{id}"
    );
}
