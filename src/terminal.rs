//! Presentation launching for `terminal=true` actions.
//!
//! A terminal action is two composed layers: the environment decides where the
//! script runs, the presentation decides which window shows it. The window is
//! opened by the host's own terminal program, so a script that runs under
//! WSL2, in a container or on a remote host still lands in a window on this
//! desktop.

use std::path::{Path, PathBuf};

use crate::exec::{Language, Quoting};

/// How long a launcher may run before it is considered started rather than
/// failed. Enough for `open`, `cmd /c start` or a missing binary to exit.
const LAUNCH_GRACE: std::time::Duration = std::time::Duration::from_millis(250);

/// The quoting a command line needs: the host writes it, so a Windows line is
/// `cmd.exe` text and a Unix line is POSIX shell text.
fn line_quoting() -> Quoting {
    if cfg!(windows) {
        Quoting::Cmd
    } else {
        Quoting::Shell
    }
}

/// What the presentation body is written as.
///
/// An `osascript` command takes AppleScript, a Windows window takes a batch
/// file, and everything else takes a POSIX shell script.
fn body_language(command: &str) -> Language {
    let first = command.split_whitespace().next().unwrap_or_default();
    if first.eq_ignore_ascii_case("osascript") {
        Language::AppleScript
    } else if cfg!(windows) {
        Language::Batch
    } else {
        Language::Shell
    }
}

fn body_quoting(language: Language) -> Quoting {
    match language {
        Language::AppleScript => Quoting::AppleScript,
        Language::Batch => Quoting::Cmd,
        Language::Shell => line_quoting(),
    }
}

/// Everything a presentation launch needs: both template pairs, the script the
/// environment body runs, and where it runs.
pub struct Launch<'a> {
    /// `presentation_command`: the host line that opens the window.
    pub command: &'a str,
    /// `presentation_script`: what that window runs.
    pub body: &'a str,
    /// `environment_command`: the way the environment starts the script.
    pub environment_command: &'a str,
    /// `environment_script`: the body that wraps the script.
    pub environment_script: &'a str,
    /// The script to run in the window.
    pub script: &'a Path,
    /// Its working directory.
    pub cwd: &'a Path,
    /// Its arguments.
    pub args: &'a [String],
    /// Directories prepended to its `PATH`.
    pub dirs: &'a [PathBuf],
}

pub fn launch(launch: &Launch) -> Result<(), String> {
    launch_in(&crate::exec::launcher_dir(None), launch)
}

/// The same launcher with the launcher directory named by the caller, so it can
/// be exercised without the user's cache location — which does not exist in a
/// build sandbox.
pub fn launch_in(dir: &Path, launch: &Launch) -> Result<(), String> {
    let language = body_language(launch.command);
    let environment = crate::exec::Environment {
        template: launch.environment_script,
        command: launch.environment_command,
        plugin: launch.script,
        cwd: launch.cwd,
        args: launch.args,
        dirs: launch.dirs,
        login: false,
    };
    let rendered = environment
        .presentation(
            dir,
            launch.command,
            launch.body,
            language,
            body_quoting(language),
            line_quoting(),
        )
        .map_err(|e| e.to_string())?;
    run_host_line(&rendered)
}

/// Run the host's own command line, which hands the script to the terminal.
fn run_host_line(rendered: &str) -> Result<(), String> {
    #[cfg(windows)]
    let mut process = {
        use std::os::windows::process::CommandExt;
        let mut process = std::process::Command::new("cmd");
        // `raw_arg` hands cmd.exe the line verbatim; `arg` would escape the
        // quotes it is meant to parse.
        process.arg("/C").raw_arg(rendered);
        process
    };
    #[cfg(not(windows))]
    let mut process = {
        let mut process = std::process::Command::new("/bin/sh");
        process.args(["-c", rendered]);
        process
    };
    process
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::platform::hide_console(&mut process);
    // A terminal window needs the session's display, which a tray started
    // outside the graphical session's environment cannot pass on by itself.
    #[cfg(all(unix, not(target_os = "macos")))]
    process.envs(crate::platform::display_env());
    let mut child = process
        .spawn()
        .map_err(|e| format!("cannot start the presentation command: {e}"))?;
    // A launcher that fails at once (unknown program, bad template) exits
    // nonzero immediately; report that so the caller can fall back headless.
    let deadline = std::time::Instant::now() + LAUNCH_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => {
                return Err(format!("presentation command exited with {status}"));
            }
            Ok(Some(_)) => return Ok(()),
            Ok(None) if std::time::Instant::now() >= deadline => break,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(e) => return Err(format!("cannot start the presentation command: {e}")),
        }
    }
    // The terminal owns the process from here; reap it so it cannot linger as
    // a zombie in a long-lived tray process.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
