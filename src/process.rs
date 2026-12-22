//! Starting a child process and collecting what it wrote.
//!
//! Everything this program starts goes through a [`ProcessSpec`], so the
//! process group, the pipes and the rule that a killed child's descendants die
//! with it are decided in one place. Policy — how many children may run, what a
//! failure means, which log text follows — belongs to the callers.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Bytes of a child's stdout that are kept. A script that prints more is
/// truncated rather than allowed to grow without limit.
pub const STDOUT_CAP: usize = 1_048_576;
/// Bytes of a child's stderr that are kept.
pub const STDERR_CAP: usize = 65_536;
/// How long a killed child's pipes are given to reach end-of-file before they
/// are abandoned.
const KILL_GRACE: Duration = Duration::from_millis(500);
/// How often a live child is asked whether it has exited.
const POLL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub enum ProcessError {
    /// The operating system refused to start the child.
    Spawn(std::io::Error),
    /// The child was still running when its time ran out.
    Timeout,
}

impl std::fmt::Display for ProcessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spawn(e) => write!(f, "cannot start the process: {e}"),
            Self::Timeout => write!(f, "the process did not finish in time"),
        }
    }
}

impl std::error::Error for ProcessError {}

impl From<std::io::Error> for ProcessError {
    fn from(e: std::io::Error) -> Self {
        Self::Spawn(e)
    }
}

/// A child to start: its command, where it runs, the environment it is given,
/// how long it may take, and whether its output is collected.
pub struct ProcessSpec {
    pub command: Command,
    pub cwd: PathBuf,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
    /// Collect stdout and stderr on pipes and leave stdin open for a body.
    pub capture: bool,
    /// Give the child a stdin pipe. Only a caller that writes a body needs one;
    /// everything else gets `/dev/null`, so no child can block on a read and no
    /// write end is left dangling.
    pub stdin_pipe: bool,
}

impl ProcessSpec {
    pub fn new(command: Command, cwd: impl Into<PathBuf>) -> Self {
        Self {
            command,
            cwd: cwd.into(),
            env: Vec::new(),
            timeout: Duration::from_secs(60),
            capture: true,
            stdin_pipe: false,
        }
    }

    /// Configure and start the child.
    ///
    /// The child gets a process group of its own on Unix, so a kill reaches its
    /// descendants; that is why every caller must come through here rather than
    /// calling `Command::spawn` directly.
    ///
    /// The command is configured in place, so a caller that retries this — a
    /// freshly written launcher answers `ETXTBSY` for a moment — gets the same
    /// process every time.
    pub fn spawn(&mut self) -> Result<Running, ProcessError> {
        self.command.current_dir(&self.cwd);
        if self.capture {
            if self.stdin_pipe {
                self.command.stdin(Stdio::piped());
            } else {
                self.command.stdin(Stdio::null());
            }
            self.command.stdout(Stdio::piped()).stderr(Stdio::piped());
        } else {
            self.command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        }
        for (key, value) in &self.env {
            self.command.env(key, value);
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            self.command.process_group(0);
        }
        let child = self.command.spawn()?;
        Ok(Running {
            pid: child.id(),
            child,
            started: Instant::now(),
            timeout: self.timeout,
        })
    }
}

/// Start a child.
pub fn spawn(mut spec: ProcessSpec) -> Result<Running, ProcessError> {
    spec.spawn()
}

/// A started child, owned until it exits.
#[derive(Debug)]
pub struct Running {
    child: Child,
    pid: u32,
    started: Instant,
    timeout: Duration,
}

impl Running {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    pub fn started(&self) -> Instant {
        self.started
    }

    /// Give the child its input and close the pipe, so it sees the end of it.
    /// A write that fails means the child stopped reading; that is its choice,
    /// not an error of ours.
    pub fn write_stdin(&mut self, body: &[u8]) {
        write_stdin(&mut self.child, body);
    }

    /// The child, for a caller that keeps it alive across many reads and writes
    /// instead of waiting for it once.
    pub fn into_child(self) -> Child {
        self.child
    }

    /// Wait for the child, killing it (and its descendants) when `cancel` is set
    /// or its time runs out, and collect what it wrote.
    pub fn wait_timeout(mut self, cancel: &AtomicBool) -> Outcome {
        // A child that was given nothing still has a stdin pipe: close it, or a
        // script that reads its input waits forever for an end that never comes.
        drop(self.child.stdin.take());
        let readers = pipe_readers(&mut self.child);
        let exit = wait_child(&mut self.child, self.pid, self.timeout, Some(cancel));
        if let Some(error) = &exit.error {
            log::warn!("process {}: waiting for it failed: {error}", self.pid);
        }
        // Both pipes share one budget, so they are drained side by side: one
        // after the other would spend the grace twice, and a descendant that
        // holds both open — which every descendant does — would hold the run
        // for a second instead of half of one.
        let stderr = std::thread::spawn(move || drain_pipe(readers.stderr, STDERR_CAP, KILL_GRACE));
        let stdout = drain_pipe(readers.stdout, STDOUT_CAP, KILL_GRACE);
        let stderr = stderr.join().unwrap_or(Drained {
            // A drain that failed leaves its pipe unread: treat it as held, so
            // the process group is killed rather than left writing.
            data: Vec::new(),
            truncated: false,
            detached: true,
        });
        if stdout.detached || stderr.detached {
            // A pipe that does not reach end-of-file is held by a descendant:
            // the group kill above did not happen, so do it now.
            log::warn!(
                "process {}: a descendant kept the output open; killing the process group",
                self.pid
            );
            kill_tree(self.pid);
        }
        Outcome {
            status: exit.status,
            stdout: stdout.data,
            stderr: stderr.data,
            timed_out: exit.timed_out,
            truncated_stdout: stdout.truncated,
            truncated_stderr: stderr.truncated,
        }
    }
}

/// Give a child its input and close the pipe, so it sees the end of it.
pub fn write_stdin(child: &mut Child, body: &[u8]) {
    use std::io::Write;
    let Some(mut stdin) = child.stdin.take() else {
        return;
    };
    let _ = stdin.write_all(body);
}

/// What a finished child did and wrote.
pub struct Outcome {
    pub status: Option<i32>,
    /// Collected stdout, at most [`STDOUT_CAP`] bytes.
    pub stdout: Vec<u8>,
    /// Collected stderr, at most [`STDERR_CAP`] bytes.
    pub stderr: Vec<u8>,
    pub timed_out: bool,
    pub truncated_stdout: bool,
    pub truncated_stderr: bool,
}

impl Outcome {
    /// Whether the child exited successfully.
    pub fn success(&self) -> bool {
        self.status == Some(0) && !self.timed_out
    }

    /// The collected stdout as text, with the reader's normalisation of invalid
    /// UTF-8.
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).to_string()
    }

    /// The collected stderr as text.
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).to_string()
    }
}

/// How a child ended: its exit code, whether the timeout fired, and the error
/// that made waiting impossible.
pub(crate) struct Exit {
    pub status: Option<i32>,
    pub timed_out: bool,
    pub error: Option<String>,
}

/// Poll a child until it exits, `cancel` is set, or `timeout` expires. A
/// cancelled or timed-out child is killed with its process group.
pub(crate) fn wait_child(
    child: &mut Child,
    pid: u32,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Exit {
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let mut error = None;
    let status = loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
            kill_tree(pid);
            let _ = child.wait();
            break None;
        }
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if Instant::now() >= deadline => {
                timed_out = true;
                kill_tree(pid);
                let _ = child.kill();
                break child.wait().ok().and_then(|status| status.code());
            }
            Ok(None) => std::thread::sleep(POLL),
            Err(e) => {
                error = Some(e.to_string());
                kill_tree(pid);
                let _ = child.wait();
                break None;
            }
        }
    };
    Exit {
        status,
        timed_out,
        error,
    }
}

/// Reader threads for a spawned child's piped stdout and stderr.
pub(crate) struct PipeReaders {
    pub stdout: Option<mpsc::Receiver<ReadEvent>>,
    pub stderr: Option<mpsc::Receiver<ReadEvent>>,
}

/// Start a reader thread for each of the child's output pipes.
pub(crate) fn pipe_readers(child: &mut Child) -> PipeReaders {
    PipeReaders {
        stdout: child
            .stdout
            .take()
            .map(|reader| read_pipe(reader, STDOUT_CAP)),
        stderr: child
            .stderr
            .take()
            .map(|reader| read_pipe(reader, STDERR_CAP)),
    }
}

pub(crate) enum ReadEvent {
    Data(Vec<u8>),
    Truncated,
}

/// Read `reader` on a thread of its own, forwarding at most `cap` bytes and
/// reporting once that more arrived.
pub(crate) fn read_pipe<R>(mut reader: R, cap: usize) -> mpsc::Receiver<ReadEvent>
where
    R: Read + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        let mut total = 0usize;
        let mut truncated = false;
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if total < cap {
                        let take = n.min(cap - total);
                        if take > 0 {
                            let _ = tx.send(ReadEvent::Data(chunk[..take].to_vec()));
                            total += take;
                        }
                        if take < n && !truncated {
                            let _ = tx.send(ReadEvent::Truncated);
                            truncated = true;
                        }
                    } else if !truncated {
                        let _ = tx.send(ReadEvent::Truncated);
                        truncated = true;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    });
    rx
}

/// What a pipe produced, and whether it reached its end.
pub(crate) struct Drained {
    pub data: Vec<u8>,
    pub truncated: bool,
    /// The pipe was still open when the budget ran out, so a descendant holds
    /// it.
    pub detached: bool,
}

/// Collect what a pipe produced, waiting at most `budget` in total.
///
/// One budget for the whole drain, not per message: a descendant that writes a
/// byte every few hundred milliseconds keeps restarting a per-message timeout
/// forever, and the run would never finish.
pub(crate) fn drain_pipe(
    rx: Option<mpsc::Receiver<ReadEvent>>,
    cap: usize,
    budget: Duration,
) -> Drained {
    let Some(rx) = rx else {
        return Drained {
            data: Vec::new(),
            truncated: false,
            detached: false,
        };
    };
    let mut data = Vec::new();
    let mut truncated = false;
    let mut detached = false;
    let deadline = Instant::now() + budget;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            detached = true;
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(ReadEvent::Data(chunk)) => {
                let remaining = cap.saturating_sub(data.len());
                if chunk.len() > remaining {
                    data.extend_from_slice(&chunk[..remaining]);
                    truncated = true;
                } else {
                    data.extend_from_slice(&chunk);
                }
            }
            Ok(ReadEvent::Truncated) => truncated = true,
            // Unreachable: the deadline above bounds every wait.
            Err(mpsc::RecvTimeoutError::Timeout) => {
                detached = true;
                break;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    Drained {
        data,
        truncated,
        detached,
    }
}

/// Ask the process group to stop with SIGTERM, wait up to `grace` for
/// `child` to exit, then kill the whole group. Windows has no SIGTERM for
/// console children, so it kills at once.
pub fn terminate_tree(pid: u32, child: &mut Child, grace: Duration) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as i32), libc::SIGTERM);
        libc::kill(pid as i32, libc::SIGTERM);
    }
    #[cfg(unix)]
    {
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => {
                    kill_tree(pid);
                    return;
                }
                Ok(None) => std::thread::sleep(POLL),
                Err(_) => break,
            }
        }
    }
    #[cfg(not(unix))]
    let _ = grace;
    kill_tree(pid);
    let _ = child.wait();
}

/// Kill a child and everything it started.
pub fn kill_tree(pid: u32) {
    #[cfg(unix)]
    unsafe {
        libc::kill(-(pid as i32), libc::SIGKILL);
        libc::kill(pid as i32, libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        let mut command = Command::new("taskkill");
        command
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        crate::platform::hide_console(&mut command);
        let _ = command.status();
    }
    #[cfg(not(any(unix, windows)))]
    let _ = pid;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flag no run sets, for the tests that spawn a child and wait for it.
    #[cfg(unix)]
    fn never() -> AtomicBool {
        AtomicBool::new(false)
    }

    #[test]
    fn a_capped_reader_marks_only_dropped_bytes() {
        let rx = read_pipe(std::io::Cursor::new(vec![b'x'; 32]), 32);
        let drained = drain_pipe(Some(rx), 32, KILL_GRACE);
        assert_eq!(drained.data.len(), 32);
        assert!(!drained.truncated);

        let rx = read_pipe(std::io::Cursor::new(vec![b'x'; 40]), 32);
        let drained = drain_pipe(Some(rx), 32, KILL_GRACE);
        assert_eq!(drained.data.len(), 32);
        assert!(drained.truncated);
    }

    #[cfg(unix)]
    #[test]
    fn a_captured_child_gives_its_output_and_status() {
        let mut spec = ProcessSpec::new(Command::new("sh"), std::env::temp_dir());
        spec.command.arg("-c").arg("echo out; echo err >&2; exit 3");
        let running = spawn(spec).expect("the shell starts");
        let outcome = running.wait_timeout(&never());
        assert_eq!(outcome.status, Some(3));
        assert_eq!(outcome.stdout_text(), "out\n");
        // A host without the caller's locale makes the shell print its own
        // warning first: what this checks is that the child's own stderr is
        // collected, not the shell's opinion of the environment.
        assert!(outcome.stderr_text().lines().any(|line| line == "err"));
        assert!(!outcome.timed_out);
        assert!(!outcome.success());
    }

    #[cfg(unix)]
    #[test]
    fn the_body_reaches_the_child_on_stdin() {
        let mut spec = ProcessSpec::new(Command::new("sh"), std::env::temp_dir());
        spec.command.arg("-c").arg("cat");
        spec.stdin_pipe = true;
        let mut running = spawn(spec).expect("the shell starts");
        running.write_stdin(b"#!/bin/sh\necho body\n");
        let outcome = running.wait_timeout(&never());
        assert_eq!(outcome.stdout_text(), "#!/bin/sh\necho body\n");
        assert!(outcome.success());
    }

    #[cfg(unix)]
    #[test]
    fn a_child_that_never_ends_is_killed_at_its_timeout() {
        let mut spec = ProcessSpec::new(Command::new("sh"), std::env::temp_dir());
        spec.command.arg("-c").arg("sleep 30");
        spec.timeout = Duration::from_millis(300);
        let started = Instant::now();
        let outcome = spawn(spec)
            .expect("the shell starts")
            .wait_timeout(&never());
        assert!(outcome.timed_out);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[cfg(unix)]
    #[test]
    fn a_cancelled_child_is_killed() {
        let mut spec = ProcessSpec::new(Command::new("sh"), std::env::temp_dir());
        spec.command.arg("-c").arg("sleep 30");
        let running = spawn(spec).expect("the shell starts");
        let cancel = AtomicBool::new(true);
        let started = Instant::now();
        let outcome = running.wait_timeout(&cancel);
        assert!(!outcome.timed_out);
        assert_eq!(outcome.status, None);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
