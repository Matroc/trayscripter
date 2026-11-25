//! What a menu row is, decided once for every renderer.
//!
//! A plugin line is a pile of parameters, and each renderer — the rich page, a
//! native menu, the tray bitmap — used to answer the same questions for itself:
//! which picture wins, whether a row is enabled, which styling it carries. They
//! now ask [`resolve::row`] instead, so a renderer draws what it is given and
//! the precedence lives in one place.

pub mod item;
pub mod presentation;
pub mod resolve;
pub mod select;

pub use presentation::Presentation;

use std::path::Path;

use crate::icons::cache::PictureCache;
use crate::model::Span;
use crate::theme::Theme;

pub use resolve::row;

/// A row as every renderer sees it.
#[derive(Debug, Clone)]
pub struct RowView {
    /// The label: its spans and the flattened text of them.
    pub text: RowText,
    /// The leading picture, after `templateimage` → `image` → `sfimage` →
    /// `:symbol:` precedence.
    pub picture: Option<Picture>,
    /// Whether the line named a picture, whether or not it could be read. A
    /// compact tray item shows one glyph, so a line that asked for a picture
    /// has its text hidden even when the picture is the monogram it fell back
    /// to.
    pub declared_picture: bool,
    pub checked: bool,
    /// Whether activating the row does anything.
    pub enabled: bool,
    pub badge: Option<String>,
    pub tooltip: Option<String>,
    /// `key=`, as the row displays it and as the page recognises it.
    pub accelerator: Option<AcceleratorView>,
    /// `alternate=true`: the row shows only while Option/Alt is held.
    pub alternate: bool,
    /// `fold=true`: a submenu whose children expand in place.
    pub fold: bool,
    /// Whether the row carries styling only a rich presenter can draw.
    pub rich: bool,
    /// `color`, `font` and `size`, as the plugin wrote them.
    pub colour: Option<String>,
    pub font: Option<String>,
    pub size: Option<f32>,
    /// How every glyph on the row is painted: the leading symbol and each
    /// inline one share these parameters.
    pub symbol: SymbolPaint,
}

/// `sfsize`, `sfvalue` and `sfconfig`, which paint every glyph on a row.
#[derive(Debug, Clone, Default)]
pub struct SymbolPaint {
    /// `sfsize`, in pixels: the size the line asked for on screen.
    pub px: Option<f32>,
    /// `sfconfig`'s `scale`, as a multiplier of the row's own font size.
    pub scale: Option<f32>,
    /// `sfconfig` colours, in order: the glyph is painted with a vertical
    /// gradient of them.
    pub palette: Vec<String>,
    /// `sfvalue`, 0.0..=1.0: how much of the glyph the gradient fills.
    pub fill: Option<f32>,
}

impl RowView {
    /// Whether the row's picture fits the one-glyph leading column.
    ///
    /// The column is one glyph wide, so it holds the tray-sized pictures — a
    /// raster decoded at that size, or a symbol at its default size — and
    /// nothing the line enlarged: `width=`/`height=` gives a picture its own
    /// box, and `sfsize` or `sfconfig`'s `scale` grows a symbol, either of which
    /// would paint over the row's own label.
    pub fn picture_fits_column(&self) -> bool {
        match &self.picture {
            None => false,
            Some(Picture::Raster { icon_box, .. }) => icon_box.is_none(),
            Some(Picture::Svg { .. }) => true,
            Some(Picture::Symbol { .. }) => {
                self.symbol.px.is_none() && self.symbol.scale.is_none_or(|factor| factor <= 1.0)
            }
        }
    }
}

/// A row's text: the spans the plugin wrote, and the label they flatten to.
#[derive(Debug, Clone, Default)]
pub struct RowText {
    pub label: String,
    pub spans: Vec<Span>,
    /// Inline symbols and where in the label they sit, for a bitmap presenter.
    pub inline: Vec<crate::model::InlineSymbol>,
    /// `sfcolor1`, `sfcolor2`, … per inline symbol, by its position in the
    /// text.
    pub inline_colours: Vec<Option<String>>,
}

/// A row's picture.
#[derive(Debug, Clone)]
pub enum Picture {
    Raster {
        image: image::RgbaImage,
        /// The box `width=`/`height=` asked for, when the line gave both.
        icon_box: Option<(u32, u32)>,
        /// `templateimage=`: the host may tint the picture with the menu bar's
        /// own colour, so it is drawn as a mask rather than as it is.
        template: bool,
    },
    /// SVG source, which only a page can draw.
    Svg { source: Vec<u8>, size: (u32, u32) },
    /// A bundled glyph, drawn as a mask so it can be tinted. How it is painted
    /// is the row's [`SymbolPaint`].
    Symbol {
        name: String,
        filled: bool,
        /// `sfcolor`, already checked as a CSS colour.
        colour: Option<String>,
    },
}

impl Picture {
    /// The bitmap a native surface can carry, and the box it asked for. An SVG
    /// has no bitmap form here.
    pub fn raster(&self) -> Option<(&image::RgbaImage, Option<(u32, u32)>)> {
        match self {
            Self::Raster {
                image, icon_box, ..
            } => Some((image, *icon_box)),
            Self::Svg { .. } | Self::Symbol { .. } => None,
        }
    }

    pub fn is_svg(&self) -> bool {
        matches!(self, Self::Svg { .. })
    }

    /// The box `width=`/`height=` asked for, whichever picture won.
    pub fn icon_box(&self) -> Option<(u32, u32)> {
        match self {
            Self::Raster { icon_box, .. } => *icon_box,
            Self::Svg { .. } | Self::Symbol { .. } => None,
        }
    }

    /// The glyph a symbol picture names.
    pub fn symbol(&self) -> Option<(&str, bool)> {
        match self {
            Self::Symbol { name, filled, .. } => Some((name, *filled)),
            Self::Raster { .. } | Self::Svg { .. } => None,
        }
    }
}

/// `key=` in both spellings a presenter needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceleratorView {
    /// The chord as the row displays it (`Ctrl+Shift+K`), and the text a native
    /// accelerator is parsed from.
    pub display: String,
    /// The same chord as the page matches key events against (`shift+ctrl+k`).
    pub chord: Option<String>,
}

impl RowView {
    /// A row that only displays text.
    pub fn label(text: impl Into<String>) -> Self {
        Self {
            text: RowText {
                label: text.into(),
                spans: Vec::new(),
                inline: Vec::new(),
                inline_colours: Vec::new(),
            },
            picture: None,
            declared_picture: false,
            checked: false,
            enabled: false,
            badge: None,
            tooltip: None,
            accelerator: None,
            alternate: false,
            fold: false,
            rich: false,
            colour: None,
            font: None,
            size: None,
            symbol: SymbolPaint::default(),
        }
    }

    /// A row that does something when activated.
    pub fn action(text: impl Into<String>) -> Self {
        Self {
            enabled: true,
            ..Self::label(text)
        }
    }
}

/// Everything resolving a row depends on besides the line itself.
#[derive(Clone)]
pub struct ResolveContext<'a> {
    pub theme: Theme,
    /// Device scale of the screen the presenter draws on.
    pub scale: f32,
    /// The directory a relative `image=` resolves against: the plugin's working
    /// directory.
    pub assets: Option<&'a Path>,
    pub cache: &'a PictureCache,
    /// The edge of the box a raster picture is decoded to, in device pixels.
    pub icon_size: u32,
    /// Whether the row is a menu entry rather than a submenu row: an entry is
    /// only enabled when it has an action.
    pub entry: bool,
    /// Whose log a warning about this row belongs to.
    pub plugin: &'a str,
}

impl<'a> ResolveContext<'a> {
    /// The same context for a menu entry: a row that only runs when it has an
    /// action.
    pub fn entry(&self) -> Self {
        Self {
            entry: true,
            ..self.clone()
        }
    }

    /// The same context for a submenu row.
    pub fn submenu(&self) -> Self {
        Self {
            entry: false,
            ..self.clone()
        }
    }
}

/// The context a tray item resolves its row with: `size` is the edge of the box
/// the item publishes, so a raster is decoded at the size the panel draws.
pub fn tray_context<'a>(
    theme: Theme,
    scale: f32,
    assets: Option<&'a Path>,
    size: u32,
    plugin: &'a str,
) -> ResolveContext<'a> {
    ResolveContext {
        theme,
        scale,
        assets,
        cache: PictureCache::shared(),
        icon_size: size.max(1),
        entry: false,
        plugin,
    }
}

/// A CSS colour a plugin may set: a hex literal, an `rgb`/`rgba`/`hsl`
/// function over digits, or a named colour. Colours come from plugin output, so
/// the grammar is what a colour needs and nothing more — no quotes, semicolons
/// or braces can reach the attribute, and an unknown name is dropped by CSS
/// itself.
pub fn css_color(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.len() > 64 {
        return None;
    }
    if let Some(hex) = value.strip_prefix('#') {
        let valid =
            matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
        return valid.then(|| value.to_string());
    }
    if let Some(inner) = value
        .strip_prefix("rgb(")
        .or_else(|| value.strip_prefix("rgba("))
        .or_else(|| value.strip_prefix("hsl("))
        .or_else(|| value.strip_prefix("hsla("))
    {
        let inner = inner.strip_suffix(')')?;
        let valid = !inner.trim().is_empty()
            && inner
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '%' | ' ' | '/' | '-'));
        return valid.then(|| value.to_string());
    }
    let valid = value.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
        && value
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic());
    valid.then(|| value.to_string())
}

/// A font family list: names, spaces and commas. A CSS declaration needs `;`
/// and `url(` to escape its slot, and neither can appear here.
pub fn css_font_family(value: &str) -> Option<String> {
    let value = value.trim();
    let valid = !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | ','));
    valid.then(|| value.to_string())
}

/// `light,dark` picks by theme; a single value is used for both. The chosen
/// half must be a colour, so a value that cannot be one is dropped instead of
/// reaching a style attribute.
pub fn theme_value(value: &str, theme: Theme) -> Option<String> {
    let (light, dark) = split_theme_pair(value);
    let chosen = match (theme.is_dark(), dark) {
        (true, Some(dark)) if !dark.trim().is_empty() => dark.trim(),
        _ => light.trim(),
    };
    css_color(chosen)
}

/// `light,dark` split at the first comma outside parentheses, so
/// `rgb(1, 2, 3)` stays one colour.
fn split_theme_pair(value: &str) -> (&str, Option<&str>) {
    let mut depth = 0i32;
    for (index, character) in value.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => return (&value[..index], Some(&value[index + 1..])),
            _ => {}
        }
    }
    (value, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_accepted_by_grammar_only() {
        assert_eq!(css_color("#ff0000").as_deref(), Some("#ff0000"));
        assert_eq!(css_color("rgb(1, 2, 3)").as_deref(), Some("rgb(1, 2, 3)"));
        assert_eq!(css_color("red").as_deref(), Some("red"));
        assert!(css_color("red;background:url(https://e/x)").is_none());
        assert!(css_color("#ff0g").is_none());
        assert!(css_color("").is_none());
    }

    #[test]
    fn a_theme_pair_picks_its_half() {
        assert_eq!(
            theme_value("#000,#fff", Theme::Dark).as_deref(),
            Some("#fff")
        );
        assert_eq!(
            theme_value("#000,#fff", Theme::Light).as_deref(),
            Some("#000")
        );
        assert_eq!(
            theme_value("rgb(1, 2, 3)", Theme::Dark).as_deref(),
            Some("rgb(1, 2, 3)")
        );
        assert!(theme_value("#000,not a colour", Theme::Dark).is_none());
    }

    #[test]
    fn a_font_family_takes_no_declaration_syntax() {
        assert_eq!(
            css_font_family("Helvetica Neue, Arial").as_deref(),
            Some("Helvetica Neue, Arial")
        );
        assert!(css_font_family("Arial;background:url(x)").is_none());
        assert!(css_font_family("").is_none());
    }
}

/// The Linux window processes: the menu and the configuration window, which run
/// beside the tray rather than inside it.
#[cfg(all(feature = "webview", target_os = "linux"))]
pub(crate) mod linux_window;
