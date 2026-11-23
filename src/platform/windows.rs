use std::path::{Path, PathBuf};

pub fn default_plugin_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("Plugins")
}

/// The directories a plugin needs on its own `PATH`: the bash that starts the
/// body also has to be findable *inside* the body (`exec {shebang} …`), and a
/// script's tools live beside it. Only directories that exist are named, so a
/// machine with Git but no MSYS2 does not get a dead entry.
pub fn default_environment_path() -> String {
    const CANDIDATES: [&str; 3] = [
        "C:/msys64/usr/bin",
        "C:/Program Files/Git/usr/bin",
        "C:/cygwin64/bin",
    ];
    CANDIDATES
        .iter()
        .filter(|dir| Path::new(dir).is_dir())
        .copied()
        .collect::<Vec<_>>()
        .join(";")
}

/// Where a script runs by default.
///
/// A plugin is a POSIX shell script, so the default starts it with a `bash`:
/// the first one the environment's `path` finds, else any on `PATH`. A machine
/// with none of them gets a clear error instead of a silent no-op.
pub fn default_environment_command() -> String {
    "bash {script}".to_string()
}

/// Which window shows a `terminal=true` action.
pub fn default_presentation_command() -> String {
    if find_executable("wt").is_some() {
        "wt -d {cwd} cmd /c {script}".to_string()
    } else {
        "cmd /c start \"\" /k {script}".to_string()
    }
}

/// The presentation body: a batch file, because that is what the Windows
/// terminal command runs.
pub fn default_presentation_script() -> String {
    "@echo off\n{run:raw}\n".to_string()
}

pub fn open_url(url: &str) -> Result<(), String> {
    let mut command = std::process::Command::new("rundll32");
    command
        .arg("url.dll,FileProtocolHandler")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::platform::hide_console(&mut command);
    let mut child = command.spawn().map_err(|e| format!("rundll32: {e}"))?;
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
    let mut command = std::process::Command::new("cmd");
    command.args(["/C", "ver"]);
    crate::platform::hide_console(&mut command);
    let output = command.output();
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
