use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn default_plugin_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("Plugins")
}

/// Terminal command template that runs a generated script.
pub fn default_terminal_command() -> String {
    if find_executable("wt").is_some() {
        "wt -d {cwd} cmd /c {script}".to_string()
    } else {
        "cmd /c start \"\" /k {script}".to_string()
    }
}

pub fn open_url(url: &str) -> Result<(), String> {
    let mut child = std::process::Command::new("rundll32")
        .arg("url.dll,FileProtocolHandler")
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("rundll32: {e}"))?;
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
    let output = std::process::Command::new("cmd")
        .args(["/C", "ver"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let Ok(output) = output else {
        return (0, 0, 0);
    };
    parse_ver(&String::from_utf8_lossy(&output.stdout))
}

fn parse_ver(text: &str) -> (u32, u32, u32) {
    let token = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .find(|part| part.matches('.').count() >= 2)
        .unwrap_or_default();
    let mut components = [0u32; 3];
    for (index, part) in token.split('.').take(3).enumerate() {
        components[index] = part.parse().unwrap_or(0);
    }
    (components[0], components[1], components[2])
}

/// Resolve an interpreter name on `PATH`, honouring `PATHEXT`.
pub fn find_executable(name: &str) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() && path.is_file() {
        return Some(path.to_path_buf());
    }
    let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into());
    let mut names = vec![name.to_string()];
    for ext in pathext.split(';') {
        if !ext.is_empty() {
            names.push(format!("{name}{ext}"));
        }
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for candidate in &names {
            let full = dir.join(candidate);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_ver_output() {
        assert_eq!(
            parse_ver("Microsoft Windows [Version 10.0.22631.4169]\r\n"),
            (10, 0, 22631)
        );
        assert_eq!(parse_ver("garbage"), (0, 0, 0));
    }
}
