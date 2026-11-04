use trayscripter::model::MenuLine;
use trayscripter::theme::Theme;
use trayscripter::tray::render;

#[test]
fn text_renders_visible_pixels_and_is_width_limited() {
    let line = MenuLine::plain("Updates");
    let rendered = render::render_line(&line, Theme::Light, 2.0).unwrap();
    assert!(rendered.image.width() < 640);
    assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
}

#[test]
fn symbol_only_line_is_square_ish() {
    let mut line = MenuLine::plain("");
    line.icon = Some("warning".into());
    let rendered = render::render_line(&line, Theme::Dark, 2.0).unwrap();
    let w = rendered.image.width() as i64;
    let h = rendered.image.height() as i64;
    assert!(w > 0 && h > 0);
    assert!((w - h).abs() < 12, "{w}x{h}");
}

#[test]
fn empty_line_returns_none() {
    assert!(render::render_line(&MenuLine::plain("   "), Theme::Light, 2.0).is_none());
}

#[test]
fn long_titles_are_truncated_at_the_cap() {
    let line = MenuLine::plain("x".repeat(600));
    let rendered = render::render_line(&line, Theme::Light, 2.0).unwrap();
    assert!(rendered.truncated);
    assert!(rendered.image.width() <= 640);
    assert!(rendered.image.width() > 0);
}

#[test]
fn scale_is_clamped() {
    assert_eq!(render::scale_for(None, 1.0), 2.0);
    assert_eq!(render::scale_for(Some(1.0), 1.0), 1.0);
    assert_eq!(render::scale_for(Some(4.0), 2.0), 4.0);
}
