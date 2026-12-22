//! Long-lived children of `plugin_type=streamable` plugins.
//!
//! The child writes frames separated by lines that trim to `~~~`. Every frame
//! goes through the normal parser and replaces the plugin's output without
//! restarting the process; the plugin stays as long as the child runs.

use std::io::Read;
use std::path::PathBuf;
use std::process::ChildStdin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::plugin::Plugin;
use crate::process::ProcessSpec;
use crate::runner::{self, ChildHandle};
use crate::scheduler::RefreshReason;
use crate::theme::Theme;

/// Largest frame kept. Anything beyond is dropped until the next separator.
pub const FRAME_CAP: usize = 1_048_576;
const STDERR_CAP: usize = 65_536;
const READ_CHUNK: usize = 8192;
/// How long the loop waits for output before checking the child again.
const POLL: Duration = Duration::from_millis(100);
/// Bound on draining the reader after the child exits, so a descendant that
/// keeps the pipe open cannot delay the end indefinitely.
const DRAIN: Duration = Duration::from_secs(1);
/// SIGTERM, up to two seconds, then SIGKILL.
const TERMINATE_GRACE: Duration = Duration::from_secs(2);

pub struct StreamRequest {
    pub plugin: Plugin,
    pub reason: RefreshReason,
    pub cfg: Config,
    pub theme: Theme,
    pub seq: u64,
    pub cancel: Arc<AtomicBool>,
    pub data_root: Option<PathBuf>,
    pub cache_root: Option<PathBuf>,
    pub url_env: std::collections::BTreeMap<String, String>,
}

pub enum StreamEvent {
    Frame {
        text: String,
        truncated: bool,
    },
    Ended {
        status: Option<i32>,
        stderr: String,
        cancelled: bool,
    },
}

/// Start the stream in a background thread. `sink` receives every frame and
/// exactly one `Ended`.
pub fn spawn(
    req: StreamRequest,
    child: Arc<Mutex<Option<ChildHandle>>>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    sink: impl Fn(StreamEvent) + Send + 'static,
) {
    std::thread::spawn(move || run_stream(req, child, stdin, &sink));
}

fn run_stream(
    req: StreamRequest,
    child_slot: Arc<Mutex<Option<ChildHandle>>>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    sink: &(impl Fn(StreamEvent) + Send),
) {
    let plugin_id = req.plugin.id.clone();
    let request = runner::RunRequest {
        plugin: &req.plugin,
        reason: req.reason,
        cfg: &req.cfg,
        theme: req.theme,
        item_args: Vec::new(),
        seq: req.seq,
        cancel: Arc::clone(&req.cancel),
        data_root: req.data_root.clone(),
        cache_root: req.cache_root.clone(),
        url_env: req.url_env.clone(),
    };
    let prepared = match runner::prepared_command(&request) {
        Ok(prepared) => prepared,
        Err(e) => {
            crate::logging::plugin_log(
                &plugin_id,
                log::Level::Warn,
                format_args!("cannot start stream: {e}"),
            );
            sink(StreamEvent::Ended {
                status: None,
                stderr: e,
                cancelled: false,
            });
            return;
        }
    };
    let mut spec = ProcessSpec::new(prepared.command, req.plugin.working_dir().to_path_buf());
    spec.timeout = Duration::from_secs(req.cfg.timeout_secs.max(1));
    // A streamable plugin reads frames on stdin; the body is a file, so the
    // pipe is its own.
    spec.stdin_pipe = true;
    // The launcher was just written; a `fork` in another thread can still hold
    // its write descriptor, and the kernel answers that exec with `ETXTBSY`.
    let mut child =
        match crate::exec::spawn_launcher(&mut spec).map(crate::process::Running::into_child) {
            Ok(child) => child,
            Err(e) => {
                crate::logging::plugin_log(
                    &plugin_id,
                    log::Level::Warn,
                    format_args!("cannot start stream: {e}"),
                );
                sink(StreamEvent::Ended {
                    status: None,
                    stderr: format!("cannot start plugin: {e}"),
                    cancelled: false,
                });
                return;
            }
        };

    let pid = child.id();
    runner::store_slot(&child_slot, request.seq, pid);
    if let Some(handle) = child.stdin.take() {
        if let Ok(mut slot) = stdin.lock() {
            *slot = Some(handle);
        }
    }

    let (chunks, reader) = mpsc::channel::<Vec<u8>>();
    if let Some(stdout) = child.stdout.take() {
        let reader_id = plugin_id.clone();
        std::thread::spawn(move || {
            let mut stdout = stdout;
            let mut chunk = [0u8; READ_CHUNK];
            loop {
                match stdout.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        if chunks.send(chunk[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        crate::logging::plugin_log(
                            &reader_id,
                            log::Level::Warn,
                            format_args!("reading stream output: {e}"),
                        );
                        break;
                    }
                }
            }
        });
    }
    let stderr = child
        .stderr
        .take()
        .map(|reader| crate::process::read_pipe(reader, STDERR_CAP));

    let mut framer = Framer::new(&plugin_id);
    let mut stderr_bytes: Vec<u8> = Vec::new();
    let mut eof = false;
    let mut cancelled = false;
    let mut failure: Option<String> = None;
    let status = loop {
        if eof {
            std::thread::sleep(POLL);
        } else {
            match reader.recv_timeout(POLL) {
                Ok(chunk) => framer.push(&chunk, sink),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => eof = true,
            }
        }
        if let Some(stderr) = &stderr {
            while let Ok(event) = stderr.try_recv() {
                push_stderr(event, &mut stderr_bytes);
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {
                if req.cancel.load(Ordering::SeqCst) {
                    cancelled = true;
                    if let Ok(mut slot) = stdin.lock() {
                        slot.take();
                    }
                    runner::terminate_tree(pid, &mut child, TERMINATE_GRACE);
                    let _ = child.wait();
                    break None;
                }
            }
            Err(e) => {
                crate::logging::plugin_log(
                    &plugin_id,
                    log::Level::Warn,
                    format_args!("waiting for stream: {e}"),
                );
                failure = Some(format!("waiting for stream: {e}"));
                cancelled = true;
                if let Ok(mut slot) = stdin.lock() {
                    slot.take();
                }
                runner::terminate_tree(pid, &mut child, TERMINATE_GRACE);
                let _ = child.wait();
                break None;
            }
        }
    };

    runner::clear_slot(&child_slot, request.seq, pid);
    if let Ok(mut slot) = stdin.lock() {
        slot.take();
    }
    // stderr written just before the exit may still be in flight. A drain that
    // ends on its deadline, rather than at end-of-file, means something still
    // holds the pipe: that is a descendant to kill, exactly like the stdout
    // case below.
    let mut stderr_finished = true;
    if let Some(stderr) = &stderr {
        stderr_finished = false;
        let deadline = Instant::now() + DRAIN;
        loop {
            match stderr.recv_timeout(POLL) {
                Ok(event) => push_stderr(event, &mut stderr_bytes),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    stderr_finished = true;
                    break;
                }
            }
            if Instant::now() >= deadline {
                break;
            }
        }
    }

    // Frames still buffered when the child exited come before the final flush.
    let deadline = Instant::now() + DRAIN;
    let mut reader_finished = false;
    while Instant::now() < deadline {
        match reader.recv_timeout(POLL) {
            Ok(chunk) => framer.push(&chunk, sink),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                reader_finished = true;
                break;
            }
        }
    }
    if !reader_finished || !stderr_finished {
        // A descendant kept a pipe open: nothing else can reach it once the
        // child slot is cleared. Both streams count — a helper that redirects
        // stdout but inherits stderr holds its reader thread just the same.
        crate::logging::plugin_log(
            &plugin_id,
            log::Level::Warn,
            format_args!("descendant kept stream output open; killing the process group"),
        );
        runner::kill_tree(pid);
    }
    framer.finish(sink);

    let status_text = status
        .map(|code| code.to_string())
        .unwrap_or_else(|| "terminated".to_string());
    if cancelled {
        crate::logging::plugin_log(
            &plugin_id,
            log::Level::Debug,
            format_args!("stream cancelled"),
        );
    } else if status == Some(0) {
        crate::logging::plugin_log(
            &plugin_id,
            log::Level::Info,
            format_args!("stream ended (status {status_text})"),
        );
    } else {
        crate::logging::plugin_log(
            &plugin_id,
            log::Level::Warn,
            format_args!("stream ended (status {status_text})"),
        );
    }
    if let Some(failure) = failure {
        stderr_bytes.clear();
        stderr_bytes.extend_from_slice(failure.as_bytes());
    }
    sink(StreamEvent::Ended {
        status,
        stderr: String::from_utf8_lossy(&stderr_bytes).to_string(),
        cancelled,
    });
}

/// Keep the first `STDERR_CAP` bytes a stream wrote to stderr.
fn push_stderr(event: crate::process::ReadEvent, bytes: &mut Vec<u8>) {
    if let crate::process::ReadEvent::Data(chunk) = event {
        let take = chunk.len().min(STDERR_CAP.saturating_sub(bytes.len()));
        bytes.extend_from_slice(&chunk[..take]);
    }
}

/// Splits stdout into `~~~`-separated frames, keeping the bytes of a frame
/// that arrives in several reads.
struct Framer {
    plugin_id: String,
    line: Vec<u8>,
    frame: Vec<u8>,
    truncated: bool,
    warned: bool,
}

impl Framer {
    fn new(plugin_id: &str) -> Self {
        Self {
            plugin_id: plugin_id.to_string(),
            line: Vec::new(),
            frame: Vec::new(),
            truncated: false,
            warned: false,
        }
    }

    fn push(&mut self, chunk: &[u8], sink: &impl Fn(StreamEvent)) {
        for &byte in chunk {
            if byte == b'\n' {
                let line = std::mem::take(&mut self.line);
                if String::from_utf8_lossy(&line).trim() == "~~~" {
                    self.emit(sink);
                } else {
                    self.append(&line);
                    self.append(b"\n");
                }
            } else if self.line.len() < FRAME_CAP {
                self.line.push(byte);
            } else {
                // A single line longer than a frame is dropped past the cap,
                // so an unterminated stream cannot grow without bound.
                self.mark_truncated();
            }
        }
    }

    /// Append a trailing partial line and emit what is left.
    fn finish(&mut self, sink: &impl Fn(StreamEvent)) {
        let line = std::mem::take(&mut self.line);
        if !line.is_empty() && String::from_utf8_lossy(&line).trim() != "~~~" {
            self.append(&line);
        }
        self.emit(sink);
    }

    fn append(&mut self, bytes: &[u8]) {
        if self.frame.len() >= FRAME_CAP {
            self.mark_truncated();
            return;
        }
        let remaining = FRAME_CAP - self.frame.len();
        if bytes.len() > remaining {
            self.frame.extend_from_slice(&bytes[..remaining]);
            self.mark_truncated();
        } else {
            self.frame.extend_from_slice(bytes);
        }
    }

    fn mark_truncated(&mut self) {
        self.truncated = true;
        if !self.warned {
            self.warned = true;
            crate::logging::plugin_log(
                &self.plugin_id,
                log::Level::Warn,
                format_args!("stream frame exceeded {FRAME_CAP} bytes; truncated"),
            );
        }
    }

    fn emit(&mut self, sink: &impl Fn(StreamEvent)) {
        let truncated = self.truncated;
        if !self.frame.is_empty() {
            sink(StreamEvent::Frame {
                text: String::from_utf8_lossy(&self.frame).to_string(),
                truncated,
            });
        }
        self.frame.clear();
        self.truncated = false;
        self.warned = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn frames() -> (Rc<RefCell<Vec<StreamEvent>>>, impl Fn(StreamEvent)) {
        let events = Rc::new(RefCell::new(Vec::new()));
        let sink_events = Rc::clone(&events);
        let sink = move |event| sink_events.borrow_mut().push(event);
        (events, sink)
    }

    fn collected(events: &Rc<RefCell<Vec<StreamEvent>>>) -> Vec<(String, bool)> {
        events
            .borrow()
            .iter()
            .filter_map(|event| match event {
                StreamEvent::Frame { text, truncated } => Some((text.clone(), *truncated)),
                StreamEvent::Ended { .. } => None,
            })
            .collect()
    }

    #[test]
    fn a_separator_split_across_pushes_ends_the_frame() {
        let (events, sink) = frames();
        let mut framer = Framer::new("t");
        framer.push(b"fra", &sink);
        framer.push(b"me\n~~", &sink);
        framer.push(b"~\nframe two\n", &sink);
        framer.finish(&sink);
        assert_eq!(
            collected(&events),
            vec![
                ("frame\n".to_string(), false),
                ("frame two\n".to_string(), false)
            ]
        );
    }

    #[test]
    fn an_empty_separator_emits_nothing() {
        let (events, sink) = frames();
        let mut framer = Framer::new("t");
        framer.push(b"~~~\n", &sink);
        framer.finish(&sink);
        assert!(collected(&events).is_empty());
    }

    #[test]
    fn an_unterminated_line_is_bounded() {
        let (events, sink) = frames();
        let mut framer = Framer::new("t");
        framer.push(&vec![b'x'; FRAME_CAP * 2], &sink);
        assert_eq!(framer.line.len(), FRAME_CAP);
        framer.push(b"\n~~~\n", &sink);
        let frames = collected(&events);
        assert_eq!(frames.len(), 1);
        assert!(frames[0].1, "the frame should be marked truncated");
        assert_eq!(frames[0].0.len(), FRAME_CAP);
    }

    #[test]
    fn a_frame_exactly_at_the_cap_is_kept() {
        let (events, sink) = frames();
        let mut framer = Framer::new("t");
        // One byte short of the cap, plus the line terminator, fills a frame.
        framer.push(&vec![b'x'; FRAME_CAP - 1], &sink);
        framer.push(b"\n~~~\n", &sink);
        let frames = collected(&events);
        assert_eq!(frames.len(), 1);
        assert!(!frames[0].1);
        assert_eq!(frames[0].0.len(), FRAME_CAP);
    }
}
