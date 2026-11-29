//! The `trayscripter://` URL scheme.
//!
//! A URL is how another program drives a running tray: a browser link, a
//! compositor binding, a shortcut, or a menu row whose `href` names the scheme.
//! The grammar is deliberately small — a verb in the authority position and a
//! query string — so a malformed URL fails with a sentence the log can show.

use std::collections::BTreeMap;
use std::time::Duration;

/// Largest plugin body accepted, from `content=` or from a download.
pub const MAX_PLUGIN_BYTES: usize = 1024 * 1024;

/// A desktop notification, as `notify` describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub href: Option<String>,
    pub silent: bool,
}

/// One command a URL can carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    RefreshAllPlugins,
    RefreshPlugin {
        name: Option<String>,
        index: Option<usize>,
        env: BTreeMap<String, String>,
    },
    /// `None` for `toggleplugin`.
    SetPluginEnabled {
        name: String,
        state: Option<bool>,
    },
    AddPlugin {
        /// The name for inline content or a package; `None` derives it from the
        /// source.
        name: Option<String>,
        sources: PluginSources,
    },
    Notify(Notification),
    SetEphemeralPlugin {
        name: String,
        body: EphemeralBody,
        exit_after: Option<u64>,
    },
}

/// Where a plugin's script comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginSource {
    /// An `http(s)` URL, downloaded at execution time.
    Url(String),
    /// The script itself, in the URL's `content` parameter.
    Content(String),
}

/// What an `addplugin` command installs: one thing, or several files that
/// together form a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginSources {
    Single(PluginSource),
    /// `src1`, `src2`, … in the order they were written.
    Files(Vec<String>),
}

impl PluginSources {
    /// The inline body, when the command carried one.
    pub fn content(&self) -> Option<&str> {
        match self {
            Self::Single(PluginSource::Content(text)) => Some(text),
            _ => None,
        }
    }

    /// The first http(s) source: the one whose URL names the package when the
    /// command names no other.
    pub fn first_url(&self) -> Option<&str> {
        match self {
            Self::Single(PluginSource::Url(src)) => Some(src),
            Self::Single(PluginSource::Content(_)) => None,
            Self::Files(sources) => sources.first().map(String::as_str),
        }
    }

    /// Every http(s) source, in order.
    pub fn urls(&self) -> Vec<&str> {
        match self {
            Self::Single(PluginSource::Url(src)) => vec![src.as_str()],
            Self::Single(PluginSource::Content(_)) => Vec::new(),
            Self::Files(sources) => sources.iter().map(String::as_str).collect(),
        }
    }
}

/// The script of an ephemeral plugin, inline or downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EphemeralBody {
    Content(String),
    Url(String),
}

/// Why a `trayscripter://` command was refused, a download failed, or the
/// scheme could not be registered.
///
/// The variants are the classes a caller can act on — a bad URL, a failed
/// download, a desktop integration that did not work — and each carries the
/// sentence the UI shows, unchanged from when it was built inline.
#[derive(Debug)]
pub enum UrlError {
    /// The URL or one of its parameters is not one this program accepts.
    Parse(String),
    /// A download failed, or the result was larger than allowed.
    Download(String),
    /// Writing, removing or registering the desktop entry failed.
    Scheme(String),
    /// The desktop entry could not be read or written.
    File {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
}

impl std::fmt::Display for UrlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(message) | Self::Download(message) | Self::Scheme(message) => {
                f.write_str(message)
            }
            Self::File { path, source } => {
                write!(f, "cannot read or write {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for UrlError {}

/// Parse `trayscripter://<verb>?<query>` into a command.
pub fn parse(url: &str) -> Result<Command, UrlError> {
    let malformed = || UrlError::Parse(format!("not a trayscripter:// url: {url}"));
    let rest = url
        .split_once(':')
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("trayscripter"))
        .map(|(_, rest)| rest)
        .ok_or_else(malformed)?;
    let rest = rest.strip_prefix("//").ok_or_else(malformed)?;
    let (verb, query) = match rest.split_once('?') {
        Some((verb, query)) => (verb, query),
        None => (rest, ""),
    };
    // A shell and a desktop normalise `scheme://verb` to `scheme://verb/`: the
    // empty path becomes one slash, which is not part of the verb.
    let verb = verb.strip_suffix('/').unwrap_or(verb);
    if verb.is_empty() || verb.contains('/') {
        return Err(malformed());
    }
    let params = query_params(query).map_err(|e| UrlError::Parse(format!("{url}: {e}")))?;
    match verb.to_ascii_lowercase().as_str() {
        "refreshallplugins" => Ok(Command::RefreshAllPlugins),
        "refreshplugin" => refresh_plugin(&params),
        "enableplugin" => set_plugin_enabled(&params, "enableplugin", Some(true)),
        "disableplugin" => set_plugin_enabled(&params, "disableplugin", Some(false)),
        "toggleplugin" => set_plugin_enabled(&params, "toggleplugin", None),
        "addplugin" => add_plugin(&params),
        "notify" => Ok(Command::Notify(notification(&params))),
        "setephemeralplugin" => set_ephemeral_plugin(&params),
        other => Err(UrlError::Parse(format!("unknown url command: {other}"))),
    }
}

fn refresh_plugin(params: &Params) -> Result<Command, UrlError> {
    let name = params.non_empty("name");
    let index = match params.non_empty("index") {
        Some(raw) => Some(raw.parse::<usize>().map_err(|_| {
            UrlError::Parse(format!("refreshplugin index is not a number: {raw:?}"))
        })?),
        None => None,
    };
    if name.is_none() && index.is_none() {
        return Err(UrlError::Parse(
            "refreshplugin needs ?name= or ?index=".to_string(),
        ));
    }
    let env = params
        .map
        .iter()
        .filter(|(key, _)| key.as_str() != "name" && key.as_str() != "index")
        .map(|(key, value)| {
            let key: String = key
                .chars()
                .map(|c| {
                    let c = c.to_ascii_uppercase();
                    if c.is_ascii_alphanumeric() || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            (key, value.clone())
        })
        .collect();
    Ok(Command::RefreshPlugin { name, index, env })
}

fn set_plugin_enabled(
    params: &Params,
    verb: &str,
    state: Option<bool>,
) -> Result<Command, UrlError> {
    let name = params
        .non_empty("name")
        .ok_or_else(|| UrlError::Parse(format!("{verb} needs ?name=")))?;
    Ok(Command::SetPluginEnabled { name, state })
}

/// Most files one `addplugin` URL may name.
const MAX_SOURCES: usize = 32;

fn add_plugin(params: &Params) -> Result<Command, UrlError> {
    let src = params.non_empty("src");
    let content = params.non_empty("content");
    if src.is_some() && content.is_some() {
        return Err(UrlError::Parse(
            "addplugin takes ?src= or ?name=&content=, not both".to_string(),
        ));
    }
    // `src1`, `src2`, … are the files of one package, ordered by their number
    // and not by the order the query string happens to carry them.
    let mut numbered: Vec<(u64, &String)> = params
        .map
        .iter()
        .filter_map(|(key, value)| {
            let digits = key.strip_prefix("src")?;
            if digits.is_empty() || !digits.chars().all(|character| character.is_ascii_digit()) {
                return None;
            }
            Some((digits.parse::<u64>().ok()?, value))
        })
        .collect();
    numbered.sort_by_key(|(number, _)| *number);

    if src.is_some() && !numbered.is_empty() {
        return Err(UrlError::Parse(
            "addplugin takes ?src= or ?src1…?srcN=, not all".to_string(),
        ));
    }
    if !numbered.is_empty() {
        if content.is_some() {
            return Err(UrlError::Parse(
                "addplugin takes ?content= or ?src1…?srcN=, not all".to_string(),
            ));
        }
        if numbered.len() > MAX_SOURCES {
            return Err(UrlError::Parse(format!(
                "addplugin takes at most {MAX_SOURCES} sources"
            )));
        }
        let mut seen: Vec<String> = Vec::new();
        let mut sources = Vec::with_capacity(numbered.len());
        for (_, raw) in numbered {
            let raw = raw.trim().to_string();
            if !is_http_url(&raw) {
                return Err(UrlError::Parse(
                    "addplugin needs ?src=http(s)://…".to_string(),
                ));
            }
            let name = name_from_url(&raw);
            if seen.contains(&name) {
                return Err(UrlError::Parse(
                    "two sources name the same file".to_string(),
                ));
            }
            seen.push(name);
            sources.push(raw);
        }
        return Ok(Command::AddPlugin {
            name: params.non_empty("name"),
            sources: PluginSources::Files(sources),
        });
    }
    if let Some(src) = src {
        if !is_http_url(&src) {
            return Err(UrlError::Parse(
                "addplugin needs ?src=http(s)://…".to_string(),
            ));
        }
        return Ok(Command::AddPlugin {
            name: params.non_empty("name"),
            sources: PluginSources::Single(PluginSource::Url(src)),
        });
    }
    if let Some(content) = content {
        let name = params
            .non_empty("name")
            .ok_or_else(|| UrlError::Parse("addplugin with content needs ?name=".to_string()))?;
        if !valid_name(&name) {
            return Err(UrlError::Parse(format!("invalid plugin name {name:?}")));
        }
        if content.len() > MAX_PLUGIN_BYTES {
            return Err(UrlError::Download(format!(
                "content is larger than {MAX_PLUGIN_BYTES} bytes"
            )));
        }
        return Ok(Command::AddPlugin {
            name: Some(name),
            sources: PluginSources::Single(PluginSource::Content(content)),
        });
    }
    Err(UrlError::Parse(
        "addplugin needs ?src=http(s)://… or ?name=&content=".to_string(),
    ))
}

fn notification(params: &Params) -> Notification {
    let title = params.get("title").unwrap_or("").trim();
    Notification {
        title: clamp(
            if title.is_empty() {
                "trayscripter"
            } else {
                title
            },
            128,
        ),
        subtitle: clamp(params.get("subtitle").unwrap_or("").trim(), 256),
        body: clamp(params.get("body").unwrap_or("").trim(), 1024),
        href: params
            .get("href")
            .map(str::trim)
            .filter(|href| is_absolute_url(href))
            .map(str::to_string),
        silent: params
            .get("silent")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true")),
    }
}

fn set_ephemeral_plugin(params: &Params) -> Result<Command, UrlError> {
    let name = params
        .non_empty("name")
        .ok_or_else(|| UrlError::Parse("setephemeralplugin needs ?name=".to_string()))?;
    if !valid_name(&name) {
        return Err(UrlError::Parse(format!(
            "invalid ephemeral plugin name {name:?}"
        )));
    }
    let content = params.non_empty("content");
    let src = params.get("src");
    if content.is_some() && src.is_some_and(|src| !src.trim().is_empty()) {
        return Err(UrlError::Parse(
            "setephemeralplugin takes ?content= or ?src=, not both".to_string(),
        ));
    }
    let body = match src {
        Some(src) => {
            if !is_http_url(src.trim()) {
                return Err(UrlError::Parse(
                    "setephemeralplugin needs ?src=http(s)://…".to_string(),
                ));
            }
            // An ephemeral plugin is written as one file and removed when the
            // tray stops, so a package has nowhere to live.
            if crate::package::is_zip_source(src.trim()) {
                return Err(UrlError::Parse(
                    "an ephemeral plugin is one file".to_string(),
                ));
            }
            EphemeralBody::Url(src.trim().to_string())
        }
        None => {
            let content = content.unwrap_or_default();
            if content.len() > MAX_PLUGIN_BYTES {
                return Err(UrlError::Download(format!(
                    "content is larger than {MAX_PLUGIN_BYTES} bytes"
                )));
            }
            EphemeralBody::Content(content)
        }
    };
    let exit_after = params
        .get("exitafter")
        .map(str::trim)
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|secs| *secs > 0);
    Ok(Command::SetEphemeralPlugin {
        name,
        body,
        exit_after,
    })
}

/// Query parameters, keys lowercased, the last occurrence of a key winning.
struct Params {
    map: BTreeMap<String, String>,
}

impl Params {
    fn get(&self, key: &str) -> Option<&str> {
        self.map.get(key).map(String::as_str)
    }

    fn non_empty(&self, key: &str) -> Option<String> {
        self.get(key)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    }
}

fn query_params(query: &str) -> Result<Params, String> {
    let mut map = BTreeMap::new();
    if query.is_empty() {
        return Ok(Params { map });
    }
    for item in query.split('&') {
        if item.is_empty() {
            continue;
        }
        let (key, value) = match item.split_once('=') {
            Some((key, value)) => (key, value),
            None => (item, ""),
        };
        // A value the link cannot spell is a parse error, named: the reader
        // gets the escape that is wrong, not a plugin name it never meant.
        let key = crate::webview::percent_decode(key)?;
        let value = crate::webview::percent_decode(value)?;
        // A NUL cannot travel in an environment variable: std refuses it at
        // `Command::env`, which disables the plugin until the entry is
        // consumed. The link is where the value comes from, so it is refused
        // here, with the key the link named.
        if value.contains('\0') {
            return Err(format!("{key}: the value contains a NUL byte"));
        }
        map.insert(key.to_lowercase(), value);
    }
    Ok(Params { map })
}

fn is_http_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// A name a plugin file may have: no separators, no leading dot.
///
/// Discovery skips dot names, so a leading dot would report success for a
/// plugin that never appears.
pub(crate) fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with('.')
        && !is_reserved_device_name(name)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Whether Windows reserves `name` for a device, with or without an extension.
///
/// `CON.sh` cannot exist on Windows no matter what follows the dot, and this
/// program installs the same plugin on every platform: a name refused here is
/// refused before anything is written, on every system, so a URL that works on
/// Linux does not produce a plugin that cannot be installed on Windows.
pub fn is_reserved_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim();
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    // `COM1`..`COM9` and `LPT1`..`LPT9`, but not `COM0`.
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && (b'1'..=b'9').contains(&bytes[3])
}

/// The file name a plugin URL implies: its last path segment, when that is a
/// plain file name.
pub fn name_from_url(src: &str) -> String {
    let path = src.split(['?', '#']).next().unwrap_or(src);
    let segment = path.rsplit('/').next().unwrap_or("");
    let valid = (1..=128).contains(&segment.len())
        && !segment.starts_with('.')
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if valid {
        segment.to_string()
    } else {
        "plugin.1m.sh".to_string()
    }
}

/// Whether `src` names a server on this machine. Parsed, never string-matched:
/// `http://127.0.0.1@evil.com/` has a loopback *userinfo*, not a loopback host.
pub fn is_loopback(src: &str) -> bool {
    let Ok(parsed) = url::Url::parse(src) else {
        return false;
    };
    match parsed.host() {
        Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Which `trayscripter://` sources may run, as `url_access` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// A menu row's `href`, run inside the tray.
    Internal,
    /// A menu row, and `trayscripter --url`.
    Cli,
    /// Everything, including the registered OS handler.
    All,
    /// Nothing, menu rows included.
    Off,
}

/// Where one `trayscripter://` command came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A menu row's `href`.
    Internal,
    /// `trayscripter --url`, which is also what the registered Linux and
    /// Windows handler runs.
    Cli,
    /// A macOS Apple Event: the OS handler on the one platform that delivers a
    /// link in-process instead of starting a CLI.
    Handler,
}

impl Access {
    /// An unknown name is `Off`: a hand-edited value must not widen access.
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "internal" => Access::Internal,
            "cli" => Access::Cli,
            "all" => Access::All,
            _ => Access::Off,
        }
    }

    /// Whether a command from `source` may run at this level.
    pub fn allows(self, source: Source) -> bool {
        match (self, source) {
            (Access::Off, _) => false,
            (Access::All, _) => true,
            (Access::Internal, Source::Internal) => true,
            (Access::Internal, _) => false,
            (Access::Cli, Source::Internal | Source::Cli) => true,
            (Access::Cli, Source::Handler) => false,
        }
    }
}

/// `scheme:` with a scheme, which is what a notification's `href` needs.
fn is_absolute_url(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    !rest.is_empty()
        && scheme.len() <= 32
        && scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

fn clamp(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

/// Download a plugin script.
///
/// One agent per call, so a hung server cannot hold a pooled connection open
/// behind a later command, and one global deadline bounds the whole exchange.
pub fn download(src: &str) -> Result<Vec<u8>, UrlError> {
    download_with_limit(src, MAX_PLUGIN_BYTES)
}

/// `download` with a caller's own cap: a package archive, or one file of a
/// package, is allowed to be larger than a single script.
pub fn download_with_limit(src: &str, limit: usize) -> Result<Vec<u8>, UrlError> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut response = agent
        .get(src)
        .call()
        .map_err(|e| UrlError::Download(format!("cannot download {src}: {e}")))?;
    // A redirect is followed before the body is read, so the final URI is where
    // the bytes come from. An https source that lands on http has lost the
    // transport the caller asked for, and the body is dropped unread.
    {
        use ureq::ResponseExt;
        let final_uri = response.get_uri().to_string();
        if scheme_downgraded(src, &final_uri) {
            return Err(UrlError::Download(format!(
                "refused a redirect from https to http: {final_uri}"
            )));
        }
    }
    if response
        .body()
        .content_length()
        .is_some_and(|len| len > limit as u64)
    {
        return Err(UrlError::Download(format!(
            "the download is larger than {limit} bytes"
        )));
    }
    // One byte past the limit, so a body that did not announce its size is
    // caught as well.
    let bytes = response
        .body_mut()
        .with_config()
        .limit(limit as u64 + 1)
        .read_to_vec()
        .map_err(|e| match e {
            // The reader stops with its own error at the limit, which is not a
            // read failure: say what actually happened.
            ureq::Error::BodyExceedsLimit(_) => {
                UrlError::Download(format!("the download is larger than {limit} bytes"))
            }
            other => UrlError::Download(format!("cannot read {src}: {other}")),
        })?;
    // A body of exactly one byte past the limit reads to the end without an
    // error, so its length is still checked.
    if bytes.len() > limit {
        return Err(UrlError::Download(format!(
            "the download is larger than {limit} bytes"
        )));
    }
    Ok(bytes)
}

/// Whether following a redirect from `from` to `final_uri` dropped https for
/// plain http.
///
/// `download_with_limit` drops such a response unread: a source the caller
/// named as https must not arrive over a transport it never accepted.
pub(crate) fn scheme_downgraded(from: &str, final_uri: &str) -> bool {
    let scheme = |value: &str| {
        value
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    scheme(from) == "https" && scheme(final_uri) == "http"
}

/// Install the `trayscripter://` handler for this user.
///
/// The desktop finds a handler through a registration of its own; which one is
/// platform-specific, and macOS needs a bundle rather than a flag.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn register_scheme() -> Result<(), UrlError> {
    let data = dirs::data_dir().ok_or_else(|| {
        UrlError::Scheme("cannot register the URL scheme: no data directory".to_string())
    })?;
    let dir = data.join("applications");
    std::fs::create_dir_all(&dir)
        .map_err(|e| UrlError::Scheme(format!("cannot create {}: {e}", dir.display())))?;
    let exe = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| UrlError::Scheme(format!("cannot find the executable: {e}")))?;
    let exe = exe.to_string_lossy();
    if exe.contains('"') {
        return Err(UrlError::Scheme(
            "cannot register the URL scheme: the executable path contains a quote".to_string(),
        ));
    }
    let desktop = dir.join(DESKTOP_FILE);
    // The home-manager module installs this entry as a store symlink, and
    // `write_private` refuses to write through one anyway: the module's file is
    // whatever it publishes.
    let managed =
        std::fs::symlink_metadata(&desktop).is_ok_and(|metadata| metadata.file_type().is_symlink());
    if managed {
        log::debug!("the URL handler entry is managed elsewhere; left alone");
    } else {
        let body = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=trayscripter URL handler\n\
             Exec={} --url %u\n\
             NoDisplay=true\n\
             MimeType={SCHEME_TYPE};\n",
            exec_program(&exe)
        );
        // `applications/` is predictable, so a symlink planted there must not
        // make this truncate another file.
        crate::fsutil::write_private(&desktop, body.as_bytes())
            .map_err(|e| UrlError::Scheme(format!("cannot write {}: {e}", desktop.display())))?;
    }
    let (associations, managed_associations) = set_association(true)?;
    update_desktop_database(&dir);
    // After the tool, not before: it regenerates the whole cache from the
    // entries it finds, and on a machine without it this line is the only one
    // that exists.
    let cache = set_cache_entry(true)?;
    // What was actually changed, item by item: a file managed by a module is
    // skipped, and a log line that claimed otherwise sent a reader looking for
    // an entry that was never written.
    let mut done: Vec<String> = Vec::new();
    done.push(if managed {
        "entry managed elsewhere, left as it is".to_string()
    } else {
        format!("entry written to {}", desktop.display())
    });
    if associations.is_empty() {
        if managed_associations.is_empty() {
            done.push("association already in place".to_string());
        } else {
            done.push(format!(
                "{} managed elsewhere, left as it is (add {}={} under [Default Applications] there; a home-manager xdg.mimeApps.defaultApplications entry does it)",
                managed_associations
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(" and "),
                SCHEME_TYPE,
                DESKTOP_FILE
            ));
        }
    } else {
        done.push(format!(
            "association written to {}",
            associations
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(" and ")
        ));
    }
    done.push(match cache {
        Edited::Wrote => "cache entry written".to_string(),
        Edited::Unchanged => "cache entry already in place".to_string(),
        Edited::Managed => "cache managed elsewhere, left as it is".to_string(),
    });
    log::info!(
        "registered trayscripter:// for {}: {}",
        desktop.display(),
        done.join("; ")
    );
    Ok(())
}

/// The MIME type a `trayscripter://` link reaches a desktop as.
#[cfg(all(unix, not(target_os = "macos")))]
const SCHEME_TYPE: &str = "x-scheme-handler/trayscripter";

/// The desktop entry that handles the scheme. Its name is also the association.
#[cfg(all(unix, not(target_os = "macos")))]
const DESKTOP_FILE: &str = "trayscripter-url.desktop";

/// The `Exec` field's program, quoted only if it has to be.
///
/// `xdg-open` — which Chromium and Brave hand a custom scheme to — takes the
/// first whitespace-separated word of `Exec` as the program and does not remove
/// quotes, so a quoted path is a program it cannot find and the URI falls back to
/// a browser. A path without a space needs no quotes at all.
#[cfg(all(unix, not(target_os = "macos")))]
fn exec_program(exe: &str) -> String {
    if exe.chars().any(char::is_whitespace) {
        format!("\"{exe}\"")
    } else {
        exe.to_string()
    }
}

/// Associate the scheme with this app in the user's `mimeapps.list`, or drop
/// that association.
///
/// The specification names two files and reads the configuration one first:
/// `$XDG_CONFIG_HOME/mimeapps.list`, then
/// `$XDG_DATA_HOME/applications/mimeapps.list`. Both are written, because an
/// implementation that predates that preference order — an older `xdg-mime`, a
/// desktop's own launcher — reads only the second, and the file is small.
#[cfg(all(unix, not(target_os = "macos")))]
fn set_association(
    present: bool,
) -> Result<(Vec<std::path::PathBuf>, Vec<std::path::PathBuf>), UrlError> {
    let mut paths: Vec<std::path::PathBuf> = Vec::new();
    if let Some(config) = dirs::config_dir() {
        paths.push(config.join("mimeapps.list"));
    }
    if let Some(data) = dirs::data_dir() {
        paths.push(data.join("applications").join("mimeapps.list"));
    }
    if paths.is_empty() {
        return Err(UrlError::Parse(
            "cannot locate the configuration or the data directory".to_string(),
        ));
    }
    let mut wrote = Vec::new();
    let mut managed = Vec::new();
    for path in paths {
        match edit_shared_file(&path, |text| association_edit(text, present))? {
            Edited::Wrote => wrote.push(path),
            // Counted as managed for the report: an unchanged file is already
            // in the state that was asked for, and the caller says so.
            Edited::Unchanged => {}
            Edited::Managed => managed.push(path),
        }
    }
    Ok((wrote, managed))
}

/// Merge this app's line into the desktop's `mimeinfo.cache`, or drop it.
///
/// The cache is what a desktop indexes handlers by: `update-desktop-database`
/// writes it from the entries' `MimeType` keys, and GIO — what Firefox and
/// Chromium resolve a scheme through — reads it to learn that the handler
/// exists at all. A machine without `desktop-file-utils` therefore has the
/// entry, the association, and still no handler; writing the one line the tool
/// would have written removes that dependency.
#[cfg(all(unix, not(target_os = "macos")))]
fn set_cache_entry(present: bool) -> Result<Edited, UrlError> {
    let Some(dir) = dirs::data_dir().map(|data| data.join("applications")) else {
        return Err(UrlError::Parse(
            "cannot locate the data directory".to_string(),
        ));
    };
    edit_shared_file(&dir.join("mimeinfo.cache"), |text| {
        cache_edit(text, present)
    })
}

/// What became of an edit of a file the desktop owns.
#[cfg(all(unix, not(target_os = "macos")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edited {
    /// The file now carries what the edit asked for.
    Wrote,
    /// It already did, so nothing was touched.
    Unchanged,
    /// It is a symlink — a home-manager module's, typically — and belongs to
    /// whoever wrote it, so it is left alone.
    Managed,
}

/// Rewrite a file the desktop owns: atomically, keeping the mode it had, and
/// leaving every line the edit returns. A symlink belongs to whoever wrote it.
#[cfg(all(unix, not(target_os = "macos")))]
fn edit_shared_file(
    path: &std::path::Path,
    edit: impl FnOnce(&str) -> String,
) -> Result<Edited, UrlError> {
    let previous = match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            log::debug!("{} is managed elsewhere; left alone", path.display());
            return Ok(Edited::Managed);
        }
        Ok(metadata) => Some(metadata),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            return Err(UrlError::Scheme(format!(
                "cannot read {}: {e}",
                path.display()
            )))
        }
    };
    let text = match &previous {
        Some(_) => std::fs::read_to_string(path)
            .map_err(|e| UrlError::Scheme(format!("cannot read {}: {e}", path.display())))?,
        None => String::new(),
    };
    let edited = edit(&text);
    if edited == text {
        return Ok(Edited::Unchanged);
    }
    // Nothing of ours was there and nothing of ours is wanted: creating an empty
    // file would only add a document the desktop did not have.
    if edited.is_empty() && previous.is_none() {
        return Ok(Edited::Unchanged);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| UrlError::Scheme(format!("cannot create {}: {e}", parent.display())))?;
    }
    let tmp = path.with_file_name(format!(
        ".{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    crate::fsutil::write_private(&tmp, edited.as_bytes())
        .map_err(|e| UrlError::Scheme(format!("cannot write {}: {e}", tmp.display())))?;
    // Every other line is the person's, so the file keeps the mode it had.
    if let Some(metadata) = &previous {
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode();
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode)).map_err(|e| {
            UrlError::Scheme(format!("cannot set the mode of {}: {e}", tmp.display()))
        })?;
    }
    std::fs::rename(&tmp, path)
        .map_err(|e| UrlError::Scheme(format!("cannot write {}: {e}", path.display())))?;
    log::debug!("updated {}", path.display());
    Ok(Edited::Wrote)
}

/// Add this app to the cache's list for the scheme, or take it out, keeping
/// every other type's line: the cache is the desktop's index, not this app's.
#[cfg(all(unix, not(target_os = "macos")))]
fn cache_edit(text: &str, present: bool) -> String {
    let key = format!("{SCHEME_TYPE}=");
    let mut lines: Vec<String> = Vec::new();
    let mut section = String::new();
    let mut ours = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            lines.push(line.to_string());
            continue;
        }
        if section != "[MIME Cache]" || !trimmed.starts_with(&key) {
            lines.push(line.to_string());
            continue;
        }
        ours = present;
        let mut apps: Vec<String> = trimmed[key.len()..]
            .split(';')
            .map(str::trim)
            .filter(|app| !app.is_empty())
            .map(str::to_string)
            .collect();
        apps.retain(|app| app != DESKTOP_FILE);
        if present {
            apps.push(DESKTOP_FILE.to_string());
        }
        if !apps.is_empty() {
            lines.push(format!("{key}{};", apps.join(";")));
        }
    }
    if present && !ours {
        let entry = format!("{key}{DESKTOP_FILE};");
        match lines.iter().position(|line| line.trim() == "[MIME Cache]") {
            Some(at) => lines.insert(at + 1, entry),
            None => {
                lines.push("[MIME Cache]".to_string());
                lines.push(entry);
            }
        }
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Set or drop this app's association in an `mimeapps.list` body, keeping every
/// other line: the file also carries the person's choices for every other type.
#[cfg(all(unix, not(target_os = "macos")))]
fn association_edit(text: &str, present: bool) -> String {
    let key = format!("{SCHEME_TYPE}=");
    let mut lines: Vec<String> = Vec::new();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            lines.push(line.to_string());
            continue;
        }
        let ours = matches!(
            section.as_str(),
            "[Default Applications]" | "[Added Associations]"
        ) && trimmed.starts_with(&key);
        if !ours {
            lines.push(line.to_string());
        }
    }
    if present {
        // A default is what a link follows; the added association is what makes
        // the handler one the desktop may offer at all.
        for (header, entry) in [
            (
                "[Default Applications]",
                format!("{SCHEME_TYPE}={DESKTOP_FILE}"),
            ),
            (
                "[Added Associations]",
                format!("{SCHEME_TYPE}={DESKTOP_FILE};"),
            ),
        ] {
            match lines.iter().position(|line| line.trim() == header) {
                Some(at) => lines.insert(at + 1, entry),
                None => {
                    lines.push(header.to_string());
                    lines.push(entry);
                }
            }
        }
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Make the desktop read the `applications` directory again.
#[cfg(all(unix, not(target_os = "macos")))]
fn update_desktop_database(dir: &std::path::Path) {
    match std::process::Command::new("update-desktop-database")
        .arg(dir)
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => log::warn!(
            "update-desktop-database exited with {status}; the handler may need a new session"
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => log::debug!(
            "update-desktop-database is not installed; the mimeapps.list association and the cache entry are written here instead"
        ),
        Err(e) => log::warn!("cannot run update-desktop-database: {e}"),
    }
}

/// Remove the `trayscripter://` handler for this user.
///
/// The association and the cache entry go first: they are this app's own lines,
/// and a link from another application has to stop being delivered even when the
/// entry they name belongs to someone else. Only an entry this app wrote is
/// removed: a symlink or a hand-written file with the same name belongs to
/// whoever made it.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn unregister_scheme() -> Result<(), UrlError> {
    set_association(false)?;
    let Some(data) = dirs::data_dir() else {
        log::debug!("no data directory, so there is no handler entry to remove");
        return Ok(());
    };
    let dir = data.join("applications");
    let desktop = dir.join(DESKTOP_FILE);
    match std::fs::symlink_metadata(&desktop) {
        Ok(metadata) if !metadata.is_file() => {
            log::debug!("{} is not a regular file; left alone", desktop.display());
        }
        Ok(_) => {
            let body = std::fs::read_to_string(&desktop)
                .map_err(|e| UrlError::Scheme(format!("cannot read {}: {e}", desktop.display())))?;
            if !body.contains(&format!("MimeType={SCHEME_TYPE};")) {
                log::debug!(
                    "{} was not written by this app; left alone",
                    desktop.display()
                );
            } else {
                std::fs::remove_file(&desktop).map_err(|e| {
                    UrlError::Scheme(format!("cannot remove {}: {e}", desktop.display()))
                })?;
                update_desktop_database(&dir);
                log::info!("unregistered trayscripter:// for {}", desktop.display());
            }
        }
        // No handler entry: the cache entry is still this app's to withdraw.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            return Err(UrlError::Scheme(format!(
                "cannot read {}: {e}",
                desktop.display()
            )))
        }
    }
    set_cache_entry(false)?;
    Ok(())
}

#[cfg(windows)]
pub fn register_scheme() -> Result<(), UrlError> {
    // Plain, not canonicalised: `canonicalize` answers with an extended-length
    // `\\?\C:\…` path, and that form is not what a registry command line or the
    // shell's own launcher accepts.
    let exe = std::env::current_exe()
        .map_err(|e| UrlError::Scheme(format!("cannot find the executable: {e}")))?;
    let exe = exe.to_string_lossy();
    let key = r"HKCU\Software\Classes\trayscripter";
    let command = format!("\"{exe}\" --url \"%1\"");
    for (path, name, value) in [
        (key, None, "URL:trayscripter"),
        (key, Some("URL Protocol"), ""),
        (
            r"HKCU\Software\Classes\trayscripter\shell\open\command",
            None,
            command.as_str(),
        ),
    ] {
        let mut process = std::process::Command::new("reg");
        process.args(["add", path]);
        match name {
            Some(name) => process.args(["/v", name]),
            None => process.arg("/ve"),
        };
        process.args(["/d", value, "/f"]);
        crate::platform::hide_console(&mut process);
        let status = process.status().map_err(|e| {
            UrlError::Scheme(format!(
                "cannot register the URL scheme: cannot run reg: {e}"
            ))
        })?;
        if !status.success() {
            return Err(UrlError::Scheme(format!(
                "cannot register the URL scheme: reg exited with {status}"
            )));
        }
    }
    log::info!("registered trayscripter:// as {command}");
    Ok(())
}

/// Remove the `trayscripter://` handler for this user.
///
/// A key that is not there is already what the caller asked for, and only this
/// app's key is deleted.
#[cfg(windows)]
pub fn unregister_scheme() -> Result<(), UrlError> {
    let key = r"HKCU\Software\Classes\trayscripter";
    let mut query = std::process::Command::new("reg");
    query
        .args(["query", key])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::platform::hide_console(&mut query);
    let status = query.status().map_err(|e| {
        UrlError::Scheme(format!(
            "cannot unregister the URL scheme: cannot run reg: {e}"
        ))
    })?;
    if !status.success() {
        return Ok(());
    }
    let mut delete = std::process::Command::new("reg");
    delete
        .args(["delete", key, "/f"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::platform::hide_console(&mut delete);
    let status = delete.status().map_err(|e| {
        UrlError::Scheme(format!(
            "cannot unregister the URL scheme: cannot run reg: {e}"
        ))
    })?;
    if !status.success() {
        return Err(UrlError::Scheme(format!(
            "cannot unregister the URL scheme: reg exited with {status}"
        )));
    }
    log::info!("unregistered trayscripter://");
    Ok(())
}

/// `lsregister`: the tool that tells LaunchServices what the bundles declare.
#[cfg(target_os = "macos")]
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

/// The `.app` around the running executable, when it runs from one.
///
/// The bundle is what LaunchServices registers: `…/Trayscripter.app/Contents/
/// MacOS/trayscripter` is three levels below it.
#[cfg(target_os = "macos")]
fn bundle_path() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    exe.ancestors()
        .nth(3)
        .filter(|dir| dir.join("Contents/Info.plist").is_file())
        .map(std::path::Path::to_path_buf)
}

#[cfg(target_os = "macos")]
pub fn register_scheme() -> Result<(), UrlError> {
    let Some(bundle) = bundle_path() else {
        return Err(UrlError::Scheme(
            "the URL scheme needs an app bundle on macOS: use the packaged Trayscripter.app and run its --register-scheme"
                .to_string(),
        ));
    };
    // LaunchServices reads the claim from the bundle's `Info.plist`; a bundle
    // without the URL type registers nothing, so say so instead of running
    // `lsregister` and reporting success.
    let plist_path = bundle.join("Contents/Info.plist");
    let plist = std::fs::read_to_string(&plist_path)
        .map_err(|e| UrlError::Scheme(format!("cannot read {}: {e}", plist_path.display())))?;
    if !plist.contains("CFBundleURLTypes") || !plist.contains("<string>trayscripter</string>") {
        return Err(UrlError::Scheme(format!(
            "{} does not declare the trayscripter URL type; use the packaged Trayscripter.app",
            plist_path.display()
        )));
    }
    let status = std::process::Command::new(LSREGISTER)
        .arg("-f")
        .arg(&bundle)
        .status()
        .map_err(|e| {
            UrlError::Scheme(format!(
                "cannot register the URL scheme: cannot run lsregister: {e}"
            ))
        })?;
    if !status.success() {
        return Err(UrlError::Scheme(format!(
            "cannot register the URL scheme: lsregister exited with {status}"
        )));
    }
    log::info!("registered trayscripter:// for {}", bundle.display());
    Ok(())
}

/// Tell LaunchServices to forget this bundle's claim.
///
/// Best effort by nature: the bundle's `Info.plist` still declares the URL
/// type, so macOS may register it again — the access level, not this call, is
/// what refuses a link.
#[cfg(target_os = "macos")]
pub fn unregister_scheme() -> Result<(), UrlError> {
    let Some(bundle) = bundle_path() else {
        log::debug!("not running from an app bundle; there is no claim to withdraw");
        return Ok(());
    };
    let status = std::process::Command::new(LSREGISTER)
        .arg("-u")
        .arg(&bundle)
        .status()
        .map_err(|e| {
            UrlError::Scheme(format!(
                "cannot unregister the URL scheme: cannot run lsregister: {e}"
            ))
        })?;
    if !status.success() {
        return Err(UrlError::Scheme(format!("lsregister exited with {status}")));
    }
    log::debug!("the bundle keeps declaring the URL type; macOS may register it again");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_loopback, name_from_url, Access, Source};

    /// The scheme entry points exist once per platform (`unix`, `windows`,
    /// `macos`) and every call site expects one error type. A body that still
    /// built a `String` compiled only on its own platform, which is how a
    /// macOS-only mismatch reached CI twice: pin that the six declarations are
    /// identical.
    #[test]
    fn the_platform_variants_of_the_scheme_entry_points_agree() {
        let source = include_str!("url.rs");
        let mut signatures: Vec<&str> = Vec::new();
        for line in source.lines() {
            let line = line.trim();
            if line.starts_with("pub fn register_scheme(")
                || line.starts_with("pub fn unregister_scheme(")
            {
                signatures.push(line);
            }
        }
        assert_eq!(signatures.len(), 6, "{signatures:?}");
        // Two names, three platforms each: the six declarations must agree on
        // the error type, which is the part a per-platform body can break.
        let error_type = |line: &str| {
            line.split("->")
                .nth(1)
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let first = error_type(signatures[0]);
        assert!(first.contains("UrlError"), "{first}");
        assert!(
            signatures.iter().all(|line| error_type(line) == first),
            "the platform variants disagree on their signature: {signatures:?}"
        );
    }

    /// A shell and a desktop normalise `scheme://verb` to `scheme://verb/` — the
    /// empty path becomes a slash — and the verb is still the verb. Windows
    /// hands the handler exactly that text.
    #[test]
    fn a_trailing_slash_after_the_verb_is_accepted() {
        use crate::url::{parse, Command};
        assert_eq!(
            parse("trayscripter://refreshallplugins/").map_err(|e| e.to_string()),
            Ok(Command::RefreshAllPlugins)
        );
        assert_eq!(
            parse("TRAYSCRIPTER://RefreshAllPlugins/").map_err(|e| e.to_string()),
            Ok(Command::RefreshAllPlugins)
        );
        let parsed = parse("trayscripter://notify/?title=Hi&body=there").unwrap();
        assert!(matches!(parsed, Command::Notify(_)), "{parsed:?}");
        // What Edge handed the handler: a slash before the query, not after it.
        assert_eq!(parse("trayscripter://addplugin/?name=inline.5m.sh&content=%23!%2Fbin%2Fsh%0Aecho%20Inline").map_err(|e| e.to_string()), Ok(Command::AddPlugin {
                name: Some("inline.5m.sh".into()),
                sources: crate::url::PluginSources::Single(crate::url::PluginSource::Content(
                    "#!/bin/sh\necho Inline".into()
                )),
            }));
        // A path is not a verb, and neither is a verb with something after it.
        for bad in [
            "trayscripter:///refreshallplugins",
            "trayscripter://a/b",
            "trayscripter://refreshallplugins//",
        ] {
            assert!(parse(bad).is_err(), "{bad} is not a verb");
        }
    }

    /// `xdg-open` reads the first word of `Exec` as the program and keeps the
    /// quotes, so a quoted path is a command it never finds; a path that needs
    /// quoting still gets it.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_exec_program_is_quoted_only_when_it_must_be() {
        use super::exec_program;
        assert_eq!(
            exec_program("/home/x/target/release/trayscripter"),
            "/home/x/target/release/trayscripter"
        );
        assert_eq!(
            exec_program("/Applications/Trayscripter Beta.app/Contents/MacOS/trayscripter"),
            "\"/Applications/Trayscripter Beta.app/Contents/MacOS/trayscripter\""
        );
        assert_eq!(exec_program("/tmp/a\tb"), "\"/tmp/a\tb\"");
    }

    /// The cache is the desktop's index of handlers, so our line is merged into
    /// it and every other type's line is left exactly as it was.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_cache_entry_is_merged_and_dropped() {
        use super::{cache_edit, DESKTOP_FILE, SCHEME_TYPE};
        let ours = format!("{SCHEME_TYPE}={DESKTOP_FILE};");

        let existing = "[MIME Cache]\nimage/png=gimp.desktop;\ntext/plain=a.desktop;b.desktop;\n";
        let added = cache_edit(existing, true);
        assert!(added.contains(&ours), "{added}");
        assert!(added.contains("image/png=gimp.desktop;"), "{added}");
        assert!(added.contains("text/plain=a.desktop;b.desktop;"), "{added}");
        // Adding twice does not build a list with our name in it twice.
        assert_eq!(cache_edit(&added, true), added);

        // Dropping it takes only our name out, and the type line goes with it.
        let dropped = cache_edit(&added, false);
        assert!(!dropped.contains(SCHEME_TYPE), "{dropped}");
        assert!(dropped.contains("image/png=gimp.desktop;"), "{dropped}");
        assert!(
            dropped.contains("text/plain=a.desktop;b.desktop;"),
            "{dropped}"
        );

        // Another application's entry for the same type keeps its place.
        let shared = cache_edit(
            "[MIME Cache]\nx-scheme-handler/trayscripter=other.desktop;\n",
            true,
        );
        assert!(
            shared
                .contains("x-scheme-handler/trayscripter=other.desktop;trayscripter-url.desktop;"),
            "{shared}"
        );
        assert_eq!(
            cache_edit(&shared, false),
            "[MIME Cache]\nx-scheme-handler/trayscripter=other.desktop;\n"
        );

        // A machine with no cache gets the section, and a no-op stays a no-op.
        let created = cache_edit("", true);
        assert_eq!(created, format!("[MIME Cache]\n{ours}\n"));
        assert_eq!(cache_edit("", false), "");
    }

    #[test]
    fn access_levels_allow_their_sources() {
        let table: [(Access, &[Source]); 4] = [
            (Access::Off, &[]),
            (Access::Internal, &[Source::Internal]),
            (Access::Cli, &[Source::Internal, Source::Cli]),
            (
                Access::All,
                &[Source::Internal, Source::Cli, Source::Handler],
            ),
        ];
        for (access, allowed) in table {
            for source in [Source::Internal, Source::Cli, Source::Handler] {
                assert_eq!(
                    access.allows(source),
                    allowed.contains(&source),
                    "{access:?} and {source:?}"
                );
            }
        }
    }

    /// A hand-edited name is the one place access can be widened by accident,
    /// so anything unreadable has to mean the closed level.
    #[test]
    fn access_names_parse_and_anything_else_is_off() {
        assert_eq!(Access::parse("ALL"), Access::All);
        assert_eq!(Access::parse(" cli "), Access::Cli);
        assert_eq!(Access::parse("internal"), Access::Internal);
        assert_eq!(Access::parse("off"), Access::Off);
        assert_eq!(Access::parse("nonsense"), Access::Off);
        assert_eq!(Access::parse(""), Access::Off);
    }

    /// `mimeapps.list` carries the person's choices for every type, so only this
    /// app's line may change, in either direction.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_association_is_added_and_dropped_without_touching_other_lines() {
        use super::{association_edit, DESKTOP_FILE, SCHEME_TYPE};
        let ours = format!("{SCHEME_TYPE}={DESKTOP_FILE}");

        // A file this app never touched gains two lines and keeps the rest.
        let existing = "[Default Applications]\ntext/plain=org.gnome.TextEditor.desktop\n\n\
                        [Removed Associations]\nimage/png=gimp.desktop\n";
        let added = association_edit(existing, true);
        assert!(
            added.contains(&format!("[Default Applications]\n{ours}\n")),
            "{added}"
        );
        assert!(
            added.contains(&format!("[Added Associations]\n{ours};\n")),
            "{added}"
        );
        assert!(
            added.contains("text/plain=org.gnome.TextEditor.desktop"),
            "{added}"
        );
        assert!(added.contains("image/png=gimp.desktop"), "{added}");
        // Adding twice does not duplicate the line: a re-registration rewrites
        // the same association.
        assert_eq!(association_edit(&added, true), added);

        // Dropping it leaves the rest byte for byte, and no trace of the key.
        let dropped = association_edit(&added, false);
        assert!(!dropped.contains(SCHEME_TYPE), "{dropped}");
        assert!(
            dropped.contains("text/plain=org.gnome.TextEditor.desktop"),
            "{dropped}"
        );
        assert!(dropped.contains("image/png=gimp.desktop"), "{dropped}");
        assert_eq!(association_edit(&dropped, false), dropped);

        // A file that did not exist is created with both sections and a newline.
        let created = association_edit("", true);
        assert!(created.ends_with('\n'), "{created}");
        assert!(created.starts_with("[Default Applications]\n"), "{created}");
        // Nothing to drop in an empty file, so nothing is written.
        assert_eq!(association_edit("", false), "");
    }

    /// A loopback source is decided from the URL's host, never from its text:
    /// a userinfo or a packed IPv4 address that merely looks like one must not
    /// count, because the warning is the reader's only hint about transport.
    #[test]
    fn loopback_is_decided_by_the_host() {
        for source in [
            "http://127.0.0.1:8080/x.sh",
            "http://localhost/x",
            "http://LOCALHOST:9/x",
            "http://[::1]/x",
            "https://127.0.0.1/x",
            // The WHATWG parser normalises a packed IPv4 literal, and the
            // request really does reach 127.0.0.1.
            "http://2130706433/x",
        ] {
            assert!(is_loopback(source), "{source} is loopback");
        }
        for source in [
            "http://127.0.0.1@evil.com/x",
            "https://example.com/x",
            "not a url",
        ] {
            assert!(!is_loopback(source), "{source} is not loopback");
        }
    }

    #[test]
    fn a_url_names_the_file_its_last_segment_gives() {
        assert_eq!(name_from_url("http://x/a/b.1m.sh?q=1"), "b.1m.sh");
        assert_eq!(name_from_url("http://x/"), "plugin.1m.sh");
        assert_eq!(name_from_url("http://x/.hidden"), "plugin.1m.sh");
        assert_eq!(name_from_url("http://x/a b.sh"), "plugin.1m.sh");
    }

    /// The final URI is what ureq reports after following redirects; only a
    /// plain-http destination below an https source counts as a downgrade.
    #[test]
    fn a_downgrade_is_https_that_lands_on_http() {
        assert!(super::scheme_downgraded("https://a/x", "http://a/x"));
        assert!(super::scheme_downgraded("HTTPS://a/x", "http://a/x"));
        assert!(!super::scheme_downgraded("http://a/x", "http://a/x"));
        assert!(!super::scheme_downgraded("https://a/x", "https://a/x"));
        assert!(!super::scheme_downgraded("https://a/x", "https://b/x"));
    }
}
