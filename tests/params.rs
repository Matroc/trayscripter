use trayscripter::model::Params;
use trayscripter::parse::{parse_line, parse_params};

#[test]
fn quoted_values_preserve_spaces_and_quotes() {
    let params = parse_params(r#"tooltip="hello world" note='single quoted' plain=value"#);
    assert_eq!(params.get("tooltip"), Some("hello world"));
    assert_eq!(params.get("note"), Some("single quoted"));
    assert_eq!(params.get("plain"), Some("value"));
}

#[test]
fn escaped_quote_characters_are_preserved_verbatim() {
    let params = parse_params(r#"text="a \" b" next=1"#);
    assert_eq!(params.get("text"), Some(r#"a \" b"#));
    assert_eq!(params.get("next"), Some("1"));
}

#[test]
fn param_order_is_numeric() {
    let params = parse_params("param10=ten param2=two param1=one param0=zero");
    assert_eq!(params.args(), ["one", "two", "ten"]);
}

#[test]
fn unknown_keys_are_stored() {
    let params = parse_params("unknown=yes another=no");
    assert_eq!(params.get("unknown"), Some("yes"));
    assert_eq!(params.get("another"), Some("no"));
}

#[test]
fn spaces_around_equals_are_accepted() {
    let params = parse_params("tooltip = \"hello\" refresh = true");
    assert_eq!(params.get("tooltip"), Some("hello"));
    assert!(params.bool("refresh", false));
}

#[test]
fn tokeniser_stops_when_a_key_has_no_equals() {
    let params = parse_params("a=1 broken b=2");
    assert_eq!(params.get("a"), Some("1"));
    assert_eq!(params.get("b"), None);
}

#[test]
fn stdin_alone_is_an_executable_action() {
    let mut params = Params::new();
    params.insert("stdin", "ping");
    assert!(trayscripter::model::has_action(&params));

    // An empty value plans nothing, so it is not an action either.
    params.insert("stdin", "   ");
    assert!(!trayscripter::model::has_action(&params));
}

#[test]
fn bool_defaults_and_invalid_values() {
    let params = parse_params("on=TRUE off=false invalid=maybe");
    assert!(params.bool("on", false));
    assert!(!params.bool("off", true));
    assert!(params.bool("invalid", true));
    assert!(!params.bool("missing", false));
}

#[test]
fn ansi_is_stripped_only_when_enabled() {
    let line = parse_line("\u{1b}[31mred\u{1b}[0m | ansi=true");
    assert_eq!(line.title, "red");
    let line = parse_line("\u{1b}[31mred\u{1b}[0m");
    assert!(line.title.contains('\u{1b}'));
}

#[test]
fn length_truncates_with_ellipsis() {
    let line = parse_line("seven chars | length=5");
    assert_eq!(line.title, "seven\u{2026}");
    assert_eq!(line.params.get("tooltip"), Some("seven chars"));
}

#[test]
fn alternate_is_parsed_and_attached() {
    let params = parse_params("alternate=true");
    assert!(params.bool("alternate", false));
}

#[test]
fn separators_have_no_action() {
    let out = trayscripter::parse::parse_output("H\n---\nItem | refresh=true\n-- ---");
    assert!(trayscripter::model::has_action(&out.body[0].line.params));
    assert!(out.body[0].children[0].separator);
    assert!(!trayscripter::model::has_action(
        &out.body[0].children[0].line.params
    ));
}

/// A picture parameter this renderer cannot use is a diagnostic, not a silent
/// nothing on the row.
#[test]
fn picture_parameters_are_checked() {
    use trayscripter::parse::parse_output;
    let output = parse_output(
        "H | sfimage=no.such\n---\nA | width=40\nB | width=0 height=40\nC | sfsize=0\nD | sfimage=thermometer.high sfsize=18 width=20 height=20\n",
    );
    let messages: Vec<String> = output
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect();
    assert!(
        messages
            .iter()
            .any(|message| message.contains("sfimage: \"no.such\" has no glyph")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message == "width and height size an image together"),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message == "width is not a pixel count from 1 to 1024"),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message == "sfsize is not a positive number of pixels"),
        "{messages:?}"
    );
    // The last line is complete, so it adds nothing.
    assert_eq!(messages.len(), 4, "{messages:?}");
}
