//! Terminal launching for `terminal=true` actions through a command template.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Placeholder that the generated script path replaces.
pub const SCRIPT_PLACEHOLDER: &str = "{script}";
/// Optional placeholder that the working directory replaces.
pub const CWD_PLACEHOLDER: &str = "{cwd}";

/// A template is usable only when it references the generated script.
pub fn valid_template(template: &str) -> bool {
    template.contains(SCRIPT_PLACEHOLDER)
}

/// Substitute the placeholders with quoted paths.
pub fn render_template(template: &str, script: &Path, cwd: &Path) -> Result<String, String> {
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
pub fn cmd_quote(value: &str) -> String {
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
pub fn unix_script_contents(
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

/// `cmd.exe` batch script with the same behaviour.
pub fn windows_script_contents(
    command: &str,
    args: &[String],
    cwd: &Path,
    environment: &BTreeMap<String, String>,
) -> String {
    let mut text = String::from("@echo off\r\n");
    text.push_str(&format!("cd /d {}\r\n", cmd_quote(&cwd.to_string_lossy())));
    for (key, value) in environment {
        text.push_str(&format!("set \"{key}={value}\"\r\n"));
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
pub fn script_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("terminal")
}

/// Write the action script and return its path.
pub fn write_script(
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
        let mut process = std::process::Command::new("cmd");
        process.args(["/C", &rendered]);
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
    process
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot start the terminal: {e}"))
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
        assert!(text.contains("exec '/bin/echo'"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);
        }
        let _ = std::fs::remove_file(&path);
    }
}
