//! The presentation layer composes around the environment layer: presentation →
//! environment → script, with no display needed to prove the order.

#![cfg(unix)]

mod common;

use trayscripter::terminal::{self, Launch};

/// A window's body runs the environment line, which runs the environment body,
/// which runs the script. Each step leaves a mark, so the order is visible even
/// though the last one owns the process.
#[test]
fn a_window_runs_the_environment_which_runs_the_script() {
    let root = common::temp_dir("terminal-compose");
    let marker = root.join("ran");
    let script = root.join("a.sh");
    common::write(&script, "#!/bin/sh\nprintf 'PLUGIN\\n'\n");
    let dir = root.join("launchers");
    let environment_script = format!(
        "#!/bin/sh\nprintf ran > {}\nexec {{shebang}} {{plugin}} {{args}}\n",
        trayscripter::runner::shell_quote(&marker.to_string_lossy())
    );

    terminal::launch_in(
        &dir,
        &Launch {
            command: "sh {script}",
            body: "#!/bin/sh\nexec {run:raw}\n",
            environment_command: "sh {script}",
            environment_script: &environment_script,
            script: &script,
            cwd: &root,
            args: &[],
            dirs: &[],
        },
    )
    .expect("the presentation launcher runs");

    let mut waited = 0;
    while !marker.exists() && waited < 200 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        waited += 1;
    }
    assert!(marker.exists(), "the environment body did not run");
    let _ = std::fs::remove_dir_all(&root);
}

/// The body receives the environment command line as text: that is what a
/// terminal types, so a template can hand it to `exec`, `sh -c` or a window.
#[test]
fn the_presentation_body_receives_the_environment_line() {
    let root = common::temp_dir("terminal-line");
    let captured = root.join("line");
    let script = root.join("a.sh");
    common::write(&script, "#!/bin/sh\nexit 0\n");
    let dir = root.join("launchers");
    let command = format!(
        "sh {{script}} > {}",
        trayscripter::runner::shell_quote(&captured.to_string_lossy())
    );

    terminal::launch_in(
        &dir,
        &Launch {
            command: &command,
            body: "#!/bin/sh\nprintf '%s' {run}\n",
            environment_command: "sh {script}",
            environment_script: "#!/bin/sh\nexec {shebang} {plugin} {args}\n",
            script: &script,
            cwd: &root,
            args: &[],
            dirs: &[],
        },
    )
    .expect("the presentation launcher runs");

    // The redirection creates the file before the window body writes into it, so
    // a poll on the file's existence can read it empty: wait for the message
    // itself, which is one quoted word and ends at its closing quote.
    let mut line = String::new();
    for _ in 0..200 {
        if let Ok(text) = std::fs::read_to_string(&captured) {
            line = text;
            if line.ends_with('\'') {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!line.is_empty(), "the window body wrote no line");
    // The environment command line, with the body file quoted for the shell
    // that still has to paste it.
    assert!(line.starts_with("sh '"), "{line}");
    assert!(line.trim_end_matches('\'').ends_with(".sh"), "{line}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A launcher that cannot be started is reported, so the action can fall back
/// to running headless instead of vanishing.
#[test]
fn a_missing_window_program_is_reported() {
    let root = common::temp_dir("terminal-missing-program");
    let script = root.join("a.sh");
    common::write(&script, "#!/bin/sh\nexit 0\n");
    let error = terminal::launch_in(
        &root.join("launchers"),
        &Launch {
            command: "definitely-not-a-terminal -e {script}",
            body: "#!/bin/sh\nexec {run:raw}\n",
            environment_command: "sh {script}",
            environment_script: "#!/bin/sh\nexec {shebang} {plugin} {args}\n",
            script: &script,
            cwd: &root,
            args: &[],
            dirs: &[],
        },
    )
    .unwrap_err();
    assert!(error.contains("exited with"), "{error}");
    let _ = std::fs::remove_dir_all(&root);
}
