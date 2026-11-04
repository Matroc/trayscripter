use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_trayscripter")
}

#[test]
fn unknown_flag_exits_2_with_usage() {
    let output = Command::new(bin()).arg("--nope").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unknown argument"), "{stderr}");
    assert!(stderr.contains("Usage:"), "{stderr}");
}

#[test]
fn version_prints_name_and_version() {
    let output = Command::new(bin()).arg("--version").output().unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        stdout.trim(),
        format!("trayscripter {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn dump_without_value_exits_2() {
    let output = Command::new(bin()).arg("--dump").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--dump requires a value"));
}

#[test]
fn render_tray_requires_out() {
    let output = Command::new(bin())
        .args(["--render-tray", "x.sh"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--out"));
}
