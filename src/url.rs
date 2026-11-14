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
        /// The file name for inline content; `None` derives it from the URL.
        name: Option<String>,
        source: PluginSource,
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

/// The script of an ephemeral plugin, inline or downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EphemeralBody {
    Content(String),
    Url(String),
}

/// Parse `trayscripter://<verb>?<query>` into a command.
pub fn parse(url: &str) -> Result<Command, String> {
    let malformed = || format!("not a trayscripter:// url: {url}");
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
    if verb.is_empty() || verb.contains('/') {
        return Err(malformed());
    }
    let params = query_params(query);
    match verb.to_ascii_lowercase().as_str() {
        "refreshallplugins" => Ok(Command::RefreshAllPlugins),
        "refreshplugin" => refresh_plugin(&params),
        "enableplugin" => set_plugin_enabled(&params, "enableplugin", Some(true)),
        "disableplugin" => set_plugin_enabled(&params, "disableplugin", Some(false)),
        "toggleplugin" => set_plugin_enabled(&params, "toggleplugin", None),
        "addplugin" => add_plugin(&params),
        "notify" => Ok(Command::Notify(notification(&params))),
        "setephemeralplugin" => set_ephemeral_plugin(&params),
        other => Err(format!("unknown url command: {other}")),
    }
}

fn refresh_plugin(params: &Params) -> Result<Command, String> {
    let name = params.non_empty("name");
    let index = match params.non_empty("index") {
        Some(raw) => Some(
            raw.parse::<usize>()
                .map_err(|_| format!("refreshplugin index is not a number: {raw:?}"))?,
        ),
        None => None,
    };
    if name.is_none() && index.is_none() {
        return Err("refreshplugin needs ?name= or ?index=".to_string());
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

fn set_plugin_enabled(params: &Params, verb: &str, state: Option<bool>) -> Result<Command, String> {
    let name = params
        .non_empty("name")
        .ok_or_else(|| format!("{verb} needs ?name="))?;
    Ok(Command::SetPluginEnabled { name, state })
}

fn add_plugin(params: &Params) -> Result<Command, String> {
    let src = params.non_empty("src");
    let content = params.non_empty("content");
    if src.is_some() && content.is_some() {
        return Err("addplugin takes ?src= or ?content=, not both".to_string());
    }
    if let Some(src) = src {
        if !is_http_url(&src) {
            return Err("addplugin needs ?src=http(s)://…".to_string());
        }
        return Ok(Command::AddPlugin {
            name: None,
            source: PluginSource::Url(src),
        });
    }
    if let Some(content) = content {
        let name = params
            .non_empty("name")
            .ok_or_else(|| "addplugin with content needs ?name=".to_string())?;
        if !valid_name(&name) {
            return Err(format!("invalid plugin name {name:?}"));
        }
        if content.len() > MAX_PLUGIN_BYTES {
            return Err(format!("content is larger than {MAX_PLUGIN_BYTES} bytes"));
        }
        return Ok(Command::AddPlugin {
            name: Some(name),
            source: PluginSource::Content(content),
        });
    }
    Err("addplugin needs ?src=http(s)://… or ?name=&content=".to_string())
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

fn set_ephemeral_plugin(params: &Params) -> Result<Command, String> {
    let name = params
        .non_empty("name")
        .ok_or_else(|| "setephemeralplugin needs ?name=".to_string())?;
    if !valid_name(&name) {
        return Err(format!("invalid ephemeral plugin name {name:?}"));
    }
    let content = params.non_empty("content");
    let src = params.get("src");
    if content.is_some() && src.is_some_and(|src| !src.trim().is_empty()) {
        return Err("setephemeralplugin takes ?content= or ?src=, not both".to_string());
    }
    let body = match src {
        Some(src) => {
            if !is_http_url(src.trim()) {
                return Err("setephemeralplugin needs ?src=http(s)://…".to_string());
            }
            EphemeralBody::Url(src.trim().to_string())
        }
        None => {
            let content = content.unwrap_or_default();
            if content.len() > MAX_PLUGIN_BYTES {
                return Err(format!("content is larger than {MAX_PLUGIN_BYTES} bytes"));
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

fn query_params(query: &str) -> Params {
    let mut map = BTreeMap::new();
    if query.is_empty() {
        return Params { map };
    }
    for item in query.split('&') {
        if item.is_empty() {
            continue;
        }
        let (key, value) = match item.split_once('=') {
            Some((key, value)) => (key, value),
            None => (item, ""),
        };
        map.insert(
            crate::webview::percent_decode(key).to_lowercase(),
            crate::webview::percent_decode(value),
        );
    }
    Params { map }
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
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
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
pub fn download(src: &str) -> Result<Vec<u8>, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut response = agent
        .get(src)
        .call()
        .map_err(|e| format!("cannot download {src}: {e}"))?;
    if response
        .body()
        .content_length()
        .is_some_and(|len| len > MAX_PLUGIN_BYTES as u64)
    {
        return Err(format!("plugin is larger than {MAX_PLUGIN_BYTES} bytes"));
    }
    // One byte past the limit, so a body that did not announce its size is
    // caught as well.
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_PLUGIN_BYTES as u64 + 1)
        .read_to_vec()
        .map_err(|e| match e {
            // The reader stops with its own error at the limit, which is not a
            // read failure: say what actually happened.
            ureq::Error::BodyExceedsLimit(_) => {
                format!("plugin is larger than {MAX_PLUGIN_BYTES} bytes")
            }
            other => format!("cannot read {src}: {other}"),
        })?;
    // A body of exactly one byte past the limit reads to the end without an
    // error, so its length is still checked.
    if bytes.len() > MAX_PLUGIN_BYTES {
        return Err(format!("plugin is larger than {MAX_PLUGIN_BYTES} bytes"));
    }
    Ok(bytes)
}

/// Install the `trayscripter://` handler for this user.
///
/// The desktop finds a handler through a registration of its own; which one is
/// platform-specific, and macOS needs a bundle rather than a flag.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn register_scheme() -> Result<(), String> {
    let data = dirs::data_dir()
        .ok_or_else(|| "cannot register the URL scheme: no data directory".to_string())?;
    let dir = data.join("applications");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let exe = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| format!("cannot find the executable: {e}"))?;
    let exe = exe.to_string_lossy();
    if exe.contains('"') {
        return Err("cannot register the URL scheme: the executable path contains a quote".into());
    }
    let desktop = dir.join("trayscripter-url.desktop");
    let body = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=trayscripter URL handler\n\
         Exec=\"{exe}\" --url %u\n\
         NoDisplay=true\n\
         MimeType=x-scheme-handler/trayscripter;\n"
    );
    // `applications/` is predictable, so a symlink planted there must not make
    // this truncate another file.
    crate::fsutil::write_private(&desktop, body.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", desktop.display()))?;
    match std::process::Command::new("update-desktop-database")
        .arg(&dir)
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => log::warn!(
            "update-desktop-database exited with {status}; the handler may need a new session"
        ),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => log::info!(
            "update-desktop-database is not installed; the handler is registered but the desktop may cache the old list"
        ),
        Err(e) => log::warn!("cannot run update-desktop-database: {e}"),
    }
    log::info!("registered trayscripter:// for {}", desktop.display());
    Ok(())
}

#[cfg(windows)]
pub fn register_scheme() -> Result<(), String> {
    let exe = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| format!("cannot find the executable: {e}"))?;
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
        let status = process
            .status()
            .map_err(|e| format!("cannot register the URL scheme: cannot run reg: {e}"))?;
        if !status.success() {
            return Err(format!(
                "cannot register the URL scheme: reg exited with {status}"
            ));
        }
    }
    log::info!("registered trayscripter:// under HKCU\\Software\\Classes");
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn register_scheme() -> Result<(), String> {
    let exe = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|e| format!("cannot find the executable: {e}"))?;
    // `…/Trayscripter.app/Contents/MacOS/trayscripter`
    let bundle = exe
        .ancestors()
        .nth(3)
        .filter(|dir| dir.join("Contents/Info.plist").is_file());
    let Some(bundle) = bundle else {
        return Err(
            "the URL scheme needs an app bundle on macOS: use the packaged Trayscripter.app and run its --register-scheme"
                .to_string(),
        );
    };
    // LaunchServices reads the claim from the bundle's `Info.plist`; a bundle
    // without the URL type registers nothing, so say so instead of running
    // `lsregister` and reporting success.
    let plist_path = bundle.join("Contents/Info.plist");
    let plist = std::fs::read_to_string(&plist_path)
        .map_err(|e| format!("cannot read {}: {e}", plist_path.display()))?;
    if !plist.contains("CFBundleURLTypes") || !plist.contains("<string>trayscripter</string>") {
        return Err(format!(
            "{} does not declare the trayscripter URL type; use the packaged Trayscripter.app",
            plist_path.display()
        ));
    }
    let lsregister
        = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
    let status = std::process::Command::new(lsregister)
        .arg("-f")
        .arg(bundle)
        .status()
        .map_err(|e| format!("cannot register the URL scheme: cannot run lsregister: {e}"))?;
    if !status.success() {
        return Err(format!(
            "cannot register the URL scheme: lsregister exited with {status}"
        ));
    }
    log::info!("registered trayscripter:// for {}", bundle.display());
    Ok(())
}
