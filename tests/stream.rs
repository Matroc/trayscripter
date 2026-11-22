#![cfg(unix)]

mod common;

use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use trayscripter::plugin::Plugin;
use trayscripter::runner::ChildHandle;
use trayscripter::scheduler::RefreshReason;
use trayscripter::stream::{self, StreamEvent, StreamRequest, FRAME_CAP};
use trayscripter::theme::Theme;

fn request(root: &Path, name: &str, cancel: Arc<AtomicBool>) -> StreamRequest {
    StreamRequest {
        plugin: common::load(root, name),
        reason: RefreshReason::Manual,
        cfg: common::config_for(root),
        theme: Theme::Light,
        seq: 1,
        cancel,
        data_root: Some(root.join(".data")),
        cache_root: Some(root.join(".cache")),
        url_env: std::collections::BTreeMap::new(),
    }
}

type StdinSlot = Arc<Mutex<Option<std::process::ChildStdin>>>;

fn start(
    req: StreamRequest,
) -> (
    mpsc::Receiver<StreamEvent>,
    Arc<Mutex<Option<ChildHandle>>>,
    StdinSlot,
) {
    let (tx, rx) = mpsc::channel();
    let child = Arc::new(Mutex::new(None));
    let stdin: StdinSlot = Arc::new(Mutex::new(None));
    stream::spawn(req, Arc::clone(&child), Arc::clone(&stdin), move |event| {
        let _ = tx.send(event);
    });
    (rx, child, stdin)
}

/// Every event up to `Ended`, or whatever arrived before the timeout.
fn drain(rx: &mpsc::Receiver<StreamEvent>) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    while let Ok(event) = rx.recv_timeout(Duration::from_secs(5)) {
        let ended = matches!(event, StreamEvent::Ended { .. });
        events.push(event);
        if ended {
            break;
        }
    }
    events
}

fn frames(events: &[StreamEvent]) -> Vec<(String, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            StreamEvent::Frame { text, truncated } => Some((text.clone(), *truncated)),
            StreamEvent::Ended { .. } => None,
        })
        .collect()
}

fn ended(events: &[StreamEvent]) -> &StreamEvent {
    events
        .iter()
        .find(|event| matches!(event, StreamEvent::Ended { .. }))
        .expect("no Ended event")
}

fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn separated_frames_arrive_in_order() {
    let root = common::temp_dir("stream-frames");
    common::write(
        &root.join("frames.sh"),
        "#!/bin/sh\nprintf '| icon=x\\n---\\nframe one\\n~~~\\nframe two\\n~~~\\n'\n",
    );
    let (rx, _, _) = start(request(
        &root,
        "frames.sh",
        Arc::new(AtomicBool::new(false)),
    ));
    let events = drain(&rx);
    assert_eq!(
        frames(&events),
        vec![
            ("| icon=x\n---\nframe one\n".to_string(), false),
            ("frame two\n".to_string(), false),
        ]
    );
    match ended(&events) {
        StreamEvent::Ended { status, .. } => assert_eq!(*status, Some(0)),
        _ => unreachable!(),
    }
}

#[test]
fn eof_flushes_a_frame_without_a_separator() {
    let root = common::temp_dir("stream-eof");
    common::write(&root.join("eof.sh"), "#!/bin/sh\nprintf 'only frame'\n");
    let (rx, _, _) = start(request(&root, "eof.sh", Arc::new(AtomicBool::new(false))));
    let events = drain(&rx);
    assert_eq!(frames(&events), vec![("only frame".to_string(), false)]);
}

#[test]
fn a_separator_split_across_reads_still_ends_the_frame() {
    let root = common::temp_dir("stream-split");
    common::write(
        &root.join("split.sh"),
        "#!/bin/sh\nprintf 'frame\\n~~'\nsleep 0.2\nprintf '~\\n'\n",
    );
    let (rx, _, _) = start(request(&root, "split.sh", Arc::new(AtomicBool::new(false))));
    let events = drain(&rx);
    assert_eq!(frames(&events), vec![("frame\n".to_string(), false)]);
}

#[test]
fn stdin_writes_reach_the_child() {
    let root = common::temp_dir("stream-stdin");
    common::write(
        &root.join("echo.sh"),
        "#!/bin/sh\nwhile read line; do\n  echo \"$line\"\n  echo '~~~'\ndone\n",
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let (rx, child, stdin) = start(request(&root, "echo.sh", Arc::clone(&cancel)));
    assert!(
        wait_until(|| stdin.lock().map(|slot| slot.is_some()).unwrap_or(false)),
        "the child never offered its stdin"
    );
    {
        let mut slot = stdin.lock().unwrap();
        let handle = slot.as_mut().expect("stdin slot filled");
        handle.write_all(b"ping\n").unwrap();
        handle.flush().unwrap();
    }
    let mut seen = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(StreamEvent::Frame { text, .. }) if text.contains("ping") => {
                seen.push(text);
                break;
            }
            Ok(_) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    assert_eq!(seen.len(), 1, "no frame carrying the written line");
    cancel.store(true, Ordering::SeqCst);
    let events = drain(&rx);
    match ended(&events) {
        StreamEvent::Ended { cancelled, .. } => assert!(cancelled),
        _ => unreachable!(),
    }
    assert!(wait_until(|| child
        .lock()
        .map(|slot| slot.is_none())
        .unwrap_or(false)));
}

#[test]
fn cancelling_kills_the_child_and_clears_the_slot() {
    let root = common::temp_dir("stream-cancel");
    common::write(
        &root.join("loop.sh"),
        "#!/bin/sh\nwhile true; do sleep 0.05; done\n",
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let (rx, child, _) = start(request(&root, "loop.sh", Arc::clone(&cancel)));
    assert!(wait_until(|| child
        .lock()
        .map(|slot| slot.is_some())
        .unwrap_or(false)));
    let started = Instant::now();
    cancel.store(true, Ordering::SeqCst);
    let events = drain(&rx);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "cancel took {:?}",
        started.elapsed()
    );
    match ended(&events) {
        StreamEvent::Ended { cancelled, .. } => assert!(cancelled),
        _ => unreachable!(),
    }
    assert!(child.lock().unwrap().is_none());
}

#[test]
fn an_oversized_frame_is_truncated_once() {
    let root = common::temp_dir("stream-cap");
    let script = format!(
        "#!/bin/sh\ndd if=/dev/zero bs=1024 count={} 2>/dev/null | tr '\\0' 'x'\nprintf '\\n~~~\\n'\n",
        FRAME_CAP / 1024 + 64
    );
    common::write(&root.join("big.sh"), &script);
    let (rx, _, _) = start(request(&root, "big.sh", Arc::new(AtomicBool::new(false))));
    let events = drain(&rx);
    let frames = frames(&events);
    assert_eq!(frames.len(), 1);
    assert!(frames[0].1, "the frame should be marked truncated");
    assert!(frames[0].0.len() <= FRAME_CAP);
}

#[test]
fn an_unstartable_plugin_ends_with_an_error() {
    let root = common::temp_dir("stream-missing");
    let missing = root.join("missing.sh");
    let req = StreamRequest {
        plugin: {
            let metadata = trayscripter::metadata::Metadata {
                run_in_bash: false,
                ..Default::default()
            };
            let id = trayscripter::plugin::PluginId::from_path(&missing);
            Plugin {
                id: id.clone(),
                paths: trayscripter::plugin::PluginPaths::new(
                    &id,
                    missing.clone(),
                    missing.clone(),
                    root.clone(),
                    None,
                    &metadata,
                ),
                bundle: None,
                metadata,
            }
        },
        reason: RefreshReason::Manual,
        cfg: common::config_for(&root),
        theme: Theme::Light,
        seq: 1,
        cancel: Arc::new(AtomicBool::new(false)),
        data_root: Some(root.join(".data")),
        cache_root: Some(root.join(".cache")),
        url_env: std::collections::BTreeMap::new(),
    };
    let (rx, _, _) = start(req);
    let events = drain(&rx);
    assert!(frames(&events).is_empty());
    match ended(&events) {
        StreamEvent::Ended {
            status,
            stderr,
            cancelled,
        } => {
            assert_eq!(*status, None);
            assert!(!cancelled);
            assert!(stderr.contains("cannot start plugin"), "{stderr}");
        }
        _ => unreachable!(),
    }
}

#[test]
fn a_failing_stream_reports_status_and_stderr() {
    let root = common::temp_dir("stream-fail");
    common::write(
        &root.join("fail.sh"),
        "#!/bin/sh\nprintf 'frame\\n~~~\\n'\necho boom >&2\nexit 7\n",
    );
    let (rx, _, _) = start(request(&root, "fail.sh", Arc::new(AtomicBool::new(false))));
    let events = drain(&rx);
    assert_eq!(frames(&events), vec![("frame\n".to_string(), false)]);
    match ended(&events) {
        StreamEvent::Ended {
            status,
            stderr,
            cancelled,
        } => {
            assert_eq!(*status, Some(7));
            assert!(!cancelled);
            assert!(stderr.contains("boom"), "{stderr}");
        }
        _ => unreachable!(),
    }
}

#[test]
fn a_chatty_stderr_does_not_block_the_stream() {
    let root = common::temp_dir("stream-stderr-cap");
    common::write(
        &root.join("noisy.sh"),
        "#!/bin/sh\ndd if=/dev/zero bs=1024 count=100 2>/dev/null | tr '\\0' 'e' >&2\nprintf 'frame\\n'\n",
    );
    let (rx, _, _) = start(request(&root, "noisy.sh", Arc::new(AtomicBool::new(false))));
    let events = drain(&rx);
    match ended(&events) {
        StreamEvent::Ended { status, stderr, .. } => {
            assert_eq!(*status, Some(0));
            assert!(
                stderr.len() <= 65_536,
                "stderr was not capped: {}",
                stderr.len()
            );
        }
        _ => panic!("the stream did not end within the timeout"),
    }
    assert_eq!(frames(&events), vec![("frame\n".to_string(), false)]);
}
