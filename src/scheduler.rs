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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// What a plugin is doing, as one value.
///
/// The flags it replaces (`running`, `error`, `blocked`) could be combined in
/// ways that never happen — a blocked plugin that is also running, a run with
/// an error and no sequence — and every reader had to agree on which
/// combination meant what.
#[derive(Debug, Clone, PartialEq)]
pub enum Lifecycle {
    /// Nothing is running and the last run, if any, succeeded.
    Idle,
    /// A run was started under `seq` and has not reported yet.
    Running { seq: u64 },
    /// A run was admitted under `seq` and waits for a slot.
    Queued { seq: u64 },
    /// The last run failed, and this is what it reported.
    Failed { seq: u64, error: RunError },
    /// The environment this plugin would run in cannot run anything.
    Blocked { environment: String },
}

#[derive(Debug)]
pub struct PluginState {
    pub plugin: Plugin,
    pub output: Option<Output>,
    pub lifecycle: Lifecycle,
    pub child: Arc<Mutex<Option<ChildHandle>>>,
    /// Writes go to the child of a streamable plugin. A one-shot run leaves it
    /// empty.
    pub stdin: Arc<Mutex<Option<std::process::ChildStdin>>>,
    pub cancel: Arc<AtomicBool>,
    pub next_due: Option<Instant>,
    /// Parsed `<swiftbar.schedule>` expressions, empty when there is none.
    pub schedule: Vec<crate::cron::Schedule>,
    /// Expressions that failed to parse, each as `"<expr>: <error>"`.
    pub schedule_errors: Vec<String>,
    pub header_index: usize,
    pub last_updated: Option<Instant>,
    /// Wall-clock ms of the most recent stream frame, when one arrived.
    pub last_frame_ms: Option<i64>,
    /// The reason a cancelled restartable stream is restarted with once the
    /// stream reports Ended.
    pub restart_after_stream: Option<RefreshReason>,
    pub run_seq: u64,
    /// Consecutive failed runs, reset by a success. It decides the backoff.
    pub failures: u32,
    pub last_run: Option<LastRun>,
    /// Set when the environment this plugin would run in cannot run anything:
    /// the sentence shown in its menu and on its Status tab. A blocked plugin
    /// is never scheduled.
    pub blocked: Option<String>,
}

impl PluginState {
    pub fn new(plugin: Plugin) -> Self {
        let (schedule, schedule_errors) = parse_schedule(&plugin);
        Self {
            plugin,
            output: None,
            lifecycle: Lifecycle::Idle,
            child: Arc::new(Mutex::new(None)),
            stdin: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
            next_due: None,
            schedule,
            schedule_errors,
            header_index: 0,
            last_updated: None,
            last_frame_ms: None,
            restart_after_stream: None,
            run_seq: 0,
            failures: 0,
            last_run: None,
            blocked: None,
        }
    }

    /// Point the state at a freshly discovered definition of the same plugin,
    /// dropping the process and schedule state that belonged to the old file.
    pub fn set_plugin(&mut self, plugin: Plugin) {
        let (schedule, schedule_errors) = parse_schedule(&plugin);
        self.plugin = plugin;
        self.schedule = schedule;
        self.schedule_errors = schedule_errors;
        self.next_due = None;
        self.last_frame_ms = None;
        self.restart_after_stream = None;
        self.child = Arc::new(Mutex::new(None));
        self.cancel = Arc::new(AtomicBool::new(false));
        self.stdin = Arc::new(Mutex::new(None));
    }

    fn now_due(&self, now: Instant) -> bool {
        !self.is_queued()
            && !self.is_blocked()
            && (!self.is_running() || self.restartable_stream())
            && self.next_due.is_some_and(|due| due <= now)
    }

    /// A stream that may be restarted while it runs, when its header allows it.
    pub(crate) fn restartable_stream(&self) -> bool {
        self.plugin.metadata.refresh_running_streamable
            && self
                .plugin
                .metadata
                .plugin_type
                .eq_ignore_ascii_case("streamable")
    }

    /// A stream started: the interval keeps running under it, so a
    /// restartable stream is restarted on time instead of after it ends.
    pub fn stream_started(&mut self, now: Instant) {
        self.next_due = next_run(now, local_now(), &self.schedule, self.plugin.interval());
    }

    /// Whether a run of this plugin has started and not reported yet.
    pub fn is_running(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::Running { .. })
    }

    /// Whether the plugin's run is waiting for a free slot.
    pub fn is_queued(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::Queued { .. })
    }

    /// A run was admitted under `seq` and waits for a slot.
    pub fn queued(&mut self, seq: u64) {
        self.lifecycle = Lifecycle::Queued { seq };
    }

    /// The last failure, while it is still the current state.
    pub fn error(&self) -> Option<&RunError> {
        match &self.lifecycle {
            Lifecycle::Failed { error, .. } => Some(error),
            _ => None,
        }
    }

    /// Why the plugin cannot run, when its environment is broken.
    pub fn blocked(&self) -> Option<&str> {
        match &self.lifecycle {
            Lifecycle::Blocked { environment } => Some(environment),
            _ => None,
        }
    }

    /// Whether the plugin cannot run because its environment is broken.
    pub fn is_blocked(&self) -> bool {
        matches!(self.lifecycle, Lifecycle::Blocked { .. })
    }

    /// A run started under `seq`.
    pub fn begun(&mut self, seq: u64) {
        self.lifecycle = Lifecycle::Running { seq };
    }

    /// Nothing is running any more, and no failure is current.
    pub fn clear(&mut self) {
        if !self.is_blocked() {
            self.lifecycle = Lifecycle::Idle;
        }
    }

    /// The environment cannot run anything: this outranks a finished run.
    pub fn block(&mut self, environment: String) {
        self.lifecycle = Lifecycle::Blocked { environment };
    }

    /// The environment is sound again: back to idle, keeping no stale failure.
    pub fn unblock(&mut self) {
        if self.is_blocked() {
            self.lifecycle = Lifecycle::Idle;
        }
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
        let seq = match self.lifecycle {
            Lifecycle::Running { seq } => seq,
            _ => self.run_seq,
        };
        self.lifecycle = Lifecycle::Idle;
        self.last_updated = Some(now);
        // A failed run backs off; a success returns to the plugin's own rhythm.
        // Without this a plugin that fails every time (a missing shell, a
        // broken host) would run on its interval for ever and fill the log.
        let scheduled = next_run(now, local_now(), &self.schedule, self.plugin.interval());
        if result.timed_out || result.status != Some(0) {
            self.failures = self.failures.saturating_add(1);
            self.next_due = backoff(now, scheduled, self.plugin.interval(), self.failures);
        } else {
            self.failures = 0;
            self.next_due = scheduled;
        }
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
            self.lifecycle = Lifecycle::Failed {
                seq,
                error: RunError {
                    message: "Plugin timed out".to_string(),
                    detail: non_empty(&result.stderr),
                },
            };
            return;
        }
        match result.status {
            Some(0) => {
                if result.stdout.trim().is_empty() {
                    self.output = None;
                } else {
                    self.output = Some(crate::parse::parse_output(&result.stdout));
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
                self.lifecycle = Lifecycle::Failed {
                    seq,
                    error: RunError { message, detail },
                };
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

    /// Apply one `~~~`-separated frame of a streamable plugin. The run keeps
    /// its process and schedule: a frame updates the rendered output only.
    pub fn apply_frame(
        &mut self,
        text: &str,
        truncated: bool,
        now: Instant,
        reason: RefreshReason,
    ) {
        self.last_updated = Some(now);
        self.last_frame_ms = Some(now_millis());
        self.last_run = Some(LastRun {
            reason,
            status: None,
            timed_out: false,
            stdout: text.to_string(),
            stderr: String::new(),
            stdout_truncated: truncated,
            finished_ms: now_millis(),
        });
        // A stream that has not reported Ended is still the run in flight; a
        // frame only clears a stale failure from an earlier run.
        if !self.is_running() {
            self.clear();
        }
        self.output = Some(crate::parse::parse_output(text));
    }

    /// Record the end of a streamable plugin's process. A stream is never
    /// restarted automatically, so the next due time is cleared; the last
    /// frame stays visible unless the process failed.
    pub fn apply_stream_end(
        &mut self,
        status: Option<i32>,
        stderr: String,
        cancelled: bool,
        _now: Instant,
    ) {
        self.clear();
        self.next_due = None;
        if let Some(run) = &mut self.last_run {
            run.status = status;
            run.stderr = stderr.clone();
        }
        let status_text = status
            .map(|code| code.to_string())
            .unwrap_or_else(|| "terminated".to_string());
        if cancelled {
            crate::logging::plugin_log(
                &self.plugin.id,
                log::Level::Debug,
                format_args!("stream cancelled"),
            );
            return;
        }
        if status != Some(0) {
            self.lifecycle = Lifecycle::Failed {
                seq: self.run_seq,
                error: RunError {
                    message: format!("stream ended (status {status_text})"),
                    detail: non_empty(&stderr),
                },
            };
            crate::logging::plugin_log(
                &self.plugin.id,
                log::Level::Warn,
                format_args!("stream ended (status {status_text})"),
            );
            return;
        }
        crate::logging::plugin_log(
            &self.plugin.id,
            log::Level::Info,
            format_args!("stream ended (status {status_text})"),
        );
    }
}

/// The wall clock a schedule is evaluated against. Without a usable local
/// offset a local-time schedule would fire hours off, so the fallback is
/// reported once instead of silently switching to UTC.
fn local_now() -> time::OffsetDateTime {
    static WARNED: std::sync::Once = std::sync::Once::new();
    match time::OffsetDateTime::now_local() {
        Ok(now) => now,
        Err(e) => {
            WARNED.call_once(|| {
                log::warn!("cannot determine the local time offset: {e}; schedules use UTC")
            });
            time::OffsetDateTime::now_utc()
        }
    }
}

fn parse_schedule(plugin: &Plugin) -> (Vec<crate::cron::Schedule>, Vec<String>) {
    let (schedule, errors) = crate::cron::parse_alternatives(&plugin.metadata.schedule);
    for error in &errors {
        crate::logging::plugin_log(
            &plugin.id,
            log::Level::Warn,
            format_args!("invalid schedule: {error}"),
        );
    }
    (schedule, errors)
}

fn non_empty(value: &str) -> String {
    if value.trim().is_empty() {
        String::new()
    } else {
        value.to_string()
    }
}

/// When a plugin runs next: the earliest cron occurrence after `wall`, or the
/// filename interval when no expression yields one.
///
/// The occurrence is computed in the UTC offset in force at the *previous* run
/// and the wait is measured on the monotonic clock, so an occurrence on the far
/// side of a DST transition fires up to an hour early or late; the run after it
/// uses the new offset. Both halves are the documented behaviour
/// (`ARCHITECTURE.md`, schedules), not a solved problem.
/// The longest a failing plugin waits before it is tried again when it has no
/// interval and no schedule: a schedule can name a year, and a plugin that
/// cannot run must not wait that long to be retried after the cause is fixed.
const BACKOFF_CEILING: Duration = Duration::from_secs(3600);

/// When a failed run is retried: 5 s, doubling per consecutive failure, capped
/// at the plugin's own interval (or an hour when it has none).
fn backoff(
    now: Instant,
    scheduled: Option<Instant>,
    interval: Option<Duration>,
    failures: u32,
) -> Option<Instant> {
    let ceiling = interval.unwrap_or(BACKOFF_CEILING);
    let factor = 1u32
        .checked_shl(failures.saturating_sub(1).min(16))
        .unwrap_or(u32::MAX);
    let delay = Duration::from_secs(5)
        .checked_mul(factor)
        .unwrap_or(ceiling)
        .min(ceiling);
    let retry = now + delay;
    // A schedule that is sooner than the backoff still wins: the plugin asked
    // to run then.
    Some(scheduled.map_or(retry, |when| when.min(retry)))
}

fn next_run(
    now: Instant,
    wall: time::OffsetDateTime,
    schedule: &[crate::cron::Schedule],
    interval: Option<Duration>,
) -> Option<Instant> {
    let soonest = schedule
        .iter()
        .filter_map(|entry| entry.next_after(wall))
        .min();
    match soonest {
        Some(next) => {
            let wait = (next - wall).as_seconds_f64().max(1.0);
            Some(now + Duration::from_secs_f64(wait))
        }
        None => due(now, interval),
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

/// The next instant the event loop has work to do: the earliest due time, or
/// one second from now when nothing is scheduled.
pub fn next_deadline(states: &[PluginState], now: Instant) -> Instant {
    states
        .iter()
        .filter_map(|state| state.next_due)
        .filter(|due| *due >= now)
        .min()
        .unwrap_or_else(|| now + Duration::from_secs(1))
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
    fn cron_waits_are_measured_against_the_wall_clock() {
        let now = Instant::now();
        let wall = time::PrimitiveDateTime::new(
            time::Date::from_calendar_date(2026, time::Month::November, 6).unwrap(),
            time::Time::from_hms(10, 3, 30).unwrap(),
        )
        .assume_offset(time::UtcOffset::from_hms(2, 0, 0).unwrap());
        let schedule = crate::cron::Schedule::parse("*/15 * * * *").unwrap();
        assert_eq!(
            next_run(now, wall, std::slice::from_ref(&schedule), None),
            Some(now + Duration::from_secs(690))
        );

        // An expression that never matches falls back to the interval.
        let impossible = crate::cron::Schedule::parse("0 0 30 2 *").unwrap();
        assert_eq!(
            next_run(
                now,
                wall,
                std::slice::from_ref(&impossible),
                Some(Duration::from_secs(3600))
            ),
            Some(now + Duration::from_secs(3600))
        );
        assert_eq!(next_run(now, wall, &[], None), None);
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
