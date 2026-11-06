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
    pub out: Option<PathBuf>,
    pub ui: bool,
    pub endpoint: Option<PathBuf>,
    pub ui_tab: Option<String>,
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
  --out <png>              Output path for --render-tray
  --ui                     Run the configuration UI window
  --endpoint <path>        Endpoint file written by the running tray app
  --ui-tab <name>          Initial tab: plugins, settings or logs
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
        out: None,
        ui: false,
        endpoint: None,
        ui_tab: None,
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
            "--out" => parsed.out = Some(PathBuf::from(value(&mut args, "--out")?)),
            "--ui" => parsed.ui = true,
            "--endpoint" => parsed.endpoint = Some(PathBuf::from(value(&mut args, "--endpoint")?)),
            "--ui-tab" => parsed.ui_tab = Some(value(&mut args, "--ui-tab")?),
            "--version" => parsed.version = true,
            "--help" | "-h" => parsed.help = true,
            other => bail!("unknown argument: {other}"),
        }
    }
    if parsed.render_tray.is_some() && parsed.out.is_none() {
        bail!("--render-tray requires --out <png>");
    }
    if parsed.endpoint.is_some() && !parsed.ui {
        bail!("--endpoint requires --ui");
    }
    if parsed.ui {
        if parsed.endpoint.is_none() {
            bail!("--ui requires --endpoint <path>");
        }
        if parsed.dump.is_some() || parsed.render_tray.is_some() || parsed.out.is_some() {
            bail!("--ui cannot be combined with --dump, --render-tray or --out");
        }
        if let Some(tab) = &parsed.ui_tab {
            let tab = tab.trim().to_ascii_lowercase();
            if !matches!(tab.as_str(), "plugins" | "settings" | "logs") {
                bail!("--ui-tab must be plugins, settings or logs, not {tab:?}");
            }
        }
    } else if parsed.ui_tab.is_some() {
        bail!("--ui-tab requires --ui");
    }
    Ok(parsed)
}

fn value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String> {
    args.next()
        .ok_or_else(|| anyhow::anyhow!("{flag} requires a value"))
}

pub fn run(args: &Args, config: &Config) -> Result<()> {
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
                plugin.name,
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
            .ok_or_else(|| anyhow::anyhow!("{}: no header line", plugin.name))?;
        let scale = crate::tray::render::scale_for(None, config.tray_scale);
        let rendered = crate::tray::render::render_line(line, theme::current(), scale)
            .ok_or_else(|| anyhow::anyhow!("{}: empty tray line", plugin.name))?;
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
            crate::menu::action::Action::RunBash { .. } => actions.push("bash"),
            crate::menu::action::Action::Stdin(_) => actions.push("stdin"),
            crate::menu::action::Action::Refresh => actions.push("refresh"),
        }
    }
    if crate::menu::action::webview_fallback(params) {
        actions.push("webview");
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
            "name": plugin.name,
            "entry": plugin.entry,
            "interval_secs": plugin.interval.map(|d| {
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
    fn ui_flags_require_each_other() {
        let error = parse(["--ui".to_string()]).unwrap_err().to_string();
        assert!(error.contains("--endpoint"), "{error}");
        let error = parse(["--endpoint".to_string(), "/tmp/x".to_string()])
            .unwrap_err()
            .to_string();
        assert!(error.contains("--ui"), "{error}");
        let args = parse([
            "--ui".to_string(),
            "--endpoint".to_string(),
            "/tmp/x".to_string(),
        ])
        .unwrap();
        assert!(args.ui);
        assert_eq!(args.endpoint, Some(PathBuf::from("/tmp/x")));
        assert!(parse([
            "--ui".to_string(),
            "--endpoint".to_string(),
            "/tmp/x".to_string(),
            "--dump".to_string(),
            "/p".to_string()
        ])
        .is_err());
    }
}
