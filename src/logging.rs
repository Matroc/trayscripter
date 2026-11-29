//! Central application logging: stderr, one append-only log file, and a
//! session ring buffer that the configuration UI reads.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

use crate::config::valid_log_level;

/// Maximum number of entries kept in the session ring buffer.
const LOG_LIMIT: usize = 2000;

/// Lines queued for the stderr writer thread. A reader that stops draining
/// stderr must never block the application, so the queue is bounded and lines
/// are dropped instead of waiting.
const STDERR_QUEUE: usize = 1024;

/// Keep the last `lines` lines of `text`, reporting whether anything was cut.
pub fn tail_lines(text: &str, lines: usize) -> (String, bool) {
    let total = text.lines().count();
    if total <= lines {
        return (text.to_string(), false);
    }
    let skip = total - lines;
    let kept = text.lines().skip(skip).collect::<Vec<_>>().join("\n");
    (format!("{kept}\n"), true)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LogEntry {
    pub time: String,
    pub level: String,
    pub target: String,
    pub message: String,
    pub plugin: Option<String>,
}

static LOGS: LazyLock<Mutex<VecDeque<LogEntry>>> = LazyLock::new(|| Mutex::new(VecDeque::new()));

/// File length when this process opened the log, i.e. where its own records
/// start. Everything before it comes from earlier runs.
static LOG_START: AtomicU64 = AtomicU64::new(0);

/// The single append-only log file. This is the only type that writes it, so
/// a future size or time based rotation policy changes here alone.
struct LogFile {
    path: PathBuf,
    file: File,
}

impl LogFile {
    pub fn open(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            crate::fsutil::create_private_dir(parent)?;
        }
        #[cfg(unix)]
        if let Ok(metadata) = std::fs::symlink_metadata(path) {
            if metadata.file_type().is_symlink() {
                return Err(io::Error::other(format!(
                    "{} is a symlink; refusing to append through it",
                    path.display()
                )));
            }
        }
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
            options.custom_flags(libc::O_NOFOLLOW);
        }
        let file = options.open(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(Self {
            path: path.to_path_buf(),
            file,
        })
    }

    /// Current file length.
    pub(crate) fn len(&self) -> u64 {
        self.file
            .metadata()
            .map(|metadata| metadata.len())
            .unwrap_or(0)
    }

    pub fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        self.file.flush()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

struct LogSink {
    /// Set once the queue overflowed, so the loss is reported exactly once.
    stderr_dropped: bool,
    stderr: Option<SyncSender<String>>,
    file: Option<LogFile>,
}

struct AppLogger {
    sink: Mutex<LogSink>,
}

/// True for records this crate produces: module paths under `trayscripter` and
/// the `plugin:<id>` target used for plugin-scoped records.
fn is_our_target(target: &str) -> bool {
    target.starts_with("trayscripter") || target.starts_with("plugin:")
}

/// Decide whether a record reaches the log file, stderr and the session ring.
///
/// Our own records follow the configured level. Dependency records (ksni, zbus,
/// wgpu, …) pass only at warning or error, because their info/debug traffic is
/// protocol chatter that would otherwise fill the file and evict our records
/// from the ring.
fn passes(level: log::Level, target: &str, max_level: log::LevelFilter) -> bool {
    if level > max_level {
        return false;
    }
    is_our_target(target) || level <= log::Level::Warn
}

impl log::Log for AppLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        passes(metadata.level(), metadata.target(), log::max_level())
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let time = timestamp();
        let level = record.level().to_string();
        let target = record.target();
        let message = sanitise(&record.args().to_string());
        let line = format!("{time} {level} {target} {message}\n");
        if let Ok(mut sink) = self.sink.lock() {
            let failure = match &mut sink.file {
                Some(file) => file
                    .write_all(line.as_bytes())
                    .err()
                    .map(|e| (file.path().to_path_buf(), e)),
                None => None,
            };
            // Stderr is handed to a writer thread: a reader that stops
            // draining it (a full pipe, a stalled console) must not block this
            // thread, which may be the event loop.
            if let Some(sender) = &sink.stderr {
                if sender.try_send(line).is_err() && !sink.stderr_dropped {
                    sink.stderr_dropped = true;
                    if let Some(file) = &mut sink.file {
                        let _ = file.write_all(
                            b"trayscripter: stderr is not being read; further stderr output dropped\n",
                        );
                    }
                }
            }
            if let Some((path, e)) = failure {
                if let Some(sender) = &sink.stderr {
                    let _ = sender.try_send(format!(
                        "trayscripter: cannot write {}: {e}\n",
                        path.display()
                    ));
                }
            }
        }
        let plugin = target.strip_prefix("plugin:").map(|id| id.to_string());
        let entry = LogEntry {
            time,
            level,
            target: target.to_string(),
            message,
            plugin,
        };
        push(entry);
    }

    fn flush(&self) {
        if let Ok(mut sink) = self.sink.lock() {
            if let Some(file) = &mut sink.file {
                let _ = file.file.flush();
            }
        }
    }
}

/// Writer thread for stderr. It owns the only blocking stderr handle.
fn spawn_stderr_writer() -> Option<SyncSender<String>> {
    let (sender, receiver) = mpsc::sync_channel::<String>(STDERR_QUEUE);
    std::thread::Builder::new()
        .name("trayscripter-log".to_string())
        .spawn(move || {
            let stderr = io::stderr();
            for line in receiver {
                let mut handle = stderr.lock();
                if handle.write_all(line.as_bytes()).is_err() {
                    break;
                }
                let _ = handle.flush();
            }
        })
        .ok()
        .map(|_| sender)
}

/// Largest message kept per log line. Action output is logged verbatim and can
/// be a megabyte; the ring and the file must not carry that.
const MAX_LOG_MESSAGE: usize = 8 * 1024;

/// Keep one record on one line and bounded. Plugin output reaches the log, so a
/// newline or an escape sequence in it must not be able to forge log lines.
fn sanitise(message: &str) -> String {
    let mut out = String::with_capacity(message.len().min(MAX_LOG_MESSAGE));
    let mut chars = message.chars();
    for _ in 0..MAX_LOG_MESSAGE {
        let Some(c) = chars.next() else { return out };
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push('\t'),
            c if c.is_control() => out.push('\u{FFFD}'),
            c => out.push(c),
        }
    }
    out.push('\u{2026}');
    out
}

fn timestamp() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

fn push(entry: LogEntry) {
    if let Ok(mut logs) = LOGS.lock() {
        logs.push_back(entry);
        while logs.len() > LOG_LIMIT {
            logs.pop_front();
        }
    }
}

fn parse_level(level: &str) -> Option<log::Level> {
    if !valid_log_level(level) {
        return None;
    }
    match level.trim().to_ascii_lowercase().as_str() {
        "trace" => Some(log::Level::Trace),
        "debug" => Some(log::Level::Debug),
        "info" => Some(log::Level::Info),
        "warn" => Some(log::Level::Warn),
        "error" => Some(log::Level::Error),
        _ => None,
    }
}

/// Install the logger. Safe to call from the tray and the UI process; each
/// appends to the same central file.
pub fn init(level: &str) {
    let parsed = parse_level(level).unwrap_or(log::Level::Info);
    let path = log_path();
    let file = match LogFile::open(&path) {
        Ok(file) => Some(file),
        Err(e) => {
            eprintln!(
                "trayscripter: cannot open log file {}: {e}; logging to stderr only",
                path.display()
            );
            None
        }
    };
    if let Some(file) = &file {
        LOG_START.store(file.len(), Ordering::SeqCst);
    }
    let logger = AppLogger {
        sink: Mutex::new(LogSink {
            stderr_dropped: false,
            stderr: spawn_stderr_writer(),
            file,
        }),
    };
    let installed = log::set_boxed_logger(Box::new(logger)).is_ok();
    // The level is applied whether or not this call installed the logger: a
    // process that initialised logging once to read its own arguments and then
    // again with the level it was asked for would otherwise keep the first
    // level, because `set_boxed_logger` only ever succeeds once.
    log::set_max_level(parsed.to_level_filter());
    if installed {
        // The directory was created before any logger existed, so its privacy
        // is reported now.
        if let Some(parent) = path.parent() {
            crate::fsutil::warn_if_not_private(parent);
        }
    }
}

/// Change the runtime level. Returns false for an unknown level.
pub fn set_level(level: &str) -> bool {
    let Some(parsed) = parse_level(level) else {
        return false;
    };
    log::set_max_level(parsed.to_level_filter());
    true
}

pub fn log_path() -> PathBuf {
    crate::platform::log_file_path()
}

/// Byte offset in the log file where this process's own records begin.
pub fn file_start_offset() -> u64 {
    LOG_START.load(Ordering::SeqCst)
}

/// Newest first, at most `limit` entries.
pub fn recent(limit: usize) -> Vec<LogEntry> {
    let Ok(logs) = LOGS.lock() else {
        return Vec::new();
    };
    recent_from(&logs, limit)
}

/// Newest first, only entries logged on behalf of `plugin_id`.
pub fn plugin_recent(plugin_id: impl AsRef<str>, limit: usize) -> Vec<LogEntry> {
    let plugin_id = plugin_id.as_ref();
    let Ok(logs) = LOGS.lock() else {
        return Vec::new();
    };
    plugin_recent_from(&logs, plugin_id, limit)
}

/// The selection `recent` makes, so it can also be read from a buffer of the
/// caller's own: the ring is process-wide, and every thread of the process
/// writes to it.
fn recent_from(logs: &VecDeque<LogEntry>, limit: usize) -> Vec<LogEntry> {
    logs.iter().rev().take(limit).cloned().collect()
}

/// The selection `plugin_recent` makes, for the same reason.
fn plugin_recent_from(logs: &VecDeque<LogEntry>, plugin_id: &str, limit: usize) -> Vec<LogEntry> {
    logs.iter()
        .rev()
        .filter(|entry| entry.plugin.as_deref() == Some(plugin_id))
        .take(limit)
        .cloned()
        .collect()
}

/// Log a message scoped to one plugin. The `log` facade stays the entry point;
/// the `plugin:<id>` target marks the record for per-plugin filtering.
/// Run `warning` the first time this key is seen, and never again.
///
/// Shared by everything that reports a per-plugin problem from a rebuild path:
/// a menu is rebuilt on every refresh, and a plugin must not flood its log for
/// a fact that cannot change. One registry, so two call sites cannot use two
/// namespaces for one policy.
pub fn warn_once(key: impl Into<String>, warning: impl FnOnce()) {
    static WARNED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    let Ok(mut warned) = WARNED.lock() else {
        return;
    };
    if warned.insert(key.into()) {
        warning();
    }
}

pub fn plugin_log(plugin_id: impl AsRef<str>, level: log::Level, message: std::fmt::Arguments<'_>) {
    let plugin_id = plugin_id.as_ref();
    let target = format!("plugin:{plugin_id}");
    log::log!(target: &target, level, "{message}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests that change the process-wide level must not run concurrently.
    static LEVEL_GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn log_file_appends_and_is_private() {
        let dir = std::env::temp_dir().join(format!("trayscripter-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("logs").join("trayscripter.log");
        let mut file = LogFile::open(&path).unwrap();
        assert_eq!(file.path(), path.as_path());
        file.write_all(b"first\n").unwrap();
        let mut file = LogFile::open(&path).unwrap();
        file.write_all(b"second\n").unwrap();
        let contents = std::fs::read_to_string(&path).unwrap();
        assert_eq!(contents, "first\nsecond\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The ring is process-wide and every test that logs writes to it, so the
    /// selection is exercised on a buffer of this test's own. Reading the
    /// shared one raced those records, and ten of them in the window between a
    /// push and the read evicted the entry the assertion looked for.
    #[test]
    fn plugin_entries_are_tagged_and_filtered() {
        let mut logs = VecDeque::new();
        for (target, message, plugin) in [
            ("plugin:alpha", "hello", Some("alpha")),
            ("trayscripter::app", "global", None),
            ("plugin:beta", "other", Some("beta")),
        ] {
            logs.push_back(LogEntry {
                time: "t".into(),
                level: "INFO".into(),
                target: target.into(),
                message: message.into(),
                plugin: plugin.map(str::to_string),
            });
        }
        let entries = plugin_recent_from(&logs, "alpha", 10);
        assert!(entries
            .iter()
            .all(|entry| entry.plugin.as_deref() == Some("alpha")));
        assert!(entries.iter().any(|entry| entry.message == "hello"));
        // Newest first, and a limit keeps the newest entries rather than the
        // oldest.
        let newest = recent_from(&logs, 10);
        assert_eq!(newest[0].message, "other");
        assert!(newest.iter().any(|entry| entry.message == "global"));
        assert_eq!(recent_from(&logs, 1)[0].message, "other");
        assert_eq!(plugin_recent_from(&logs, "alpha", 1)[0].message, "hello");
        assert!(plugin_recent_from(&logs, "gamma", 10).is_empty());
    }

    #[test]
    fn dependency_records_need_warning_or_error() {
        use log::{Level, LevelFilter};
        assert!(passes(Level::Info, "trayscripter::app", LevelFilter::Info));
        assert!(passes(
            Level::Debug,
            "trayscripter::app",
            LevelFilter::Debug
        ));
        assert!(!passes(
            Level::Debug,
            "trayscripter::app",
            LevelFilter::Info
        ));
        assert!(passes(Level::Info, "plugin:/p/a.1m.sh", LevelFilter::Info));
        assert!(!passes(Level::Info, "zbus::connection", LevelFilter::Trace));
        assert!(!passes(
            Level::Debug,
            "zbus::connection",
            LevelFilter::Debug
        ));
        assert!(passes(Level::Warn, "zbus::connection", LevelFilter::Info));
        assert!(passes(Level::Error, "wgpu_hal::vulkan", LevelFilter::Info));
        assert!(!passes(Level::Error, "zbus::connection", LevelFilter::Off));
    }

    /// Regression for the stall where a full stderr pipe blocked the logging
    /// mutex and froze the event loop: a record must never wait for stderr.
    #[test]
    fn logging_never_blocks_on_an_unread_stderr() {
        let _guard = LEVEL_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let previous = log::max_level();
        log::set_max_level(log::LevelFilter::Info);
        let (sender, _receiver) = mpsc::sync_channel::<String>(1);
        let logger = AppLogger {
            sink: Mutex::new(LogSink {
                stderr_dropped: false,
                stderr: Some(sender),
                file: None,
            }),
        };
        let record = log::Record::builder()
            .args(format_args!("hello"))
            .level(log::Level::Info)
            .target("trayscripter::test")
            .build();
        let started = std::time::Instant::now();
        for _ in 0..64 {
            log::Log::log(&logger, &record);
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "logging blocked for {:?}",
            started.elapsed()
        );
        let sink = logger.sink.lock().unwrap();
        assert!(sink.stderr_dropped, "overflow must be reported");
        drop(sink);
        log::set_max_level(previous);
    }

    #[test]
    fn log_messages_stay_on_one_bounded_line() {
        assert_eq!(sanitise("one\ntwo"), "one\\ntwo");
        assert_eq!(sanitise("cr\rhere"), "cr\\rhere");
        assert_eq!(sanitise("esc\u{1b}[31m"), "esc\u{FFFD}[31m");
        let long = "x".repeat(MAX_LOG_MESSAGE + 100);
        let bounded = sanitise(&long);
        assert_eq!(bounded.chars().count(), MAX_LOG_MESSAGE + 1);
        assert!(bounded.ends_with('\u{2026}'));
    }

    #[test]
    fn unknown_levels_are_rejected() {
        let _guard = LEVEL_GUARD.lock().unwrap_or_else(|e| e.into_inner());
        let previous = log::max_level();
        assert!(!set_level("loud"));
        assert!(set_level("debug"));
        log::set_max_level(previous);
    }
}
