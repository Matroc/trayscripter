use anstyle_parse::{Parser, Perform};

use crate::model::{InlineSymbol, Item, MenuLine, Output, Params};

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

    let mut header = Vec::new();
    for line in header_lines {
        let parsed = parse_line(line);
        if parsed.is_empty() {
            continue;
        }
        header.push(parsed);
    }

    let mut body = Vec::new();
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut suppressed: Option<usize> = None;

    for line in body_lines {
        if line.trim().is_empty() {
            continue;
        }
        let (level, mut menu_line, separator) = parse_body_line(line);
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

    Output { header, body }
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

fn parse_body_line(line: &str) -> (usize, MenuLine, bool) {
    if line.trim() == "---" {
        return (0, MenuLine::plain(""), true);
    }
    let mut rest = line;
    let mut level = 0;
    while let Some(stripped) = rest.strip_prefix("--") {
        level += 1;
        rest = stripped;
    }
    let separator = rest.trim() == "---";
    let parsed = if separator {
        MenuLine::plain("")
    } else {
        parse_line(rest)
    };
    (level, parsed, separator)
}

/// Parse one line (header or body, after `--` stripping).
pub fn parse_line(line: &str) -> MenuLine {
    let (title, params) = match line.split_once('|') {
        Some((title, rest)) => (title, parse_params(rest)),
        None => (line, Params::new()),
    };
    render_line(title, params)
}

pub fn parse_params(input: &str) -> Params {
    let chars: Vec<char> = input.chars().collect();
    let mut params = Params::new();
    let mut i = 0;
    while i < chars.len() {
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let key_start = i;
        while i < chars.len() {
            if chars[i] == '=' {
                break;
            }
            if chars[i] == ' ' || chars[i] == '\t' {
                let mut j = i;
                while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
                    j += 1;
                }
                if j < chars.len() && chars[j] == '=' {
                    i = j;
                    break;
                }
                i = chars.len();
                break;
            }
            i += 1;
        }
        if i >= chars.len() || chars[i] != '=' {
            break;
        }
        let key: String = chars[key_start..i].iter().collect();
        let key = key.trim().to_ascii_lowercase();
        i += 1;
        while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
            i += 1;
        }
        let mut value = String::new();
        if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
            let quote = chars[i];
            i += 1;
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
                    break;
                }
                value.push(c);
                i += 1;
            }
        } else {
            while i < chars.len() && chars[i] != ' ' && chars[i] != '\t' {
                value.push(chars[i]);
                i += 1;
            }
        }
        if !key.is_empty() {
            params.insert(key, value);
        } else {
            break;
        }
    }
    params
}

fn render_line(title: &str, mut params: Params) -> MenuLine {
    let mut text = title.to_string();
    if params.bool("ansi", false) {
        text = strip_ansi(&text);
    }
    if params.bool("md", false) {
        text = strip_markdown(&text);
    }
    let (icon, inline) = if params.bool("symbolize", true) {
        let (rendered, icon, inline) = symbolize(&text);
        text = rendered;
        (icon, inline)
    } else {
        (None, Vec::new())
    };
    let mut inline = inline;
    if params.bool("emojize", true) {
        text = emojize(&text, &mut inline);
    }
    if params.bool("trim", true) {
        let leading = text.chars().count() - text.trim_start().chars().count();
        text = text.trim().to_string();
        for symbol in &mut inline {
            symbol.index = symbol.index.saturating_sub(leading);
        }
    }
    if let Some(length) = params.int("length") {
        if length >= 0 {
            let length = length as usize;
            if text.chars().count() > length {
                let tooltip = text.clone();
                text = text.chars().take(length).collect::<String>() + "\u{2026}";
                inline.retain(|symbol| symbol.index < length);
                if params.get("tooltip").is_none() {
                    params.insert("tooltip", tooltip);
                }
            }
        }
    }
    let icon_filled = icon.as_ref().is_some_and(|(_, filled)| *filled);
    let icon = icon.map(|(name, _)| name);
    MenuLine {
        title: text,
        params,
        icon,
        icon_filled,
        inline,
    }
}

fn strip_markdown(input: &str) -> String {
    input.replace("**", "").replace(['*', '`'], "")
}

struct AnsiStrip {
    out: String,
}

impl Perform for AnsiStrip {
    fn print(&mut self, c: char) {
        self.out.push(c);
    }
}

pub fn strip_ansi(input: &str) -> String {
    let mut performer = AnsiStrip { out: String::new() };
    let mut parser = Parser::<anstyle_parse::DefaultCharAccumulator>::new();
    for byte in input.bytes() {
        parser.advance(&mut performer, byte);
    }
    performer.out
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

fn symbolize(input: &str) -> (String, Option<(String, bool)>, Vec<InlineSymbol>) {
    let tokens = symbol_tokens(input);
    if tokens.is_empty() {
        return (input.to_string(), None, Vec::new());
    }
    let mut out = String::with_capacity(input.len());
    let mut icon = None;
    let mut inline = Vec::new();
    let mut last = 0;
    for (start, end, name) in tokens {
        out.push_str(&input[last..start]);
        if let Some(resolved) = crate::icons::resolve(&name) {
            if icon.is_none() {
                icon = Some((resolved.icon.to_string(), resolved.filled));
            } else {
                inline.push(InlineSymbol {
                    index: out.chars().count(),
                    icon: resolved.icon.to_string(),
                    filled: resolved.filled,
                });
            }
            // Native menus cannot render inline symbol images.
        } else {
            out.push_str(&input[start..end]);
        }
        last = end;
    }
    out.push_str(&input[last..]);
    (out, icon, inline)
}

fn emojize(input: &str, inline: &mut [InlineSymbol]) -> String {
    let tokens = symbol_tokens(input);
    if tokens.is_empty() {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut last = 0;
    for (start, end, name) in tokens {
        out.push_str(&input[last..start]);
        let original_start = input[..start].chars().count();
        let original_len = input[start..end].chars().count();
        match emojis::get_by_shortcode(&name) {
            Some(emoji) => {
                let replacement = emoji.as_str();
                let replacement_len = replacement.chars().count();
                let delta = replacement_len as isize - original_len as isize;
                out.push_str(replacement);
                if delta != 0 {
                    for symbol in inline.iter_mut() {
                        if symbol.index > original_start {
                            symbol.index = (symbol.index as isize + delta).max(0) as usize;
                        }
                    }
                }
            }
            None => out.push_str(&input[start..end]),
        }
        last = end;
    }
    out.push_str(&input[last..]);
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
