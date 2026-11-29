//! The decisions `app` makes that can be checked without a loop: which policy a
//! click takes, what a name rule refuses, and which keys a save keeps.

use super::{click_policy, known_plugin_keys, monitors_rect, page_anchor, url_refusal, Origin};
use crate::config::{Config, Override};
use crate::plugin;

/// What a request installs decides the name rule and the write: an inline
/// body or a bare script URL is one file, while an archive is a package even
/// when it holds a single `plugin.sh` — installing that as a file would put
/// it under the archive's name with no interval.
#[test]
fn an_archive_is_always_a_package() {
    use crate::url::{PluginSource, PluginSources};
    assert!(crate::install::is_one_script(&PluginSources::Single(
        PluginSource::Content("echo hi".into())
    )));
    assert!(crate::install::is_one_script(&PluginSources::Single(
        PluginSource::Url("https://example.com/weather.5m.sh".into())
    )));
    assert!(!crate::install::is_one_script(&PluginSources::Single(
        PluginSource::Url("https://example.com/fx.zip".into())
    )));
    assert!(!crate::install::is_one_script(&PluginSources::Files(vec![
        "https://example.com/a.sh".into()
    ])));
}

/// A mapping names a plugin that exists, so a save keeps it while the
/// plugin is here — including one a configuration override hides, which a
/// plain discovery pass does not return.
#[test]
fn a_save_keeps_mappings_for_plugins_an_override_hides() {
    let dir = std::env::temp_dir().join(format!(
        "trayscripter-known-keys-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("kept.1m.sh"), "#!/bin/sh\necho kept\n").unwrap();
    std::fs::write(dir.join("hidden.1m.sh"), "#!/bin/sh\necho hidden\n").unwrap();
    let config = Config {
        plugin_dirs: vec![dir.clone()],
        overrides: vec![Override {
            path: "hidden.*".into(),
            enabled: Some(false),
        }],
        ..Config::default()
    };
    let discovered: Vec<String> = plugin::discover(&config)
        .into_iter()
        .map(|plugin| plugin.name().to_string())
        .collect();
    assert_eq!(discovered, ["kept"], "the override hides `hidden`");
    let keys = known_plugin_keys(&config, &[]);
    assert!(keys.contains("kept"), "{keys:?}");
    assert!(keys.contains("hidden"), "{keys:?}");

    // A file renamed `.disabled` is not in the walk, so the disabled list
    // carries it.
    let keys = known_plugin_keys(
        &config,
        &[plugin::DisabledPlugin {
            name: "sleepy".into(),
            name_part: "sleepy".into(),
            path: dir.join("sleepy.1m.sh.disabled"),
        }],
    );
    assert!(keys.contains("sleepy"), "{keys:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A name is claimed by a check and a rename, and the prompt decides
/// replacement from what the reader was told: the writer honours that
/// decision and refuses a name discovery would not find.
#[test]
fn a_plugin_name_is_written_once_unless_replaced() {
    let dir = std::env::temp_dir().join(format!(
        "trayscripter-write-plugin-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let first =
        crate::install::write_for_test(&dir, "x.1m.sh", b"#!/bin/sh\necho one\n", false).unwrap();
    assert_eq!(std::fs::read(&first).unwrap(), b"#!/bin/sh\necho one\n");

    let refused = crate::install::write_for_test(&dir, "x.1m.sh", b"#!/bin/sh\necho two\n", false)
        .unwrap_err();
    assert!(refused.starts_with("plugin already exists"), "{refused}");
    assert_eq!(std::fs::read(&first).unwrap(), b"#!/bin/sh\necho one\n");

    crate::install::write_for_test(&dir, "x.1m.sh", b"#!/bin/sh\necho two\n", true).unwrap();
    assert_eq!(std::fs::read(&first).unwrap(), b"#!/bin/sh\necho two\n");

    let invalid = crate::install::write_for_test(&dir, "../x", b"", true).unwrap_err();
    assert_eq!(invalid, "invalid plugin name \"../x\"");

    // The staging file is gone either way: only the plugin is left.
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, ["x.1m.sh"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A menu row names code that is installed, so its command runs at once. A
/// URL from anywhere else asks first, and only where the command installs
/// code or changes what a plugin runs.
/// The permission decision the run path consults: internal rows run,
/// external links ask, and an `addplugin` asks even from a menu row.
#[test]
fn every_external_command_asks_by_default() {
    use crate::permission::{decide, Outcome, RequestKind};
    use crate::url::{Access, Source};
    for kind in RequestKind::ALL {
        assert_eq!(
            decide(Access::All, Source::Internal, kind, Some("a"), &[]),
            if kind == RequestKind::Install {
                Outcome::Ask
            } else {
                Outcome::Allow
            },
            "internal {kind}"
        );
        for source in [Source::Cli, Source::Handler] {
            assert_eq!(
                decide(Access::All, source, kind, Some("a"), &[]),
                Outcome::Ask,
                "{kind} from {source:?}"
            );
        }
    }
}

#[test]
fn click_policy_matrix() {
    #[cfg(target_os = "linux")]
    {
        assert_eq!(click_policy(true, true), (false, true));
        assert_eq!(click_policy(true, false), (true, true));
    }
    #[cfg(not(target_os = "linux"))]
    {
        assert_eq!(click_policy(true, true), (false, false));
        assert_eq!(click_policy(true, false), (false, false));
        assert_eq!(click_policy(false, false), (true, true));
    }
}

/// The anchor reconciles three frames: a host that speaks logical pixels,
/// a monitor described in physical ones, and a page that lays out in one or
/// the other. Each case is a position on screen that used to move.
#[test]
fn an_anchor_is_converted_out_of_the_hosts_logical_frame() {
    let primary = (0.0, 0.0, 3840.0, 2160.0);
    let click = |x: f64, y: f64| crate::webview::Anchor::Click((x, y));
    let page = |x: f64, y: f64| crate::menu::html::MenuAnchor::Click { x, y };

    // A logical page on a logical host: the point is used as it is, offset
    // by the monitor's own logical origin (zero on the primary).
    assert_eq!(
        page_anchor(click(100.0, 50.0), primary, 2.0, false, false),
        page(100.0, 50.0)
    );

    // The same page, but the host reported device pixels: a point beyond the
    // monitor's logical size can only be device pixels, so it is halved.
    assert_eq!(
        page_anchor(click(2000.0, 600.0), primary, 2.0, false, false),
        page(1000.0, 300.0)
    );

    // An X11 page lays out in device pixels, so a logical point is scaled up
    // again after the monitor's origin is taken out.
    assert_eq!(
        page_anchor(click(100.0, 50.0), primary, 2.0, false, true),
        page(200.0, 100.0)
    );

    // A secondary monitor: its origin is not zero, so the logical size must
    // be compared against the point's offset *inside* it. This is the case
    // that used to produce a negative anchor.
    let secondary = (3840.0, 0.0, 3840.0, 2160.0);
    assert_eq!(
        page_anchor(click(2000.0, 400.0), secondary, 2.0, false, false),
        page(80.0, 400.0)
    );
}

/// Regression: on a Retina display the macOS tray reports its rect in
/// device pixels while the page lays out in logical ones, so a point used
/// as-is opened the panel at twice its distance from the left edge — far to
/// the right of its icon, worst for the icons left of the notch.
#[test]
fn a_device_pixel_host_is_divided_down_for_a_logical_page() {
    let built_in = (0.0, 0.0, 3024.0, 1964.0);
    let tray = |x: f64, y: f64, width: f64, height: f64| {
        crate::webview::Anchor::Tray(crate::tray::Rect {
            x,
            y,
            width,
            height,
        })
    };
    // An icon at 600 device pixels (300 logical) with a 44-pixel (22
    // logical) width.
    assert_eq!(
        page_anchor(tray(600.0, 0.0, 44.0, 44.0), built_in, 2.0, true, false),
        crate::menu::html::MenuAnchor::Tray {
            x: 300.0,
            y: 0.0,
            width: 22.0,
            height: 22.0
        }
    );
    // A device-pixel page keeps the pixels as they are.
    assert_eq!(
        page_anchor(tray(600.0, 0.0, 44.0, 44.0), built_in, 2.0, true, true),
        crate::menu::html::MenuAnchor::Tray {
            x: 600.0,
            y: 0.0,
            width: 22.0,
            height: 22.0
        }
    );
    // A click point is converted the same way.
    assert_eq!(
        page_anchor(
            crate::webview::Anchor::Click((600.0, 100.0)),
            built_in,
            2.0,
            true,
            false
        ),
        crate::menu::html::MenuAnchor::Click { x: 300.0, y: 50.0 }
    );
}

/// The level decides every source, and the sentence names the level's
/// reason so the reader can find the row that refuses it.
#[test]
fn an_access_level_refuses_the_sources_it_excludes() {
    use crate::url::Access;
    let off = "URL access is off (Settings → URL access)";
    let cli = "the command line may not run trayscripter:// commands here (Settings → URL access)";
    let handler = "links from other applications may not run trayscripter:// commands here \
                   (Settings → URL access)";
    let table = [
        (Access::Off, Origin::Internal, Some(off)),
        (Access::Off, Origin::Cli, Some(off)),
        (Access::Off, Origin::Handler, Some(off)),
        (Access::Internal, Origin::Internal, None),
        (Access::Internal, Origin::Cli, Some(cli)),
        (Access::Internal, Origin::Handler, Some(handler)),
        (Access::Cli, Origin::Internal, None),
        (Access::Cli, Origin::Cli, None),
        (Access::Cli, Origin::Handler, Some(handler)),
        (Access::All, Origin::Internal, None),
        (Access::All, Origin::Cli, None),
        (Access::All, Origin::Handler, None),
    ];
    for (access, origin, expected) in table {
        assert_eq!(
            url_refusal(access, origin).as_deref(),
            expected,
            "{access:?} and {origin:?}"
        );
    }
}

/// One grab covers every monitor, wherever the session placed it: the union of
/// the rectangles, not the primary's own.
#[test]
fn the_desktop_rect_covers_every_monitor() {
    assert_eq!(
        monitors_rect([(0.0, 0.0, 1920.0, 1080.0)].into_iter()),
        (0.0, 0.0, 1920.0, 1080.0)
    );
    // A monitor left of the primary widens the union to the left, and the
    // rectangle keeps its origin.
    assert_eq!(
        monitors_rect([(-1280.0, 0.0, 1280.0, 1024.0), (0.0, 0.0, 1920.0, 1080.0)].into_iter()),
        (-1280.0, 0.0, 3200.0, 1080.0)
    );
    // A monitor above the primary moves the origin up.
    assert_eq!(
        monitors_rect([(0.0, -1080.0, 1920.0, 1080.0), (0.0, 0.0, 1920.0, 1080.0)].into_iter()),
        (0.0, -1080.0, 1920.0, 2160.0)
    );
    // No monitor at all: a grab still covers the default desktop.
    assert_eq!(
        monitors_rect(std::iter::empty()),
        (0.0, 0.0, 1920.0, 1080.0)
    );
}
