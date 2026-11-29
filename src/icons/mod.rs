//! Symbols, raster pictures and the cache that keeps decoded pictures.

pub mod cache;

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use base64::Engine;
use fontdue::{Font, FontSettings};
use image::{imageops::FilterType, RgbaImage};

use crate::theme::Theme;

include!(concat!(env!("OUT_DIR"), "/phosphor.rs"));

struct Alias {
    name: &'static str,
    icon: &'static str,
    filled: bool,
}

const ALIASES: &[Alias] = &[
    Alias {
        name: "arrow.up.circle.fill",
        icon: "arrow-circle-up",
        filled: true,
    },
    Alias {
        name: "arrow.up.circle",
        icon: "arrow-circle-up",
        filled: false,
    },
    Alias {
        name: "arrow.triangle.2.circlepath",
        icon: "arrows-clockwise",
        filled: false,
    },
    Alias {
        name: "questionmark.circle",
        icon: "question-mark",
        filled: false,
    },
    Alias {
        name: "checkmark.circle",
        icon: "check-circle",
        filled: false,
    },
    Alias {
        name: "checkmark.circle.fill",
        icon: "check-circle",
        filled: true,
    },
    Alias {
        name: "exclamationmark.triangle",
        icon: "warning",
        filled: false,
    },
    Alias {
        name: "exclamationmark.triangle.fill",
        icon: "warning",
        filled: true,
    },
    Alias {
        name: "xmark",
        icon: "x",
        filled: false,
    },
    Alias {
        name: "gear",
        icon: "gear",
        filled: false,
    },
    Alias {
        name: "bell",
        icon: "bell",
        filled: false,
    },
    Alias {
        name: "bell.fill",
        icon: "bell",
        filled: true,
    },
    Alias {
        name: "cloud",
        icon: "cloud",
        filled: false,
    },
    Alias {
        name: "cloud.fill",
        icon: "cloud",
        filled: true,
    },
    Alias {
        name: "sun.max",
        icon: "sun",
        filled: false,
    },
    Alias {
        name: "sun.max.fill",
        icon: "sun",
        filled: true,
    },
    Alias {
        name: "moon",
        icon: "moon",
        filled: false,
    },
    Alias {
        name: "moon.fill",
        icon: "moon",
        filled: true,
    },
    Alias {
        name: "wifi",
        icon: "wifi-high",
        filled: false,
    },
    Alias {
        name: "battery.100",
        icon: "battery-full",
        filled: false,
    },
    Alias {
        name: "magnifyingglass",
        icon: "magnifying-glass",
        filled: false,
    },
    Alias {
        name: "plus",
        icon: "plus",
        filled: false,
    },
    Alias {
        name: "minus",
        icon: "minus",
        filled: false,
    },
    Alias {
        name: "trash",
        icon: "trash",
        filled: false,
    },
    Alias {
        name: "folder",
        icon: "folder",
        filled: false,
    },
    Alias {
        name: "doc",
        icon: "file",
        filled: false,
    },
    Alias {
        name: "play",
        icon: "play",
        filled: false,
    },
    Alias {
        name: "pause",
        icon: "pause",
        filled: false,
    },
    Alias {
        name: "stop",
        icon: "stop",
        filled: false,
    },
    Alias {
        name: "circle",
        icon: "circle",
        filled: false,
    },
    Alias {
        name: "arrow.up",
        icon: "arrow-up",
        filled: false,
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolved {
    pub icon: &'static str,
    pub ch: char,
    pub filled: bool,
}

pub fn resolve(name: &str) -> Option<Resolved> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(alias) = ALIASES.iter().find(|a| a.name == name) {
        return lookup(alias.icon, alias.filled);
    }

    let normalized = name.replace('.', "-");
    if let Some(icon) = normalized.strip_suffix("-fill") {
        if let Some(resolved) = lookup(icon, true) {
            return Some(resolved);
        }
    }
    lookup(&normalized, false)
}

/// An SF Symbol name as the devices that name symbols spell it, and the
/// bundled Phosphor glyph it stands for.
const SF_ALIASES: &[(&str, &str, bool)] = &[
    ("thermometer.high", "thermometer", false),
    ("thermometer.medium", "thermometer", false),
    ("thermometer.low", "thermometer", false),
    ("wifi", "wifi-high", false),
    ("wifi.slash", "wifi-slash", false),
    ("wifi.exclamationmark", "wifi-high", false),
    ("arrow.triangle.branch", "git-branch", false),
    ("arrow.clockwise", "arrows-clockwise", false),
    ("gauge.with.needle", "gauge", false),
    ("square.grid.2x2", "squares-four", false),
    ("person.crop.circle", "user-circle", false),
    ("magnifyingglass", "magnifying-glass", false),
    ("cable.connector", "plug", false),
    ("externaldrive", "hard-drives", false),
    ("externaldrive.fill", "hard-drives", true),
    ("externaldrive.badge.xmark", "hard-drives", false),
    ("externaldrive.badge.questionmark", "hard-drives", false),
    ("exclamationmark.triangle", "warning", false),
    ("circle", "circle", false),
    ("circle.fill", "circle", true),
    ("number", "hash", false),
    ("timer", "timer", false),
    ("stop.fill", "stop", true),
    ("checkmark", "check", false),
    ("checklist", "list-checks", false),
    ("key", "key", false),
    ("gear", "gear", false),
    ("pencil", "pencil", false),
];

/// The glyph an `sfimage=` name asks for: the SF table first, then the
/// SwiftUI-style lookup the rest of the module uses.
pub fn sf_symbol(name: &str) -> Option<Resolved> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let lowered = name.to_ascii_lowercase();
    if let Some((_, icon, filled)) = SF_ALIASES.iter().find(|(alias, _, _)| *alias == lowered) {
        return lookup(icon, *filled);
    }
    resolve(name)
}

fn lookup(icon: &str, filled: bool) -> Option<Resolved> {
    let (key, ch) = PHOSPHOR.iter().find(|(name, _)| *name == icon)?;
    Some(Resolved {
        icon: key,
        ch: *ch,
        filled,
    })
}

static PHOSPHOR_REGULAR: LazyLock<Font> = LazyLock::new(|| {
    Font::from_bytes(
        include_bytes!("../../assets/phosphor/Phosphor.ttf").as_slice(),
        FontSettings::default(),
    )
    .expect("bundled Phosphor font is valid")
});

static PHOSPHOR_FILL: LazyLock<Font> = LazyLock::new(|| {
    Font::from_bytes(
        include_bytes!("../../assets/phosphor/Phosphor-Fill.ttf").as_slice(),
        FontSettings::default(),
    )
    .expect("bundled Phosphor font is valid")
});

fn phosphor_font(filled: bool) -> &'static Font {
    if filled {
        &PHOSPHOR_FILL
    } else {
        &PHOSPHOR_REGULAR
    }
}

/// Rasterise a symbol into a cropped, theme-coloured RGBA image.
pub fn symbol_image(name: &str, px: f32, theme: Theme) -> Option<RgbaImage> {
    let resolved = resolve(name)?;
    symbol_image_resolved(resolved.icon, resolved.filled, px, theme.text_color())
}

/// Rasterise a symbol with an explicit fill variant.
pub fn symbol_image_filled(name: &str, filled: bool, px: f32, theme: Theme) -> Option<RgbaImage> {
    let resolved = resolve(name)?;
    symbol_image_resolved(
        resolved.icon,
        resolved.filled || filled,
        px,
        theme.text_color(),
    )
}

/// Rasterise a symbol as a white mask: the rich renderer colours it with CSS,
/// so the image itself must not carry a theme colour.
pub fn symbol_image_white(name: &str, filled: bool, px: f32) -> Option<RgbaImage> {
    let resolved = resolve(name)?;
    symbol_image_resolved(
        resolved.icon,
        resolved.filled || filled,
        px,
        [255, 255, 255],
    )
}

/// Rasterise an already resolved glyph with an explicit colour.
pub fn resolved_image(resolved: Resolved, px: f32, color: [u8; 3]) -> Option<RgbaImage> {
    symbol_image_resolved(resolved.icon, resolved.filled, px, color)
}

/// Rasters kept for glyphs already drawn.
const MAX_SYMBOLS: usize = 256;

/// The raster of one glyph: the same shape at the same size and colour draws
/// the same pixels, and a menu rebuilds on every run completion and every poll.
type SymbolKey = (String, bool, u32, [u8; 3]);

struct Symbols {
    rasters: std::collections::HashMap<SymbolKey, RgbaImage>,
    order: std::collections::VecDeque<SymbolKey>,
    /// How often each key was served from the cache. A test reads one key's
    /// count to prove a second draw did not rasterise again; the cache is
    /// process-wide and tests run in parallel, so only a per-key count can
    /// attribute a hit to the caller.
    #[cfg(test)]
    hits: std::collections::HashMap<SymbolKey, usize>,
}

static SYMBOLS: LazyLock<Mutex<Symbols>> = LazyLock::new(|| {
    Mutex::new(Symbols {
        rasters: std::collections::HashMap::new(),
        order: std::collections::VecDeque::new(),
        #[cfg(test)]
        hits: std::collections::HashMap::new(),
    })
});

fn symbol_image_resolved(icon: &str, filled: bool, px: f32, color: [u8; 3]) -> Option<RgbaImage> {
    let key = (icon.to_string(), filled, px.to_bits(), color);
    if let Ok(mut symbols) = SYMBOLS.lock() {
        if let Some(raster) = symbols.rasters.get(&key).cloned() {
            record_hit(&mut symbols, &key);
            return Some(raster);
        }
    }
    let resolved = lookup(icon, filled)?;
    let font = phosphor_font(filled);
    let (metrics, bitmap) = font.rasterize(resolved.ch, px);
    if metrics.width == 0 || metrics.height == 0 {
        return None;
    }
    let width = metrics.width as u32 + 2;
    let height = metrics.height as u32 + 2;
    let mut image = RgbaImage::new(width, height);
    for y in 0..metrics.height {
        for x in 0..metrics.width {
            let coverage = bitmap[y * metrics.width + x];
            if coverage == 0 {
                continue;
            }
            image.put_pixel(
                x as u32 + 1,
                y as u32 + 1,
                image::Rgba([color[0], color[1], color[2], coverage]),
            );
        }
    }
    if let Ok(mut symbols) = SYMBOLS.lock() {
        if symbols.rasters.insert(key.clone(), image.clone()).is_none() {
            symbols.order.push_back(key);
        }
        while symbols.order.len() > MAX_SYMBOLS {
            let Some(oldest) = symbols.order.pop_front() else {
                break;
            };
            symbols.rasters.remove(&oldest);
        }
    }
    Some(image)
}

/// How many glyph rasters are held, for a test that a rebuild reuses them.
#[cfg(test)]
fn symbol_cache_len() -> usize {
    SYMBOLS
        .lock()
        .map(|symbols| symbols.rasters.len())
        .unwrap_or(0)
}

/// Count one cache hit, in a test build.
#[cfg(not(test))]
#[inline]
fn record_hit(_symbols: &mut Symbols, _key: &SymbolKey) {}

#[cfg(test)]
#[inline]
fn record_hit(symbols: &mut Symbols, key: &SymbolKey) {
    *symbols.hits.entry(key.clone()).or_default() += 1;
}

/// How often this exact glyph, size and colour was served from the cache.
#[cfg(test)]
fn symbol_hits(icon: &str, filled: bool, px: f32, color: [u8; 3]) -> usize {
    SYMBOLS
        .lock()
        .ok()
        .and_then(|symbols| {
            symbols
                .hits
                .get(&(icon.to_string(), filled, px.to_bits(), color))
                .copied()
        })
        .unwrap_or(0)
}

/// Why a picture could not be loaded or drawn.
///
/// One variant per sentence the UI shows, so a caller can act on the kind
/// (a missing file is not a malformed one) while the text stays what it was.
#[derive(Debug)]
pub enum ImageError {
    /// The file could not be read at all.
    Read {
        path: std::path::PathBuf,
        source: std::io::Error,
    },
    /// The file is larger than the loader will read.
    FileTooLarge {
        path: std::path::PathBuf,
        limit_mib: u64,
    },
    /// A `data:` URI that is not base64-encoded.
    UnsupportedDataUri,
    /// Base64 that does not decode.
    InvalidBase64(String),
    /// Bytes whose format the decoder does not recognise.
    UnknownFormat(String),
    /// A header that cannot be read for its size.
    UnreadableDimensions(String),
    /// A picture larger than the loader will decode.
    TooLarge { width: u32, height: u32 },
    /// Bytes in a recognised format that do not decode.
    Decode(String),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read { path, source } => write!(f, "cannot read {}: {source}", path.display()),
            Self::FileTooLarge { path, limit_mib } => {
                write!(
                    f,
                    "image is larger than {limit_mib} MiB: {}",
                    path.display()
                )
            }
            Self::UnsupportedDataUri => f.write_str("unsupported data URI encoding"),
            Self::InvalidBase64(e) => write!(f, "invalid base64 image: {e}"),
            Self::UnknownFormat(e) => write!(f, "cannot read image: {e}"),
            Self::UnreadableDimensions(e) => write!(f, "cannot read image dimensions: {e}"),
            Self::TooLarge { width, height } => {
                write!(f, "image is too large: {width}x{height}")
            }
            Self::Decode(e) => write!(f, "cannot decode image: {e}"),
        }
    }
}

impl std::error::Error for ImageError {}

/// Decode the `image=`/`templateImage=` value into an RGBA image.
///
/// `value` is `light,dark` or a single value. A data URI is accepted. When
/// `template` is true the RGB channels are replaced with `theme_color`.
pub fn decode_image(
    value: &str,
    theme: Theme,
    theme_color: [u8; 3],
    template: bool,
    size: Option<(u32, u32)>,
) -> Result<RgbaImage, ImageError> {
    let selected = select_theme_value(value, theme);
    let bytes = decode_data_uri(&selected)?;
    decode_bytes(&bytes, theme_color, template, size)
}

/// Largest image file read from disk.
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

/// Read an image for a menu row.
///
/// `value` is what a plugin wrote: a `data:` URI, bare base64, a `file://` URI,
/// an absolute path, or a path relative to `base` — the plugin's working
/// directory. SVG is recognised by content, not by extension.
pub fn load_entry_image(
    value: &str,
    base: Option<&Path>,
    theme: Theme,
    theme_color: [u8; 3],
    template: bool,
    size: Option<(u32, u32)>,
) -> Result<Image, ImageError> {
    let selected = select_theme_value(value, theme);
    let inline = selected.trim_start().starts_with("data:") || selected.contains(";base64,");
    if !inline {
        if let Some(path) = file_path(&selected, base).filter(|path| path.is_file()) {
            let bytes = read_capped(&path)?;
            if is_svg(&bytes) {
                let size = svg_size(&bytes);
                return Ok(Image::Svg {
                    source: bytes,
                    size,
                });
            }
            return decode_bytes(&bytes, theme_color, template, size).map(Image::Raster);
        }
    }
    decode_image(&selected, Theme::Light, theme_color, template, size).map(Image::Raster)
}

/// A loaded picture: a raster, or SVG source a page embeds itself.
#[derive(Clone)]
pub enum Image {
    Raster(RgbaImage),
    Svg { source: Vec<u8>, size: (u32, u32) },
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Raster(image) => write!(f, "Raster({:?})", image.dimensions()),
            Self::Svg { source, size } => write!(f, "Svg({size:?}, {} bytes)", source.len()),
        }
    }
}

impl Image {
    /// The image a native surface can carry: an SVG has no bitmap form here.
    pub fn raster(&self) -> Option<&RgbaImage> {
        match self {
            Self::Raster(image) => Some(image),
            Self::Svg { .. } => None,
        }
    }
}

/// The path `value` names, relative to `base` when it is relative.
///
/// A `file:` value is a URL, so the URL parser answers what it names: a
/// percent-decoded path everywhere, a drive path for a Windows `file:///C:/…`,
/// a UNC share for `file://server/share/…`, and nothing when the value cannot
/// become a path this platform reads (the host form on Unix, for instance).
/// Handing that to `Path` directly is what broke a `file://` value on Windows,
/// where the drive letter read as a host and the path was dropped.
pub(crate) fn file_path(value: &str, base: Option<&Path>) -> Option<PathBuf> {
    let value = value.trim();
    if value.is_empty() || value.trim_start().starts_with("data:") {
        return None;
    }
    let is_url = value
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"));
    if is_url {
        return url::Url::parse(value).ok()?.to_file_path().ok();
    }
    let path = PathBuf::from(value);
    if path.is_absolute() {
        Some(path)
    } else {
        Some(base?.join(path))
    }
}

/// Read at most `MAX_IMAGE_BYTES` from `path`.
fn read_capped(path: &Path) -> Result<Vec<u8>, ImageError> {
    let read = |source| ImageError::Read {
        path: path.to_path_buf(),
        source,
    };
    let metadata = std::fs::metadata(path).map_err(read)?;
    if metadata.len() > MAX_IMAGE_BYTES {
        return Err(ImageError::FileTooLarge {
            path: path.to_path_buf(),
            limit_mib: MAX_IMAGE_BYTES / (1024 * 1024),
        });
    }
    std::fs::read(path).map_err(read)
}

/// Whether the bytes are an SVG document rather than a raster.
fn is_svg(bytes: &[u8]) -> bool {
    let start = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .unwrap_or(bytes.len());
    let head = &bytes[start..];
    head.starts_with(b"<svg") || head.starts_with(b"<?xml")
}

/// The size an SVG document asks for: its `width`/`height` attributes, else
/// its `viewBox`, else a square large enough for a menu row.
fn svg_size(bytes: &[u8]) -> (u32, u32) {
    let text = String::from_utf8_lossy(bytes);
    let head = text.split('>').next().unwrap_or_default();
    let attribute = |name: &str| -> Option<&str> {
        let pattern = format!("{name}=");
        let mut rest = &head[head.find(&pattern)? + pattern.len()..];
        rest = rest.trim_start();
        let quote = rest.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        rest = &rest[1..];
        Some(&rest[..rest.find(quote)?])
    };
    let clamp = |value: f32| -> u32 { value.round().clamp(1.0, 1024.0) as u32 };
    let length = |value: &str| -> Option<f32> {
        let number: String = value
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        number
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    if let (Some(width), Some(height)) = (
        attribute("width").and_then(length),
        attribute("height").and_then(length),
    ) {
        return (clamp(width), clamp(height));
    }
    if let Some(view_box) = attribute("viewBox") {
        let numbers: Vec<f32> = view_box
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter_map(|piece| piece.parse::<f32>().ok())
            .collect();
        if numbers.len() == 4 {
            return (clamp(numbers[2]), clamp(numbers[3]));
        }
    }
    (512, 512)
}

/// Decode raster bytes at `min(size)`, themed and possibly tinted.
///
/// A menu icon is drawn at 18-22 px, so a huge source image is only a way to
/// make the tray process allocate and decode for seconds. The cap is well above
/// what a retina asset needs.
fn decode_bytes(
    bytes: &[u8],
    theme_color: [u8; 3],
    template: bool,
    size: Option<(u32, u32)>,
) -> Result<RgbaImage, ImageError> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| ImageError::UnknownFormat(e.to_string()))?;
    let (source_width, source_height) = reader
        .into_dimensions()
        .map_err(|e| ImageError::UnreadableDimensions(e.to_string()))?;
    const MAX_DIMENSION: u32 = 1024;
    const MAX_PIXELS: u64 = 4 * 1024 * 1024;
    if source_width > MAX_DIMENSION
        || source_height > MAX_DIMENSION
        || u64::from(source_width) * u64::from(source_height) > MAX_PIXELS
    {
        return Err(ImageError::TooLarge {
            width: source_width,
            height: source_height,
        });
    }
    let mut image =
        image::load_from_memory(bytes).map_err(|e| ImageError::Decode(e.to_string()))?;
    if let Some((w, h)) = size {
        if w > 0 && h > 0 {
            image = image.resize_exact(w, h, FilterType::Triangle);
        }
    }
    let mut rgba = image.to_rgba8();
    if template {
        for pixel in rgba.pixels_mut() {
            pixel[0] = theme_color[0];
            pixel[1] = theme_color[1];
            pixel[2] = theme_color[2];
        }
    }
    Ok(rgba)
}

fn select_theme_value(value: &str, theme: Theme) -> String {
    if value.trim_start().starts_with("data:") {
        return value.trim().to_string();
    }
    let mut parts = value.split(',');
    let light = parts.next().unwrap_or_default().trim();
    let dark = parts.next().map(str::trim);
    match (theme, dark) {
        (Theme::Dark, Some(dark)) if !dark.is_empty() => dark.to_string(),
        _ => light.to_string(),
    }
}

fn decode_data_uri(value: &str) -> Result<Vec<u8>, ImageError> {
    let raw = if let Some(pos) = value.find(";base64,") {
        if value[..pos].trim_start().starts_with("data:") {
            &value[pos + ";base64,".len()..]
        } else if let Some(pos) = value.find(',') {
            &value[pos + 1..]
        } else {
            value
        }
    } else if value.trim_start().starts_with("data:") {
        return Err(ImageError::UnsupportedDataUri);
    } else {
        value
    };
    let cleaned: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    base64::engine::general_purpose::STANDARD
        .decode(cleaned)
        .map_err(|e| ImageError::InvalidBase64(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The glyph cache is process-wide and the suite runs in parallel. The
    /// bounded test fills it to its limit and evicts while it does, which would
    /// pull the key the reuse test is proving out from under it, so the two hold
    /// this against each other.
    static GLYPH_CACHE_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn cache_tests() -> std::sync::MutexGuard<'static, ()> {
        GLYPH_CACHE_TESTS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    #[test]
    fn aliases_and_fill_variants_resolve() {
        assert_eq!(
            resolve("arrow.up.circle.fill").unwrap().icon,
            "arrow-circle-up"
        );
        assert!(resolve("arrow.up.circle.fill").unwrap().filled);
        assert_eq!(resolve("checkmark.circle").unwrap().icon, "check-circle");
        assert!(resolve("warning.fill").unwrap().filled);
        assert_eq!(resolve("arrow-circle-up").unwrap().icon, "arrow-circle-up");
        assert!(resolve("definitely-not-an-icon").is_none());
    }

    /// A menu rebuild draws the same glyphs again; the raster is made once.
    ///
    /// The cache is process-wide and the suite runs in parallel, so the proof is
    /// this key's own hit count — `bell` drawn filled at 19.5, which no other
    /// test uses — rather than the cache length, which other tests change at any
    /// moment.
    #[test]
    fn a_glyph_is_rasterised_once() {
        let _cache = cache_tests();
        let hits = || symbol_hits("bell", true, 19.5, [255, 255, 255]);
        let before = hits();
        let first = symbol_image_white("bell", true, 19.5).expect("the glyph draws");
        assert_eq!(hits(), before, "the first draw is a miss");
        let second = symbol_image_white("bell", true, 19.5).expect("the glyph draws again");
        assert_eq!(first.as_raw(), second.as_raw());
        assert_eq!(hits(), before + 1, "the second draw came from the cache");
    }

    /// Distinct sizes are distinct rasters, and the cache stays bounded.
    #[test]
    fn the_glyph_cache_is_bounded() {
        let _cache = cache_tests();
        for step in 0..(MAX_SYMBOLS + 8) {
            let px = 8.0 + step as f32 * 0.5;
            assert!(symbol_image_white("bell", false, px).is_some(), "{px}");
        }
        assert!(symbol_cache_len() <= MAX_SYMBOLS, "{}", symbol_cache_len());
    }

    #[test]
    fn table_contains_required_icons() {
        for name in ["arrow-circle-up", "check-circle", "warning"] {
            assert!(PHOSPHOR.iter().any(|(n, _)| *n == name), "{name}");
        }
    }

    /// Each variant is the sentence the log line shows, and the kind is
    /// checkable without matching on text: a missing file is not a malformed
    /// one, and a caller that wants to fall back can tell them apart.
    #[test]
    fn a_picture_failure_names_its_cause() {
        use super::ImageError;

        let missing = decode_image(
            "/definitely/not/here.png",
            Theme::Light,
            [0, 0, 0],
            false,
            None,
        )
        .unwrap_err();
        // A path with no readable bytes is tried as base64, which fails.
        assert!(
            matches!(missing, ImageError::InvalidBase64(_)),
            "{missing:?}"
        );

        let too_large = ImageError::TooLarge {
            width: 4000,
            height: 4000,
        };
        assert_eq!(too_large.to_string(), "image is too large: 4000x4000");

        let unreadable = ImageError::Read {
            path: std::path::PathBuf::from("/a/b.png"),
            source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
        };
        assert_eq!(unreadable.to_string(), "cannot read /a/b.png: denied");

        assert_eq!(
            ImageError::FileTooLarge {
                path: std::path::PathBuf::from("/a/b.png"),
                limit_mib: 8,
            }
            .to_string(),
            "image is larger than 8 MiB: /a/b.png"
        );
        assert_eq!(
            ImageError::UnsupportedDataUri.to_string(),
            "unsupported data URI encoding"
        );
        assert_eq!(
            ImageError::Decode("bad".into()).to_string(),
            "cannot decode image: bad"
        );
    }

    #[test]
    fn an_oversized_source_is_refused_by_its_dimensions() {
        // A 2048x1 PNG: legal to decode, outside what a menu icon may allocate.
        let png = "iVBORw0KGgoAAAANSUhEUgAACAAAAAABCAAAAABvfxEuAAAAF0lEQVR42mNgGAWjYBSMglEwCkbBiAMACAEAAfRT8E0AAAAASUVORK5CYII=";
        let error = decode_image(png, Theme::Light, [0, 0, 0], false, None).unwrap_err();
        assert!(matches!(error, ImageError::TooLarge { .. }), "{error:?}");
    }

    #[test]
    fn decodes_tiny_png() {
        // 1x1 transparent PNG.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let image = decode_image(png, Theme::Light, [255, 255, 255], false, None).unwrap();
        assert_eq!(image.dimensions(), (1, 1));
    }
}
