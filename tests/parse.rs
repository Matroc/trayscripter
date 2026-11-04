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
fn text_pipeline_runs_in_order() {
    let out = parse_output("**bold** :warning: :smile:  | ansi=true md=true length=20");
    let title = &out.header[0].title;
    assert!(title.chars().count() <= 21, "{title}");
    assert!(!title.contains("**"), "{title}");
    let mut out = parse_output("plain :smile:");
    let line = out.header.remove(0);
    assert!(!line.title.contains(":smile:"), "{}", line.title);
}

#[test]
fn params_are_case_insensitive_keys() {
    let params = parse_params(" TemplateImage=abc Width=2");
    assert_eq!(params.get("templateimage"), Some("abc"));
    assert_eq!(params.get("width"), Some("2"));
}
