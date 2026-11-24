//! The reference tables, rendered from the registry.
//!
//! `docs/plugin-reference.md` carries them between markers, and `--dump-docs`
//! prints them; `tests/docs.rs` fails when the file and the tables disagree, so
//! a parameter cannot be added to the code without appearing in the reference.

use super::{presenters, Kind, PARAMS, TAGS};

/// The sentence a renderer set is described with.
fn honours(presenters_mask: u32) -> &'static str {
    match presenters_mask {
        presenters::ALL => "every renderer",
        mask if mask == presenters::RICH | presenters::NATIVE => "rich and native menus",
        mask if mask == presenters::RICH | presenters::TRAY | presenters::TRAY_LINUX => {
            "rich page and tray"
        }
        mask if mask == presenters::RICH => "rich only",
        _ => "some renderers",
    }
}

/// What a value is, as the reference says it.
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Text => "text",
        Kind::Bool => "true/false",
        Kind::Number => "number",
        Kind::Colour => "colour",
        Kind::Size => "pixels",
        Kind::Image => "picture",
        Kind::Enum(_) => "choice",
    }
}

/// The parameter index: one row per entry in [`PARAMS`], then the numbered
/// families, which are prefixes rather than entries.
pub fn reference_table() -> String {
    let mut out = String::new();
    out.push_str("| parameter | kind | honoured by | what it does |\n");
    out.push_str("|---|---|---|---|\n");
    for param in PARAMS {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} |\n",
            param.name,
            kind_name(param.kind),
            honours(param.presenters),
            param.doc
        ));
    }
    out.push_str(
        "| `sfcolorN` | colour | rich and native menus | A palette entry for a multicolour `sfimage=` glyph. |\n",
    );
    out.push_str(
        "| `param1`…`paramN` | text | every renderer | Passed to a `bash=`/`shell=` action in numeric order. |\n",
    );
    out
}

/// The metadata tags, for the reference's metadata section.
pub fn tag_table() -> String {
    let mut out = String::new();
    out.push_str("| tag | what it does |\n");
    out.push_str("|---|---|\n");
    for tag in TAGS {
        out.push_str(&format!("| `<{}>` | {} |\n", tag.name, tag.doc));
    }
    out
}

/// Both tables, as `--dump-docs` prints them.
pub fn all() -> String {
    format!(
        "<!-- generated:params -->\n{}<!-- /generated:params -->\n\n<!-- generated:tags -->\n{}<!-- /generated:tags -->\n",
        reference_table(),
        tag_table()
    )
}

/// Replace the region between `start` and `end` markers in `text`, and answer
/// the result. A file without the markers is left alone.
pub fn replace_region(text: &str, start: &str, end: &str, body: &str) -> String {
    let Some(open) = text.find(start) else {
        return text.to_string();
    };
    let Some(close) = text[open..].find(end).map(|offset| open + offset) else {
        return text.to_string();
    };
    format!(
        "{}{}{}{}{}",
        &text[..open + start.len()],
        "\n",
        body.trim_end(),
        "\n",
        &text[close..]
    )
}

#[cfg(test)]
mod tests {
    use super::{all, reference_table, tag_table, PARAMS, TAGS};

    #[test]
    fn every_parameter_has_a_row() {
        let table = reference_table();
        for param in PARAMS {
            assert!(
                table.contains(&format!("| `{}` |", param.name)),
                "{}",
                param.name
            );
        }
        assert!(table.contains("| `param1`…`paramN` |"));
        assert!(table.contains("| `sfcolorN` |"));
    }

    #[test]
    fn every_tag_has_a_row() {
        let table = tag_table();
        for tag in TAGS {
            assert!(
                table.contains(&format!("| `<{}>` |", tag.name)),
                "{}",
                tag.name
            );
        }
    }

    #[test]
    fn a_row_names_the_kind_and_the_renderers() {
        let table = reference_table();
        let color = table
            .lines()
            .find(|line| line.starts_with("| `color` |"))
            .expect("colour has a row");
        assert!(color.contains("| colour | every renderer |"), "{color}");
        let font = table
            .lines()
            .find(|line| line.starts_with("| `font` |"))
            .expect("font has a row");
        assert!(font.contains("| rich only |"), "{font}");
    }

    #[test]
    fn both_tables_are_marked_for_the_reference() {
        let text = all();
        assert!(text.contains("<!-- generated:params -->"));
        assert!(text.contains("<!-- generated:tags -->"));
    }
}
