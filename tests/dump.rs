#![cfg(unix)]

mod common;

use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_trayscripter")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("testdata")
        .join("plugins")
        .join(name)
}

/// Copy a fixture out of the repository: the app applies `auto_chmod` while
/// loading, and the tracked fixtures must keep their modes.
fn fixture_copy(name: &str) -> PathBuf {
    let dir = common::temp_dir("dump-fixture");
    let target = dir.join(name);
    std::fs::copy(fixture(name), &target).unwrap();
    target
}

fn command() -> Command {
    let dir = common::private_home("dump");
    let config = dir.join("config.toml");
    common::write_raw(&config, "");
    let mut command = Command::new(bin());
    command
        .arg("--config")
        .arg(&config)
        .env("HOME", &dir)
        .env("XDG_CONFIG_HOME", &dir)
        .env("XDG_DATA_HOME", &dir)
        .env("XDG_CACHE_HOME", &dir)
        .env("APPDATA", &dir)
        .env("LOCALAPPDATA", &dir);
    command
}

fn dump(name: &str) -> serde_json::Value {
    dump_path(&fixture_copy(name))
}

fn dump_path(path: &std::path::Path) -> serde_json::Value {
    let output = command()
        .args(["--dump", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn valid_output_has_an_empty_diagnostics_array() {
    let json = dump("full.1m.sh");
    assert_eq!(json["diagnostics"], serde_json::json!([]));
}

#[test]
fn malformed_output_reports_diagnostics() {
    let dir = common::temp_dir("dump-diagnostics");
    let path = dir.join("bad.1m.sh");
    common::write(
        &path,
        "#!/bin/sh\nprintf 'Bad | x=\"oops\\n---\\nA | length=abc\\n'\n",
    );
    let json = dump_path(&path);
    assert_eq!(json["header"][0]["title"], "Bad");
    assert_eq!(json["diagnostics"][0]["line"], 1);
    assert_eq!(json["diagnostics"][0]["severity"], "warning");
    // The key is not one this program acts on, and the value is unterminated:
    // both are reported, in that order.
    // One letter away from `md`, so the diagnostic points at it.
    assert_eq!(
        json["diagnostics"][0]["message"],
        "unknown parameter \"x\"; did you mean \"md\"?"
    );
    assert_eq!(
        json["diagnostics"][1]["message"],
        "unterminated quoted value for \"x\""
    );
    assert_eq!(json["diagnostics"][2]["line"], 3);
    assert_eq!(
        json["diagnostics"][2]["message"],
        "length is not an integer: abc"
    );
}

#[test]
fn full_fixture_has_nested_menu_and_separator() {
    let json = dump("full.1m.sh");
    assert_eq!(json["plugin"]["name"], "full");
    assert_eq!(json["plugin"]["interval_secs"], 60);
    assert_eq!(json["header"][0]["title"], "Full");
    assert_eq!(
        json["menu"][0]["actions"],
        serde_json::json!(["bash", "refresh"])
    );
    assert_eq!(json["menu"][1]["children"][0]["title"], "Child");
    assert_eq!(
        json["menu"][1]["children"][0]["children"][0]["title"],
        "Grandchild"
    );
    assert!(json["menu"][1]["children"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["separator"] == true));
    assert!(json["error"].is_null());
}

#[test]
fn dotfiles_fixture_has_symbol_tooltip_and_actions() {
    let json = dump("dotfiles.30s.sh");
    assert_eq!(json["header"][0]["icon"], "arrow-circle-up");
    assert_eq!(
        json["header"][0]["params"]["tooltip"],
        "dotfiles: 3 package(s), 0 brew cask(s) to apply"
    );
    let menu = json["menu"].as_array().unwrap();
    assert_eq!(menu[3]["separator"], true);
    assert_eq!(menu[4]["title"], "Update now…");
    assert_eq!(menu[4]["actions"], serde_json::json!(["bash"]));
    assert_eq!(menu[5]["actions"], serde_json::json!(["bash", "refresh"]));
}

/// Regression for N11: dump exposes icon_filled and inline symbol positions.
#[test]
fn inline_and_filled_symbol_fields_are_dumped() {
    let json = dump("inline.1h.sh");
    assert_eq!(json["header"][0]["icon"], "gear");
    assert_eq!(json["header"][0]["icon_filled"], false);
    assert_eq!(json["header"][0]["inline"][0]["icon"], "bell");
    assert_eq!(json["header"][0]["inline"][0]["filled"], false);
    assert!(json["header"][0]["inline"][0]["index"].as_u64().unwrap() > 0);
}

#[test]
fn failure_fixture_reports_error() {
    let json = dump("fail.1m.sh");
    assert!(json["error"]["message"]
        .as_str()
        .unwrap()
        .contains("status 3"));
    assert!(json["error"]["detail"].as_str().unwrap().contains("boom"));
}

#[test]
fn render_tray_writes_an_rgba_png() {
    let dir = std::env::temp_dir().join(format!("trayscripter-png-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("tray.png");
    let output = command()
        .args([
            "--render-tray",
            fixture_copy("symbols.1h.sh").to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let image = image::open(&out).unwrap().to_rgba8();
    assert!(image.width() > 0);
    assert!(image.height() > 0);
    assert!(image.pixels().any(|p| p[3] > 0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn markdown_emphasis_is_dumped_as_spans() {
    let dir = common::temp_dir("dump-spans");
    let path = dir.join("md.1m.sh");
    common::write(
        &path,
        "#!/bin/sh\nprintf '**Bold** plain | md=true\\n---\\nRow | color=red\\n'\n",
    );
    let json = dump_path(&path);
    assert_eq!(json["header"][0]["spans"][0]["kind"], "text");
    assert_eq!(json["header"][0]["spans"][0]["text"], "Bold");
    assert_eq!(json["header"][0]["spans"][0]["bold"], true);
    assert_eq!(json["header"][0]["spans"][1]["bold"], false);
    assert_eq!(json["menu"][0]["spans"][0]["text"], "Row");
}
