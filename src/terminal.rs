//! Terminal launching for `terminal=true` actions through a command template.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Placeholder that the generated script path replaces.
const SCRIPT_PLACEHOLDER: &str = "{script}";
/// Optional placeholder that the working directory replaces.
const CWD_PLACEHOLDER: &str = "{cwd}";

/// How long a launcher may run before it is considered started rather than
/// failed. Enough for `open`/`cmd /c start`/a missing binary to exit.
const LAUNCH_GRACE: std::time::Duration = std::time::Duration::from_millis(250);

/// A template is usable only when it references the generated script.
pub fn valid_template(template: &str) -> bool {
    template.contains(SCRIPT_PLACEHOLDER)
}

/// Substitute the placeholders with quoted paths.
fn render_template(template: &str, script: &Path, cwd: &Path) -> Result<String, String> {
    if !valid_template(template) {
        return Err("terminal command must contain {script}".to_string());
    }
    Ok(template
        .replace(SCRIPT_PLACEHOLDER, &quote(&script.to_string_lossy()))
        .replace(CWD_PLACEHOLDER, &quote(&cwd.to_string_lossy())))
}

/// Quote one argument for the shell the template runs under.
pub fn quote(value: &str) -> String {
    #[cfg(windows)]
    {
        cmd_quote(value)
    }
    #[cfg(not(windows))]
    {
        crate::runner::shell_quote(value)
    }
}

/// Quote one argument for `cmd.exe`.
#[cfg(windows)]
fn cmd_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/:\\+=".contains(c))
    {
        return value.to_string();
    }
    format!("\"{}\"", value.replace('"', "\"\""))
}

/// POSIX shell script that changes directory, exports the plugin environment
/// and replaces itself with the action command.
#[cfg(not(windows))]
fn unix_script_contents(
    command: &str,
    args: &[String],
    cwd: &Path,
    environment: &BTreeMap<String, String>,
) -> String {
    let mut text = String::from("#!/bin/sh\n");
    text.push_str(&format!(
        "cd {} || exit 1\n",
        crate::runner::shell_quote(&cwd.to_string_lossy())
    ));
    for (key, value) in environment {
        if !valid_env_name(key) {
            continue;
        }
        text.push_str(&format!(
            "export {}={}\n",
            key,
            crate::runner::shell_quote(value)
        ));
    }
    let mut words = vec![crate::runner::shell_quote(command)];
    words.extend(args.iter().map(|arg| crate::runner::shell_quote(arg)));
    text.push_str(&format!("exec {}\n", words.join(" ")));
    text
}

/// Environment names are written into shell and batch scripts, where only
/// portable identifiers survive: a name with `-`, `;` or whitespace would not
/// be exported, and on Unix an unquoted name could inject a command.
pub fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `cmd.exe` disassembles batch files line by line: a quote, a percent sign or
/// a newline in a value would end the `set` and start a new command.
#[cfg(windows)]
fn batch_value(value: &str) -> String {
    value
        .replace('%', "%%")
        .replace('"', "")
        .replace(['\r', '\n'], " ")
}

/// `cmd.exe` cannot `cd /d` into a `\\?\` verbatim path, which is what
/// `fs::canonicalize` returns on Windows.
#[cfg(windows)]
fn plain_path(path: &str) -> String {
    path.strip_prefix("\\\\?\\").unwrap_or(path).to_string()
}

/// `cmd.exe` batch script with the same behaviour.
#[cfg(windows)]
fn windows_script_contents(
    command: &str,
    args: &[String],
    cwd: &Path,
    environment: &BTreeMap<String, String>,
) -> String {
    let mut text = String::from("@echo off\r\n");
    text.push_str(&format!(
        "cd /d {}\r\nif errorlevel 1 exit /b 1\r\n",
        cmd_quote(&plain_path(&cwd.to_string_lossy()))
    ));
    for (key, value) in environment {
        if !valid_env_name(key) {
            continue;
        }
        text.push_str(&format!("set \"{key}={}\"\r\n", batch_value(value)));
    }
    let mut words = vec![cmd_quote(command)];
    words.extend(args.iter().map(|arg| cmd_quote(arg)));
    text.push_str(&words.join(" "));
    text.push_str("\r\n");
    text
}

fn script_contents(
    command: &str,
    args: &[String],
    cwd: &Path,
    environment: &BTreeMap<String, String>,
) -> String {
    #[cfg(windows)]
    {
        windows_script_contents(command, args, cwd, environment)
    }
    #[cfg(not(windows))]
    {
        unix_script_contents(command, args, cwd, environment)
    }
}

fn script_extension() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "command"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "sh"
    }
    #[cfg(windows)]
    {
        "cmd"
    }
}

/// Directory holding generated action scripts.
fn script_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("terminal")
}

/// Write the action script and return its path.
fn write_script(
    command: &str,
    args: &[String],
    cwd: &Path,
    environment: &BTreeMap<String, String>,
) -> Result<PathBuf, String> {
    let dir = script_dir();
    crate::fsutil::create_private_dir(&dir)
        .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let path = dir.join(format!(
        "action-{}-{stamp}.{}",
        std::process::id(),
        script_extension()
    ));
    let text = script_contents(command, args, cwd, environment);
    crate::fsutil::write_private(&path, text.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("cannot make {} executable: {e}", path.display()))?;
    }
    Ok(path)
}

/// Open `template` in a terminal, running the action through a generated
/// script. The terminal owns the process from then on.
pub fn launch(
    template: &str,
    command: &str,
    args: &[String],
    cwd: &Path,
    environment: &BTreeMap<String, String>,
) -> Result<(), String> {
    if !valid_template(template) {
        return Err("terminal command must contain {script}".to_string());
    }
    let script = write_script(command, args, cwd, environment)?;
    let rendered = render_template(template, &script, cwd)?;
    #[cfg(windows)]
    let mut process = {
        use std::os::windows::process::CommandExt;
        let mut process = std::process::Command::new("cmd");
        // `raw_arg` hands cmd.exe the line verbatim; `arg` would escape the
        // quotes it is meant to parse.
        process.arg("/C").raw_arg(&rendered);
        process
    };
    #[cfg(unix)]
    let mut process = {
        let mut process = std::process::Command::new("/bin/sh");
        process.args(["-c", &rendered]);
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
        .map_err(|e| format!("cannot start the terminal: {e}"))?;
    // A launcher that fails at once (unknown program, bad template) exits
    // nonzero immediately; report that so the caller can fall back headless.
    let deadline = std::time::Instant::now() + LAUNCH_GRACE;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => {
                return Err(format!("terminal command exited with {status}"));
            }
            Ok(Some(_)) => return Ok(()),
            Ok(None) if std::time::Instant::now() >= deadline => break,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(e) => return Err(format!("cannot start the terminal: {e}")),
        }
    }
    // The terminal owns the process from here; reap it so it cannot linger as
    // a zombie in a long-lived tray process.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        env.insert("SWIFTBAR".into(), "1".into());
        env.insert("NAME".into(), "two words".into());
        env
    }

    #[cfg(unix)]
    #[test]
    fn template_substitutes_script_and_cwd() {
        let rendered = render_template(
            "open -a Terminal {script}",
            Path::new("/tmp/a b/action.sh"),
            Path::new("/tmp/cwd"),
        )
        .unwrap();
        assert_eq!(rendered, "open -a Terminal '/tmp/a b/action.sh'");
        let rendered = render_template(
            "wt -d {cwd} cmd /c {script}",
            Path::new("/s.sh"),
            Path::new("/w d"),
        )
        .unwrap();
        assert_eq!(rendered, "wt -d '/w d' cmd /c '/s.sh'");
    }

    #[cfg(windows)]
    #[test]
    fn template_substitutes_script_and_cwd() {
        let rendered = render_template(
            "wt -d {cwd} cmd /c {script}",
            Path::new("C:\\a b\\action.cmd"),
            Path::new("C:\\w d"),
        )
        .unwrap();
        assert_eq!(rendered, "wt -d \"C:\\w d\" cmd /c \"C:\\a b\\action.cmd\"");
        assert_eq!(
            render_template("cmd /c {script}", Path::new("C:\\s.cmd"), Path::new("C:\\")).unwrap(),
            "cmd /c C:\\s.cmd"
        );
    }

    #[test]
    fn missing_script_placeholder_is_rejected() {
        assert!(!valid_template("open -a Terminal"));
        assert_eq!(
            render_template("open -a Terminal", Path::new("/s"), Path::new("/c")).unwrap_err(),
            "terminal command must contain {script}"
        );
        assert_eq!(
            launch("open -a Terminal", "/bin/true", &[], Path::new("/"), &env()).unwrap_err(),
            "terminal command must contain {script}"
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_script_changes_directory_and_exports() {
        let text =
            unix_script_contents("/bin/echo", &["one two".into()], Path::new("/w d"), &env());
        assert!(text.starts_with("#!/bin/sh\n"));
        assert!(text.contains("cd '/w d' || exit 1\n"));
        assert!(text.contains("export NAME='two words'\n"));
        assert!(text.contains("export SWIFTBAR='1'\n"));
        assert!(text.trim_end().ends_with("exec '/bin/echo' 'one two'"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_script_quotes_and_exports() {
        let text = windows_script_contents(
            "C:\\Program Files\\x.exe",
            &["a b".into()],
            Path::new("C:\\work dir"),
            &env(),
        );
        assert!(text.starts_with("@echo off\r\n"));
        assert!(text.contains("cd /d \"C:\\work dir\"\r\n"));
        assert!(text.contains("set \"NAME=two words\"\r\n"));
        assert!(text.contains("\"C:\\Program Files\\x.exe\" \"a b\""));
        assert_eq!(cmd_quote("plain"), "plain");
        assert_eq!(cmd_quote("two words"), "\"two words\"");
    }

    #[test]
    fn written_scripts_are_private_and_executable() {
        let path = write_script("/bin/echo", &[], Path::new("/"), &env()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        #[cfg(unix)]
        {
            assert!(text.contains("exec '/bin/echo'"));
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);
        }
        #[cfg(windows)]
        {
            assert!(text.contains("set \"SWIFTBAR=1\""), "{text}");
            assert!(text.starts_with("@echo off"));
        }
        let _ = std::fs::remove_file(&path);
    }
}
