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

#[test]
fn diagnostics_report_line_numbers_without_changing_the_result() {
    let out = parse_output("H | x=\"unterminated\n---\nA | length=abc");
    assert_eq!(out.header[0].title, "H");
    assert_eq!(out.body[0].line.title, "A");
    let messages: Vec<(usize, &str)> = out
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.line, diagnostic.message.as_str()))
        .collect();
    assert_eq!(
        messages,
        [
            (1, "unknown parameter \"x\"; did you mean \"md\"?"),
            (1, "unterminated quoted value for \"x\""),
            (3, "length is not an integer: abc"),
        ]
    );
    assert!(out
        .diagnostics
        .iter()
        .all(|d| d.severity == trayscripter::model::DiagnosticSeverity::Warning));
}

#[test]
fn diagnostics_flag_missing_equals_and_empty_keys() {
    let out = parse_output("A | flag\n---\nB | =x");
    let messages: Vec<(usize, &str)> = out
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.line, diagnostic.message.as_str()))
        .collect();
    assert_eq!(
        messages,
        [
            (1, "parameter \"flag\" has no '='"),
            (3, "empty parameter key"),
        ]
    );
    assert_eq!(out.header[0].title, "A");
    assert_eq!(out.body[0].line.title, "B");
}

#[test]
fn valid_output_has_no_diagnostics() {
    let out = parse_output("H | color=red\n---\nA | bash=/bin/true\n-- B");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

#[test]
fn negative_length_is_reported() {
    let out = parse_output("H | length=-3");
    assert_eq!(
        out.diagnostics[0].message,
        "length must not be negative: -3"
    );
    assert_eq!(out.header[0].title, "H");
}

#[test]
fn body_indentation_jumps_are_reported() {
    let out = parse_output("H\n---\nA\n---- B");
    assert_eq!(out.diagnostics.len(), 1);
    assert_eq!(out.diagnostics[0].line, 4);
    assert_eq!(
        out.diagnostics[0].message,
        "body indentation jumps from level 0 to 2"
    );
    assert_eq!(out.body[0].children[0].line.title, "B");
}

#[test]
fn header_only_output_is_valid() {
    let out = parse_output("H\nSecond");
    assert!(out.diagnostics.is_empty());
    assert_eq!(out.header.len(), 2);
}

/// Regression: the snapshot's inline-symbol budget is global, so a plugin
/// printing thousands of symbol tokens cannot inflate every poll.
#[test]
fn many_symbol_tokens_stay_parseable() {
    let line = ":gear:".repeat(5_000);
    let out = parse_output(&line);
    assert_eq!(out.header.len(), 1);
    assert!(
        out.header[0].inline.len() > 1_000,
        "the parser keeps every resolved token: {}",
        out.header[0].inline.len()
    );
}

#[test]
fn ansi_colours_become_styled_spans() {
    use trayscripter::model::Span;

    let out = parse_output("\u{1b}[31mred\u{1b}[0m plain | ansi=true");
    let line = &out.header[0];
    assert_eq!(line.title, "red plain");
    assert_eq!(line.spans.len(), 2, "{:?}", line.spans);
    assert!(
        matches!(
            &line.spans[0],
            Span::Text {
                text,
                color: Some(color),
                ..
            } if text == "red" && color == "#cd0000"
        ),
        "{:?}",
        line.spans
    );
    assert!(
        matches!(
            &line.spans[1],
            Span::Text {
                text,
                color: None,
                ..
            } if text == " plain"
        ),
        "{:?}",
        line.spans
    );

    let truecolor = parse_output("\u{1b}[38;2;1;2;3mrgb\u{1b}[0m | ansi=true");
    assert!(
        matches!(
            &truecolor.header[0].spans[0],
            Span::Text { color: Some(color), .. } if color == "#010203"
        ),
        "{:?}",
        truecolor.header[0].spans
    );

    let cube = parse_output("\u{1b}[38;5;196mred\u{1b}[0m | ansi=true");
    assert!(
        matches!(
            &cube.header[0].spans[0],
            Span::Text { color: Some(color), .. } if color == "#ff0000"
        ),
        "{:?}",
        cube.header[0].spans
    );
}

#[test]
fn markdown_emphasis_becomes_a_bold_span() {
    use trayscripter::model::Span;

    let out = parse_output("**Hi** :sun.max: there | md=true");
    let line = &out.header[0];
    assert_eq!(line.icon.as_deref(), Some("sun"));
    assert_eq!(line.title, "Hi  there");
    assert!(line.inline.is_empty(), "{:?}", line.inline);
    assert!(
        matches!(
            &line.spans[0],
            Span::Text { text, bold: true, .. } if text == "Hi"
        ),
        "{:?}",
        line.spans
    );
    assert!(
        matches!(&line.spans.last(), Some(Span::Text { bold: false, .. })),
        "emphasis ends at the closing marker: {:?}",
        line.spans
    );
}

#[test]
fn inline_symbols_are_spans_with_flattened_offsets() {
    use trayscripter::model::Span;

    let out = parse_output("a :bell: :gear: b");
    let line = &out.header[0];
    assert_eq!(line.icon.as_deref(), Some("bell"));
    assert_eq!(line.title, "a   b");
    assert_eq!(line.inline.len(), 1);
    assert_eq!(line.inline[0].index, 3);
    assert!(
        matches!(
            &line.spans[1],
            Span::Symbol { name, filled: false } if name == "gear"
        ),
        "{:?}",
        line.spans
    );
}

#[test]
fn truncation_keeps_spans_and_tooltips_the_full_text() {
    let out = parse_output("a :bell: :gear: bcdef | length=4");
    let line = &out.header[0];
    assert_eq!(line.title, "a   \u{2026}");
    assert_eq!(line.params.get("tooltip"), Some("a   bcdef"));
    assert_eq!(line.inline.len(), 1);
    assert_eq!(line.inline[0].index, 3);
}

/// Render hints are plugin output, so a malformed one is a diagnostic, not a
/// log line raised when a menu is built.
#[test]
fn render_hints_are_diagnostics() {
    let output = trayscripter::parse::parse_output(
        "H\n---\nRow | sfconfig=!!! bash=/bin/true\nBad | sfvalue=soon bash=/bin/true",
    );
    let messages: Vec<&str> = output
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("sfconfig:")),
        "{messages:?}"
    );
    assert!(
        messages
            .iter()
            .any(|message| message.starts_with("sfvalue is not a number")),
        "{messages:?}"
    );

    // A well-formed payload and a numeric sfvalue say nothing.
    let clean = trayscripter::parse::parse_output(
        "H\n---\nRow | sfconfig=eyJjb2xvcnMiOlsiI2ZmMDAwMCJdfQ== sfvalue=0.4",
    );
    assert!(clean.diagnostics.is_empty(), "{:?}", clean.diagnostics);
}
