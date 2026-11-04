use std::path::{Path, PathBuf};

pub fn default_plugin_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("Plugins")
}

pub fn open_url(url: &str) -> Result<(), String> {
    std::process::Command::new("rundll32")
        .arg("url.dll,FileProtocolHandler")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("rundll32: {e}"))
}

pub fn os_version() -> (u32, u32, u32) {
    let output = std::process::Command::new("cmd")
        .args(["/C", "ver"])
        .output();
    let Ok(output) = output else {
        return (0, 0, 0);
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut numbers = text
        .split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|s| !s.is_empty());
    let mut parse = || {
        numbers
            .next()
            .and_then(|s| s.split('.').next())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    };
    (parse(), parse(), parse())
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
