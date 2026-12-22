use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VariableKind {
    String,
    Number,
    Boolean,
    Select,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    pub kind: VariableKind,
    pub default: String,
    pub description: String,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Metadata {
    pub title: String,
    pub version: String,
    pub author: String,
    pub author_github: String,
    pub description: String,
    pub image: String,
    pub dependencies: String,
    pub about_url: String,
    /// The tag exactly as written, for the dump and the snapshot.
    pub drop_types: String,
    /// The same value split into its entries: a drop type per item.
    pub droptypes: Vec<String>,
    pub schedule: String,
    pub plugin_type: String,
    pub hide_about: bool,
    pub hide_run_in_terminal: bool,
    pub hide_last_updated: bool,
    pub hide_disable_plugin: bool,
    pub hide_swiftbar: bool,
    pub environment: BTreeMap<String, String>,
    pub run_in_bash: bool,
    pub refresh_on_open: bool,
    /// A streamable plugin whose interval restarts it while it runs.
    pub refresh_running_streamable: bool,
    /// Seconds the next scheduled refresh is pushed out when the menu opens,
    /// so a refresh does not replace (and close) the menu right after it opens.
    pub refresh_delay_secs: Option<u64>,
    pub collapse_on_close: bool,
    pub persistent_web_view: bool,
    pub use_trailing_stream_separator: bool,
    pub always_visible: bool,
    pub variables: Vec<Variable>,
}

impl Default for Metadata {
    fn default() -> Self {
        Self {
            title: String::new(),
            version: String::new(),
            author: String::new(),
            author_github: String::new(),
            description: String::new(),
            image: String::new(),
            dependencies: String::new(),
            about_url: String::new(),
            drop_types: String::new(),
            droptypes: Vec::new(),
            schedule: String::new(),
            plugin_type: "Executable".to_string(),
            hide_about: false,
            hide_run_in_terminal: false,
            hide_last_updated: false,
            hide_disable_plugin: true,
            hide_swiftbar: false,
            environment: BTreeMap::new(),
            run_in_bash: true,
            refresh_on_open: false,
            refresh_running_streamable: false,
            refresh_delay_secs: None,
            collapse_on_close: false,
            persistent_web_view: false,
            use_trailing_stream_separator: false,
            always_visible: false,
            variables: Vec::new(),
        }
    }
}

impl Metadata {
    pub fn has_about(&self) -> bool {
        !self.title.is_empty() || !self.version.is_empty() || !self.description.is_empty()
    }
}

/// Largest accepted `refreshDelay`. Beyond a day the value is certainly a
/// mistake, and large durations must never reach `Instant + Duration`.
const MAX_REFRESH_DELAY: u64 = 86_400;

pub fn parse(script: &str) -> Metadata {
    let mut metadata = Metadata::default();
    for (tag, value) in tags(script) {
        match tag.as_str() {
            "title" => metadata.title = value.trim().to_string(),
            "version" => metadata.version = value.trim().to_string(),
            "author" => metadata.author = value.trim().to_string(),
            "author.github" => metadata.author_github = value.trim().to_string(),
            "desc" => metadata.description = value.trim().to_string(),
            "image" => metadata.image = value.trim().to_string(),
            "dependencies" => metadata.dependencies = value.trim().to_string(),
            "abouturl" => metadata.about_url = value.trim().to_string(),
            "droptypes" => {
                metadata.drop_types = value.trim().to_string();
                metadata.droptypes = value
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            "schedule" => metadata.schedule = value.trim().to_string(),
            "type" => {
                if !value.trim().is_empty() {
                    metadata.plugin_type = value.trim().to_string();
                }
            }
            "hideabout" => metadata.hide_about = bool_value(&value, false),
            "hideruninterminal" => metadata.hide_run_in_terminal = bool_value(&value, false),
            "hidelastupdated" => metadata.hide_last_updated = bool_value(&value, false),
            "hidedisableplugin" => metadata.hide_disable_plugin = bool_value(&value, false),
            "hideswiftbar" => metadata.hide_swiftbar = bool_value(&value, false),
            "environment" => metadata.environment = parse_environment(&value),
            "runinbash" => metadata.run_in_bash = bool_value(&value, true),
            "refreshonopen" => metadata.refresh_on_open = bool_value(&value, false),
            "refreshrunningstreamable" => {
                metadata.refresh_running_streamable = bool_value(&value, false)
            }
            "refreshdelay" => match value.trim().parse::<u64>() {
                Ok(secs) if secs == 0 || secs > MAX_REFRESH_DELAY => {
                    log::warn!("refreshDelay {secs}s is outside 1..={MAX_REFRESH_DELAY}; ignored");
                }
                Ok(secs) => metadata.refresh_delay_secs = Some(secs),
                Err(_) => log::warn!("refreshDelay is not a whole number of seconds: {value:?}"),
            },
            "collapseonclose" => metadata.collapse_on_close = bool_value(&value, false),
            "persistentwebview" => metadata.persistent_web_view = bool_value(&value, false),
            "usetrailingstreamseparator" => {
                metadata.use_trailing_stream_separator = bool_value(&value, false)
            }
            "alwaysvisible" => metadata.always_visible = bool_value(&value, false),
            "var" => {
                if let Some(variable) = parse_variable(&value) {
                    metadata.variables.push(variable);
                }
            }
            _ => {}
        }
    }
    metadata
}

fn bool_value(value: &str, default: bool) -> bool {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => true,
        "false" | "0" | "no" => false,
        _ => default,
    }
}

/// Tag prefixes accepted for every metadata name. Plugins written for xbar,
/// SwiftBar or trayscripter read the same, so the flavour a plugin uses does
/// not matter.
const PREFIXES: [&str; 3] = ["xbar", "swiftbar", "trayscripter"];

fn tags(script: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = script;
    while let Some((pos, prefix)) = find_tag_start(rest) {
        let after_prefix = &rest[pos + 1 + prefix.len() + 1..];
        let Some(name_end) = after_prefix.find('>') else {
            break;
        };
        let name = after_prefix[..name_end].trim();
        if name.is_empty() {
            rest = &after_prefix[name_end + 1..];
            continue;
        }
        let content_start = &after_prefix[name_end + 1..];
        let closing = format!("</{prefix}.{name}>");
        // The closing tag matches whatever case the plugin wrote: an HTML tag
        // name is case-insensitive, and the offsets are the same because a tag
        // name and prefix are ASCII.
        let Some(close) = content_start
            .to_ascii_lowercase()
            .find(&closing.to_ascii_lowercase())
        else {
            rest = content_start;
            continue;
        };
        out.push((
            name.to_ascii_lowercase(),
            content_start[..close].to_string(),
        ));
        rest = &content_start[close + closing.len()..];
    }
    out
}

/// Earliest known tag opening in `input`, with the prefix that matched.
fn find_tag_start(input: &str) -> Option<(usize, &'static str)> {
    PREFIXES
        .iter()
        .filter_map(|prefix| {
            input
                .find(&format!("<{prefix}."))
                .map(|position| (position, *prefix))
        })
        .min_by_key(|(position, _)| *position)
}

fn declaration_close(input: &str, open: usize) -> Option<usize> {
    let mut quote = None;
    let mut escaped = false;
    for (offset, ch) in input[open + 1..].char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && quote.is_some() {
            escaped = true;
            continue;
        }
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == ')' {
            let absolute = open + 1 + offset;
            let rest = input[absolute + 1..].trim_start();
            if rest.is_empty() || rest.starts_with(':') {
                return Some(absolute);
            }
        }
    }
    None
}

pub fn parse_variable(input: &str) -> Option<Variable> {
    let open = input.find('(')?;
    let close = declaration_close(input, open)?;
    let kind = match input[..open].trim().to_ascii_lowercase().as_str() {
        "string" => VariableKind::String,
        "number" => VariableKind::Number,
        "boolean" => VariableKind::Boolean,
        "select" => VariableKind::Select,
        _ => return None,
    };
    let inner = &input[open + 1..close];
    let (name, default) = inner.split_once('=')?;
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_whitespace) {
        return None;
    }
    let mut default = default.trim().to_string();
    if default.len() >= 2
        && ((default.starts_with('"') && default.ends_with('"'))
            || (default.starts_with('\'') && default.ends_with('\'')))
    {
        default = default[1..default.len() - 1].to_string();
    }

    let rest = input[close + 1..].trim();
    let mut description = rest.strip_prefix(':').unwrap_or(rest).trim().to_string();
    let mut options = Vec::new();
    if kind == VariableKind::Select && description.ends_with(']') {
        if let Some(open) = description.rfind('[') {
            options = description[open + 1..description.len() - 1]
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            description = description[..open].trim().to_string();
        }
    }
    if description.ends_with('.') {
        description.pop();
        description = description.trim().to_string();
    }

    Some(Variable {
        name: name.to_string(),
        kind,
        default,
        description,
        options,
    })
}

pub fn parse_environment(input: &str) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut value = input.trim();
    if value.starts_with('[') && value.ends_with(']') && value.len() >= 2 {
        value = &value[1..value.len() - 1];
    }
    for segment in value.split(',') {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        let eq = segment.find('=');
        let colon = segment.find(':');
        let separator = match (eq, colon) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(separator) = separator else { continue };
        let key = segment[..separator].trim();
        let value = segment[separator + 1..].trim();
        if key.is_empty() {
            continue;
        }
        result.insert(key.to_string(), value.to_string());
    }
    result
}

/// `<entry>.vars.json` for a file plugin, `<bundle>.vars.json` for a bundle.
pub fn variables_path(entry: &Path, bundle: Option<&Path>) -> PathBuf {
    let base = bundle.unwrap_or(entry);
    let mut name = base.file_name().unwrap_or_default().to_os_string();
    name.push(".vars.json");
    base.with_file_name(name)
}

pub type VarsMap = Map<String, Value>;

/// Largest vars file parsed; a plugin (or anything else) can create a huge one.
const MAX_VARS_BYTES: u64 = 1024 * 1024;

pub fn read_vars(path: &Path) -> Result<VarsMap, String> {
    match fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() || metadata.len() > MAX_VARS_BYTES => {
            // A FIFO would block the event loop in `open`, a device has no
            // useful length. Both must be refused before reading.
            return Err(format!(
                "{}: not a regular file of at most {MAX_VARS_BYTES} bytes; not parsed",
                path.display()
            ));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    match fs::read_to_string(path) {
        Ok(text) => {
            let value: Value =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            match value {
                Value::Object(map) => Ok(map),
                _ => Err(format!("{}: expected a JSON object", path.display())),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub fn vars_as_strings(map: &VarsMap) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (key, value) in map {
        match value {
            Value::String(s) => {
                out.insert(key.clone(), s.clone());
            }
            Value::Number(n) => {
                out.insert(key.clone(), n.to_string());
            }
            Value::Bool(b) => {
                out.insert(key.clone(), b.to_string());
            }
            _ => {}
        }
    }
    out
}

/// Apply submitted form values to the declared variables, keeping every key the
/// plugin does not declare. Returns an error instead of writing an invalid value.
pub fn merge_variable_values(
    variables: &[Variable],
    existing: &VarsMap,
    values: &BTreeMap<String, String>,
) -> Result<VarsMap, String> {
    let mut merged = existing.clone();
    for variable in variables {
        let Some(raw) = values.get(&variable.name) else {
            return Err(format!("missing value for {}", variable.name));
        };
        let value = match variable.kind {
            VariableKind::String => Value::String(raw.clone()),
            VariableKind::Number => {
                let number: f64 = raw
                    .trim()
                    .parse()
                    .map_err(|_| format!("{}: not a number: {raw}", variable.name))?;
                if !number.is_finite() {
                    return Err(format!("{}: not a finite number: {raw}", variable.name));
                }
                // Keep whole numbers as integers: the file stays readable and
                // a plugin reading it sees `42`, not `42.0`.
                match serde_json::Number::from_f64(number) {
                    Some(_) if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 => {
                        Value::Number((number as i64).into())
                    }
                    Some(number) => Value::Number(number),
                    None => return Err(format!("{}: not a finite number: {raw}", variable.name)),
                }
            }
            VariableKind::Boolean => match raw.trim().to_ascii_lowercase().as_str() {
                "true" => Value::Bool(true),
                "false" => Value::Bool(false),
                _ => {
                    return Err(format!(
                        "{}: expected true or false, got {raw}",
                        variable.name
                    ))
                }
            },
            VariableKind::Select => {
                if !variable.options.is_empty()
                    && !variable.options.iter().any(|option| option == raw)
                {
                    return Err(format!(
                        "{}: must be one of {}",
                        variable.name,
                        variable.options.join(", ")
                    ));
                }
                Value::String(raw.clone())
            }
        };
        merged.insert(variable.name.clone(), value);
    }
    Ok(merged)
}

/// Create the vars file with declared defaults when it does not exist.
pub fn ensure_vars_file(path: &Path, variables: &[Variable]) -> Result<PathBuf, String> {
    if path.exists() {
        return Ok(path.to_path_buf());
    }
    if let Some(parent) = path.parent() {
        crate::fsutil::create_private_dir(parent)
            .map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let mut map = Map::new();
    for variable in variables {
        map.insert(
            variable.name.clone(),
            Value::String(variable.default.clone()),
        );
    }
    write_vars(path, &map)?;
    Ok(path.to_path_buf())
}

pub fn write_vars(path: &Path, map: &VarsMap) -> Result<(), String> {
    let text = serde_json::to_string_pretty(map).map_err(|e| e.to_string())?;
    // A vars file may be a symlink into a dotfiles repository: replace the
    // file it names instead of replacing the link with a private copy.
    let target = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?
        }
        _ => path.to_path_buf(),
    };
    crate::fsutil::replace_private(&target, text.as_bytes())
        .map_err(|e| format!("{}: {e}", target.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_metadata_and_hides() {
        let script = r#"
<xbar.title>My Plugin</xbar.title>
<xbar.version>1.2</xbar.version>
<swiftbar.hideAbout>true</swiftbar.hideAbout>
<swiftbar.runInBash>false</swiftbar.runInBash>
<swiftbar.type>streamable</swiftbar.type>
"#;
        let m = parse(script);
        assert_eq!(m.title, "My Plugin");
        assert_eq!(m.version, "1.2");
        assert!(m.hide_about);
        assert!(!m.run_in_bash);
        assert_eq!(m.plugin_type, "streamable");
        assert!(m.has_about());
    }

    /// HTML tag names are case-insensitive, so a plugin that writes
    /// `</Xbar.Title>` still gets its title.
    #[test]
    fn a_closing_tag_matches_in_any_case() {
        let metadata = parse("<xbar.title>Mixed</Xbar.Title>");
        assert_eq!(metadata.title, "Mixed");
    }

    #[test]
    fn parses_environment_separators() {
        let map = parse_environment("[A=1, B:two, C=three:four, =bad, D=]");
        assert_eq!(map.get("A").unwrap(), "1");
        assert_eq!(map.get("B").unwrap(), "two");
        assert_eq!(map.get("C").unwrap(), "three:four");
        assert!(!map.contains_key(""));
        assert_eq!(map.get("D").unwrap(), "");
    }

    #[test]
    fn parses_variables() {
        let v = parse_variable(r#"string(NAME="World"): Who to greet."#).unwrap();
        assert_eq!(v.name, "NAME");
        assert_eq!(v.kind, VariableKind::String);
        assert_eq!(v.default, "World");
        assert_eq!(v.description, "Who to greet");
        assert!(v.options.is_empty());

        let v = parse_variable(r#"select(COLOR="red"): Pick one. [red, green, blue]"#).unwrap();
        assert_eq!(v.kind, VariableKind::Select);
        assert_eq!(v.options, ["red", "green", "blue"]);
        assert_eq!(v.description, "Pick one");
    }

    #[test]
    fn var_defaults_can_be_empty_or_numeric() {
        let v = parse_variable(r#"number(N="42"): count"#).unwrap();
        assert_eq!(v.default, "42");
        let v = parse_variable(r#"string(E=""): empty"#).unwrap();
        assert_eq!(v.default, "");
        assert!(parse_variable("bogus").is_none());
    }

    #[test]
    fn vars_file_roundtrip_preserves_unknown_keys() {
        let dir = std::env::temp_dir().join(format!("trayscripter-meta-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.vars.json");
        let mut map = Map::new();
        map.insert("NAME".into(), Value::String("Ada".into()));
        map.insert("EXTRA".into(), Value::Bool(true));
        write_vars(&path, &map).unwrap();
        let read = read_vars(&path).unwrap();
        assert_eq!(read.get("EXTRA"), Some(&Value::Bool(true)));
        let strings = vars_as_strings(&read);
        assert_eq!(strings.get("EXTRA").unwrap(), "true");
        let _ = fs::remove_dir_all(&dir);
    }

    fn variable(name: &str, kind: VariableKind, default: &str, options: &[&str]) -> Variable {
        Variable {
            name: name.to_string(),
            kind,
            default: default.to_string(),
            description: String::new(),
            options: options.iter().map(|option| option.to_string()).collect(),
        }
    }

    fn submitted(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn merged_values_use_the_declared_kind() {
        let variables = vec![
            variable("NAME", VariableKind::String, "Ada", &[]),
            variable("COUNT", VariableKind::Number, "1", &[]),
            variable("ON", VariableKind::Boolean, "false", &[]),
            variable("COLOR", VariableKind::Select, "red", &["red", "blue"]),
            variable("OPEN", VariableKind::Select, "x", &[]),
        ];
        let mut existing = Map::new();
        existing.insert("EXTRA".into(), Value::Number(7.into()));
        let values = submitted(&[
            ("NAME", "Grace"),
            ("COUNT", " 42 "),
            ("ON", "TRUE"),
            ("COLOR", "blue"),
            ("OPEN", "anything"),
            ("UNKNOWN", "ignored"),
        ]);
        let merged = merge_variable_values(&variables, &existing, &values).unwrap();
        assert_eq!(merged.get("NAME"), Some(&Value::String("Grace".into())));
        assert_eq!(merged.get("COUNT"), Some(&Value::Number(42.into())));
        assert_eq!(merged.get("ON"), Some(&Value::Bool(true)));
        assert_eq!(merged.get("COLOR"), Some(&Value::String("blue".into())));
        assert_eq!(merged.get("OPEN"), Some(&Value::String("anything".into())));
        assert_eq!(merged.get("EXTRA"), Some(&Value::Number(7.into())));
        assert!(!merged.contains_key("UNKNOWN"));
    }

    #[test]
    fn numbers_keep_fractions_and_large_values() {
        let number = vec![variable("COUNT", VariableKind::Number, "1", &[])];
        let fractional =
            merge_variable_values(&number, &Map::new(), &submitted(&[("COUNT", "1.5")])).unwrap();
        assert_eq!(
            fractional.get("COUNT"),
            Some(&Value::Number(serde_json::Number::from_f64(1.5).unwrap()))
        );

        // Beyond the exactly-representable range the value must not be forced
        // into an integer.
        let large = merge_variable_values(
            &number,
            &Map::new(),
            &submitted(&[("COUNT", "9007199254740993")]),
        )
        .unwrap();
        assert!(matches!(large.get("COUNT"), Some(Value::Number(_))));
        assert_ne!(large.get("COUNT"), Some(&Value::Number(1.into())));
    }

    #[test]
    fn the_false_boolean_is_stored_as_a_boolean() {
        let boolean = vec![variable("ON", VariableKind::Boolean, "true", &[])];
        let merged =
            merge_variable_values(&boolean, &Map::new(), &submitted(&[("ON", "false")])).unwrap();
        assert_eq!(merged.get("ON"), Some(&Value::Bool(false)));
    }

    #[test]
    fn an_unreadable_vars_file_is_never_overwritten() {
        let dir = std::env::temp_dir().join(format!("trayscripter-vars-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.vars.json");
        fs::write(&path, "not json").unwrap();
        let variables = vec![variable("COUNT", VariableKind::Number, "1", &[])];
        let saved = read_vars(&path)
            .and_then(|existing| {
                merge_variable_values(&variables, &existing, &submitted(&[("COUNT", "2")]))
            })
            .and_then(|merged| write_vars(&path, &merged));
        assert!(saved.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "not json");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_submissions_are_reported() {
        let number = vec![variable("COUNT", VariableKind::Number, "1", &[])];
        assert_eq!(
            merge_variable_values(&number, &Map::new(), &submitted(&[("COUNT", "x")])).unwrap_err(),
            "COUNT: not a number: x"
        );
        assert_eq!(
            merge_variable_values(&number, &Map::new(), &submitted(&[("COUNT", "inf")]))
                .unwrap_err(),
            "COUNT: not a finite number: inf"
        );
        let boolean = vec![variable("ON", VariableKind::Boolean, "false", &[])];
        assert_eq!(
            merge_variable_values(&boolean, &Map::new(), &submitted(&[("ON", "yes")])).unwrap_err(),
            "ON: expected true or false, got yes"
        );
        let select = vec![variable(
            "COLOR",
            VariableKind::Select,
            "red",
            &["red", "blue"],
        )];
        assert_eq!(
            merge_variable_values(&select, &Map::new(), &submitted(&[("COLOR", "green")]))
                .unwrap_err(),
            "COLOR: must be one of red, blue"
        );
        assert_eq!(
            merge_variable_values(&select, &Map::new(), &submitted(&[])).unwrap_err(),
            "missing value for COLOR"
        );
    }
}
