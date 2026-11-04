#![cfg(unix)]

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

fn dump(name: &str) -> serde_json::Value {
    let output = Command::new(bin())
        .args(["--dump", fixture(name).to_str().unwrap()])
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
    let output = Command::new(bin())
        .args([
            "--render-tray",
            fixture("symbols.1h.sh").to_str().unwrap(),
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
