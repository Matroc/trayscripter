use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::model::Output;
use crate::plugin::Plugin;
use crate::runner::RunResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshReason {
    FirstLaunch,
    Schedule,
    MenuOpen,
    Manual,
}

impl RefreshReason {
    pub fn as_str(self) -> &'static str {
        match self {
            RefreshReason::FirstLaunch => "FirstLaunch",
            RefreshReason::Schedule => "Schedule",
            RefreshReason::MenuOpen => "MenuOpen",
            RefreshReason::Manual => "Manual",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RunError {
    pub message: String,
    pub detail: String,
    pub last_updated: Instant,
}

#[derive(Debug)]
pub struct PluginState {
    pub plugin: Plugin,
    pub output: Option<Output>,
    pub raw: String,
    pub error: Option<RunError>,
    pub running: bool,
    pub child: Arc<Mutex<Option<u32>>>,
    pub next_due: Option<Instant>,
    pub header_index: usize,
    pub enabled: bool,
    pub last_updated: Option<Instant>,
    pub run_seq: u64,
}

impl PluginState {
    pub fn new(plugin: Plugin, enabled: bool) -> Self {
        Self {
            plugin,
            output: None,
            raw: String::new(),
            error: None,
            running: false,
            child: Arc::new(Mutex::new(None)),
            next_due: None,
            header_index: 0,
            enabled,
            last_updated: None,
            run_seq: 0,
        }
    }

    pub fn now_due(&self, now: Instant) -> bool {
        self.enabled && !self.running && self.next_due.is_some_and(|due| due <= now)
    }

    pub fn current_header(&self) -> Option<&crate::model::MenuLine> {
        let output = self.output.as_ref()?;
        if output.header.is_empty() {
            return None;
        }
        output.header.get(self.header_index % output.header.len())
    }

    pub fn advance_cycle(&mut self) {
        let Some(output) = &self.output else { return };
        if output.header.len() > 1 {
            self.header_index = (self.header_index + 1) % output.header.len();
        }
    }

    pub fn apply_result(&mut self, result: RunResult, reason: RefreshReason, now: Instant) {
        self.running = false;
        self.last_updated = Some(now);
        self.raw = result.stdout.clone();
        self.next_due = self
            .plugin
            .interval
            .and_then(|interval| due(now, Some(interval)));

        if result.timed_out {
            self.output = None;
            self.error = Some(RunError {
                message: "Plugin timed out".to_string(),
                detail: non_empty(&result.stderr),
                last_updated: now,
            });
            return;
        }
        match result.status {
            Some(0) => {
                if result.stdout.trim().is_empty() {
                    self.output = None;
                    self.error = None;
                } else {
                    self.output = Some(crate::parse::parse_output(&result.stdout));
                    self.error = None;
                }
            }
            status => {
                self.output = None;
                let message = match status {
                    Some(code) => format!("Plugin exited with status {code}"),
                    None => "Plugin was terminated".to_string(),
                };
                let detail = if result.stderr.trim().is_empty() {
                    result.stdout
                } else {
                    result.stderr
                };
                self.error = Some(RunError {
                    message,
                    detail,
                    last_updated: now,
                });
            }
        }
        log::debug!(
            "{} finished ({reason:?}), next due in {:?}",
            self.plugin.name,
            self.next_due.map(|due| due.saturating_duration_since(now))
        );
    }
}

fn non_empty(value: &str) -> String {
    if value.trim().is_empty() {
        String::new()
    } else {
        value.to_string()
    }
}

pub fn due(now: Instant, interval: Option<Duration>) -> Option<Instant> {
    interval.map(|interval| now + interval)
}

pub fn next_deadline(states: &[PluginState], now: Instant) -> Option<Instant> {
    states
        .iter()
        .filter(|state| state.enabled)
        .filter_map(|state| state.next_due)
        .filter(|due| *due >= now)
        .min()
        .or(Some(now + Duration::from_secs(1)))
}

/// Indices of plugins whose next due time has passed.
pub fn due_plugins(states: &[PluginState], now: Instant) -> Vec<usize> {
    states
        .iter()
        .enumerate()
        .filter(|(_, state)| state.now_due(now))
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasons_match_environment_strings() {
        assert_eq!(RefreshReason::FirstLaunch.as_str(), "FirstLaunch");
        assert_eq!(RefreshReason::Schedule.as_str(), "Schedule");
        assert_eq!(RefreshReason::MenuOpen.as_str(), "MenuOpen");
        assert_eq!(RefreshReason::Manual.as_str(), "Manual");
    }

    #[test]
    fn due_arithmetic() {
        let now = Instant::now();
        assert_eq!(due(now, None), None);
        assert_eq!(
            due(now, Some(Duration::from_secs(5))),
            Some(now + Duration::from_secs(5))
        );
    }
}
