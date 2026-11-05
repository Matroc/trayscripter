use std::path::PathBuf;

pub fn default_plugin_dir() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("Plugins")
}

/// Terminal command template that runs a generated script.
pub fn default_terminal_command() -> String {
    match std::env::var("TERMINAL") {
        Ok(terminal) if !terminal.trim().is_empty() => "$TERMINAL -e {script}".to_string(),
        _ => "x-terminal-emulator -e {script}".to_string(),
    }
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
