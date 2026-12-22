use std::path::PathBuf;

use anyhow::{bail, Result};
use serde_json::json;

use crate::config::Config;
use crate::model::{has_action, Item, MenuLine, Params};
use crate::plugin::{self, Plugin};
use crate::runner;
use crate::scheduler::RefreshReason;
use crate::theme;

#[derive(Debug)]
pub struct Args {
    pub config: Option<PathBuf>,
    pub plugin_dirs: Vec<PathBuf>,
    pub log_level: Option<String>,
    pub dump: Option<PathBuf>,
    pub render_tray: Option<PathBuf>,
    pub render_menu: Option<PathBuf>,
    pub out: Option<PathBuf>,
    pub webview: Option<String>,
    pub webvieww: Option<f64>,
    pub webviewh: Option<f64>,
    pub zoom: Option<f64>,
    /// Print the generated reference tables and exit.
    pub dump_docs: bool,
    pub render_settings: bool,
    /// Ask the running instance to open its configuration window.
    pub open_settings: bool,
    /// Run a menu action of the running tray and exit: an action id, or
    /// `<plugin>:<row title>`. This is what a compositor's key binding runs.
    pub trigger: Option<String>,
    /// Run a `trayscripter://` command in the running tray and exit.
    pub url: Option<String>,
    /// Install the `trayscripter://` URL handler for this user.
    pub register_scheme: bool,
    /// Run the configuration window in its own process (internal: the tray
    /// starts it, and it asks for its page URL over the control protocol).
    pub settings_window: bool,
    /// A menu process: the spec file the tray wrote.
    pub menu_window: Option<std::path::PathBuf>,
    pub version: bool,
    pub help: bool,
}

pub const USAGE: &str = "\
trayscripter — SwiftBar/xbar/BitBar compatible tray app

Usage: trayscripter [OPTIONS]

Options:
  --config <path>          Configuration file
  --plugin-dir <path>      Plugin directory (repeatable)
  --log-level <level>      trace|debug|info|warn|error
  --dump <plugin>          Print parsed plugin output as JSON and exit
  --render-tray <plugin>   Render the first tray icon line to PNG and exit
  --render-menu <plugin>   Print the rich menu HTML for a plugin and exit
  --out <path>             Output path for --render-tray, --render-menu or
                           --render-settings
  --webview <url>          Open one embedded webview window and exit
  --webvieww <px>          Width of the --webview window (default 500)
  --webviewh <px>          Height of the --webview window (default 400)
  --zoom <factor>          Zoom of the --webview window (default 1)
  --render-settings        Print the configuration page HTML and exit
  --open-settings          Open the configuration window of the running tray
  --trigger <action>       Run a menu action of the running tray and exit:
                           an action id, or <plugin>:<row title>. Point a
                           compositor's key binding at this.
  --url <url>              Run a trayscripter:// command in the running tray:
                           refreshallplugins, refreshplugin, enableplugin,
                           disableplugin, toggleplugin, addplugin, notify,
                           setephemeralplugin
  --register-scheme        Install the trayscripter:// URL handler for this user
  --version                Print version
  --help                   Print this help
";

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args> {
    let mut parsed = Args {
        config: None,
        plugin_dirs: Vec::new(),
        log_level: None,
        dump: None,
        render_tray: None,
        render_menu: None,
        out: None,
        webview: None,
        webvieww: None,
        webviewh: None,
        zoom: None,
        dump_docs: false,
        render_settings: false,
        open_settings: false,
        trigger: None,
        url: None,
        register_scheme: false,
        settings_window: false,
        menu_window: None,
        version: false,
        help: false,
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => parsed.config = Some(PathBuf::from(value(&mut args, "--config")?)),
            "--plugin-dir" => parsed
                .plugin_dirs
                .push(PathBuf::from(value(&mut args, "--plugin-dir")?)),
            "--log-level" => parsed.log_level = Some(value(&mut args, "--log-level")?),
            "--dump" => parsed.dump = Some(PathBuf::from(value(&mut args, "--dump")?)),
            "--render-tray" => {
                parsed.render_tray = Some(PathBuf::from(value(&mut args, "--render-tray")?))
            }
            "--render-menu" => {
                parsed.render_menu = Some(PathBuf::from(value(&mut args, "--render-menu")?))
            }
            "--out" => parsed.out = Some(PathBuf::from(value(&mut args, "--out")?)),
            "--dump-docs" => parsed.dump_docs = true,
            "--webview" => parsed.webview = Some(value(&mut args, "--webview")?),
            "--webvieww" => {
                parsed.webvieww = Some(number(&mut args, "--webvieww")?);
            }
            "--webviewh" => {
                parsed.webviewh = Some(number(&mut args, "--webviewh")?);
            }
            "--zoom" => parsed.zoom = Some(number(&mut args, "--zoom")?),
            "--render-settings" => parsed.render_settings = true,
            "--open-settings" => parsed.open_settings = true,
            "--trigger" => parsed.trigger = Some(value(&mut args, "--trigger")?),
            "--url" => parsed.url = Some(value(&mut args, "--url")?),
            "--register-scheme" => parsed.register_scheme = true,
            "--settings-window" => parsed.settings_window = true,
            "--menu-window" => {
                parsed.menu_window =
                    Some(std::path::PathBuf::from(value(&mut args, "--menu-window")?))
            }
            "--version" => parsed.version = true,
            "--help" | "-h" => parsed.help = true,
            other => bail!("unknown argument: {other}"),
        }
    }
    if parsed.render_tray.is_some() && parsed.out.is_none() {
        bail!("--render-tray requires --out <png>");
    }
    if parsed.webview.is_none()
        && (parsed.webvieww.is_some() || parsed.webviewh.is_some() || parsed.zoom.is_some())
    {
        bail!("--webvieww, --webviewh and --zoom require --webview <url>");
    }
    for (flag, value) in [
        ("--webvieww", parsed.webvieww),
        ("--webviewh", parsed.webviewh),
        ("--zoom", parsed.zoom),
    ] {
        if let Some(value) = value {
            if !value.is_finite() || value <= 0.0 {
                bail!("{flag} must be a positive number, not {value}");
            }
        }
    }
    let one_shots: Vec<&str> = [
        ("--dump", parsed.dump.is_some()),
        ("--render-tray", parsed.render_tray.is_some()),
        ("--render-menu", parsed.render_menu.is_some()),
        ("--webview", parsed.webview.is_some()),
        ("--dump-docs", parsed.dump_docs),
    ]
    .into_iter()
    .filter_map(|(flag, set)| set.then_some(flag))
    .collect();
    if one_shots.len() > 1 {
        bail!("{} cannot be combined", one_shots.join(" and "));
    }
    let talks_to_tray = parsed.open_settings
        || parsed.trigger.is_some()
        || parsed.url.is_some()
        || parsed.register_scheme;
    if talks_to_tray
        && (parsed.dump.is_some()
            || parsed.render_tray.is_some()
            || parsed.render_menu.is_some()
            || parsed.webview.is_some()
            || parsed.render_settings)
    {
        bail!(
            "--open-settings, --trigger, --url and --register-scheme talk to the running tray and cannot be combined with an output command"
        );
    }
    if parsed.url.is_some() && (parsed.open_settings || parsed.trigger.is_some()) {
        bail!("--url cannot be combined with --open-settings or --trigger");
    }
    // Registration returns before any command that talks to the tray, so the
    // combination would silently drop the other one.
    if parsed.register_scheme
        && (parsed.open_settings || parsed.trigger.is_some() || parsed.url.is_some())
    {
        bail!("--register-scheme cannot be combined with --open-settings, --trigger or --url");
    }
    if parsed.render_settings
        && (parsed.dump.is_some()
            || parsed.render_tray.is_some()
            || parsed.render_menu.is_some()
            || parsed.webview.is_some()
            || parsed.dump_docs)
    {
        bail!("--render-settings cannot be combined with --dump, --render-tray, --render-menu or --webview");
    }
    Ok(parsed)
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String> {
    args.next()
        .ok_or_else(|| anyhow::anyhow!("{flag} requires a value"))
}

fn number(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<f64> {
    let raw = value(args, flag)?;
    raw.trim()
        .parse::<f64>()
        .map_err(|_| anyhow::anyhow!("{flag} needs a number, not {raw:?}"))
}

pub fn run(args: &Args, config: &Config) -> Result<()> {
    if args.render_settings {
        let page = crate::settings::page();
        match &args.out {
            Some(out) => std::fs::write(out, page)
                .map_err(|e| anyhow::anyhow!("cannot write {}: {e}", out.display()))?,
            None => print!("{page}"),
        }
        return Ok(());
    }
    if let Some(url) = &args.webview {
        return crate::webview::run_standalone(
            url,
            (
                args.webvieww.unwrap_or(500.0),
                args.webviewh.unwrap_or(400.0),
            ),
            crate::webview::parse_zoom(&args.zoom.unwrap_or(1.0).to_string()),
            config.webview_devtools,
        );
    }
    if args.dump_docs {
        print!("{}", crate::params::render::all());
        return Ok(());
    }
    if let Some(path) = &args.render_menu {
        let plugin = plugin::load_one(path, config)?;
        let (result, output) = execute(&plugin, config);
        let output = output.ok_or_else(|| {
            // The stderr is what says why: a plugin killed by a signal, a shell
            // that cannot find its interpreter, a path that is not there.
            let stderr = result.stderr.trim();
            anyhow::anyhow!(
                "{}: no output to render ({}){}",
                plugin.name(),
                if result.timed_out {
                    "timed out".to_string()
                } else {
                    format!("status {:?}", result.status)
                },
                if stderr.is_empty() {
                    String::new()
                } else {
                    format!(": {}", stderr.lines().next().unwrap_or_default())
                }
            )
        })?;
        let mut state = crate::scheduler::PluginState::new(plugin.clone());
        state.output = Some(output);
        let theme = theme::current();
        let model = crate::menu::model(
            0,
            std::slice::from_ref(&state),
            &[],
            false,
            theme,
            2.0,
            // What the dropdown shows on this platform, not the reference view:
            // a compact item's menu starts with the line it stands for.
            crate::tray::compact_items(config),
        )
        .map_err(|e| anyhow::anyhow!("{}: {e}", plugin.name()))?;
        let html = crate::menu::html::document(
            &plugin,
            &model.nodes,
            crate::menu::html::MenuAnchor::Click { x: 8.0, y: 8.0 },
            theme,
            2.0,
            config.menu_scale,
            // The inspection command writes a document, not a surface.
            false,
            crate::webview::system_font_px(),
            false,
            // Inspection shows the page as the platform would: `auto` decides.
            config.menu_shadow_enabled(),
            config.hide_empty_icon_column,
        );
        match &args.out {
            Some(out) => std::fs::write(out, html)
                .map_err(|e| anyhow::anyhow!("cannot write {}: {e}", out.display()))?,
            None => print!("{html}"),
        }
        return Ok(());
    }
    if let Some(path) = &args.dump {
        let plugin = plugin::load_one(path, config)?;
        let (result, output) = execute(&plugin, config);
        let json = dump_json(&plugin, &result, output.as_ref());
        println!("{}", serde_json::to_string_pretty(&json)?);
        return Ok(());
    }
    if let Some(path) = &args.render_tray {
        let out = args
            .out
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("--render-tray requires --out <png>"))?;
        let plugin = plugin::load_one(path, config)?;
        let (result, output) = execute(&plugin, config);
        let output = output.ok_or_else(|| {
            anyhow::anyhow!(
                "{}: no output to render ({})",
                plugin.name(),
                if result.timed_out {
                    "timed out".to_string()
                } else {
                    format!("status {:?}", result.status)
                }
            )
        })?;
        let line = output
            .header
            .first()
            .ok_or_else(|| anyhow::anyhow!("{}: no header line", plugin.name()))?;
        let scale = crate::tray::render::scale_for(None, config.tray_scale);
        let theme = theme::current();
        let view = crate::present::row(
            line,
            &crate::present::tray_context(
                theme,
                scale,
                Some(plugin.working_dir()),
                (15.0 * scale).round().max(1.0) as u32,
                &plugin.id,
            ),
        );
        let rendered = crate::tray::render::render_line(&view, theme, scale)
            .ok_or_else(|| anyhow::anyhow!("{}: empty tray line", plugin.name()))?;
        rendered.image.save(out)?;
        return Ok(());
    }
    Ok(())
}

fn execute(plugin: &Plugin, config: &Config) -> (runner::RunResult, Option<crate::model::Output>) {
    let child = std::sync::Arc::new(std::sync::Mutex::new(None));
    let request = runner::RunRequest {
        plugin,
        reason: RefreshReason::Manual,
        cfg: config,
        theme: theme::current(),
        item_args: Vec::new(),
        seq: 0,
        cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        data_root: None,
        cache_root: None,
        url_env: std::collections::BTreeMap::new(),
    };
    let result = runner::run(&request, &child);
    let output =
        if result.status == Some(0) && !result.timed_out && !result.stdout.trim().is_empty() {
            Some(crate::parse::parse_output(&result.stdout))
        } else {
            None
        };
    (result, output)
}

fn actions_for(params: &Params) -> Vec<&'static str> {
    let mut actions = Vec::new();
    for action in crate::menu::action::plan(params) {
        match action {
            crate::menu::action::Action::OpenUrl(_) => actions.push("href"),
            // The dump names the parameter, and a scheme row is an `href`.
            crate::menu::action::Action::Scheme(_) => actions.push("href"),
            crate::menu::action::Action::WebView(_) => actions.push("webview"),
            crate::menu::action::Action::RunBash { .. } => actions.push("bash"),
            crate::menu::action::Action::Stdin(_) => actions.push("stdin"),
            crate::menu::action::Action::Refresh => actions.push("refresh"),
        }
    }
    actions
}

fn inline_json(line: &MenuLine) -> serde_json::Value {
    line.inline
        .iter()
        .map(|symbol| {
            json!({
                "index": symbol.index,
                "icon": symbol.icon,
                "filled": symbol.filled,
            })
        })
        .collect()
}

fn line_json(line: &MenuLine) -> serde_json::Value {
    let params: serde_json::Map<String, serde_json::Value> = line
        .params
        .iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    json!({
        "title": line.title,
        "spans": line.spans,
        "params": params,
        "icon": line.icon,
        "icon_filled": line.icon_filled,
        "inline": inline_json(line),
        "actions": actions_for(&line.params),
    })
}

fn item_json(item: &Item) -> serde_json::Value {
    if item.separator {
        return json!({
            "title": "",
            "spans": [],
            "params": {},
            "separator": true,
            "disabled": false,
            "checked": false,
            "icon": null,
            "icon_filled": false,
            "inline": [],
            "tooltip": null,
            "actions": [],
            "children": [],
        });
    }
    let params: serde_json::Map<String, serde_json::Value> = item
        .line
        .params
        .iter()
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    let disabled = item.line.params.bool("disabled", false)
        || (!has_action(&item.line.params) && item.children.is_empty());
    json!({
        "title": item.line.title,
        "spans": item.line.spans,
        "params": params,
        "separator": false,
        "disabled": disabled,
        "checked": item.line.params.bool("checked", false),
        "icon": item.line.icon,
        "icon_filled": item.line.icon_filled,
        "inline": inline_json(&item.line),
        "tooltip": item.line.params.get("tooltip"),
        "actions": actions_for(&item.line.params),
        "children": item.children.iter().map(item_json).collect::<Vec<_>>(),
    })
}

fn metadata_json(plugin: &Plugin) -> serde_json::Value {
    let metadata = &plugin.metadata;
    let variables: Vec<_> = plugin
        .metadata
        .variables
        .iter()
        .map(|variable| {
            json!({
                "name": variable.name,
                "type": match variable.kind {
                    crate::metadata::VariableKind::String => "string",
                    crate::metadata::VariableKind::Number => "number",
                    crate::metadata::VariableKind::Boolean => "boolean",
                    crate::metadata::VariableKind::Select => "select",
                },
                "default": variable.default,
                "description": variable.description,
                "options": variable.options,
            })
        })
        .collect();
    json!({
        "title": metadata.title,
        "version": metadata.version,
        "author": metadata.author,
        "author_github": metadata.author_github,
        "description": metadata.description,
        "image": metadata.image,
        "dependencies": metadata.dependencies,
        "about_url": metadata.about_url,
        "drop_types": metadata.drop_types,
        "schedule": metadata.schedule,
        "plugin_type": metadata.plugin_type,
        "hide_about": metadata.hide_about,
        "hide_run_in_terminal": metadata.hide_run_in_terminal,
        "hide_last_updated": metadata.hide_last_updated,
        "hide_disable_plugin": metadata.hide_disable_plugin,
        "hide_swiftbar": metadata.hide_swiftbar,
        "environment": metadata.environment,
        "run_in_bash": metadata.run_in_bash,
        "refresh_on_open": metadata.refresh_on_open,
        "refresh_running_streamable": metadata.refresh_running_streamable,
        "refresh_delay_secs": metadata.refresh_delay_secs,
        "collapse_on_close": metadata.collapse_on_close,
        "persistent_web_view": metadata.persistent_web_view,
        "use_trailing_stream_separator": metadata.use_trailing_stream_separator,
        "always_visible": metadata.always_visible,
        "variables": variables,
    })
}

fn dump_json(
    plugin: &Plugin,
    result: &runner::RunResult,
    output: Option<&crate::model::Output>,
) -> serde_json::Value {
    let header: Vec<_> = output
        .map(|output| output.header.iter().map(line_json).collect())
        .unwrap_or_default();
    let menu: Vec<_> = output
        .map(|output| output.body.iter().map(item_json).collect())
        .unwrap_or_default();
    let error = if result.timed_out {
        Some(json!({"message": "Plugin timed out", "detail": result.stderr}))
    } else if result.status != Some(0) {
        Some(json!({
            "message": result.status
                .map(|code| format!("Plugin exited with status {code}"))
                .unwrap_or_else(|| "Plugin was terminated".to_string()),
            "detail": if result.stderr.is_empty() { &result.stdout } else { &result.stderr },
        }))
    } else {
        None
    };
    json!({
        "plugin": {
            "id": plugin.id,
            "name": plugin.name(),
            "entry": plugin.entry(),
            "interval_secs": plugin.interval().map(|d| {
                if d.subsec_nanos() == 0 {
                    serde_json::json!(d.as_secs())
                } else {
                    serde_json::json!(d.as_secs_f64())
                }
            }),
            "metadata": metadata_json(plugin),
        },
        "header": header,
        "menu": menu,
        "error": error,
        "diagnostics": output.map(|output| &output.diagnostics).cloned().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flags() {
        let args = parse([
            "--config".to_string(),
            "/tmp/c.toml".to_string(),
            "--plugin-dir".to_string(),
            "/a".to_string(),
            "--plugin-dir".to_string(),
            "/b".to_string(),
            "--log-level".to_string(),
            "debug".to_string(),
        ])
        .unwrap();
        assert_eq!(args.config, Some(PathBuf::from("/tmp/c.toml")));
        assert_eq!(args.plugin_dirs, [PathBuf::from("/a"), PathBuf::from("/b")]);
        assert_eq!(args.log_level.as_deref(), Some("debug"));
    }

    #[test]
    fn unknown_flag_is_an_error() {
        assert!(parse(["--nope".to_string()]).is_err());
    }

    #[test]
    fn webview_flags_are_validated() {
        assert!(parse(["--webvieww".to_string(), "640".to_string(),]).is_err());
        assert!(parse([
            "--webview".to_string(),
            "https://example.com".to_string(),
            "--webvieww".to_string(),
            "640".to_string(),
            "--webviewh".to_string(),
            "480".to_string(),
            "--zoom".to_string(),
            "1.5".to_string(),
        ])
        .is_ok());
        assert!(parse([
            "--webview".to_string(),
            "https://example.com".to_string(),
            "--zoom".to_string(),
            "-1".to_string(),
        ])
        .is_err());
        assert!(parse([
            "--webview".to_string(),
            "https://example.com".to_string(),
            "--zoom".to_string(),
            "wide".to_string(),
        ])
        .is_err());
    }

    #[test]
    fn one_shot_commands_are_exclusive() {
        assert!(parse([
            "--dump".to_string(),
            "/p".to_string(),
            "--render-menu".to_string(),
            "/p".to_string(),
        ])
        .is_err());
        assert!(parse([
            "--render-menu".to_string(),
            "/p".to_string(),
            "--out".to_string(),
            "/tmp/menu.html".to_string(),
        ])
        .is_ok());
        assert!(parse([
            "--render-menu".to_string(),
            "/p".to_string(),
            "--render-settings".to_string(),
        ])
        .is_err());
        assert!(parse(["--render-settings".to_string()]).is_ok());
        assert!(parse([
            "--render-settings".to_string(),
            "--out".to_string(),
            "/tmp/settings.html".to_string(),
        ])
        .is_ok());
    }

    #[test]
    fn render_settings_is_exclusive() {
        assert!(parse([
            "--render-settings".to_string(),
            "--dump".to_string(),
            "/p".to_string(),
        ])
        .is_err());
    }
}
