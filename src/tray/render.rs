use std::sync::LazyLock;

use fontdue::{Font, FontSettings};
use image::RgbaImage;

use crate::model::MenuLine;
use crate::theme::Theme;

pub struct Rendered {
    pub image: RgbaImage,
    pub truncated: bool,
}

struct SystemFont {
    font: Font,
}

static SYSTEM_FONT: LazyLock<Option<SystemFont>> = LazyLock::new(|| {
    let mut database = fontdb::Database::new();
    database.load_system_fonts();
    let families = [
        "SF Pro Text",
        "Inter",
        "Segoe UI",
        "Cantarell",
        "Noto Sans",
        "DejaVu Sans",
    ];
    for family in families {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb::Weight::NORMAL,
            style: fontdb::Style::Normal,
            stretch: fontdb::Stretch::Normal,
        };
        if let Some(id) = database.query(&query) {
            if let Some(font) = load_face(&database, id) {
                return Some(SystemFont { font });
            }
        }
    }
    let any = fontdb::Query::default();
    if let Some(id) = database.query(&any) {
        if let Some(font) = load_face(&database, id) {
            return Some(SystemFont { font });
        }
    }
    for face in database.faces() {
        if let Some(font) = load_face(&database, face.id) {
            return Some(SystemFont { font });
        }
    }
    log::warn!("no system UI font found; tray text will not be rendered");
    None
});

fn load_face(database: &fontdb::Database, id: fontdb::ID) -> Option<Font> {
    let font = database.with_face_data(id, |data, face_index| {
        Font::from_bytes(
            data,
            FontSettings {
                collection_index: face_index,
                ..FontSettings::default()
            },
        )
        .ok()
    })??;
    let (metrics, _) = font.rasterize('A', 16.0);
    (metrics.width > 0 && metrics.height > 0).then_some(font)
}

fn system_font() -> Option<&'static Font> {
    SYSTEM_FONT.as_ref().map(|font| &font.font)
}

pub fn scale_for(monitor_scale: Option<f64>, tray_scale: f32) -> f32 {
    let base = monitor_scale.map(|s| s as f32).unwrap_or(2.0);
    (base * tray_scale).clamp(1.0, 4.0)
}

/// Render one header line into an RGBA tray icon.
pub fn has_visible_content(line: &MenuLine) -> bool {
    line.params.get("templateimage").is_some()
        || line.params.get("image").is_some()
        || line.icon.is_some()
        || !line.title.trim().is_empty()
        || !line.inline.is_empty()
}

pub fn render_line(
    line: &MenuLine,
    theme: Theme,
    scale: f32,
    asset_dir: Option<&std::path::Path>,
) -> Option<Rendered> {
    let template = line.params.get("templateimage");
    let image_value = template.or_else(|| line.params.get("image"));
    let text = line.title.as_str();
    if !has_visible_content(line) {
        return None;
    }

    let scale = scale.clamp(1.0, 4.0);
    let height = (22.0 * scale).round().max(1.0) as u32;
    let font_px = (15.0 * scale).round().max(1.0);
    let baseline = height as f32 * 0.78;
    let padding = (2.0 * scale).round() as i32;
    let max_width = (320.0 * scale).round() as u32;
    let color = theme.text_color();

    let mut canvas = RgbaImage::new(max_width.max(1), height);
    let mut pen_x = padding as f32;
    let mut max_x = padding;
    let mut visible = false;

    if let Some(value) = image_value {
        let size = font_px.round().max(1.0) as u32;
        match crate::icons::load_entry_image(
            value,
            asset_dir,
            theme,
            color,
            template.is_some(),
            Some((size, size)),
        ) {
            Ok(crate::menu::EntryImage::Raster(image)) => {
                let y = ((height as i32 - image.height() as i32) / 2).max(0);
                draw_image(&mut canvas, &image, pen_x.round() as i32, y);
                pen_x += image.width() as f32;
                max_x = max_x.max(pen_x.round() as i32);
                visible = true;
            }
            Ok(crate::menu::EntryImage::Svg { .. }) => {
                // The tray slot is a small bitmap, so an SVG line keeps its
                // text there and the rich menu draws the picture.
                log::debug!("svg icon is drawn by the rich menu only");
            }
            Err(e) => log::warn!("cannot decode tray image: {e}"),
        }
    } else if let Some(value) = line.params.get("sfimage") {
        if let Some(resolved) = crate::icons::sf_symbol(value) {
            if let Some(width) = draw_symbol(
                &mut canvas,
                resolved.icon,
                resolved.filled,
                font_px,
                theme,
                pen_x,
                height,
            ) {
                pen_x += width;
                max_x = max_x.max(pen_x.round() as i32);
                visible = true;
            }
        }
    } else if let Some(icon) = &line.icon {
        if let Some(width) = draw_symbol(
            &mut canvas,
            icon,
            line.icon_filled,
            font_px,
            theme,
            pen_x,
            height,
        ) {
            pen_x += width;
            max_x = max_x.max(pen_x.round() as i32);
            visible = true;
        }
    }

    let mut truncated = false;
    let chars: Vec<char> = text.chars().collect();
    let mut inline = line.inline.iter().peekable();
    let right_limit = max_width as f32 - padding as f32;
    let ellipsis_width = system_font()
        .map(|font| font.metrics('\u{2026}', font_px).advance_width)
        .unwrap_or(font_px * 0.6);

    for (index, ch) in chars.iter().enumerate() {
        while inline.peek().is_some_and(|symbol| symbol.index <= index) {
            if let Some(symbol) = inline.next() {
                if let Some(width) = draw_symbol(
                    &mut canvas,
                    &symbol.icon,
                    symbol.filled,
                    font_px,
                    theme,
                    pen_x,
                    height,
                ) {
                    pen_x += width;
                    max_x = max_x.max(pen_x.round() as i32);
                    visible = true;
                }
            }
        }

        if let Some(font) = system_font() {
            let metrics = font.metrics(*ch, font_px);
            if pen_x + metrics.advance_width > right_limit {
                if pen_x + ellipsis_width <= right_limit {
                    draw_glyph(
                        &mut canvas,
                        font,
                        '\u{2026}',
                        font_px,
                        pen_x,
                        baseline,
                        color,
                    );
                    pen_x += ellipsis_width;
                    max_x = max_x.max(pen_x.round() as i32);
                }
                truncated = true;
                break;
            }
            draw_glyph(&mut canvas, font, *ch, font_px, pen_x, baseline, color);
            pen_x += metrics.advance_width;
            max_x = max_x.max(pen_x.round() as i32);
            if !ch.is_whitespace() {
                visible = true;
            }
        }
    }

    for symbol in inline {
        if let Some(width) = draw_symbol(
            &mut canvas,
            &symbol.icon,
            symbol.filled,
            font_px,
            theme,
            pen_x,
            height,
        ) {
            pen_x += width;
            max_x = max_x.max(pen_x.round() as i32);
            visible = true;
        }
    }

    if !visible {
        return None;
    }

    let width = ((max_x + padding).max(1) as u32).min(max_width);
    let cropped = image::imageops::crop_imm(&canvas, 0, 0, width, height).to_image();
    Some(Rendered {
        image: cropped,
        truncated,
    })
}

/// Draw a symbol and return the width the pen advances by, or `None` when the
/// glyph cannot be resolved.
fn draw_symbol(
    canvas: &mut RgbaImage,
    icon: &str,
    filled: bool,
    px: f32,
    theme: Theme,
    pen_x: f32,
    canvas_height: u32,
) -> Option<f32> {
    let image = crate::icons::symbol_image_filled(icon, filled, px, theme)?;
    let y = ((canvas_height as i32 - image.height() as i32) / 2).max(0);
    draw_image(canvas, &image, pen_x.round() as i32, y);
    Some(image.width() as f32)
}

fn draw_image(canvas: &mut RgbaImage, image: &RgbaImage, x: i32, y: i32) {
    for (px, py, pixel) in image.enumerate_pixels() {
        let dx = x + px as i32;
        let dy = y + py as i32;
        if dx >= 0 && dy >= 0 && (dx as u32) < canvas.width() && (dy as u32) < canvas.height() {
            blend(canvas, dx as u32, dy as u32, pixel.0);
        }
    }
}

/// The one character a compact item shows for a line with no icon of its own:
/// the first character of its text, which is legible at tray size where a line
/// of text is not.
pub fn monogram(text: &str) -> Option<char> {
    text.trim().chars().next()
}

/// Whether the tray shows the whole text of `line`, so a menu row for it would
/// only repeat it.
///
/// A compact item draws one glyph — the line's own image, else its leading
/// symbol, else the first character of its text — so only a one-character line
/// is shown in full there. An item that carries a title, as a macOS menu-bar
/// item does, shows all of it.
pub fn text_shown(line: &MenuLine, compact: bool) -> bool {
    let text = line.title.trim();
    if text.is_empty() || !compact {
        return true;
    }
    let has_image =
        line.params.get("image").is_some() || line.params.get("templateimage").is_some();
    if has_image || line.icon.is_some() {
        return false;
    }
    text.chars().count() == 1
}

/// One compact item's glyph: the line's image, else its leading symbol, else the
/// first character of its text drawn large. Trimmed to its ink, so the glyph
/// fills the slot the host gives it instead of sitting in a wide canvas.
pub fn compact_image(
    line: &MenuLine,
    theme: Theme,
    scale: f32,
    asset_dir: Option<&std::path::Path>,
) -> Option<RgbaImage> {
    let scale = scale.clamp(1.0, 4.0);
    let size = (22.0 * scale).round().max(1.0) as u32;
    let template = line.params.get("templateimage");
    if let Some(value) = template.or_else(|| line.params.get("image")) {
        // A picture keeps its own margins: it was drawn for this slot. One that
        // cannot be read leaves the line to its symbol or its monogram.
        match crate::icons::load_entry_image(
            value,
            asset_dir,
            theme,
            theme.text_color(),
            template.is_some(),
            Some((size, size)),
        ) {
            Ok(crate::menu::EntryImage::Raster(image)) => return Some(image),
            Ok(crate::menu::EntryImage::Svg { .. }) => {
                log::debug!("svg icon is drawn by the rich menu only");
            }
            Err(e) => log::warn!("cannot decode tray image: {e}"),
        }
    }
    let margin = scale.round().max(1.0) as u32;
    if let Some(value) = line.params.get("sfimage") {
        if let Some(resolved) = crate::icons::sf_symbol(value) {
            if let Some(image) =
                crate::icons::resolved_image(resolved, size as f32 * 0.95, theme.text_color())
            {
                return Some(trim_to_ink(image, margin));
            }
        }
    }
    if let Some(icon) = line.icon.as_deref() {
        if let Some(image) =
            crate::icons::symbol_image_filled(icon, line.icon_filled, size as f32 * 0.95, theme)
        {
            return Some(trim_to_ink(image, margin));
        }
    }
    let ch = monogram(&line.title)?;
    let image = render_monogram(ch, theme.text_color(), size)?;
    Some(trim_to_ink(image, margin))
}

/// One character, drawn to fill a square canvas.
fn render_monogram(ch: char, color: [u8; 3], size: u32) -> Option<RgbaImage> {
    let font = system_font()?;
    // Three quarters of the slot is the whole point: a line raster sets its text
    // to 15px in a 22px canvas, which is what makes it a smudge at tray size.
    let px = size as f32 * 0.86;
    let (metrics, bitmap) = font.rasterize(ch, px);
    if metrics.width == 0 || metrics.height == 0 || bitmap.is_empty() {
        return None;
    }
    let mut canvas = RgbaImage::new(size, size);
    let top = (size as f32 - metrics.height as f32) / 2.0;
    let baseline = top + metrics.ymin as f32 + metrics.height as f32;
    let pen_x = (size as f32 - metrics.advance_width) / 2.0;
    draw_glyph(&mut canvas, font, ch, px, pen_x, baseline, color);
    Some(canvas)
}

/// The icon a compact item publishes, and whether macOS may tint it.
#[cfg(not(target_os = "linux"))]
pub fn compact_icon(
    line: &MenuLine,
    theme: Theme,
    scale: f32,
    asset_dir: Option<&std::path::Path>,
) -> Option<(tray_icon::Icon, bool)> {
    let image = compact_image(line, theme, scale, asset_dir)?;
    let (width, height) = image.dimensions();
    let icon = tray_icon::Icon::from_rgba(image.into_raw(), width, height).ok()?;
    // A symbol or a monogram is drawn in the text colour, which the system then
    // tints; a picture is shown as it is unless it asked to be a template.
    let has_image =
        line.params.get("image").is_some() || line.params.get("templateimage").is_some();
    let templated = !has_image || line.params.get("templateimage").is_some();
    Some((icon, templated))
}

/// The compact glyph at several sizes, smallest first.
///
/// A StatusNotifier host fits the published pixmap into its own slot and the
/// panel's size is unknown, so the same glyph is offered at 1×, 1.5× and 2× and
/// the host picks what it needs.
#[cfg(target_os = "linux")]
pub fn compact_pixmaps(
    line: &MenuLine,
    theme: Theme,
    scale: f32,
    asset_dir: Option<&std::path::Path>,
) -> Vec<(u32, u32, Vec<u8>)> {
    let mut images = Vec::new();
    for factor in [1.0, 1.5, 2.0] {
        let Some(image) = compact_image(line, theme, scale * factor, asset_dir) else {
            continue;
        };
        let (width, height) = image.dimensions();
        // A high `tray_scale` can make two factors render the same size:
        // publishing it twice gains nothing and costs the host a duplicate.
        if images.iter().any(|(known, _, _)| *known == width) {
            continue;
        }
        images.push((width, height, image.into_raw()));
    }
    images
}

/// Crop a rendered icon to its visible ink plus `margin` pixels.
///
/// Pixels whose alpha is under a few percent are the glyph's antialiasing
/// fringe and do not count as ink. An image with no ink is returned unchanged.
pub fn trim_to_ink(image: RgbaImage, margin: u32) -> RgbaImage {
    let (width, height) = image.dimensions();
    let (mut min_x, mut min_y) = (width, height);
    let (mut max_x, mut max_y) = (0, 0);
    let mut any = false;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] > 8 {
            any = true;
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    }
    if !any {
        return image;
    }
    let x0 = min_x.saturating_sub(margin);
    let y0 = min_y.saturating_sub(margin);
    let x1 = (max_x + margin + 1).min(width);
    let y1 = (max_y + margin + 1).min(height);
    image::imageops::crop_imm(&image, x0, y0, x1 - x0, y1 - y0).to_image()
}

fn draw_glyph(
    canvas: &mut RgbaImage,
    font: &Font,
    ch: char,
    px: f32,
    pen_x: f32,
    baseline: f32,
    color: [u8; 3],
) {
    let (metrics, bitmap) = font.rasterize(ch, px);
    if metrics.width == 0 || metrics.height == 0 {
        return;
    }
    let x0 = pen_x.round() as i32 + metrics.xmin;
    let y0 = baseline.round() as i32 - (metrics.ymin + metrics.height as i32);
    for y in 0..metrics.height {
        for x in 0..metrics.width {
            let coverage = bitmap[y * metrics.width + x];
            if coverage == 0 {
                continue;
            }
            let dx = x0 + x as i32;
            let dy = y0 + y as i32;
            if dx >= 0 && dy >= 0 && (dx as u32) < canvas.width() && (dy as u32) < canvas.height() {
                let rgba = [color[0], color[1], color[2], coverage];
                blend(canvas, dx as u32, dy as u32, rgba);
            }
        }
    }
}

fn blend(canvas: &mut RgbaImage, x: u32, y: u32, source: [u8; 4]) {
    if x >= canvas.width() || y >= canvas.height() {
        return;
    }
    let target = canvas.get_pixel_mut(x, y);
    let sa = source[3] as u32;
    if sa == 0 {
        return;
    }
    let inv = 255 - sa;
    let alpha = sa + (target[3] as u32 * inv) / 255;
    if alpha == 0 {
        return;
    }
    for i in 0..3 {
        target[i] = ((source[i] as u32 * sa + target[i] as u32 * inv) / alpha.max(1)) as u8;
    }
    target[3] = alpha as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A StatusNotifier item publishes a set of sizes; a host picks the one it
    /// draws, which is what makes a HiDPI tray sharp instead of stretched.
    #[cfg(target_os = "linux")]
    #[test]
    fn compact_pixmaps_cover_several_sizes() {
        let line = MenuLine::plain("Updates");
        let images = compact_pixmaps(&line, Theme::Light, 1.0, None);
        assert_eq!(images.len(), 3, "one image per size");
        let heights: Vec<u32> = images.iter().map(|(_, height, _)| *height).collect();
        assert!(
            heights.windows(2).all(|pair| pair[0] < pair[1]),
            "{heights:?}"
        );
        for (width, height, pixels) in &images {
            assert_eq!(pixels.len(), (*width as usize) * (*height as usize) * 4);
        }
    }

    /// The item shows one character, and it has to be a big one: a line's text
    /// is drawn at 15/22 of the canvas, which is what makes it a smudge in a
    /// 16px tray slot.
    #[test]
    fn a_monogram_fills_most_of_its_slot() {
        let size = 22.0 * 2.0;
        let image = compact_image(&MenuLine::plain("Updates"), Theme::Light, 2.0, None)
            .expect("no usable system font: the monogram cannot be verified here");
        assert!(image.width() > 0);
        assert!(
            f32::from(image.height() as u16) > size * 0.5,
            "the glyph fills the slot: {} of {size}",
            image.height()
        );
        // And it is a glyph, not an empty canvas: the ink covers a fair share.
        let ink = image.pixels().filter(|pixel| pixel[3] > 8).count();
        let area = (image.width() * image.height()) as usize;
        assert!(ink > area / 10, "the glyph has ink: {ink} of {area}");
    }

    /// The first character is the monogram, whatever the rest of the line says.
    #[test]
    fn the_monogram_is_the_first_character() {
        assert_eq!(monogram("  Updates"), Some('U'));
        assert_eq!(monogram("\u{1F680} Launch"), Some('\u{1F680}'));
        assert_eq!(monogram("   "), None);
        assert_eq!(monogram(""), None);
    }

    /// A menu row is only worth its space when the item does not already show
    /// the same text.
    #[test]
    fn text_shown_says_what_a_compact_item_hides() {
        let plain = MenuLine::plain("Test");
        assert!(text_shown(&plain, false), "a title shows the whole line");
        assert!(!text_shown(&plain, true), "one glyph hides most of it");

        let single = MenuLine::plain("T");
        assert!(text_shown(&single, true), "the glyph is the whole text");

        let mut symbol = MenuLine::plain("Test");
        symbol.icon = Some("gear".into());
        assert!(!text_shown(&symbol, true), "the glyph is the symbol");

        let mut image = MenuLine::plain("T");
        image.params.insert("image", "x.png");
        assert!(!text_shown(&image, true), "the glyph is the image");

        assert!(text_shown(&MenuLine::plain(""), true), "nothing to repeat");
    }

    /// A picture or a symbol that cannot be read must not hide the item: the
    /// text still has a glyph to show.
    #[test]
    fn an_unreadable_glyph_falls_back_to_the_text() {
        let mut image = MenuLine::plain("Updates");
        image.params.insert("image", "definitely-not-a-picture.png");
        assert!(
            compact_image(&image, Theme::Light, 2.0, None).is_some(),
            "a broken image falls back to the monogram"
        );

        let mut symbol = MenuLine::plain("Updates");
        symbol.icon = Some("definitely-not-a-symbol".into());
        assert!(
            compact_image(&symbol, Theme::Light, 2.0, None).is_some(),
            "an unknown symbol falls back to the monogram"
        );
    }

    #[test]
    fn renders_text_and_respects_width() {
        let line = MenuLine::plain("Updates");
        let rendered = render_line(&line, Theme::Light, 2.0, None)
            .expect("no usable system font: text rendering cannot be verified here");
        assert!(rendered.image.width() < 640);
        assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
    }

    #[test]
    fn empty_line_is_none() {
        assert!(render_line(&MenuLine::plain(""), Theme::Light, 2.0, None).is_none());
    }

    #[test]
    fn symbol_only_line_renders() {
        let mut line = MenuLine::plain("");
        line.icon = Some("warning".into());
        let rendered = render_line(&line, Theme::Dark, 2.0, None).unwrap();
        assert!(rendered.image.width() > 0);
        assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
    }

    /// A panel fits the published bitmap into its own slot: transparent margins
    /// around the ink would be scaled down with it and leave the icon smaller
    /// than its neighbours.
    #[test]
    fn trimming_leaves_the_ink_and_its_margin() {
        let mut image = RgbaImage::new(20, 20);
        for y in 8..12 {
            for x in 8..12 {
                image.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        let trimmed = trim_to_ink(image, 1);
        assert_eq!(trimmed.dimensions(), (6, 6));
        assert_eq!(trimmed.get_pixel(1, 1).0, [255, 0, 0, 255]);

        // No ink is left untouched rather than cropped to nothing.
        let empty = RgbaImage::new(4, 4);
        assert_eq!(trim_to_ink(empty, 1).dimensions(), (4, 4));
    }

    /// A panel fits the published bitmap into its own slot, so the glyph is
    /// trimmed to its ink and fills the slot rather than sitting in a canvas.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_symbol_the_item_shows_is_published_trimmed() {
        let mut line = MenuLine::plain("");
        line.icon = Some("gear".into());
        let full = render_line(&line, Theme::Dark, 1.0, None).expect("a render");
        let pixmaps = compact_pixmaps(&line, Theme::Dark, 1.0, None);
        assert!(!pixmaps.is_empty());
        let (_, height, _) = &pixmaps[0];
        assert!(
            *height < full.image.height(),
            "trimmed: {height} < {}",
            full.image.height()
        );
    }
}
