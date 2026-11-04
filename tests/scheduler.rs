use std::path::PathBuf;
use std::time::{Duration, Instant};

use trayscripter::metadata::Metadata;
use trayscripter::plugin::Plugin;
use trayscripter::runner::RunResult;
use trayscripter::scheduler::{self, PluginState, RefreshReason};

fn plugin(interval: Option<Duration>) -> Plugin {
    Plugin {
        id: "/tmp/p.1m.sh".into(),
        name: "p".into(),
        entry: PathBuf::from("/tmp/p.1m.sh"),
        bundle: None,
        root: PathBuf::from("/tmp"),
        interval,
        metadata: Metadata::default(),
    }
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
    let mut state = PluginState::new(plugin(Some(Duration::from_secs(60))), true);
    state.running = true;
    state.apply_result(result("H\n---\nItem"), RefreshReason::Manual, now);
    assert!(!state.running);
    assert!(state.error.is_none());
    assert_eq!(state.output.as_ref().unwrap().header[0].title, "H");
    assert_eq!(state.next_due, Some(now + Duration::from_secs(60)));
}

#[test]
fn empty_stdout_hides_output() {
    let mut state = PluginState::new(plugin(None), true);
    state.apply_result(result("  \n"), RefreshReason::Manual, Instant::now());
    assert!(state.output.is_none());
    assert!(state.error.is_none());
    assert!(state.next_due.is_none());
}

#[test]
fn nonzero_exit_is_an_error_with_detail() {
    let mut state = PluginState::new(plugin(None), true);
    let mut run = result("");
    run.status = Some(2);
    run.stderr = "bad".into();
    state.apply_result(run, RefreshReason::Schedule, Instant::now());
    let error = state.error.unwrap();
    assert!(error.message.contains("status 2"));
    assert_eq!(error.detail, "bad");
}

#[test]
fn timeout_is_an_error() {
    let mut state = PluginState::new(plugin(None), true);
    let mut run = result("");
    run.timed_out = true;
    state.apply_result(run, RefreshReason::Schedule, Instant::now());
    assert!(state.error.unwrap().message.contains("timed out"));
}

#[test]
fn cycle_rotates_only_when_multiple_headers() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(None), true);
    state.apply_result(result("A\nB\n---\nC"), RefreshReason::Manual, now);
    assert_eq!(state.current_header().unwrap().title, "A");
    state.advance_cycle();
    assert_eq!(state.current_header().unwrap().title, "B");
    state.advance_cycle();
    assert_eq!(state.current_header().unwrap().title, "A");

    let mut single = PluginState::new(plugin(None), true);
    single.apply_result(result("A"), RefreshReason::Manual, now);
    single.advance_cycle();
    assert_eq!(single.current_header().unwrap().title, "A");
}

#[test]
fn due_plugins_and_next_deadline() {
    let now = Instant::now();
    let mut first = PluginState::new(plugin(Some(Duration::from_secs(1))), true);
    first.next_due = Some(now - Duration::from_secs(1));
    let mut second = PluginState::new(plugin(Some(Duration::from_secs(30))), true);
    second.next_due = Some(now + Duration::from_secs(5));
    let states = vec![first, second];
    assert_eq!(scheduler::due_plugins(&states, now), vec![0]);
    assert_eq!(
        scheduler::next_deadline(&states, now),
        Some(now + Duration::from_secs(5))
    );
}

#[test]
fn disabled_plugins_are_never_due() {
    let now = Instant::now();
    let mut state = PluginState::new(plugin(None), false);
    state.next_due = Some(now - Duration::from_secs(1));
    assert!(scheduler::due_plugins(&[state], now).is_empty());
}

#[test]
fn state_file_roundtrip_is_json() {
    let dir = std::env::temp_dir().join(format!("trayscripter-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let state = trayscripter::plugin::StateFile {
        disabled: vec!["/a".into(), "/b".into()],
    };
    let path = dir.join("state.json");
    trayscripter::plugin::save_state_to(&state, &path).unwrap();
    let parsed = trayscripter::plugin::load_state_from(&path);
    assert_eq!(parsed.disabled, ["/a", "/b"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
