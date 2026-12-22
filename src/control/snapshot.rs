//! The configuration page's snapshot: every plugin's state, the configuration
//! itself, and the platform facts the page offers — as one bounded DTO.
//!
//! The builder takes its inputs rather than reaching for an `App`, so the DTO can
//! be built and checked without an event loop; the lengths here are the client's
//! read limit expressed as budgets, which is why they live with the shape they
//! bound.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::config::Config;
use crate::control::{LaunchDefaults, PluginSnapshot, Rendering, Snapshot};
use crate::host::PluginHost;
use crate::logging;
use crate::plugin::DisabledPlugin;
use crate::runner;
use crate::scheduler::{self, RefreshReason};
use crate::theme::Theme;

/// Characters kept from one rendered string in a snapshot.
const SNAPSHOT_LINE_LIMIT: usize = 1024;
/// Menu rows carried per snapshot body level.
const SNAPSHOT_ITEMS_LIMIT: usize = 2000;

/// What a snapshot is built from.
pub struct Inputs<'a> {
    pub host: &'a PluginHost,
    pub config: &'a Config,
    pub config_path: &'a Path,
    pub plugin_dir_override: &'a [PathBuf],
    pub theme: Theme,
    pub scale: f32,
    pub renderings: &'a [Option<Rendering>],
    pub disabled: &'a [DisabledPlugin],
    /// The prompt waiting for its answer, already checked for its lifetime.
    pub confirmation: Option<&'a crate::confirm::ConfirmationSummary>,
}

/// Build the page's snapshot from `input`.
pub fn snapshot(input: Inputs<'_>) -> Snapshot {
    let now = Instant::now();
    let wall = scheduler::now_millis();
    let mut inline_budget = SNAPSHOT_INLINE_LIMIT;
    let plugins = input
        .host
        .plugins()
        .iter()
        .enumerate()
        .map(|(index, state)| {
            let mut environment =
                runner::build_env(&state.plugin, RefreshReason::Manual, input.theme);
            let spec = input.config.environment(
                input
                    .config
                    .plugin_environment(&state.plugin.paths.name_part.clone()),
            );
            for var in spec.vars {
                let name = var.name.trim();
                if crate::config::env_name_ok(name) {
                    environment.insert(name.to_string(), var.value.clone());
                }
            }
            for (key, value) in runner::build_variables(&state.plugin) {
                environment.entry(key).or_insert(value);
            }
            let rendering = input.renderings.get(index).cloned().flatten();
            PluginSnapshot {
                id: state.plugin.id.clone(),
                name: state.plugin.paths.name.clone(),
                name_part: state.plugin.paths.name_part.clone(),
                interval_part: state.plugin.paths.interval_part.clone(),
                entry: state.plugin.entry().to_path_buf(),
                display_path: state.plugin.display_path().to_path_buf(),
                root: state.plugin.root().to_path_buf(),
                // Discovered plugins are enabled by definition: disabling
                // renames the file out of discovery, so the page's switch is
                // the discovery state, not a stored flag.
                enabled: true,
                running: state.is_running(),
                blocked: state.blocked().map(str::to_string),
                interval_secs: state.plugin.interval().map(|d| d.as_secs_f64()),
                // The DTO is bounded: a chatty plugin must not blow the
                // response past the client's read limit.
                schedule: clipped(&state.plugin.metadata.schedule, SNAPSHOT_LINE_LIMIT),
                schedule_errors: state
                    .schedule_errors
                    .iter()
                    .map(|error| clipped(error, SNAPSHOT_LINE_LIMIT))
                    .collect(),
                last_updated_ms: state.last_updated.map(|updated| {
                    wall - now.saturating_duration_since(updated).as_millis() as i64
                }),
                last_frame_ms: state.last_frame_ms,
                next_due_ms: state
                    .next_due
                    .map(|due| wall + due.saturating_duration_since(now).as_millis() as i64),
                error: state.error().map(|error| scheduler::RunError {
                    message: clipped(&error.message, SNAPSHOT_LINE_LIMIT),
                    detail: clipped(&error.detail, crate::control::SNAPSHOT_TEXT_LIMIT),
                }),
                rendering,
                output: state
                    .output
                    .as_ref()
                    .map(|output| bounded(output, &mut inline_budget)),
                last_run: state.last_run.as_ref().map(bounded_run),
                metadata: bounded_metadata(&state.plugin.metadata),
                environment: environment
                    .into_iter()
                    .map(|(key, value)| {
                        (
                            clipped(&key, SNAPSHOT_LINE_LIMIT),
                            clipped(&value, crate::control::SNAPSHOT_TEXT_LIMIT),
                        )
                    })
                    .collect(),
                variables: declared_variables(&state.plugin),
                logs: logging::plugin_recent(&state.plugin.id, 500)
                    .iter()
                    .map(bounded_log)
                    .collect(),
            }
        })
        .collect();
    Snapshot {
        version: env!("CARGO_PKG_VERSION").to_string(),
        config_path: input.config_path.to_path_buf(),
        config: input.config.clone(),
        plugin_dir_override: input.plugin_dir_override.to_vec(),
        log_path: logging::log_path(),
        log_start: logging::file_start_offset(),
        theme: format!("{:?}", input.theme).to_ascii_lowercase(),
        scale: input.scale,
        launch_defaults: LaunchDefaults {
            environment_command: crate::platform::default_environment_command(),
            environment_script: crate::platform::default_environment_script(),
            environment_path: crate::platform::default_environment_path(),
            presentation_command: crate::platform::default_presentation_command(),
            presentation_script: crate::platform::default_presentation_script(),
        },
        platform: std::env::consts::OS.to_string(),
        rich_unavailable: crate::webview::rich_unavailable_reason().map(str::to_string),
        logs: logging::recent(500).iter().map(bounded_log).collect(),
        plugins,
        disabled_plugins: input.disabled.to_vec(),
        confirmation: input.confirmation.cloned(),
    }
}

/// Inline symbols carried across the whole snapshot. A line cannot show
/// hundreds, and one long stdout line can contain tens of thousands.
const SNAPSHOT_INLINE_LIMIT: usize = 4096;

fn clipped(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push('\u{2026}');
    out
}

fn bounded_params(params: &crate::model::Params) -> crate::model::Params {
    let mut bounded = crate::model::Params::new();
    for (key, value) in params.iter() {
        bounded.insert(key, clipped(value, SNAPSHOT_LINE_LIMIT));
    }
    bounded
}

fn bounded_line(
    line: &crate::model::MenuLine,
    inline_budget: &mut usize,
) -> crate::model::MenuLine {
    let take = line.inline.len().min(*inline_budget);
    *inline_budget -= take;
    crate::model::MenuLine {
        title: clipped(&line.title, SNAPSHOT_LINE_LIMIT),
        params: bounded_params(&line.params),
        icon: line.icon.clone(),
        icon_filled: line.icon_filled,
        inline: line
            .inline
            .iter()
            .take(take)
            .map(|symbol| crate::model::InlineSymbol {
                index: symbol.index,
                icon: clipped(&symbol.icon, SNAPSHOT_LINE_LIMIT),
                filled: symbol.filled,
            })
            .collect(),
        spans: line
            .spans
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(bound_span)
            .collect(),
    }
}

fn bound_span(span: &crate::model::Span) -> crate::model::Span {
    match span {
        crate::model::Span::Text {
            text,
            color,
            bold,
            italic,
            underline,
            code,
        } => crate::model::Span::Text {
            text: clipped(text, SNAPSHOT_LINE_LIMIT),
            color: color.clone(),
            bold: *bold,
            italic: *italic,
            underline: *underline,
            code: *code,
        },
        crate::model::Span::Symbol { name, filled } => crate::model::Span::Symbol {
            name: clipped(name, SNAPSHOT_LINE_LIMIT),
            filled: *filled,
        },
    }
}

fn bounded_item(item: &crate::model::Item, inline_budget: &mut usize) -> crate::model::Item {
    crate::model::Item {
        line: bounded_line(&item.line, inline_budget),
        children: item
            .children
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|child| bounded_item(child, inline_budget))
            .collect(),
        separator: item.separator,
    }
}

fn bounded(output: &crate::model::Output, inline_budget: &mut usize) -> crate::model::Output {
    crate::model::Output {
        header: output
            .header
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|line| bounded_line(line, inline_budget))
            .collect(),
        body: output
            .body
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|item| bounded_item(item, inline_budget))
            .collect(),
        diagnostics: output
            .diagnostics
            .iter()
            .take(SNAPSHOT_ITEMS_LIMIT)
            .map(|diagnostic| crate::model::Diagnostic {
                line: diagnostic.line,
                severity: diagnostic.severity,
                message: clipped(&diagnostic.message, SNAPSHOT_LINE_LIMIT),
            })
            .collect(),
    }
}

/// Bound a log record so a chatty plugin cannot inflate a snapshot.
fn bounded_log(entry: &crate::logging::LogEntry) -> crate::logging::LogEntry {
    let mut bounded = entry.clone();
    bounded.message = clipped(&entry.message, SNAPSHOT_LINE_LIMIT);
    bounded
}

/// Bound the metadata strings a plugin file can set to any length.
fn bounded_metadata(metadata: &crate::metadata::Metadata) -> crate::metadata::Metadata {
    let mut bounded = metadata.clone();
    bounded.title = clipped(&metadata.title, SNAPSHOT_LINE_LIMIT);
    bounded.version = clipped(&metadata.version, SNAPSHOT_LINE_LIMIT);
    bounded.author = clipped(&metadata.author, SNAPSHOT_LINE_LIMIT);
    bounded.author_github = clipped(&metadata.author_github, SNAPSHOT_LINE_LIMIT);
    bounded.description = clipped(&metadata.description, SNAPSHOT_LINE_LIMIT);
    bounded.image = clipped(&metadata.image, SNAPSHOT_LINE_LIMIT);
    bounded.dependencies = clipped(&metadata.dependencies, SNAPSHOT_LINE_LIMIT);
    bounded.about_url = clipped(&metadata.about_url, SNAPSHOT_LINE_LIMIT);
    bounded.drop_types = clipped(&metadata.drop_types, SNAPSHOT_LINE_LIMIT);
    bounded.droptypes = metadata
        .droptypes
        .iter()
        .take(SNAPSHOT_ITEMS_LIMIT)
        .map(|item| clipped(item, SNAPSHOT_LINE_LIMIT))
        .collect();
    bounded.schedule = clipped(&metadata.schedule, SNAPSHOT_LINE_LIMIT);
    bounded.plugin_type = clipped(&metadata.plugin_type, SNAPSHOT_LINE_LIMIT);
    bounded.environment = metadata
        .environment
        .iter()
        .take(SNAPSHOT_ITEMS_LIMIT)
        .map(|(key, value)| {
            (
                clipped(key, SNAPSHOT_LINE_LIMIT),
                clipped(value, SNAPSHOT_LINE_LIMIT),
            )
        })
        .collect();
    bounded.variables = metadata
        .variables
        .iter()
        .take(SNAPSHOT_ITEMS_LIMIT)
        .map(|variable| {
            let mut variable = variable.clone();
            variable.name = clipped(&variable.name, SNAPSHOT_LINE_LIMIT);
            variable.default = clipped(&variable.default, SNAPSHOT_LINE_LIMIT);
            variable.description = clipped(&variable.description, SNAPSHOT_LINE_LIMIT);
            variable.options = variable
                .options
                .iter()
                .take(SNAPSHOT_ITEMS_LIMIT)
                .map(|option| clipped(option, SNAPSHOT_LINE_LIMIT))
                .collect();
            variable
        })
        .collect();
    bounded
}

/// Effective value of every declared variable, keyed by name. These are not
/// clipped: the configuration window submits them back, and a shortened value
/// would overwrite the user's file with a truncated one.
fn declared_variables(
    plugin: &crate::plugin::Plugin,
) -> std::collections::BTreeMap<String, String> {
    let values = runner::build_variables(plugin);
    plugin
        .metadata
        .variables
        .iter()
        .filter_map(|variable| {
            values
                .get(&variable.name)
                .map(|value| (variable.name.clone(), value.clone()))
        })
        .collect()
}

fn bounded_run(run: &scheduler::LastRun) -> scheduler::LastRun {
    let mut bounded = run.clone();
    bounded.stdout = clipped(&run.stdout, crate::control::SNAPSHOT_TEXT_LIMIT);
    bounded.stderr = clipped(&run.stderr, crate::control::SNAPSHOT_TEXT_LIMIT);
    bounded
}

/// The bounds that keep a snapshot inside a client's read limit. They are easy
/// to get wrong in a way nobody notices — a title cut mid-word, an icon column
/// that loses its offsets — so they are pinned here.
#[cfg(test)]
mod tests {
    use super::*;

    /// A long string is cut at the limit and says so with an ellipsis; a short
    /// one is returned unchanged and keeps its own bytes.
    #[test]
    fn a_long_line_is_cut_with_an_ellipsis() {
        assert_eq!(clipped("short", SNAPSHOT_LINE_LIMIT), "short");
        let long = "é".repeat(SNAPSHOT_LINE_LIMIT + 5);
        let cut = clipped(&long, SNAPSHOT_LINE_LIMIT);
        assert_eq!(cut.chars().count(), SNAPSHOT_LINE_LIMIT + 1);
        assert!(cut.ends_with('\u{2026}'), "the cut is marked");
        // Characters, not bytes: a multi-byte title is not split mid-character.
        assert!(cut.chars().all(|c| c == 'é' || c == '\u{2026}'));
        assert!(
            clipped(&long, SNAPSHOT_LINE_LIMIT).len() > SNAPSHOT_LINE_LIMIT,
            "the byte length is not the character limit"
        );
    }

    /// The inline-symbol budget is shared by the whole output, so a plugin
    /// cannot spend the client's limit on one line's symbols.
    #[test]
    fn the_inline_budget_runs_out_across_lines() {
        let symbol = |index: usize| crate::model::InlineSymbol {
            index,
            icon: "bell".to_string(),
            filled: false,
        };
        let line = |count: usize| crate::model::MenuLine {
            title: "row".to_string(),
            params: crate::model::Params::default(),
            icon: None,
            icon_filled: false,
            inline: (0..count).map(symbol).collect(),
            spans: Vec::new(),
        };
        let mut budget = 3usize;
        let first = bounded_line(&line(2), &mut budget);
        assert_eq!(first.inline.len(), 2);
        let second = bounded_line(&line(2), &mut budget);
        assert_eq!(second.inline.len(), 1, "the budget is shared");
        let third = bounded_line(&line(1), &mut budget);
        assert!(third.inline.is_empty(), "and then there is none left");
    }

    /// A body deeper or wider than the snapshot allows is cut, not dropped
    /// whole, and the shape it keeps is the shape it had.
    #[test]
    fn a_large_output_is_cut_not_lost() {
        let leaf = || crate::model::Item {
            line: crate::model::MenuLine {
                title: "leaf".to_string(),
                params: crate::model::Params::default(),
                icon: None,
                icon_filled: false,
                inline: Vec::new(),
                spans: Vec::new(),
            },
            children: Vec::new(),
            separator: false,
        };
        let mut item = leaf();
        for _ in 0..(SNAPSHOT_ITEMS_LIMIT + 10) {
            item.children.push(leaf());
        }
        let mut budget = SNAPSHOT_INLINE_LIMIT;
        let bounded = bounded_item(&item, &mut budget);
        assert_eq!(bounded.children.len(), SNAPSHOT_ITEMS_LIMIT);
        assert_eq!(bounded.line.title, "leaf");
    }
}
