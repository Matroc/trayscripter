use std::path::{Path, PathBuf};

pub fn default_plugin_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("Plugins")
}

/// Environment that lets a child join the display this process runs on.
///
/// A process started outside the graphical session — a systemd user service, a
/// supervisor, a login shell that predates the session — has no `DISPLAY` or
/// `WAYLAND_DISPLAY` to pass on even though the session's sockets are there for
/// the same user. Those sockets are discovered in that case, so launching a
/// window does not depend on how the tray itself was started.
pub fn display_env() -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for name in ["WAYLAND_DISPLAY", "DISPLAY"] {
        if let Some(value) = std::env::var_os(name) {
            if !value.is_empty() {
                pairs.push((name.to_string(), value.to_string_lossy().into_owned()));
            }
        }
    }
    if !pairs.is_empty() {
        return pairs;
    }
    if let Some(name) = wayland_socket(&dirs::runtime_dir().unwrap_or_default()) {
        pairs.push(("WAYLAND_DISPLAY".to_string(), name));
    } else if let Some(display) = x11_socket(Path::new("/tmp/.X11-unix")) {
        pairs.push(("DISPLAY".to_string(), display));
    }
    pairs
}

/// The first Wayland socket in `dir`, as `WAYLAND_DISPLAY` spells it.
fn wayland_socket(dir: &Path) -> Option<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
        .filter_map(|name| name.into_string().ok())
        .filter(|name| name.starts_with("wayland-") && !name.ends_with(".lock"))
        .collect();
    names.sort_by_key(|name| (name.len(), name.clone()));
    names.into_iter().next()
}

/// The first X11 display socket in `dir`, as `DISPLAY` spells it.
fn x11_socket(dir: &Path) -> Option<String> {
    let mut numbers: Vec<u32> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
        .filter_map(|name| name.into_string().ok())
        .filter_map(|name| name.strip_prefix('X')?.parse().ok())
        .collect();
    numbers.sort_unstable();
    numbers
        .into_iter()
        .next()
        .map(|number| format!(":{number}"))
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

/// Which window shows a `terminal=true` action. `x-terminal-emulator` only
/// exists on Debian-style systems, so the first installed candidate is used
/// instead of handing the user a template that cannot work.
pub fn default_presentation_command() -> String {
    // `-e` is not universal: kitty and foot take the program positionally and
    // wezterm needs `start`. Each entry carries the form its program accepts.
    const CANDIDATES: [(&str, &str); 8] = [
        ("x-terminal-emulator", "{program} -e {script}"),
        ("gnome-terminal", "{program} -- {script}"),
        ("konsole", "{program} -e {script}"),
        ("alacritty", "{program} -e {script}"),
        ("kitty", "{program} {script}"),
        ("wezterm", "{program} start -- {script}"),
        ("foot", "{program} {script}"),
        ("xterm", "{program} -e {script}"),
    ];
    if let Ok(terminal) = std::env::var("TERMINAL") {
        let terminal = terminal.trim();
        if !terminal.is_empty() {
            // A `$TERMINAL` that names one of the programs above needs that
            // program's form, with the value's own path as the program; another
            // terminal keeps the template's `-e` and the variable, so the
            // session decides what it means.
            let base = std::path::Path::new(terminal)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Some((_, form)) = CANDIDATES.iter().find(|(program, _)| *program == base) {
                return form.replace("{program}", terminal);
            }
            return "$TERMINAL -e {script}".to_string();
        }
    }
    match CANDIDATES
        .iter()
        .find(|(program, _)| on_path(program))
        .map(|(program, form)| form.replace("{program}", program))
    {
        Some(form) => form,
        None => "x-terminal-emulator -e {script}".to_string(),
    }
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

/// The presentation body: hand the window the environment line.
pub fn default_presentation_script() -> String {
    "#!/bin/sh\nexec {run:raw}\n".to_string()
}

pub fn open_url(url: &str) -> Result<(), String> {
    let mut command = std::process::Command::new("xdg-open");
    command
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // The opener hands the URL to a browser, which needs the session's display
    // just like a window of ours does.
    command.envs(display_env());
    let mut child = command.spawn().map_err(|e| format!("xdg-open: {e}"))?;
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
    let output = std::process::Command::new("uname").arg("-r").output();
    let Ok(output) = output else {
        return (0, 0, 0);
    };
    parse_unix_version(&String::from_utf8_lossy(&output.stdout))
}

fn parse_unix_version(text: &str) -> (u32, u32, u32) {
    let mut components = [0u32; 3];
    for (index, part) in text.trim().split('.').take(3).enumerate() {
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        components[index] = digits.parse().unwrap_or(0);
    }
    (components[0], components[1], components[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_display_sockets_by_name() {
        let dir = std::env::temp_dir().join("trayscripter-display-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(wayland_socket(&dir), None);
        std::fs::write(dir.join("wayland-1.lock"), b"").unwrap();
        assert_eq!(wayland_socket(&dir), None, "a lock file is not a socket");
        std::fs::write(dir.join("wayland-1"), b"").unwrap();
        assert_eq!(wayland_socket(&dir).as_deref(), Some("wayland-1"));
        std::fs::write(dir.join("wayland-0"), b"").unwrap();
        assert_eq!(wayland_socket(&dir).as_deref(), Some("wayland-0"));

        let xdir = dir.join("x11");
        std::fs::create_dir_all(&xdir).unwrap();
        assert_eq!(x11_socket(&xdir), None);
        std::fs::write(xdir.join("X1"), b"").unwrap();
        std::fs::write(xdir.join("X0"), b"").unwrap();
        assert_eq!(x11_socket(&xdir).as_deref(), Some(":0"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_kernel_versions_with_suffixes() {
        assert_eq!(
            parse_unix_version("6.16.10-200.fc42.aarch64\n"),
            (6, 16, 10)
        );
        assert_eq!(parse_unix_version("14.5.0"), (14, 5, 0));
        assert_eq!(parse_unix_version(""), (0, 0, 0));
    }
}
