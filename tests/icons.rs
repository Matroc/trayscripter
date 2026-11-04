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
    assert!(error.contains("too large"), "{error}");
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
