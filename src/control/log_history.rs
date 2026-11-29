//! Earlier runs of the log, bounded and tailed for the page’s Logs tab.

use super::*;

/// The part of the log file written before this run.
///
/// `start` is the file length when the tray process opened the log, so the
/// result holds exactly the earlier runs. A partial trailing line is dropped
/// and the last [`MAX_LOG_FILE_BYTES`] are kept when the file is larger.
pub fn read_log_history(path: &Path, start: u64) -> Result<(String, usize, bool), String> {
    use std::io::{Read, Seek, SeekFrom};

    if start == 0 {
        return Ok((String::new(), 0, false));
    }
    let mut file =
        std::fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    let len = file
        .metadata()
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?
        .len();
    let end = len.min(start);
    let truncated = end > MAX_LOG_FILE_BYTES;
    let from = end.saturating_sub(MAX_LOG_FILE_BYTES);
    file.seek(SeekFrom::Start(from))
        .map_err(|e| format!("cannot seek {}: {e}", path.display()))?;
    let mut buffer = Vec::new();
    file.take(end - from)
        .read_to_end(&mut buffer)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut text = String::from_utf8_lossy(&buffer).to_string();
    if from > 0 {
        // Drop the partial first line produced by seeking into the middle.
        if let Some(index) = text.find('\n') {
            text.drain(..=index);
        }
    }
    // Drop the partial last line: the run that wrote it is still appending.
    if !text.ends_with('\n') {
        if let Some(index) = text.rfind('\n') {
            text.truncate(index + 1);
        } else {
            text.clear();
        }
    }
    let (text, trimmed) = crate::logging::tail_lines(&text, HISTORY_VIEW_LINES);
    let lines = text.lines().count();
    Ok((text, lines, truncated || trimmed))
}

/// Largest portion of the log file the history view loads.
pub const MAX_LOG_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// Lines of earlier runs the history view lays out.
pub const HISTORY_VIEW_LINES: usize = 2_000;
