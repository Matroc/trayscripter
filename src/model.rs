use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A plugin output line split into its text and its `key=value` parameters.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Params {
    map: BTreeMap<String, String>,
}

impl Params {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.map.insert(key.into(), value.into());
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.map.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn bool(&self, key: &str, default: bool) -> bool {
        match self.get(key).map(|v| v.trim().to_ascii_lowercase()) {
            Some(v) if v == "true" => true,
            Some(v) if v == "false" => false,
            _ => default,
        }
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        self.get(key)?.trim().parse().ok()
    }

    pub fn f32(&self, key: &str) -> Option<f32> {
        self.get(key)?.trim().parse().ok()
    }

    /// `paramN` values in numeric order, for `N >= 1`.
    pub fn args(&self) -> Vec<String> {
        let mut indexed: Vec<(u32, String)> = self
            .map
            .iter()
            .filter_map(|(k, v)| {
                let n = k.strip_prefix("param")?.parse::<u32>().ok()?;
                (n >= 1).then(|| (n, v.clone()))
            })
            .collect();
        indexed.sort_by_key(|(n, _)| *n);
        indexed.into_iter().map(|(_, v)| v).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlineSymbol {
    /// Character offset in `MenuLine.title` where the symbol belongs.
    pub index: usize,
    pub icon: String,
    pub filled: bool,
}

/// One run of the styled text a line carries.
///
/// `MenuLine.title` and `MenuLine.inline` are derived from these spans, so the
/// native menu text and a webview rendering of the same line cannot drift.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Span {
    Text {
        text: String,
        /// `#rrggbb` from an ANSI colour or a `color`-style parameter.
        color: Option<String>,
        bold: bool,
        italic: bool,
        underline: bool,
        /// Markdown code span.
        code: bool,
    },
    Symbol {
        name: String,
        filled: bool,
    },
}

impl Span {
    /// An unstyled text run.
    pub fn text(text: impl Into<String>) -> Self {
        Span::Text {
            text: text.into(),
            color: None,
            bold: false,
            italic: false,
            underline: false,
            code: false,
        }
    }

    /// Number of characters this span contributes to the flattened text.
    pub fn chars(&self) -> usize {
        match self {
            Span::Text { text, .. } => text.chars().count(),
            Span::Symbol { .. } => 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuLine {
    pub title: String,
    pub params: Params,
    pub icon: Option<String>,
    pub icon_filled: bool,
    pub inline: Vec<InlineSymbol>,
    /// Styled text after the leading icon: `title` and `inline` are derived
    /// from it.
    pub spans: Vec<Span>,
}

impl MenuLine {
    pub fn plain(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            params: Params::new(),
            icon: None,
            icon_filled: false,
            inline: Vec::new(),
            spans: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_empty()
            && self.params.is_empty()
            && self.icon.is_none()
            && self.inline.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub line: MenuLine,
    pub children: Vec<Item>,
    pub separator: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    pub header: Vec<MenuLine>,
    pub body: Vec<Item>,
    pub diagnostics: Vec<Diagnostic>,
}

/// A parser diagnostic attached to a line of plugin output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// 1-based line number in the original stdout.
    pub line: usize,
    pub severity: DiagnosticSeverity,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    Warning,
    Error,
}

/// True when a line has an action the action pipeline can execute.
pub fn has_action(params: &Params) -> bool {
    let href = params
        .get("href")
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != ".");
    href.is_some()
        || params
            .get("bash")
            .or_else(|| params.get("shell"))
            .is_some_and(|v| !v.trim().is_empty())
        || params.bool("refresh", false)
        || params
            .get("stdin")
            .is_some_and(|value| !value.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bool_and_numbers_are_lenient() {
        let mut p = Params::new();
        p.insert("a", "TRUE");
        p.insert("b", "nonsense");
        p.insert("c", "42");
        p.insert("d", "1.5");
        assert!(p.bool("a", false));
        assert!(p.bool("b", true));
        assert!(!p.bool("b", false));
        assert_eq!(p.int("c"), Some(42));
        assert_eq!(p.f32("d"), Some(1.5));
    }

    #[test]
    fn args_are_numeric_and_one_based() {
        let mut p = Params::new();
        p.insert("param10", "ten");
        p.insert("param2", "two");
        p.insert("param1", "one");
        p.insert("param0", "zero");
        assert_eq!(p.args(), ["one", "two", "ten"]);
    }
}
