use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::model::Output;
use crate::plugin::Plugin;
use crate::runner::{ChildHandle, RunResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunError {
    pub message: String,
    pub detail: String,
}

/// The raw outcome of the most recent run, kept for the configuration UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastRun {
    pub reason: RefreshReason,
    pub status: Option<i32>,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    /// Unix epoch milliseconds.
    pub finished_ms: i64,
}

/// Unix epoch milliseconds for the current instant.
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug)]
pub struct PluginState {
    pub plugin: Plugin,
    pub output: Option<Output>,
    pub error: Option<RunError>,
    pub running: bool,
    pub child: Arc<Mutex<Option<ChildHandle>>>,
    pub cancel: Arc<AtomicBool>,
    pub next_due: Option<Instant>,
    pub header_index: usize,
    pub enabled: bool,
    pub last_updated: Option<Instant>,
    pub run_seq: u64,
    pub last_run: Option<LastRun>,
}

impl PluginState {
    pub fn new(plugin: Plugin, enabled: bool) -> Self {
        Self {
            plugin,
            output: None,
            error: None,
            running: false,
            child: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
            next_due: None,
            header_index: 0,
            enabled,
            last_updated: None,
            run_seq: 0,
            last_run: None,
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
        self.next_due = self
            .plugin
            .interval
            .and_then(|interval| due(now, Some(interval)));
        self.last_run = Some(LastRun {
            reason,
            status: result.status,
            timed_out: result.timed_out,
            stdout: result.stdout.clone(),
            stderr: result.stderr.clone(),
            stdout_truncated: result.stdout_truncated,
            finished_ms: now_millis(),
        });

        if result.timed_out {
            self.output = None;
            self.error = Some(RunError {
                message: "Plugin timed out".to_string(),
                detail: non_empty(&result.stderr),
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
                self.error = Some(RunError { message, detail });
            }
        }
        crate::logging::plugin_log(
            &self.plugin.id,
            log::Level::Debug,
            format_args!(
                "finished ({reason:?}), next due in {:?}",
                self.next_due.map(|due| due.saturating_duration_since(now))
            ),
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

/// Postpone a due refresh that would land too soon after the menu opened.
///
/// `refreshDelay` gives the menu time to be read: when the next refresh is
/// closer than the delay, it is moved to `now + delay`. The wait never exceeds
/// one interval past the last run, so opening the menu repeatedly cannot starve
/// a plugin of refreshes.
pub fn delay_for_menu(
    next_due: Option<Instant>,
    delay: Duration,
    interval: Option<Duration>,
    last_updated: Option<Instant>,
    now: Instant,
) -> Option<Instant> {
    let due = next_due?;
    let Some(target) = now.checked_add(delay) else {
        return Some(due);
    };
    if due >= target {
        return Some(due);
    }
    let cap = match (last_updated, interval) {
        (Some(updated), Some(interval)) => updated.checked_add(interval),
        _ => None,
    };
    Some(match cap {
        // Already at or past the one-interval mark: refresh immediately rather
        // than postponing again, otherwise reopening the menu starves it.
        Some(cap) if cap <= now => now,
        Some(cap) if cap < target => cap,
        _ => target,
    })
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
    fn a_menu_open_delays_imminent_refreshes_only() {
        let now = Instant::now();
        let interval = Duration::from_secs(60);
        let delay = Duration::from_secs(30);

        // Due in 5s: pushed to the full delay.
        let due = now + Duration::from_secs(5);
        assert_eq!(
            delay_for_menu(Some(due), delay, Some(interval), Some(now), now),
            Some(now + delay)
        );

        // Due after the delay: untouched.
        let later = now + Duration::from_secs(45);
        assert_eq!(
            delay_for_menu(Some(later), delay, Some(interval), Some(now), now),
            Some(later)
        );

        // Nothing scheduled stays unscheduled.
        assert_eq!(delay_for_menu(None, delay, None, None, now), None);

        // The wait never exceeds one interval past the last run, so repeated
        // openings cannot starve the plugin.
        let updated = now - Duration::from_secs(40);
        assert_eq!(
            delay_for_menu(
                Some(now + Duration::from_secs(1)),
                Duration::from_secs(600),
                Some(interval),
                Some(updated),
                now
            ),
            Some(updated + interval)
        );

        // A cap already in the past refreshes immediately rather than
        // postponing again.
        let updated = now - Duration::from_secs(120);
        assert_eq!(
            delay_for_menu(Some(now), delay, Some(interval), Some(updated), now),
            Some(now)
        );
        // The cap (last run + interval) is still ahead: it wins when it is
        // sooner than the delay window.
        let updated = now - Duration::from_secs(5);
        assert_eq!(
            delay_for_menu(
                Some(now + Duration::from_secs(3)),
                Duration::from_secs(600),
                Some(interval),
                Some(updated),
                now
            ),
            Some(now + Duration::from_secs(55))
        );
    }

    #[test]
    fn absurd_delays_do_not_overflow() {
        let now = Instant::now();
        let due = now + Duration::from_secs(5);
        // checked_add fails here; the due time must survive unchanged.
        assert_eq!(
            delay_for_menu(Some(due), Duration::MAX, None, None, now),
            Some(due)
        );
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
