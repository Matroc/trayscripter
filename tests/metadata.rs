mod common;

use trayscripter::metadata::{self, parse, parse_environment, parse_variable, VariableKind};

#[test]
fn metadata_tags_last_occurrence_wins() {
    let metadata = parse(
        "<xbar.title>One</xbar.title>\n<swiftbar.title>Two</swiftbar.title>\n\
         <xbar.version>1</xbar.version>\n<swiftbar.desc>Desc</swiftbar.desc>",
    );
    assert_eq!(metadata.title, "Two");
    assert_eq!(metadata.version, "1");
    assert_eq!(metadata.description, "Desc");
}

#[test]
fn defaults_match_reference_semantics() {
    let metadata = parse("");
    assert!(metadata.run_in_bash);
    assert!(!metadata.refresh_on_open);
    assert!(!metadata.refresh_running_streamable);
    assert!(!metadata.hide_about);
    assert!(!metadata.hide_last_updated);
    assert!(metadata.hide_disable_plugin);
    assert_eq!(metadata.plugin_type, "Executable");
}

#[test]
fn streamable_type_is_recognised() {
    let metadata = parse("<swiftbar.type>streamable</swiftbar.type>");
    assert_eq!(metadata.plugin_type, "streamable");
}

#[test]
fn environment_accepts_equals_colon_mixed_and_brackets() {
    let map = parse_environment("[A=1,B:2,C=3:4, D = five , bad, =x]");
    assert_eq!(map.get("A").unwrap(), "1");
    assert_eq!(map.get("B").unwrap(), "2");
    assert_eq!(map.get("C").unwrap(), "3:4");
    assert_eq!(map.get("D").unwrap(), "five");
    assert!(!map.contains_key("bad"));
}

/// Regression for N2/F07: defaults and descriptions may contain parentheses.
#[test]
fn variables_parse_all_kinds() {
    let s = parse_variable(r#"string(S="hi"): A string."#).unwrap();
    assert_eq!(
        (s.name.as_str(), s.kind, s.default.as_str()),
        ("S", VariableKind::String, "hi")
    );
    assert_eq!(s.description, "A string");

    let n = parse_variable(r#"number(N="1.5"): A number"#).unwrap();
    assert_eq!((n.name.as_str(), n.kind), ("N", VariableKind::Number));

    let b = parse_variable(r#"boolean(B="true"): A boolean"#).unwrap();
    assert_eq!((b.name.as_str(), b.kind), ("B", VariableKind::Boolean));

    let url = parse_variable(r#"string(URL="https://example.com"): Endpoint URL"#).unwrap();
    assert_eq!(url.default, "https://example.com");

    let paren = parse_variable(r#"number(N="5"): Count (per day)."#).unwrap();
    assert_eq!(paren.default, "5");
    assert_eq!(paren.description, "Count (per day)");

    let nested = parse_variable(r#"string(OPTS="--flag=(on)"): Toggle (per group)."#).unwrap();
    assert_eq!(nested.default, "--flag=(on)");
    assert_eq!(nested.description, "Toggle (per group)");

    let unquoted = parse_variable(r#"string(OPTS=--flag=(on)): Toggle (per group)."#).unwrap();
    assert_eq!(unquoted.default, "--flag=(on)");
    assert_eq!(unquoted.description, "Toggle (per group)");

    let sel = parse_variable(r#"select(C="red"): Pick. [red, green]"#).unwrap();
    assert_eq!(sel.kind, VariableKind::Select);
    assert_eq!(sel.options, ["red", "green"]);
    assert_eq!(sel.description, "Pick");
}

#[test]
fn multiple_variables_are_collected_in_order() {
    let metadata = parse(
        "<xbar.var>string(A=\"1\"): a</xbar.var>\n\
         <xbar.var>number(B=\"2\"): b</xbar.var>",
    );
    assert_eq!(metadata.variables.len(), 2);
    assert_eq!(metadata.variables[0].name, "A");
    assert_eq!(metadata.variables[1].name, "B");
}

#[test]
fn vars_file_roundtrip_and_defaults() {
    let dir = common::temp_dir("metadata-vars");
    let path = dir.join("p.1m.sh.vars.json");
    let variables = vec![
        parse_variable(r#"string(NAME="World"): who"#).unwrap(),
        parse_variable(r#"number(COUNT="3"): how many"#).unwrap(),
    ];
    let created = metadata::ensure_vars_file(&path, &variables).unwrap();
    assert_eq!(created, path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let map = metadata::read_vars(&path).unwrap();
    assert_eq!(map.get("NAME").unwrap().as_str(), Some("World"));

    let mut map = map;
    map.insert("EXTRA".into(), serde_json::json!({"nested": true}));
    metadata::write_vars(&path, &map).unwrap();
    let read = metadata::read_vars(&path).unwrap();
    assert_eq!(
        read.get("EXTRA").unwrap()["nested"],
        serde_json::Value::Bool(true)
    );
}

#[test]
fn variables_path_appends_to_full_name() {
    let entry = std::path::Path::new("/p/a.1m.sh");
    assert_eq!(
        metadata::variables_path(entry, None),
        std::path::Path::new("/p/a.1m.sh.vars.json")
    );
    let bundle = std::path::Path::new("/p/a.1m.swiftbar");
    assert_eq!(
        metadata::variables_path(
            std::path::Path::new("/p/a.1m.swiftbar/plugin.sh"),
            Some(bundle)
        ),
        std::path::Path::new("/p/a.1m.swiftbar.vars.json")
    );
}

/// Every metadata name works under any of the known prefixes, so a plugin
/// written for xbar, SwiftBar or trayscripter reads the same.
#[test]
fn prefixes_are_interchangeable() {
    let metadata = parse(
        "# <trayscripter.title>T</trayscripter.title>\n\
         # <trayscripter.refreshOnOpen>true</trayscripter.refreshOnOpen>\n\
         # <swiftbar.refreshDelay>45</swiftbar.refreshDelay>\n\
         # <xbar.version>1.2</xbar.version>\n",
    );
    assert_eq!(metadata.title, "T");
    assert!(metadata.refresh_on_open);
    assert_eq!(metadata.refresh_delay_secs, Some(45));
    assert_eq!(metadata.version, "1.2");
}

#[test]
fn refresh_delay_accepts_seconds_and_ignores_junk() {
    assert_eq!(
        parse("<swiftbar.refreshDelay>30</swiftbar.refreshDelay>").refresh_delay_secs,
        Some(30)
    );
    assert_eq!(
        parse("<trayscripter.refreshDelay>0</trayscripter.refreshDelay>").refresh_delay_secs,
        None
    );
    assert_eq!(
        parse("<swiftbar.refreshDelay>soon</swiftbar.refreshDelay>").refresh_delay_secs,
        None
    );
    // The documented bound: a day is accepted, anything above is ignored.
    assert_eq!(
        parse("<swiftbar.refreshDelay>86400</swiftbar.refreshDelay>").refresh_delay_secs,
        Some(86_400)
    );
    assert_eq!(
        parse("<swiftbar.refreshDelay>86401</swiftbar.refreshDelay>").refresh_delay_secs,
        None
    );
    assert_eq!(
        parse("<swiftbar.refreshDelay>18446744073709551615</swiftbar.refreshDelay>")
            .refresh_delay_secs,
        None
    );
    assert!(parse("<swiftbar.refreshOnOpen>yes</swiftbar.refreshOnOpen>").refresh_on_open);
}

#[test]
fn drop_types_are_split_into_entries() {
    let metadata = parse("<xbar.droptypes>public.png, public.file-url</xbar.droptypes>");
    assert_eq!(metadata.droptypes, ["public.png", "public.file-url"]);
    assert_eq!(metadata.drop_types, "public.png, public.file-url");
    // Spaces separate as readily as commas, and empty entries are dropped.
    let metadata = parse("<swiftbar.dropTypes> public.png  ,,  text/plain </swiftbar.dropTypes>");
    assert_eq!(metadata.droptypes, ["public.png", "text/plain"]);
    assert!(parse("").droptypes.is_empty());
}
