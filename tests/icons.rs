use base64::Engine;

use trayscripter::icons;

#[test]
fn every_documented_alias_resolves() {
    let names = [
        "arrow.up.circle.fill",
        "arrow.up.circle",
        "arrow.triangle.2.circlepath",
        "questionmark.circle",
        "checkmark.circle",
        "checkmark.circle.fill",
        "exclamationmark.triangle",
        "exclamationmark.triangle.fill",
        "xmark",
        "gear",
        "bell",
        "bell.fill",
        "cloud",
        "cloud.fill",
        "sun.max",
        "sun.max.fill",
        "moon",
        "moon.fill",
        "wifi",
        "battery.100",
        "magnifyingglass",
        "plus",
        "minus",
        "trash",
        "folder",
        "doc",
        "play",
        "pause",
        "stop",
        "circle",
        "arrow.up",
    ];
    for name in names {
        assert!(icons::resolve(name).is_some(), "{name}");
    }
}

#[test]
fn fill_suffix_selects_the_filled_font() {
    let filled = icons::resolve("warning.fill").unwrap();
    assert!(filled.filled);
    let regular = icons::resolve("warning").unwrap();
    assert!(!regular.filled);
}

#[test]
fn unknown_symbols_are_none() {
    assert!(icons::resolve("totally.made.up").is_none());
    assert!(icons::resolve("").is_none());
}

#[test]
fn symbol_images_are_cropped_and_coloured() {
    let image = icons::symbol_image("warning", 18.0, trayscripter::theme::Theme::Dark).unwrap();
    assert!(image.width() > 0 && image.height() > 0);
    assert!(image.pixels().any(|p| p[3] > 0));
    let opaque = image.pixels().find(|p| p[3] > 0).unwrap();
    assert_eq!(&opaque.0[..3], &[255, 255, 255]);
}

#[test]
fn template_images_become_monochrome() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let image = icons::decode_image(
        png,
        trayscripter::theme::Theme::Light,
        [0, 0, 0],
        true,
        Some((4, 4)),
    )
    .unwrap();
    assert_eq!(image.dimensions(), (4, 4));
    assert!(image.pixels().all(|p| p[0] == 0 && p[1] == 0 && p[2] == 0));
}

#[test]
fn oversized_images_are_rejected() {
    let image = image::RgbaImage::from_pixel(9000, 1, image::Rgba([0, 0, 0, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes.into_inner());
    let error = icons::decode_image(
        &encoded,
        trayscripter::theme::Theme::Light,
        [0, 0, 0],
        false,
        None,
    )
    .unwrap_err();
    // The variant is what a caller acts on; the sentence is what the log shows.
    assert!(
        matches!(error, icons::ImageError::TooLarge { .. }),
        "{error:?}"
    );
    assert_eq!(error.to_string(), "image is too large: 9000x1");
}

#[test]
fn invalid_image_is_an_error() {
    assert!(icons::decode_image(
        "not-an-image",
        trayscripter::theme::Theme::Light,
        [0, 0, 0],
        false,
        None
    )
    .is_err());
}

#[test]
fn sf_symbols_resolve_to_bundled_glyphs() {
    assert_eq!(
        icons::sf_symbol("thermometer.high").unwrap().icon,
        "thermometer"
    );
    assert_eq!(icons::sf_symbol("wifi").unwrap().icon, "wifi-high");
    // Names are case-insensitive, as the devices spell them inconsistently.
    assert_eq!(icons::sf_symbol("WiFi").unwrap().icon, "wifi-high");
    assert!(icons::sf_symbol("no.such").is_none());
    assert!(icons::sf_symbol("").is_none());
}

/// A row's picture can come from disk, named by a path or a `file://` URI, and
/// an SVG is carried as its own source rather than decoded.
#[test]
fn pictures_load_from_paths_and_uris() {
    use trayscripter::icons::Image;
    let dir = std::env::temp_dir().join(format!("trayscripter-icons-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let png = dir.join("dot.png");
    image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]))
        .save(&png)
        .unwrap();
    let svg = dir.join("map.svg");
    std::fs::write(
        &svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="20"></svg>"#,
    )
    .unwrap();

    let theme = trayscripter::theme::Theme::Light;
    let relative = icons::load_entry_image("dot.png", Some(&dir), theme, [0, 0, 0], false, None)
        .expect("a relative path resolves against the plugin directory");
    assert!(matches!(relative, Image::Raster(_)));

    // The URI a plugin writes is a URL, so it is built as one: `file:///C:/…`
    // on Windows, `file:///tmp/…` on Unix. Formatting `file://` onto a native
    // path is not a URL on either platform.
    let uri = url::Url::from_file_path(&png).unwrap().to_string();
    let absolute = icons::load_entry_image(&uri, None, theme, [0, 0, 0], false, None)
        .unwrap_or_else(|e| panic!("a file URI is a path ({uri}): {e}"));
    assert!(matches!(absolute, Image::Raster(_)));

    // A URL encodes what a path cannot carry, so the name is decoded on the way
    // back: this is the form a plugin gets from `Url::from_file_path`.
    let spaced = dir.join("dot with space.png");
    std::fs::copy(&png, &spaced).unwrap();
    let encoded = url::Url::from_file_path(&spaced).unwrap().to_string();
    assert!(encoded.contains("%20"), "{encoded}");
    let decoded = icons::load_entry_image(&encoded, None, theme, [0, 0, 0], false, None)
        .unwrap_or_else(|e| panic!("a percent-encoded path ({encoded}): {e}"));
    assert!(matches!(decoded, Image::Raster(_)));

    // On Unix a host names another machine, which this platform cannot turn
    // into a path: the value falls through to the picture decoder and fails.
    #[cfg(unix)]
    assert!(
        icons::load_entry_image(
            "file://example.com/etc/dot.png",
            None,
            theme,
            [0, 0, 0],
            false,
            None
        )
        .is_err(),
        "a file URI with a host is not a local path"
    );

    match icons::load_entry_image("map.svg", Some(&dir), theme, [0, 0, 0], false, None) {
        Ok(Image::Svg { size, source }) => {
            assert_eq!(size, (32, 20));
            assert!(source.starts_with(b"<svg"));
        }
        other => panic!("expected an SVG, got {other:?}"),
    }

    assert!(
        icons::load_entry_image("missing.png", Some(&dir), theme, [0, 0, 0], false, None).is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
