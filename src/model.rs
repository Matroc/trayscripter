use std::collections::BTreeMap;

/// A plugin output line split into its text and its `key=value` parameters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

    /// Split a `light,dark` colour value. A single value applies to both themes.
    pub fn colors(&self, key: &str) -> Option<(String, String)> {
        let value = self.get(key)?;
        let mut parts = value.split(',');
        let first = parts.next().unwrap_or_default().trim().to_string();
        let second = parts.next().map(str::trim).unwrap_or(&first).to_string();
        Some((first, second))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuLine {
    pub title: String,
    pub params: Params,
    pub icon: Option<String>,
}

impl MenuLine {
    pub fn plain(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            params: Params::new(),
            icon: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_empty() && self.params.is_empty() && self.icon.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub line: MenuLine,
    pub children: Vec<Item>,
    pub separator: bool,
}

impl Item {
    pub fn line(line: MenuLine) -> Self {
        Self {
            line,
            children: Vec::new(),
            separator: false,
        }
    }

    pub fn separator() -> Self {
        Self {
            line: MenuLine::plain(""),
            children: Vec::new(),
            separator: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Output {
    pub header: Vec<MenuLine>,
    pub body: Vec<Item>,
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
        || params.get("stdin").is_some_and(|v| !v.trim().is_empty())
        || params.bool("refresh", false)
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

    #[test]
    fn colors_single_value_means_both() {
        let mut p = Params::new();
        p.insert("color", "red");
        assert_eq!(p.colors("color"), Some(("red".into(), "red".into())));
        p.insert("color", "red,blue");
        assert_eq!(p.colors("color"), Some(("red".into(), "blue".into())));
    }
}
