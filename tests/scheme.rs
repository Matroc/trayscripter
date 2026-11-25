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
    // The home a test gives the binary is the test's own: a build sandbox has
    // no writable `$HOME`, and the binary writes its log and configuration
    // where the XDG variables point.
    std::process::Command::new(env!("CARGO_BIN_EXE_trayscripter"))
        .arg("--register-scheme")
        .env("HOME", data)
        .env("XDG_DATA_HOME", data.join("data"))
        .env("XDG_CONFIG_HOME", data.join("config"))
        .env("XDG_STATE_HOME", data.join("state"))
        .env("XDG_CACHE_HOME", data.join("cache"))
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
    let desktop = data.join("data/applications/trayscripter-url.desktop");
    let text = std::fs::read_to_string(&desktop).expect("the desktop entry");
    assert!(
        text.contains("MimeType=x-scheme-handler/trayscripter;"),
        "{text}"
    );
    assert!(text.contains("--url %u"), "{text}");
    // Unquoted: `xdg-open` takes the first word of `Exec` as the program and
    // keeps the quotes, so a quoted path is one it never finds.
    let exe = std::fs::canonicalize(env!("CARGO_BIN_EXE_trayscripter")).expect("the binary");
    let line = format!("Exec={} --url %u", exe.display());
    assert!(text.contains(&line), "{text}");
    // The test binary lives under a path with no space, which is why the entry
    // can carry the bare word.
    assert!(!exe.to_string_lossy().contains(' '), "{exe:?}");

    // A second run replaces the entry instead of failing on an existing file.
    let output = register(&data);
    assert!(output.status.success(), "the second run must succeed");
    let replaced = std::fs::read_to_string(&desktop).expect("the desktop entry");
    assert_eq!(text, replaced);
}

/// A URL a browser hands over keeps the names it was written with, however many
/// files it installs. Covered here because the handler is registered for this
/// scheme and a parser that rejects its own scheme's URLs would be a defect
/// nothing else catches.
#[test]
fn a_package_url_parses() {
    let parsed = trayscripter::url::parse(
        "trayscripter://addplugin?src1=https://example.com/plugin.sh&src2=https://example.com/a.png",
    )
    .expect("a package URL");
    match parsed {
        trayscripter::url::Command::AddPlugin { sources, .. } => {
            assert_eq!(sources.urls().len(), 2);
        }
        other => panic!("expected an install, got {other:?}"),
    }
}
