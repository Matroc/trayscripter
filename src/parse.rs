use anstyle_parse::{Parser, Perform};

use crate::model::{
    Diagnostic, DiagnosticSeverity, InlineSymbol, Item, MenuLine, Output, Params, Span,
};

fn warning(line: usize, message: impl Into<String>) -> Diagnostic {
    Diagnostic {
        line,
        severity: DiagnosticSeverity::Warning,
        message: message.into(),
    }
}

/// Parse a plugin's stdout into header lines and a body tree.
pub fn parse_output(raw: &str) -> Output {
    let normalized = raw.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();

    let split = lines.iter().position(|line| line.trim() == "---");
    let (header_lines, body_lines) = match split {
        Some(index) => (&lines[..index], &lines[index + 1..]),
        None => (&lines[..], &[][..]),
    };

    let mut diagnostics = Vec::new();
    let mut header = Vec::new();
    for (offset, line) in header_lines.iter().enumerate() {
        let (parsed, line_diagnostics) = parse_line_with_diagnostics(line, offset + 1);
        diagnostics.extend(line_diagnostics);
        if parsed.is_empty() {
            continue;
        }
        header.push(parsed);
    }

    let mut body = Vec::new();
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut suppressed: Option<usize> = None;
    let mut previous_level = 0usize;

    for (offset, line) in body_lines.iter().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let line_number = split.map_or(offset + 1, |index| index + 2 + offset);
        let (level, mut menu_line, separator, mut line_diagnostics) =
            parse_body_line_with_diagnostics(line, line_number);
        if level > previous_level + 1 {
            line_diagnostics.push(warning(
                line_number,
                format!("body indentation jumps from level {previous_level} to {level}"),
            ));
        }
        previous_level = level;
        diagnostics.extend(line_diagnostics);
        if let Some(suppressed_level) = suppressed {
            if level > suppressed_level {
                continue;
            }
            suppressed = None;
        }
        if let Some(last) = stack.last() {
            if last.0 >= level {
                while stack.last().is_some_and(|(l, _)| *l >= level) {
                    stack.pop();
                }
            }
        }
        if !separator && !menu_line.params.bool("dropdown", true) {
            suppressed = Some(level);
            continue;
        }
        let item = Item {
            line: std::mem::replace(&mut menu_line, MenuLine::plain("")),
            children: Vec::new(),
            separator,
        };
        let path = if let Some((_, parent_path)) = stack.last() {
            let mut path = parent_path.clone();
            let parent = node_at_mut(&mut body, parent_path).expect("parent path is valid");
            path.push(parent.children.len());
            parent.children.push(item);
            path
        } else {
            body.push(item);
            vec![body.len() - 1]
        };
        if !separator {
            stack.push((level, path));
        }
    }

    Output {
        header,
        body,
        diagnostics,
    }
}

fn node_at_mut<'a>(nodes: &'a mut [Item], path: &[usize]) -> Option<&'a mut Item> {
    let (first, rest) = path.split_first()?;
    let node = nodes.get_mut(*first)?;
    if rest.is_empty() {
        Some(node)
    } else {
        node_at_mut(&mut node.children, rest)
    }
}

fn parse_body_line_with_diagnostics(
    line: &str,
    line_number: usize,
) -> (usize, MenuLine, bool, Vec<Diagnostic>) {
    if line.trim() == "---" {
        return (0, MenuLine::plain(""), true, Vec::new());
    }
    let mut rest = line;
    let mut level = 0;
    while let Some(stripped) = rest.strip_prefix("--") {
        level += 1;
        rest = stripped;
    }
    let separator = rest.trim() == "---";
    let (parsed, diagnostics) = if separator {
        (MenuLine::plain(""), Vec::new())
    } else {
        parse_line_with_diagnostics(rest, line_number)
    };
    (level, parsed, separator, diagnostics)
}

/// Parse one line (header or body, after `--` stripping).
pub fn parse_line(line: &str) -> MenuLine {
    parse_line_with_diagnostics(line, 1).0
}

fn parse_line_with_diagnostics(line: &str, line_number: usize) -> (MenuLine, Vec<Diagnostic>) {
    let (title, params, mut diagnostics) = match line.split_once('|') {
        Some((title, rest)) => {
            let (params, diagnostics) = parse_params_with_diagnostics(rest, line_number);
            (title, params, diagnostics)
        }
        None => (line, Params::new(), Vec::new()),
    };
    if let Some(value) = params.get("length") {
        match value.trim().parse::<i64>() {
            Ok(length) if length < 0 => diagnostics.push(warning(
                line_number,
                format!("length must not be negative: {value}"),
            )),
            Ok(_) => {}
            Err(_) => diagnostics.push(warning(
                line_number,
                format!("length is not an integer: {value}"),
            )),
        }
    }
    // Render hints are still plugin output: a value this renderer cannot use is
    // reported here, where every diagnostic lives, instead of in the plugin log
    // at menu-build time.
    if let Some(value) = params.get("sfconfig") {
        if let Err(e) = validate_sfconfig(value) {
            diagnostics.push(warning(line_number, format!("sfconfig: {e}")));
        }
    }
    if let Some(value) = params.get("sfvalue") {
        if !value.trim().parse::<f32>().is_ok_and(f32::is_finite) {
            diagnostics.push(warning(
                line_number,
                format!("sfvalue is not a number: {value}"),
            ));
        }
    }
    if let Some(value) = params.get("sfimage") {
        if crate::icons::sf_symbol(value).is_none() {
            diagnostics.push(warning(
                line_number,
                format!("sfimage: {value:?} has no glyph"),
            ));
        }
    }
    // A picture box needs both edges, and each is a whole number of pixels.
    let pixel_count = |key: &str| -> Option<bool> {
        let value = params.get(key)?;
        let valid = value
            .trim()
            .parse::<f32>()
            .is_ok_and(|px| px.is_finite() && (1.0..=1024.0).contains(&px));
        Some(valid)
    };
    match (pixel_count("width"), pixel_count("height")) {
        (Some(_), None) | (None, Some(_)) => diagnostics.push(warning(
            line_number,
            "width and height size an image together",
        )),
        (width, height) => {
            for (key, valid) in [("width", width), ("height", height)] {
                if valid == Some(false) {
                    diagnostics.push(warning(
                        line_number,
                        format!("{key} is not a pixel count from 1 to 1024"),
                    ));
                }
            }
        }
    }
    if let Some(value) = params.get("sfsize") {
        if !value
            .trim()
            .parse::<f32>()
            .is_ok_and(|px| px.is_finite() && px > 0.0)
        {
            diagnostics.push(warning(
                line_number,
                "sfsize is not a positive number of pixels".to_string(),
            ));
        }
    }
    (render_line(title, params), diagnostics)
}

/// Check an `sfconfig` payload without interpreting it: base64 over a JSON
/// object. The colours and the scale inside are the renderer's business.
fn validate_sfconfig(value: &str) -> Result<(), String> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(value.trim())
        .map_err(|e| format!("cannot decode base64: {e}"))?;
    serde_json::from_slice::<serde_json::Value>(&raw)
        .map(|_| ())
        .map_err(|e| format!("cannot parse JSON: {e}"))
}

pub fn parse_params(input: &str) -> Params {
    parse_params_with_diagnostics(input, 1).0
}

fn parse_params_with_diagnostics(input: &str, line_number: usize) -> (Params, Vec<Diagnostic>) {
    let chars: Vec<char> = input.chars().collect();
    let mut params = Params::new();
    let mut diagnostics = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let key_start = i;
        let mut key_end = chars.len();
        let mut equals = None;
        while i < chars.len() {
            match chars[i] {
                '=' => {
                    key_end = i;
                    equals = Some(i);
                    break;
                }
                ' ' | '\t' => {
                    let mut j = i;
                    while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                        j += 1;
                    }
                    key_end = i;
                    if j < chars.len() && chars[j] == '=' {
                        equals = Some(j);
                    }
                    break;
                }
                _ => i += 1,
            }
        }
        let key: String = chars[key_start..key_end.min(chars.len())].iter().collect();
        let key = key.trim().to_string();
        let Some(equals) = equals else {
            if !key.is_empty() {
                diagnostics.push(warning(
                    line_number,
                    format!("parameter {key:?} has no '='"),
                ));
            }
            break;
        };
        if key.is_empty() {
            diagnostics.push(warning(line_number, "empty parameter key"));
            break;
        }
        let key = key.to_ascii_lowercase();
        // SwiftBar compatibility: the key stays in the line, and the reader is
        // told it is not one this program acts on.
        if !crate::params::known(&key) {
            let message = match crate::params::suggestion(&key) {
                Some(hint) => format!("unknown parameter {key:?}; did you mean {hint:?}?"),
                None => format!("unknown parameter {key:?}"),
            };
            diagnostics.push(warning(line_number, message));
        }
        i = equals + 1;
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        let mut value = String::new();
        if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
            let quote = chars[i];
            i += 1;
            let mut terminated = false;
            while i < chars.len() {
                let c = chars[i];
                if c == '\\' && i + 1 < chars.len() {
                    value.push(c);
                    value.push(chars[i + 1]);
                    i += 2;
                    continue;
                }
                if c == quote {
                    i += 1;
                    terminated = true;
                    break;
                }
                value.push(c);
                i += 1;
            }
            if !terminated {
                diagnostics.push(warning(
                    line_number,
                    format!("unterminated quoted value for {key:?}"),
                ));
            }
        } else {
            while i < chars.len() && chars[i] != ' ' && chars[i] != '\t' {
                value.push(chars[i]);
                i += 1;
            }
        }
        params.insert(key, value);
    }
    (params, diagnostics)
}

fn render_line(title: &str, mut params: Params) -> MenuLine {
    let (icon, mut spans) = render_spans(title, &params);
    if let Some(length) = params.int("length") {
        if length >= 0 {
            truncate_spans(&mut spans, length as usize, &mut params);
        }
    }
    let icon_filled = icon.as_ref().is_some_and(|(_, filled)| *filled);
    MenuLine {
        title: span_text(&spans),
        icon: icon.map(|(name, _)| name),
        icon_filled,
        inline: span_inline(&spans),
        spans,
        params,
    }
}

/// Styled spans for one line: ANSI colours, markdown emphasis, `:symbol:`
/// tokens and emoji. The first resolvable symbol becomes the line icon and is
/// removed from the spans.
fn render_spans(input: &str, params: &Params) -> (Option<(String, bool)>, Vec<Span>) {
    let mut spans = if params.bool("ansi", false) {
        ansi_spans(input)
    } else {
        vec![Span::text(input)]
    };
    if params.bool("md", false) {
        spans = spans.into_iter().flat_map(markdown_spans).collect();
    }
    let mut icon = None;
    if params.bool("symbolize", true) {
        let (resolved, next) = symbolize_spans(spans);
        icon = resolved;
        spans = next;
    }
    if params.bool("emojize", true) {
        spans = emojize_spans(spans);
    }
    spans = merge_spans(spans);
    if params.bool("trim", true) {
        trim_spans(&mut spans);
    }
    spans.retain(|span| !matches!(span, Span::Text { text, .. } if text.is_empty()));
    (icon, spans)
}

/// The flattened text of a span list, as the native menu shows it.
pub(crate) fn span_text(spans: &[Span]) -> String {
    let mut text = String::new();
    for span in spans {
        if let Span::Text { text: body, .. } = span {
            text.push_str(body);
        }
    }
    text
}

/// Inline symbols of a span list; `index` is the flattened character offset.
fn span_inline(spans: &[Span]) -> Vec<InlineSymbol> {
    let mut inline = Vec::new();
    let mut offset = 0;
    for span in spans {
        match span {
            Span::Text { text, .. } => offset += text.chars().count(),
            Span::Symbol { name, filled } => inline.push(InlineSymbol {
                index: offset,
                icon: name.clone(),
                filled: *filled,
            }),
        }
    }
    inline
}

/// Join neighbouring text runs that share their styling, so a line renders as
/// the fewest spans that describe it.
fn merge_spans(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        if let Some(last) = out.last_mut() {
            if merge_text(last, &span) {
                continue;
            }
        }
        out.push(span);
    }
    out
}

fn merge_text(last: &mut Span, span: &Span) -> bool {
    let (
        Span::Text {
            text: previous,
            color: previous_color,
            bold: previous_bold,
            italic: previous_italic,
            underline: previous_underline,
            code: previous_code,
        },
        Span::Text {
            text,
            color,
            bold,
            italic,
            underline,
            code,
        },
    ) = (last, span)
    else {
        return false;
    };
    if previous_color != color
        || previous_bold != bold
        || previous_italic != italic
        || previous_underline != underline
        || previous_code != code
    {
        return false;
    }
    previous.push_str(text);
    true
}

/// Trim leading whitespace of the flattened text and trailing whitespace of it,
/// so the result matches a plain `trim()` on the plain title.
///
/// A symbol contributes no characters, so the walk continues past symbols and
/// past runs that were only whitespace, exactly as the character-level `trim()`
/// did before the text was split into runs.
fn trim_spans(spans: &mut [Span]) {
    for span in spans.iter_mut() {
        let Span::Text { text, .. } = span else {
            continue;
        };
        let trimmed = text.trim_start();
        let emptied = trimmed.is_empty();
        *text = trimmed.to_string();
        if !emptied {
            break;
        }
    }
    for span in spans.iter_mut().rev() {
        let Span::Text { text, .. } = span else {
            continue;
        };
        let trimmed = text.trim_end();
        let emptied = trimmed.is_empty();
        *text = trimmed.to_string();
        if !emptied {
            break;
        }
    }
}

/// Keep `length` text characters, then append an ellipsis. A symbol consumes no
/// character, as in the native menu, and a symbol at or past the cut is dropped.
fn truncate_spans(spans: &mut Vec<Span>, length: usize, params: &mut Params) {
    let total: usize = spans.iter().map(Span::chars).sum();
    if total <= length {
        return;
    }
    let full = span_text(spans);
    if params.get("tooltip").is_none() {
        params.insert("tooltip", full);
    }
    let mut kept: Vec<Span> = Vec::new();
    let mut remaining = length;
    let mut cut = false;
    for span in spans.drain(..) {
        if cut {
            continue;
        }
        match span {
            Span::Symbol { .. } if remaining == 0 => cut = true,
            Span::Symbol { .. } => kept.push(span),
            Span::Text {
                text,
                color,
                bold,
                italic,
                underline,
                code,
            } => {
                let available = text.chars().count();
                if available <= remaining {
                    remaining -= available;
                    kept.push(Span::Text {
                        text,
                        color,
                        bold,
                        italic,
                        underline,
                        code,
                    });
                    continue;
                }
                let clipped: String = text.chars().take(remaining).collect();
                remaining = 0;
                cut = true;
                if !clipped.is_empty() {
                    kept.push(Span::Text {
                        text: clipped,
                        color,
                        bold,
                        italic,
                        underline,
                        code,
                    });
                }
            }
        }
    }
    match kept.last_mut() {
        Some(Span::Text { text, .. }) => text.push('\u{2026}'),
        _ => kept.push(Span::text("\u{2026}")),
    }
    *spans = kept;
}

/// SGR state carried across one ANSI run.
#[derive(Debug, Clone, Default, PartialEq)]
struct AnsiStyle {
    color: Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
}

struct AnsiSpans {
    spans: Vec<Span>,
    style: AnsiStyle,
    buffer: String,
}

impl AnsiSpans {
    fn flush(&mut self) {
        if self.buffer.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.buffer);
        self.spans.push(Span::Text {
            text,
            color: self.style.color.clone(),
            bold: self.style.bold,
            italic: self.style.italic,
            underline: self.style.underline,
            code: false,
        });
    }

    fn apply_sgr(&mut self, params: &anstyle_parse::Params) {
        // The text printed so far carries the style that is about to change.
        self.flush();
        let groups: Vec<&[u16]> = params.iter().collect();
        let mut index = 0;
        while index < groups.len() {
            let group = groups[index];
            index += 1;
            let Some(&code) = group.first() else {
                continue;
            };
            match code {
                0 => self.style = AnsiStyle::default(),
                1 => self.style.bold = true,
                3 => self.style.italic = true,
                4 => self.style.underline = true,
                22 => self.style.bold = false,
                23 => self.style.italic = false,
                24 => self.style.underline = false,
                30..=37 => self.style.color = palette_color(code - 30),
                90..=97 => self.style.color = palette_color(code - 90 + 8),
                39 => self.style.color = None,
                38 => {
                    // `38;5;n` and `38;2;r;g;b` arrive as separate parameters,
                    // the colon form as one group with subparameters.
                    let sub: Vec<u16> = if group.len() > 1 {
                        group[1..].to_vec()
                    } else {
                        let mut sub = Vec::new();
                        let need = match groups.get(index).and_then(|g| g.first()) {
                            Some(5) => 2,
                            Some(2) => 4,
                            _ => 0,
                        };
                        while sub.len() < need && index < groups.len() {
                            if let Some(&value) = groups[index].first() {
                                sub.push(value);
                            }
                            index += 1;
                        }
                        sub
                    };
                    self.style.color = extended_color(&sub);
                }
                _ => {}
            }
        }
    }
}

impl Perform for AnsiSpans {
    fn print(&mut self, c: char) {
        self.buffer.push(c);
    }

    fn csi_dispatch(
        &mut self,
        params: &anstyle_parse::Params,
        intermediates: &[u8],
        ignore: bool,
        action: u8,
    ) {
        if action != b'm' || ignore || !intermediates.is_empty() {
            return;
        }
        self.apply_sgr(params);
    }
}

fn ansi_spans(input: &str) -> Vec<Span> {
    let mut performer = AnsiSpans {
        spans: Vec::new(),
        style: AnsiStyle::default(),
        buffer: String::new(),
    };
    let mut parser = Parser::<anstyle_parse::DefaultCharAccumulator>::new();
    for byte in input.bytes() {
        parser.advance(&mut performer, byte);
    }
    performer.flush();
    performer.spans
}

/// `[5, n]` or `[2, r, g, b]`, the parameters that follow `38`.
fn extended_color(sub: &[u16]) -> Option<String> {
    match sub {
        [5, index] => palette_color(*index),
        [2, r, g, b] => Some(rgb(*r, *g, *b)),
        _ => None,
    }
}

fn rgb(r: u16, g: u16, b: u16) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        r.min(255) as u8,
        g.min(255) as u8,
        b.min(255) as u8
    )
}

/// The xterm 256-colour palette: 16 named colours, a 6×6×6 cube and a grey
/// ramp.
fn palette_color(index: u16) -> Option<String> {
    const NAMED: [(u8, u8, u8); 16] = [
        (0x00, 0x00, 0x00),
        (0xcd, 0x00, 0x00),
        (0x00, 0xcd, 0x00),
        (0xcd, 0xcd, 0x00),
        (0x00, 0x00, 0xee),
        (0xcd, 0x00, 0xcd),
        (0x00, 0xcd, 0xcd),
        (0xe5, 0xe5, 0xe5),
        (0x7f, 0x7f, 0x7f),
        (0xff, 0x00, 0x00),
        (0x00, 0xff, 0x00),
        (0xff, 0xff, 0x00),
        (0x5c, 0x5c, 0xff),
        (0xff, 0x00, 0xff),
        (0x00, 0xff, 0xff),
        (0xff, 0xff, 0xff),
    ];
    const LEVELS: [u16; 6] = [0, 95, 135, 175, 215, 255];
    match index {
        0..=15 => {
            let (r, g, b) = NAMED[index as usize];
            Some(rgb(r as u16, g as u16, b as u16))
        }
        16..=231 => {
            let cube = index - 16;
            Some(rgb(
                LEVELS[(cube / 36) as usize],
                LEVELS[((cube % 36) / 6) as usize],
                LEVELS[(cube % 6) as usize],
            ))
        }
        232..=255 => {
            let grey = 8 + 10 * (index - 232);
            Some(rgb(grey, grey, grey))
        }
        _ => None,
    }
}

/// Whether a closing `marker` for an emphasis run is ahead.
///
/// A closer must follow text (not a space) and, for `_`, must not be inside a
/// word. Markers without one are kept as text rather than dropped.
fn has_closer(chars: &[char], from: usize, marker: char, doubled: bool) -> bool {
    let mut position = from;
    while position < chars.len() {
        // A single marker is not closed by half of a doubled one, or the `*`
        // in `2 * 3 and 2 ** 3` would pair with the second character of `**`.
        let paired = chars.get(position + 1) == Some(&marker)
            || (position > 0 && chars[position - 1] == marker);
        let found = chars[position] == marker
            && position > 0
            && !chars[position - 1].is_whitespace()
            && (doubled || !paired)
            && (marker != '_' || !chars.get(position + 1).is_some_and(|c| c.is_alphanumeric()));
        if found && (!doubled || chars.get(position + 1) == Some(&marker)) {
            return true;
        }
        position += 1;
    }
    false
}

/// Markdown emphasis inside one text run: `**bold**`, `*italic*`, `_italic_` and
/// `` `code` ``. A marker without a closer in the same run is text, not a deletion.
fn markdown_spans(span: Span) -> Vec<Span> {
    let (text, color, was_code, base_bold, base_italic, base_underline) = match span {
        Span::Text {
            text,
            color,
            code,
            bold,
            italic,
            underline,
        } => (text, color, code, bold, italic, underline),
        other => return vec![other],
    };
    let mut spans = Vec::new();
    if was_code {
        spans.push(Span::Text {
            text,
            color,
            bold: base_bold,
            italic: base_italic,
            underline: base_underline,
            code: true,
        });
        return spans;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut buffer = String::new();
    let mut bold = false;
    let mut italic = false;
    let mut in_code = false;
    let mut index = 0;
    // Four identical calls with four consecutive booleans; a swapped pair would
    // compile, so the call is written once.
    macro_rules! flush {
        () => {
            flush_text(
                &mut spans,
                &mut buffer,
                &color,
                bold || base_bold,
                italic || base_italic,
                base_underline,
                in_code,
            )
        };
    }
    while index < chars.len() {
        let c = chars[index];
        if in_code {
            if c == '`' {
                in_code = false;
            } else {
                buffer.push(c);
            }
            index += 1;
            continue;
        }
        if c == '`' {
            flush!();
            in_code = !in_code && chars[index + 1..].contains(&'`');
            index += 1;
            continue;
        }
        if c == '*' || c == '_' {
            if c == '*' && chars.get(index + 1) == Some(&'*') {
                if bold || has_closer(&chars, index + 2, '*', true) {
                    flush!();
                    bold = !bold;
                } else {
                    // `2 ** 3`: no partner, so the characters are text.
                    buffer.push_str("**");
                }
                index += 2;
                continue;
            }
            // An underscore inside a word is part of the word: `plugin_name`
            // must not turn `name` italic.
            let intraword = c == '_' && index > 0 && chars[index - 1].is_alphanumeric();
            if italic {
                // Any marker closes the run; the intraword rule governs only
                // where one may start, or `_ital_` could never end.
                flush!();
                italic = false;
                index += 1;
                continue;
            }
            if !intraword && has_closer(&chars, index + 1, c, false) {
                flush!();
                italic = true;
                index += 1;
                continue;
            }
            buffer.push(c);
            index += 1;
            continue;
        }
        buffer.push(c);
        index += 1;
    }
    flush!();
    spans
}

#[allow(clippy::too_many_arguments)]
fn flush_text(
    spans: &mut Vec<Span>,
    buffer: &mut String,
    color: &Option<String>,
    bold: bool,
    italic: bool,
    underline: bool,
    code: bool,
) {
    if buffer.is_empty() {
        return;
    }
    spans.push(Span::Text {
        text: std::mem::take(buffer),
        color: color.clone(),
        bold,
        italic,
        underline,
        code,
    });
}

fn symbol_tokens(input: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<(usize, char)> = input.char_indices().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].1 != ':' {
            i += 1;
            continue;
        }
        let start = chars[i].0;
        let mut j = i + 1;
        while j < chars.len()
            && chars[j].1 != ':'
            && !chars[j].1.is_whitespace()
            && chars[j].1 != '\u{2026}'
        {
            j += 1;
        }
        if j < chars.len() && chars[j].1 == ':' && j > i + 1 {
            let name: String = chars[i + 1..j].iter().map(|(_, c)| *c).collect();
            let end = chars[j].0 + chars[j].1.len_utf8();
            tokens.push((start, end, name));
            i = j + 1;
        } else {
            i += 1;
        }
    }
    tokens
}

fn symbolize_spans(spans: Vec<Span>) -> (Option<(String, bool)>, Vec<Span>) {
    let mut out = Vec::with_capacity(spans.len());
    let mut icon: Option<(String, bool)> = None;
    for span in spans {
        let Span::Text { text, .. } = &span else {
            out.push(span);
            continue;
        };
        let tokens = symbol_tokens(text);
        if tokens.is_empty() {
            out.push(span);
            continue;
        }
        let mut last = 0;
        for (start, end, name) in tokens {
            if let Some(resolved) = crate::icons::resolve(&name) {
                if start > last {
                    let piece: String = text[last..start].to_string();
                    out.push(restyle(&span, piece));
                }
                let resolved_name = resolved.icon.to_string();
                if icon.is_none() {
                    icon = Some((resolved_name, resolved.filled));
                } else {
                    out.push(Span::Symbol {
                        name: resolved_name,
                        filled: resolved.filled,
                    });
                }
            } else {
                // An unresolved token stays part of the surrounding text, even
                // when it starts the run.
                let mut piece: String = text[last..start].to_string();
                piece.push_str(&text[start..end]);
                out.push(restyle(&span, piece));
            }
            last = end;
        }
        if last < text.len() {
            let piece: String = text[last..].to_string();
            out.push(restyle(&span, piece));
        }
    }
    (icon, out)
}

/// A copy of `span`'s styling with new text.
fn restyle(span: &Span, text: String) -> Span {
    match span {
        Span::Text {
            color,
            bold,
            italic,
            underline,
            code,
            ..
        } => Span::Text {
            text,
            color: color.clone(),
            bold: *bold,
            italic: *italic,
            underline: *underline,
            code: *code,
        },
        Span::Symbol { .. } => Span::text(text),
    }
}

fn emojize_spans(spans: Vec<Span>) -> Vec<Span> {
    let mut out = Vec::with_capacity(spans.len());
    for span in spans {
        let Span::Text { text, .. } = &span else {
            out.push(span);
            continue;
        };
        let tokens = symbol_tokens(text);
        if tokens.is_empty() {
            out.push(span);
            continue;
        }
        let mut rendered = String::with_capacity(text.len());
        let mut last = 0;
        for (start, end, name) in tokens {
            rendered.push_str(&text[last..start]);
            match emojis::get_by_shortcode(&name) {
                Some(emoji) => rendered.push_str(emoji.as_str()),
                None => rendered.push_str(&text[start..end]),
            }
            last = end;
        }
        rendered.push_str(&text[last..]);
        out.push(restyle(&span, rendered));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_header_and_body() {
        let out = parse_output("A | x=1\nB\n---\nC\n-- D\n---- E\n");
        assert_eq!(out.header.len(), 2);
        assert_eq!(out.body.len(), 1);
        assert_eq!(out.body[0].children[0].children[0].line.title, "E");
    }

    #[test]
    fn crlf_and_trailing_newline() {
        let out = parse_output("A\r\n---\r\nB\r\n");
        assert_eq!(out.header[0].title, "A");
        assert_eq!(out.body[0].line.title, "B");
    }

    #[test]
    fn dropdown_false_removes_subtree() {
        let out = parse_output("---\nA | dropdown=false\n-- B\nC");
        assert_eq!(out.body.len(), 1);
        assert_eq!(out.body[0].line.title, "C");
    }

    #[test]
    fn empty_header_line_is_dropped_unless_params() {
        let out = parse_output("\n | x=1\n---");
        assert_eq!(out.header.len(), 1);
        assert_eq!(out.header[0].params.get("x"), Some("1"));
    }

    #[test]
    fn length_truncates_and_sets_tooltip() {
        let out = parse_output("seven chars | length=5");
        assert_eq!(out.header[0].title, "seven\u{2026}");
        assert_eq!(out.header[0].params.get("tooltip"), Some("seven chars"));
    }

    #[test]
    fn a_leading_emoji_shortcode_survives() {
        let out = parse_output(":smile: hi");
        assert_eq!(out.header[0].title, "😄 hi");
        assert_eq!(out.header[0].icon, None);
    }

    #[test]
    fn a_leading_unknown_shortcode_is_kept() {
        let out = parse_output(":nope: x");
        assert_eq!(out.header[0].title, ":nope: x");
    }

    #[test]
    fn markdown_keeps_the_ansi_emphasis() {
        let out = parse_output("**bold** and *italic* | md=true ansi=true");
        let spans = &out.header[0].spans;
        assert!(spans
            .iter()
            .any(|span| matches!(span, Span::Text { text, bold: true, .. } if text == "bold")));
        assert!(spans
            .iter()
            .any(|span| matches!(span, Span::Text { text, italic: true, .. } if text == "italic")));
    }

    /// A marker with no partner is text, not a deletion: `2 * 3` is a
    /// multiplication, and the reference promises the marker stays visible.
    #[test]
    fn unmatched_markers_stay_in_the_text() {
        let out = parse_output("2 * 3 and 2 ** 3 | md=true");
        let title: String = out.header[0]
            .spans
            .iter()
            .map(|span| match span {
                Span::Text { text, .. } => text.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(title, "2 * 3 and 2 ** 3");
    }

    /// `_italic_` is documented, and an underscore inside a word is not a
    /// marker: `plugin_name` is a name.
    #[test]
    fn an_underscore_italicises_only_between_words() {
        let out = parse_output("_ital_ and plugin_name | md=true");
        assert!(out.header[0].spans.iter().any(|span| matches!(
            span,
            Span::Text { text, italic: true, .. } if text == "ital"
        )));
        let title: String = out.header[0]
            .spans
            .iter()
            .map(|span| match span {
                Span::Text { text, italic, .. } if !italic => text.as_str(),
                _ => "",
            })
            .collect();
        assert!(title.contains("plugin_name"), "{title}");
    }

    #[test]
    fn trimming_walks_across_symbols() {
        let out = parse_output(":bell: :gear: y");
        assert_eq!(out.header[0].icon.as_deref(), Some("bell"));
        assert_eq!(out.header[0].title, "y");
    }

    #[test]
    fn separator_inside_submenu() {
        let out = parse_output("---\nA\n-- ---\n-- B\n---\nC");
        assert!(out.body[0].children[0].separator);
        assert_eq!(out.body[0].children[1].line.title, "B");
        assert!(out.body[1].separator);
        assert_eq!(out.body[2].line.title, "C");
    }

    #[test]
    fn leading_symbol_becomes_icon() {
        let out = parse_output(":arrow.up.circle.fill: hi");
        assert_eq!(out.header[0].icon.as_deref(), Some("arrow-circle-up"));
        assert_eq!(out.header[0].title, "hi");
    }
}
