use trayscripter::model::{InlineSymbol, MenuLine};
use trayscripter::present::{self, RowView};
use trayscripter::theme::Theme;
use trayscripter::tray::render;

/// The row a tray item resolves from a line: one glyph in a 15-point box at
/// this scale, which is what an item that draws its picture beside its text
/// publishes.
fn view(line: &MenuLine) -> RowView {
    present::row(
        line,
        &present::tray_context(Theme::Light, 2.0, None, 30, "test"),
    )
}

/// Text rendering needs a system font. Without one the text tests cannot assert
/// anything, so they fail instead of reporting a pass they did not earn.
fn require_text_font() {
    assert!(
        render::render_line(&view(&MenuLine::plain("A")), Theme::Light, 2.0).is_some(),
        "no usable system font: text rendering cannot be verified here"
    );
}

#[test]
fn text_renders_visible_pixels_and_is_width_limited() {
    require_text_font();
    let line = MenuLine::plain("Updates");
    let rendered = render::render_line(&view(&line), Theme::Light, 2.0).unwrap();
    assert!(rendered.image.width() < 640);
    assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
}

#[test]
fn symbol_only_line_is_square_ish() {
    let mut line = MenuLine::plain("");
    line.icon = Some("warning".into());
    let rendered = render::render_line(&view(&line), Theme::Dark, 2.0).unwrap();
    let w = rendered.image.width() as i64;
    let h = rendered.image.height() as i64;
    assert!(w > 0 && h > 0);
    assert!((w - h).abs() < 12, "{w}x{h}");
}

#[test]
fn empty_line_returns_none() {
    assert!(render::render_line(&view(&MenuLine::plain("   ")), Theme::Light, 2.0).is_none());
}

#[test]
fn long_titles_are_truncated_at_the_cap() {
    require_text_font();
    let line = MenuLine::plain("x".repeat(600));
    let rendered = render::render_line(&view(&line), Theme::Light, 2.0).unwrap();
    assert!(rendered.truncated);
    assert!(rendered.image.width() <= 640);
    assert!(rendered.image.width() > 500);
}

#[test]
fn image_only_header_is_rendered() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    let mut line = MenuLine::plain("");
    line.params.insert("image", png);
    let rendered = render::render_line(&view(&line), Theme::Light, 2.0).unwrap();
    assert!(rendered.image.width() > 0);
    assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
}

#[test]
fn filled_symbols_differ_from_regular() {
    let mut regular = MenuLine::plain("");
    regular.icon = Some("warning".into());
    let regular = render::render_line(&view(&regular), Theme::Light, 2.0).unwrap();
    let mut filled = MenuLine::plain("");
    filled.icon = Some("warning".into());
    filled.icon_filled = true;
    let filled = render::render_line(&view(&filled), Theme::Light, 2.0).unwrap();
    assert_ne!(regular.image.into_raw(), filled.image.into_raw());
}

#[test]
fn inline_symbols_are_rendered() {
    let mut line = MenuLine::plain("CPU  50%");
    line.inline.push(InlineSymbol {
        index: 4,
        icon: "warning".into(),
        filled: false,
    });
    let rendered = render::render_line(&view(&line), Theme::Dark, 2.0).unwrap();
    assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
}

#[test]
fn scale_is_clamped() {
    assert_eq!(render::scale_for(None, 1.0), 2.0);
    assert_eq!(render::scale_for(Some(1.0), 1.0), 1.0);
    assert_eq!(render::scale_for(Some(4.0), 2.0), 4.0);
}
