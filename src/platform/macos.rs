use std::path::PathBuf;

pub fn default_plugin_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Library")
        .join("Application Support")
        .join("trayscripter")
        .join("Plugins")
}

/// Where a script runs by default: the launcher itself, so the local shell is
/// all that stands between the plugin and its output.
/// No directory is added by default: a Unix shell already finds its own tools.
pub fn default_environment_path() -> String {
    String::new()
}

pub fn default_environment_command() -> String {
    "sh {script}".to_string()
}

/// Which window shows a `terminal=true` action.
pub fn default_presentation_command() -> String {
    "osascript {script}".to_string()
}

/// The presentation body, as AppleScript.
///
/// Terminal.app takes a command as input to its login shell, so a shell that is
/// still starting (a large zsh or bash profile alike) swallows the line. The
/// body opens a window, waits for that shell to go idle and only then sends the
/// command; the wait is bounded so a shell that never settles still gets it.
pub fn default_presentation_script() -> String {
    "on run
  set target to {run}
  tell application \"Terminal\"
    activate
    set t to do script \"\"
    set waited to 0
    repeat while (busy of t) and waited < 150
      delay 0.1
      set waited to waited + 1
    end repeat
    do script target in t
  end tell
end run
"
    .to_string()
}

pub fn open_url(url: &str) -> Result<(), String> {
    let mut child = std::process::Command::new("open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("open: {e}"))?;
    let target = url.to_string();
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            if !status.success() {
                log::warn!("opener failed for {target}: {status}");
            }
        }
    });
    Ok(())
}

pub fn os_version() -> (u32, u32, u32) {
    let output = std::process::Command::new("sw_vers")
        .arg("-productVersion")
        .output();
    let Ok(output) = output else {
        return (0, 0, 0);
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut parts = text.trim().split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}
