mod common;

use std::time::{Duration, Instant};

use trayscripter::metadata::Metadata;
use trayscripter::plugin::Plugin;
use trayscripter::runner::RunResult;
use trayscripter::scheduler::{self, PluginState, RefreshReason};

fn plugin(interval: Option<Duration>) -> Plugin {
    common::plugin(
        std::path::Path::new("/tmp/p.1m.sh"),
        "p",
        std::path::Path::new("/tmp"),
        interval,
    )
}

fn result(stdout: &str) -> RunResult {
    RunResult {
        stdout: stdout.into(),
        stderr: String::new(),
        status: Some(0),
        timed_out: false,
        stdout_truncated: false,
    }
}

#[test]
fn success_parses_output_and_sets_next_due() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))));
    state.begun(1);
    assert!(state.is_running());
    state.apply_result(result("H\n---\nItem"), RefreshReason::Manual, now);
    assert!(!state.is_running());
    assert!(state.error().is_none());
    assert_eq!(state.output.as_ref().unwrap().header[0].title, "H");
    assert_eq!(state.next_due, Some(now + Duration::from_secs(60)));
}

#[test]
fn empty_stdout_hides_output() {
    let mut state = PluginState::new(plugin(None));
    state.apply_result(result("  \n"), RefreshReason::Manual, Instant::now());
    assert!(state.output.is_none());
    assert!(state.error().is_none());
    assert!(state.next_due.is_none());
}

#[test]
fn nonzero_exit_is_an_error_with_detail() {
    let mut state = PluginState::new(plugin(None));
    let mut run = result("");
    run.status = Some(2);
    run.stderr = "bad".into();
    state.apply_result(run, RefreshReason::Schedule, Instant::now());
    let error = state.error().expect("the run failed");
    assert!(error.message.contains("status 2"));
    assert_eq!(error.detail, "bad");
}

#[test]
fn timeout_is_an_error() {
    let mut state = PluginState::new(plugin(None));
    let mut run = result("");
    run.timed_out = true;
    state.apply_result(run, RefreshReason::Schedule, Instant::now());
    assert!(state.error().unwrap().message.contains("timed out"));
}

/// A plugin that fails keeps its own interval as the ceiling: 5 s, then 10,
/// then 20, and a success puts it back on schedule.
#[test]
fn a_failing_plugin_backs_off_and_a_success_resets_it() {
    let now = Instant::now();
    let interval = Duration::from_secs(60);
    let mut state = PluginState::new(plugin(Some(interval)));
    let failure = || {
        let mut run = result("");
        run.status = Some(1);
        run
    };

    let mut delays = Vec::new();
    for _ in 0..3 {
        state.apply_result(failure(), RefreshReason::Schedule, now);
        delays.push(state.next_due.unwrap() - now);
    }
    assert_eq!(
        delays,
        vec![
            Duration::from_secs(5),
            Duration::from_secs(10),
            Duration::from_secs(20)
        ]
    );
    assert_eq!(state.failures, 3);
    assert!(state.error().is_some());

    // A success returns to the interval and forgets the failures.
    state.apply_result(result("H\n---\nA"), RefreshReason::Schedule, now);
    assert_eq!(state.failures, 0);
    assert_eq!(state.next_due, Some(now + interval));
    assert!(state.error().is_none());
}

/// The backoff never exceeds the plugin's interval, so a plugin with a short
/// interval retries at its own pace.
#[test]
fn the_backoff_is_capped_by_the_interval() {
    let now = Instant::now();
    let interval = Duration::from_secs(7);
    let mut state = PluginState::new(plugin(Some(interval)));
    for _ in 0..8 {
        let mut run = result("");
        run.status = Some(2);
        state.apply_result(run, RefreshReason::Schedule, now);
    }
    assert_eq!(state.next_due, Some(now + interval));
}

#[test]
fn cycle_rotates_only_when_multiple_headers() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(None));
    state.apply_result(result("A\nB\n---\nC"), RefreshReason::Manual, now);
    assert_eq!(state.current_header().unwrap().title, "A");
    state.advance_cycle();
    assert_eq!(state.current_header().unwrap().title, "B");
    state.advance_cycle();
    assert_eq!(state.current_header().unwrap().title, "A");

    let mut single = PluginState::new(plugin(None));
    single.apply_result(result("A"), RefreshReason::Manual, now);
    single.advance_cycle();
    assert_eq!(single.current_header().unwrap().title, "A");
}

#[test]
fn due_plugins_and_next_deadline() {
    let now = Instant::now();
    let mut first = PluginState::new(plugin(Some(Duration::from_secs(1))));
    first.next_due = Some(now - Duration::from_secs(1));
    let mut second = PluginState::new(plugin(Some(Duration::from_secs(30))));
    second.next_due = Some(now + Duration::from_secs(5));
    let states = vec![first, second];
    assert_eq!(scheduler::due_plugins(&states, now), vec![0]);
    assert_eq!(
        scheduler::next_deadline(&states, now),
        now + Duration::from_secs(5)
    );
    assert_eq!(
        scheduler::next_deadline(&[], now),
        now + Duration::from_secs(1)
    );
}

/// A disabled plugin is not in the state list at all: discovery lists only
/// enabled files, so there is no flag that could disagree with the directory.
#[test]
fn only_listed_plugins_are_scheduled() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(None));
    state.next_due = Some(now - Duration::from_secs(1));
    assert_eq!(scheduler::due_plugins(&[state], now).len(), 1);
}

#[test]
fn legacy_state_file_is_read() {
    let dir = std::env::temp_dir().join(format!("trayscripter-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("state.json");
    std::fs::write(&path, "{\"disabled\":[\"/a\",\"/b\"]}").unwrap();
    let parsed = trayscripter::plugin::load_state_from(&path);
    assert_eq!(parsed.disabled, ["/a", "/b"]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn scheduled_plugin(schedule: &str, interval: Option<Duration>) -> Plugin {
    Plugin {
        metadata: Metadata {
            schedule: schedule.to_string(),
            ..Metadata::default()
        },
        ..plugin(interval)
    }
}

#[test]
fn a_cron_schedule_wins_over_the_filename_interval() {
    let now = Instant::now();
    let mut state = PluginState::new(scheduled_plugin(
        "*/1 * * * *",
        Some(Duration::from_secs(3600)),
    ));
    state.apply_result(result("H"), RefreshReason::Manual, now);
    let due = state
        .next_due
        .expect("a cron schedule always yields a wait");
    assert!(due > now);
    assert!(
        due <= now + Duration::from_secs(61),
        "cron run waited {:?}",
        due - now
    );
}

#[test]
fn an_impossible_schedule_falls_back_to_the_interval() {
    let now = Instant::now();
    let mut state = PluginState::new(scheduled_plugin(
        "0 0 30 2 *",
        Some(Duration::from_secs(3600)),
    ));
    state.apply_result(result("H"), RefreshReason::Manual, now);
    assert_eq!(
        state.next_due,
        Some(now + Duration::from_secs(3600)),
        "the filename interval is the fallback"
    );
}

#[test]
fn no_schedule_keeps_the_interval_result() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(90))));
    state.apply_result(result("H"), RefreshReason::Manual, now);
    assert_eq!(state.next_due, Some(now + Duration::from_secs(90)));
}

#[test]
fn invalid_schedule_entries_are_reported_and_ignored() {
    let state = PluginState::new(scheduled_plugin("*/15 * * * * | nope", None));
    assert_eq!(state.schedule.len(), 1);
    assert_eq!(
        state.schedule_errors,
        vec!["nope: expected 5 fields, got 1".to_string()]
    );
}

#[test]
fn a_frame_updates_output_without_scheduling_a_restart() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))));
    state.begun(1);
    state.lifecycle = trayscripter::scheduler::Lifecycle::Failed {
        seq: 1,
        error: trayscripter::scheduler::RunError {
            message: "old".into(),
            detail: String::new(),
        },
    };
    state.apply_frame("| icon=x\n---\nitem\n", false, now, RefreshReason::Manual);
    assert_eq!(state.output.as_ref().unwrap().body.len(), 1);
    assert!(state.error().is_none());
    assert_eq!(
        state.last_run.as_ref().unwrap().stdout,
        "| icon=x\n---\nitem\n"
    );
}

#[test]
fn a_failed_stream_keeps_the_last_frame_and_is_not_restarted() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))));
    state.begun(1);
    state.next_due = Some(now + Duration::from_secs(30));
    state.apply_frame("frame", false, now, RefreshReason::Manual);
    state.apply_stream_end(Some(1), "boom".into(), false, now);
    assert!(!state.is_running());
    assert!(state.next_due.is_none());
    let error = state.error().expect("the stream failed");
    assert!(error.message.contains("status 1"), "{}", error.message);
    assert_eq!(error.detail, "boom");
    assert_eq!(state.current_header().unwrap().title, "frame");
}

#[test]
fn a_cancelled_stream_is_not_an_error() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))));
    state.begun(1);
    state.apply_frame("frame", false, now, RefreshReason::Manual);
    state.apply_stream_end(None, String::new(), true, now);
    assert!(!state.is_running());
    assert!(state.next_due.is_none());
    assert!(state.error().is_none());
    assert_eq!(state.current_header().unwrap().title, "frame");
}

#[test]
fn a_running_restartable_stream_is_due_on_its_interval() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(5))));
    state.plugin.metadata.plugin_type = "streamable".to_string();
    state.plugin.metadata.refresh_running_streamable = true;
    state.begun(1);
    state.next_due = Some(now - Duration::from_secs(1));
    assert_eq!(
        scheduler::due_plugins(std::slice::from_ref(&state), now),
        vec![0]
    );

    // Without the header a running stream is never scheduled again.
    let mut plain = PluginState::new(plugin(Some(Duration::from_secs(5))));
    plain.plugin.metadata.plugin_type = "streamable".to_string();
    plain.begun(1);
    plain.next_due = Some(now - Duration::from_secs(1));
    assert!(scheduler::due_plugins(std::slice::from_ref(&plain), now).is_empty());
}

#[test]
fn stream_started_schedules_the_next_run_from_the_start() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))));
    state.begun(1);
    state.stream_started(now);
    assert_eq!(state.next_due, Some(now + Duration::from_secs(60)));
}

#[test]
fn a_frame_keeps_a_running_stream_marked_running() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))));
    state.plugin.metadata.plugin_type = "streamable".to_string();
    state.begun(1);
    state.apply_frame("frame", false, now, RefreshReason::Manual);
    assert!(state.is_running());
}

#[test]
fn a_frame_records_the_last_frame_stamp() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))));
    state.begun(1);
    assert!(state.last_frame_ms.is_none());
    state.apply_frame("frame", false, now, RefreshReason::Manual);
    assert!(state.last_frame_ms.is_some());
}

#[test]
fn set_plugin_reparses_the_schedule_and_drops_process_state() {
    let now = Instant::now();
    let mut state = PluginState::new(scheduled_plugin("*/15 * * * *", None));
    assert_eq!(state.schedule.len(), 1);
    state.next_due = Some(now);
    state
        .cancel
        .store(true, std::sync::atomic::Ordering::SeqCst);
    *state.child.lock().unwrap() = Some(trayscripter::runner::ChildHandle { seq: 1, pid: 1 });
    #[cfg(unix)]
    {
        // By name, so a system without `/bin/cat` (NixOS has none) still runs it.
        let mut child = std::process::Command::new("cat")
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        *state.stdin.lock().unwrap() = child.stdin.take();
        let _ = child.kill();
        let _ = child.wait();
    }

    state.set_plugin(scheduled_plugin("nope", None));
    assert!(state.schedule.is_empty());
    assert_eq!(
        state.schedule_errors,
        vec!["nope: expected 5 fields, got 1".to_string()]
    );
    assert!(state.next_due.is_none());
    assert!(state.child.lock().unwrap().is_none());
    assert!(state.stdin.lock().unwrap().is_none());
    assert!(!state.cancel.load(std::sync::atomic::Ordering::SeqCst));
}
