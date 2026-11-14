//! `--register-scheme` on Linux: the entry a desktop reads, written where the
//! desktop looks for it and pointing at this executable.

#![cfg(target_os = "linux")]

use std::path::PathBuf;

fn temp_dir(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "trayscripter-scheme-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn register(data: &std::path::Path) -> std::process::Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_trayscripter"))
        .arg("--register-scheme")
        .env("XDG_DATA_HOME", data)
        .output()
        .expect("the binary runs")
}

#[test]
fn a_desktop_entry_claims_the_scheme() {
    let data = temp_dir("entry");
    let output = register(&data);
    assert!(
        output.status.success(),
        "registration failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let desktop = data.join("applications/trayscripter-url.desktop");
    let text = std::fs::read_to_string(&desktop).expect("the desktop entry");
    assert!(
        text.contains("MimeType=x-scheme-handler/trayscripter;"),
        "{text}"
    );
    assert!(text.contains("--url %u"), "{text}");
    let exe = std::fs::canonicalize(env!("CARGO_BIN_EXE_trayscripter")).expect("the binary");
    assert!(
        text.contains(&format!("Exec=\"{}\" --url %u", exe.display())),
        "{text}"
    );

    // A second run replaces the entry instead of failing on an existing file.
    let output = register(&data);
    assert!(output.status.success(), "the second run must succeed");
    let replaced = std::fs::read_to_string(&desktop).expect("the desktop entry");
    assert_eq!(text, replaced);
}
