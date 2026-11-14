//! The store behind `setephemeralplugin`: the script on disk, its mode, and
//! when it goes away.

use std::path::PathBuf;

use trayscripter::ephemeral::Store;
use trayscripter::url;

fn temp_dir(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "trayscripter-ephemeral-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn a_script_is_written_executable_with_a_shebang() {
    let dir = temp_dir("write");
    let mut store = Store::with_dir(dir.clone());
    store.set("demo", b"echo Hi", None).expect("a plugin");
    let path = dir.join("demo.sh");
    let text = std::fs::read_to_string(&path).expect("the script");
    assert_eq!(text, "#!/bin/sh\necho Hi\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            mode, 0o700,
            "an ephemeral plugin runs, and nobody else sees it"
        );
    }
}

#[test]
fn a_body_with_its_own_shebang_is_kept() {
    let dir = temp_dir("shebang");
    let mut store = Store::with_dir(dir.clone());
    store
        .set("demo", b"#!/usr/bin/env bash\necho x\n", None)
        .unwrap();
    let text = std::fs::read_to_string(dir.join("demo.sh")).unwrap();
    assert_eq!(text, "#!/usr/bin/env bash\necho x\n");
}

#[test]
fn an_empty_body_removes_the_plugin() {
    let dir = temp_dir("remove");
    let mut store = Store::with_dir(dir.clone());
    store.set("demo", b"echo Hi", Some(60)).unwrap();
    store.set("demo", b"", None).unwrap();
    assert!(!dir.join("demo.sh").exists());
    // A removal of something that was never there is not an error.
    store.set("demo", b"", None).unwrap();
}

#[test]
fn binary_content_is_refused() {
    let dir = temp_dir("binary");
    let mut store = Store::with_dir(dir.clone());
    let error = store.set("demo", &[0xff, 0xfe, 0x00], None).unwrap_err();
    assert_eq!(error, "ephemeral plugin content is not text");
    assert!(!dir.join("demo.sh").exists());
}

/// `ureq` reads the session's proxy from the environment; the loopback fixture
/// must not be routed through it.
static NO_PROXY_SET: std::sync::LazyLock<()> = std::sync::LazyLock::new(|| {
    let existing = std::env::var("NO_PROXY").unwrap_or_default();
    let value = if existing.is_empty() {
        "127.0.0.1,localhost".to_string()
    } else {
        format!("{existing},127.0.0.1,localhost")
    };
    // Safety: set before the first download of this binary; the value never
    // changes afterwards.
    unsafe { std::env::set_var("NO_PROXY", value) };
});

#[test]
fn a_downloaded_body_is_written_verbatim() {
    let _no_proxy = &*NO_PROXY_SET;
    // A loopback server stands in for the `src=` download: bytes are bytes,
    // whether they came from `content=` or from the network.
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let body = b"echo Downloaded\n";
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut request)
            .unwrap();
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(body);
        stream.write_all(&response).unwrap();
    });
    let downloaded = url::download(&format!("http://{addr}/demo.sh")).expect("a download");

    let dir = temp_dir("download");
    let mut store = Store::with_dir(dir.clone());
    store.set("demo", &downloaded, None).unwrap();
    let text = std::fs::read_to_string(dir.join("demo.sh")).unwrap();
    assert_eq!(text, "#!/bin/sh\necho Downloaded\n");
}

#[test]
fn exit_after_is_honoured_without_waiting() {
    let dir = temp_dir("expiry");
    let mut store = Store::with_dir(dir.clone());
    store.set("short", b"echo x", Some(0)).unwrap();
    store.set("long", b"echo y", Some(3600)).unwrap();
    // A zero-second plugin is already past its instant; no test sleeps.
    let expired = store.expired();
    assert_eq!(expired, vec!["short".to_string()]);
    assert!(!dir.join("short.sh").exists());
    assert!(dir.join("long.sh").exists());
    assert!(store.expired().is_empty(), "an expiry fires once");
}

#[test]
fn clear_removes_the_directory() {
    let dir = temp_dir("clear");
    let mut store = Store::with_dir(dir.clone());
    store.set("demo", b"echo Hi", Some(60)).unwrap();
    store.clear();
    assert!(!dir.exists());
    assert!(
        store.expired().is_empty(),
        "clearing forgets the instants too"
    );
}

#[test]
fn a_name_cannot_escape_the_directory() {
    let dir = temp_dir("escape");
    let mut store = Store::with_dir(dir.clone());
    let error = store.set("../outside", b"echo x", None).unwrap_err();
    assert!(error.contains("invalid ephemeral plugin name"), "{error}");
    // The parser refuses the same names before they ever reach the store.
    assert!(url::parse("trayscripter://setephemeralplugin?name=../x&content=echo").is_err());
}

#[test]
fn an_unrepresentable_exitafter_is_refused_before_writing() {
    let dir = temp_dir("overflow");
    let mut store = Store::with_dir(dir.clone());
    let error = store.set("demo", b"echo x", Some(u64::MAX)).unwrap_err();
    assert!(error.contains("too large"), "{error}");
    assert!(
        !dir.join("demo.sh").exists(),
        "a plugin with no representable expiry must not be created"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_directory_still_owns_its_scripts() {
    use std::os::unix::fs::symlink;
    let real = temp_dir("real");
    let link = temp_dir("link");
    let link = link.join("data");
    symlink(&real, &link).expect("a symlink");
    let mut store = Store::with_dir(link);
    store.set("demo", b"echo x", None).unwrap();

    // Discovery hands out canonical paths, so the store must compare against
    // its canonical directory.
    let canonical = real.canonicalize().expect("a canonical path");
    assert_eq!(
        store.name_of(&canonical.join("demo.sh")),
        Some("demo".to_string())
    );
    let other = temp_dir("other");
    assert_eq!(store.name_of(&other.join("demo.sh")), None);
}
