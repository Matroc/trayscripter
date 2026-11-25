//! The generated regions of the documentation.
//!
//! `docs/plugin-reference.md` carries the parameter and tag tables between
//! markers. They are rendered from `src/params/mod.rs`, so a parameter added to
//! the code without regenerating the file fails here instead of drifting out of
//! the documentation.

use std::path::PathBuf;

fn repository_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(name)
}

/// The body between `start` and `end` markers in `text`.
///
/// Line endings are normalised: a Windows checkout (`core.autocrlf`) has the
/// same document with `\r\n`, and the tables are compared by their text, not by
/// how git stored it.
fn region(text: &str, start: &str, end: &str) -> String {
    let open = text
        .find(start)
        .unwrap_or_else(|| panic!("{start} is missing from the file"));
    let from = open + start.len();
    let close = text[from..]
        .find(end)
        .unwrap_or_else(|| panic!("{end} is missing from the file"));
    text[from..from + close]
        .replace("\r\n", "\n")
        .trim_matches('\n')
        .to_string()
}

#[test]
fn the_reference_tables_match_the_registry() {
    let path = repository_file("docs/plugin-reference.md");
    let text = std::fs::read_to_string(&path).expect("the reference is there");

    let params = region(
        &text,
        "<!-- generated:params -->",
        "<!-- /generated:params -->",
    );
    assert_eq!(
        params,
        trayscripter::params::render::reference_table().trim_end(),
        "docs/plugin-reference.md's parameter table is stale; run `cargo run -- --dump-docs`"
    );

    let tags = region(&text, "<!-- generated:tags -->", "<!-- /generated:tags -->");
    assert_eq!(
        tags,
        trayscripter::params::render::tag_table().trim_end(),
        "docs/plugin-reference.md's tag table is stale; run `cargo run -- --dump-docs`"
    );
}

/// Every parameter the parser knows has prose somewhere in the reference: the
/// generated index is the list, and the subsections are hand-written, so a new
/// parameter must arrive with its section or be noticed here.
#[test]
fn every_parameter_is_named_in_the_reference() {
    let text = std::fs::read_to_string(repository_file("docs/plugin-reference.md"))
        .expect("the reference is there");
    let mut missing = Vec::new();
    for param in trayscripter::params::PARAMS {
        let needle = format!("`{}`", param.name);
        if !text.contains(&needle) {
            missing.push(param.name);
        }
    }
    assert!(missing.is_empty(), "not documented: {missing:?}");
}

/// The feature matrix stays hand-written (its columns are per platform
/// renderer, not per host), but coverage is checked: a parameter added to the
/// registry has to appear there, or the table silently omits it.
#[test]
fn every_parameter_is_named_in_the_feature_matrix() {
    let text = std::fs::read_to_string(repository_file("docs/feature-matrix.md"))
        .expect("the matrix is there");
    let mut missing = Vec::new();
    for param in trayscripter::params::PARAMS {
        if !trayscripter::params::render::matrix_names_parameter(&text, param.name) {
            missing.push(param.name);
        }
    }
    assert!(
        missing.is_empty(),
        "not in docs/feature-matrix.md: {missing:?}"
    );
}

#[test]
fn every_tag_is_named_in_the_reference() {
    let text = std::fs::read_to_string(repository_file("docs/plugin-reference.md"))
        .expect("the reference is there");
    let mut missing = Vec::new();
    for tag in trayscripter::params::TAGS {
        let needle = format!("<{}>", tag.name);
        if !text.contains(&needle) {
            missing.push(tag.name);
        }
    }
    assert!(missing.is_empty(), "not documented: {missing:?}");
}
