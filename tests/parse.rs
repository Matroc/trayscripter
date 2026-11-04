use trayscripter::parse::{parse_output, parse_params};

#[test]
fn first_separator_splits_and_is_dropped() {
    let out = parse_output("A\n---\nB\n---\nC");
    assert_eq!(out.header.len(), 1);
    assert_eq!(out.body.len(), 3);
    assert!(out.body[1].separator);
    assert_eq!(out.body[2].line.title, "C");
}

#[test]
fn nesting_reaches_depth_two_and_more() {
    let out = parse_output("H\n---\nA\n-- B\n---- C\n------ D\n-- E");
    let a = &out.body[0];
    assert_eq!(a.children.len(), 2);
    assert_eq!(a.children[0].line.title, "B");
    assert_eq!(a.children[0].children[0].line.title, "C");
    assert_eq!(a.children[0].children[0].children[0].line.title, "D");
    assert_eq!(a.children[1].line.title, "E");
}

#[test]
fn separator_inside_submenu_and_dropdown_false() {
    let out = parse_output("H\n---\nMenu\n-- ---\n-- Hidden | dropdown=false\n---- Child\n-- Kept");
    let menu = &out.body[0];
    assert!(menu.children[0].separator);
    assert_eq!(menu.children[1].line.title, "Kept");
}

#[test]
fn empty_title_with_params_is_kept_and_blank_lines_dropped() {
    let out = parse_output("\n | x=1\n---\n\n | y=2\n");
    assert_eq!(out.header.len(), 1);
    assert_eq!(out.header[0].title, "");
    assert_eq!(out.body.len(), 1);
    assert_eq!(out.body[0].line.params.get("y"), Some("2"));
}

#[test]
fn crlf_is_normalised() {
    let out = parse_output("A\r\n---\r\nB\r\n-- C\r\n");
    assert_eq!(out.header[0].title, "A");
    assert_eq!(out.body[0].line.title, "B");
    assert_eq!(out.body[0].children[0].line.title, "C");
}

#[test]
fn inline_symbols_and_fill_variants_are_preserved() {
    let out = parse_output("CPU :thermometer: 50% :warning.fill: hot");
    let line = &out.header[0];
    assert_eq!(line.title, "CPU  50%  hot");
    assert_eq!(line.icon.as_deref(), Some("thermometer"));
    assert_eq!(line.inline.len(), 1);
    assert_eq!(line.inline[0].icon, "warning");
    assert!(line.inline[0].filled);

    let filled = parse_output(":warning.fill:");
    assert_eq!(filled.header[0].icon.as_deref(), Some("warning"));
    assert!(filled.header[0].icon_filled);
}

/// Regression for N3: emoji expansion must shift inline symbol offsets.
#[test]
fn emoji_expansion_shifts_inline_symbol_positions() {
    let out = parse_output("Done :smile: ok :gear: more :bell: end");
    let line = &out.header[0];
    assert_eq!(line.title, "Done 😄 ok  more  end");
    assert_eq!(line.inline.len(), 1);
    assert_eq!(line.inline[0].icon, "bell");
    assert!(line.inline[0].index < line.title.chars().count());
    assert!(line.inline[0].index > 10);
}

#[test]
fn text_pipeline_runs_in_order() {
    let out = parse_output("**bold** :warning: :smile: | ansi=true md=true length=20");
    let line = &out.header[0];
    assert_eq!(line.title, "bold  😄");
    assert_eq!(line.icon.as_deref(), Some("warning"));
    let line = parse_output("plain :smile:").header.remove(0);
    assert_eq!(line.title, "plain 😄");
}

#[test]
fn params_are_case_insensitive_keys() {
    let params = parse_params(" TemplateImage=abc Width=2");
    assert_eq!(params.get("templateimage"), Some("abc"));
    assert_eq!(params.get("width"), Some("2"));
}
