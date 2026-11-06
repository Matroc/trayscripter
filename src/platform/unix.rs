use std::path::PathBuf;

pub fn default_plugin_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("Plugins")
}

/// Terminal command template that runs a generated script. `x-terminal-emulator`
/// only exists on Debian-style systems, so the first installed candidate is
/// used instead of handing the user a template that cannot work.
pub fn default_terminal_command() -> String {
    if let Ok(terminal) = std::env::var("TERMINAL") {
        if !terminal.trim().is_empty() {
            return "$TERMINAL -e {script}".to_string();
        }
    }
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

pub fn open_url(url: &str) -> Result<(), String> {
    let mut child = std::process::Command::new("xdg-open")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("xdg-open: {e}"))?;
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
    fn parses_kernel_versions_with_suffixes() {
        assert_eq!(
            parse_unix_version("6.16.10-200.fc42.aarch64\n"),
            (6, 16, 10)
        );
        assert_eq!(parse_unix_version("14.5.0"), (14, 5, 0));
        assert_eq!(parse_unix_version(""), (0, 0, 0));
    }
}
