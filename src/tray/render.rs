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

pub fn render_line(line: &MenuLine, theme: Theme, scale: f32) -> Option<Rendered> {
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
        if let Ok(image) =
            crate::icons::decode_image(value, theme, color, template.is_some(), Some((size, size)))
        {
            let y = ((height as i32 - image.height() as i32) / 2).max(0);
            draw_image(&mut canvas, &image, pen_x.round() as i32, y);
            pen_x += image.width() as f32;
            max_x = max_x.max(pen_x.round() as i32);
            visible = true;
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

#[cfg(not(target_os = "linux"))]
pub fn pixmap(line: &MenuLine, theme: Theme, scale: f32) -> Option<tray_icon::Icon> {
    let rendered = render_line(line, theme, scale)?;
    let width = rendered.image.width();
    let height = rendered.image.height();
    tray_icon::Icon::from_rgba(rendered.image.into_raw(), width, height).ok()
}

/// The icon at several sizes, smallest first.
///
/// A StatusNotifier item publishes a set of pixmaps and the host draws the one
/// closest to its own tray size; scaling that one is how a HiDPI panel gets a
/// sharp icon instead of a stretched 1× bitmap.
#[cfg(target_os = "linux")]
pub fn pixmaps(line: &MenuLine, theme: Theme, scale: f32) -> Vec<(u32, u32, Vec<u8>)> {
    let mut images = Vec::new();
    for factor in [1.0, 1.5, 2.0] {
        let Some(rendered) = render_line(line, theme, scale * factor) else {
            continue;
        };
        let width = rendered.image.width();
        // `render_line` clamps its own scale, so a high `tray_scale` can make two
        // factors render the same size: publishing it twice gains nothing and
        // costs the host a duplicate entry.
        if images.iter().any(|(known, _, _)| *known == width) {
            continue;
        }
        let width = rendered.image.width();
        let height = rendered.image.height();
        images.push((width, height, rendered.image.into_raw()));
    }
    images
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
    fn pixmaps_cover_several_sizes() {
        let line = MenuLine::plain("Updates");
        let images = pixmaps(&line, Theme::Light, 1.0);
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

    #[test]
    fn renders_text_and_respects_width() {
        let line = MenuLine::plain("Updates");
        let rendered = render_line(&line, Theme::Light, 2.0)
            .expect("no usable system font: text rendering cannot be verified here");
        assert!(rendered.image.width() < 640);
        assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
    }

    #[test]
    fn empty_line_is_none() {
        assert!(render_line(&MenuLine::plain(""), Theme::Light, 2.0).is_none());
    }

    #[test]
    fn symbol_only_line_renders() {
        let mut line = MenuLine::plain("");
        line.icon = Some("warning".into());
        let rendered = render_line(&line, Theme::Dark, 2.0).unwrap();
        assert!(rendered.image.width() > 0);
        assert!(rendered.image.pixels().any(|pixel| pixel[3] > 0));
    }
}
