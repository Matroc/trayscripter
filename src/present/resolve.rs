//! Resolving a plugin line into the row every presenter draws.

use super::{
    css_font_family, theme_value, AcceleratorView, Picture, ResolveContext, RowText, RowView,
    SymbolPaint,
};
use crate::model::{has_action, MenuLine, Params};

/// Resolve one line into its row.
pub fn row(line: &MenuLine, context: &ResolveContext) -> RowView {
    let params = &line.params;
    let sfcolor = params.get("sfcolor").map(str::to_string);
    // An inline symbol's colour: its own `sfcolorN`, else the row's `sfcolor`,
    // else the row's `color`. The value is the plugin's text, so the page
    // checks it as a colour where it uses it.
    let inline_colours: Vec<Option<String>> = line
        .inline
        .iter()
        .enumerate()
        .map(|(index, _)| {
            params
                .get(&format!("sfcolor{}", index + 1))
                .or_else(|| params.get("sfcolor"))
                .or_else(|| params.get("color"))
                .map(str::to_string)
        })
        .collect();
    let colour = params.get("color").map(str::to_string);
    let font = params.get("font").map(str::to_string);
    let size = params.f32("size");
    let badge = params.get("badge").map(str::to_string);
    let tooltip = params.get("tooltip").map(str::to_string);
    let alternate = params.bool("alternate", false);
    let fold = params.bool("fold", false);
    let paint = symbol_paint(params);
    let picture = picture(line, context, &paint);
    let declared_picture = params.get("templateimage").is_some()
        || params.get("image").is_some()
        || params.get("sfimage").is_some()
        || line.icon.is_some();

    if params.get("droptypes").is_some() {
        // A `droptypes` row parameter is a metadata tag's name: a row cannot
        // take a drop, and a plugin must hear that once, not once per rebuild.
        warn_once(format!("droptypes-row:{}", context.plugin), || {
            crate::logging::plugin_log(
                context.plugin,
                log::Level::Warn,
                format_args!("droptypes is a metadata tag, not a row parameter"),
            )
        });
    }

    // A value this renderer would drop must not choose the renderer: a
    // malformed `color=` (an unterminated quote swallows the rest of the line,
    // for instance) used to make a plain menu rich for no visible reason.
    let usable_colour = |value: Option<&str>| {
        value.is_some_and(|value| theme_value(value, context.theme).is_some())
    };
    let rich = usable_colour(colour.as_deref())
        || usable_colour(sfcolor.as_deref())
        // A per-symbol colour is checked the same way: the page drops one it
        // cannot parse, so counting it would pick a renderer that styles
        // nothing.
        || inline_colours
            .iter()
            .flatten()
            .any(|value| theme_value(value, context.theme).is_some())
        || font
            .as_deref()
            .is_some_and(|value| css_font_family(value).is_some())
        || size.is_some()
        || badge.is_some()
        || tooltip.is_some()
        || alternate
        || fold
        || !paint.palette.is_empty()
        || paint.fill.is_some()
        || params.bool("md", false)
        || params.bool("ansi", false);

    RowView {
        text: RowText {
            label: line.title.clone(),
            spans: line.spans.clone(),
            inline: line.inline.clone(),
            inline_colours,
        },
        picture,
        declared_picture,
        checked: context.entry && params.bool("checked", false),
        enabled: !params.bool("disabled", false) && (!context.entry || has_action(params)),
        badge,
        tooltip,
        accelerator: accelerator(params),
        alternate,
        fold,
        rich,
        colour,
        font,
        size,
        symbol: paint,
    }
}

/// The colour and paint of a row's glyphs: `sfsize`, `sfvalue` and `sfconfig`.
fn symbol_paint(params: &crate::model::Params) -> SymbolPaint {
    let configuration = params
        .get("sfconfig")
        .and_then(|value| match decode_sfconfig(value) {
            Ok(configuration) => Some(configuration),
            // The output parser already reports a malformed payload as a
            // diagnostic; here it simply leaves the symbol unpainted.
            Err(e) => {
                log::debug!("sfconfig ignored: {e}");
                None
            }
        });
    SymbolPaint {
        px: icon_px(params),
        scale: configuration
            .as_ref()
            .and_then(|configuration| configuration.scale),
        palette: configuration
            .map(|configuration| configuration.colors)
            .unwrap_or_default(),
        fill: params.get("sfvalue").and_then(|value| {
            match value.trim().parse::<f32>() {
                // A fraction outside 0..=1 has no meaning for a mask.
                Ok(number) if number.is_finite() => Some(number.clamp(0.0, 1.0)),
                // Reported as a diagnostic by the parser.
                _ => None,
            }
        }),
    }
}

/// Warnings that must appear once rather than once per rebuild: a menu is
/// rebuilt on every refresh, and a plugin must not flood its log.
fn warn_once(key: String, warning: impl FnOnce()) {
    static WARNED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));
    let Ok(mut warned) = WARNED.lock() else {
        return;
    };
    if warned.insert(key) {
        warning();
    }
}

/// The row's picture, in `templateimage` → `image` → `sfimage` → `:symbol:`
/// order.
///
/// `width=` and `height=` together name the box; otherwise a raster is decoded
/// at the context's icon size and a symbol keeps the size its parameters ask
/// for.
fn picture(line: &MenuLine, context: &ResolveContext, paint: &SymbolPaint) -> Option<Picture> {
    let params = &line.params;
    let icon_box = image_box(params);
    let template = params.get("templateimage");
    let image_value = template.or_else(|| params.get("image"));
    if let Some(value) = image_value {
        let size = icon_box.or(Some((context.icon_size, context.icon_size)));
        if let Some(image) = context.cache.get_loaded(
            value,
            context.assets,
            context.theme,
            template.is_some(),
            size,
        ) {
            return Some(match image {
                crate::icons::Image::Raster(image) => Picture::Raster {
                    image,
                    icon_box,
                    template: template.is_some(),
                },
                crate::icons::Image::Svg { source, size } => Picture::Svg { source, size },
            });
        }
    }
    let _ = paint;
    let (name, filled) = if let Some(value) = params.get("sfimage") {
        match crate::icons::sf_symbol(value) {
            Some(resolved) => (resolved.icon.to_string(), resolved.filled),
            // An `sfimage` that names no glyph leaves the row to its `:symbol:`.
            None => symbol_span(line)?,
        }
    } else {
        symbol_span(line)?
    };
    Some(Picture::Symbol {
        name,
        filled,
        colour: params
            .get("sfcolor")
            .and_then(|value| theme_value(value, context.theme)),
    })
}

/// The line's leading `:symbol:`, when it has one.
fn symbol_span(line: &MenuLine) -> Option<(String, bool)> {
    line.icon.clone().map(|name| (name, line.icon_filled))
}

/// The pixel box a line asks for: `width` and `height` together, each a whole
/// number of pixels from 1 to 1024.
fn image_box(params: &Params) -> Option<(u32, u32)> {
    let number = |key: &str| -> Option<u32> {
        params
            .get(key)?
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 1.0 && *value <= 1024.0)
            .map(|value| value.round() as u32)
    };
    Some((number("width")?, number("height")?))
}

/// `sfsize`, in pixels: a positive number, else nothing.
fn icon_px(params: &Params) -> Option<f32> {
    params
        .get("sfsize")
        .and_then(|value| value.trim().parse::<f32>().ok())
        .filter(|px| px.is_finite() && *px > 0.0)
}

/// The parts of an `sfconfig` value this program uses.
#[derive(Debug, Default, Clone, PartialEq)]
struct SfConfig {
    /// Colours for the glyph's gradient, already checked as CSS colours.
    colors: Vec<String>,
    /// `small`, `medium` or `large`, as a size multiplier.
    scale: Option<f32>,
}

/// Decode an `sfconfig` parameter: base64 over a JSON object.
///
/// The payload is plugin output, so everything in it is treated as a hint: a
/// value that does not decode, does not parse, or holds a colour that is not a
/// colour is dropped instead of reaching the page.
fn decode_sfconfig(value: &str) -> Result<SfConfig, String> {
    use base64::Engine;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(value.trim())
        .map_err(|e| format!("cannot decode base64: {e}"))?;
    let json: serde_json::Value =
        serde_json::from_slice(&raw).map_err(|e| format!("cannot parse JSON: {e}"))?;
    let mut configuration = SfConfig::default();
    if let Some(colors) = json.get("colors").and_then(|value| value.as_array()) {
        for colour in colors {
            if let Some(colour) = colour.as_str().and_then(super::css_color) {
                configuration.colors.push(colour);
            }
        }
    }
    if let Some(scale) = json.get("scale").and_then(|value| value.as_str()) {
        configuration.scale = match scale.trim().to_ascii_lowercase().as_str() {
            // The factor sizes the icon box, so it reads as a size change next
            // to the row's text: `large` was 1.25 at first, which inked only a
            // few pixels wider than the default box and looked unchanged.
            "small" => Some(0.75),
            "medium" => Some(1.0),
            "large" => Some(1.5),
            other => {
                log::debug!("sfconfig scale {other:?} is not small, medium or large");
                None
            }
        };
    }
    for ignored in ["renderingMode", "weight"] {
        if json.get(ignored).is_some() {
            log::debug!("sfconfig {ignored} is ignored");
        }
    }
    Ok(configuration)
}

/// `key=` in both spellings a presenter needs: the text the row shows, and the
/// page's own chord. A chord whose modifiers are not understood keeps its text
/// — the plugin author wrote it — but carries no chord, so no presenter binds
/// a key it cannot honour.
fn accelerator(params: &Params) -> Option<AcceleratorView> {
    let raw = params.get("key")?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut pieces = raw.split('+').collect::<Vec<_>>();
    let key = pieces.pop()?.trim();
    if key.is_empty() {
        return None;
    }
    let understood = pieces.iter().all(|modifier| {
        matches!(
            modifier.trim().to_ascii_lowercase().as_str(),
            "cmd" | "command" | "super" | "meta" | "ctrl" | "control" | "alt" | "option" | "shift"
        )
    });
    Some(AcceleratorView {
        display: raw.to_string(),
        chord: if understood { page_chord(raw) } else { None },
    })
}

/// A `key=` chord in the spelling the page matches key events against.
///
/// The page builds the same string from a `keydown` event, so the modifiers are
/// written in one fixed order (`shift`, `ctrl`, `alt`, `cmd`) and the key is
/// lowercased. A chord with an unknown modifier, or without a key, has no
/// page-side form and is left to a native presenter.
fn page_chord(key: &str) -> Option<String> {
    let mut pieces: Vec<&str> = key
        .split('+')
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .collect();
    let key = pieces.pop()?;
    let mut modifiers = Vec::new();
    for piece in pieces {
        let modifier = match piece.to_ascii_lowercase().as_str() {
            "cmd" | "command" | "super" | "meta" => "cmd",
            "ctrl" | "control" => "ctrl",
            "alt" | "option" => "alt",
            "shift" => "shift",
            _ => return None,
        };
        if !modifiers.contains(&modifier) {
            modifiers.push(modifier);
        }
    }
    let mut parts: Vec<String> = ["shift", "ctrl", "alt", "cmd"]
        .into_iter()
        .filter(|name| modifiers.contains(name))
        .map(str::to_string)
        .collect();
    parts.push(key.to_ascii_lowercase());
    Some(parts.join("+"))
}

/// The theme a row is resolved for, when a test needs one.
#[cfg(test)]
pub(crate) fn test_context(cache: &crate::icons::cache::PictureCache) -> ResolveContext<'_> {
    ResolveContext {
        theme: crate::theme::Theme::Light,
        scale: 2.0,
        assets: None,
        cache,
        icon_size: 36,
        entry: true,
        plugin: "test",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_with(params: &[(&str, &str)]) -> MenuLine {
        let mut line = MenuLine::plain("Row");
        for (key, value) in params {
            line.params.insert(*key, *value);
        }
        line
    }

    /// The picture precedence, asked once: `templateimage` wins over `image`,
    /// which wins over `sfimage`, which wins over the `:symbol:` span.
    #[test]
    fn the_four_picture_sources_resolve_in_order() {
        let cache = crate::icons::cache::PictureCache::new();
        let context = test_context(&cache);

        const PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        let mut line = line_with(&[("image", PNG), ("sfimage", "star")]);
        line.icon = Some("check".to_string());
        let view = row(&line, &context);
        assert!(
            matches!(view.picture, Some(Picture::Raster { .. })),
            "image= answers first"
        );

        let mut line = line_with(&[("sfimage", "star")]);
        line.icon = Some("check".to_string());
        let view = row(&line, &context);
        assert_eq!(
            view.picture.as_ref().and_then(Picture::symbol),
            Some(("star", false)),
            "sfimage= wins over the symbol span"
        );

        let mut line = line_with(&[]);
        line.icon = Some("check".to_string());
        line.icon_filled = true;
        let view = row(&line, &context);
        assert_eq!(
            view.picture.as_ref().and_then(Picture::symbol),
            Some(("check", true))
        );
    }

    /// Enablement, checks and the alternate flag are decided from the line's
    /// parameters, once.
    #[test]
    fn state_flags_come_from_the_parameters() {
        let cache = crate::icons::cache::PictureCache::new();
        let mut context = test_context(&cache);
        let line = line_with(&[("checked", "true"), ("alt", "x")]);
        let view = row(&line, &context);
        assert!(view.checked, "a checked entry is checked");
        assert!(!view.enabled, "a row without an action is disabled");

        context.entry = false;
        let view = row(&line, &context);
        assert!(!view.checked, "a submenu row is never checked");
        assert!(view.enabled, "a submenu row is enabled unless disabled");

        let line = line_with(&[("disabled", "true")]);
        assert!(!row(&line, &context).enabled);
    }

    /// `sfsize` and `sfconfig`'s scale take a symbol out of the one-glyph
    /// column; a plain picture stays in it.
    #[test]
    fn a_grown_symbol_leaves_the_leading_column() {
        let cache = crate::icons::cache::PictureCache::new();
        let context = test_context(&cache);
        let mut line = line_with(&[("sfimage", "star")]);
        let view = row(&line, &context);
        assert!(view.picture_fits_column());
        line.params.insert("sfsize", "32");
        let view = row(&line, &context);
        assert!(!view.picture_fits_column());
    }

    /// `key=` yields one display text and one page chord, the modifiers in a
    /// fixed order.
    #[test]
    fn an_accelerator_carries_both_spellings() {
        let view = accelerator(&line_with(&[("key", "alt+ctrl+K")]).params).expect("a chord");
        assert_eq!(view.display, "alt+ctrl+K", "the row shows what was written");
        assert_eq!(view.chord.as_deref(), Some("ctrl+alt+k"));

        let view = accelerator(&line_with(&[("key", "ctrl+k")]).params).expect("a chord");
        assert_eq!(view.display, "ctrl+k");
        assert_eq!(view.chord.as_deref(), Some("ctrl+k"));
        // A modifier no presenter understands leaves the text visible and the
        // key unbound, rather than hiding what the plugin author wrote.
        let view = accelerator(&line_with(&[("key", "hyper+k")]).params).expect("displayed");
        assert_eq!(view.display, "hyper+k");
        assert_eq!(view.chord, None);
        assert!(accelerator(&line_with(&[("shortcut", "ctrl+k")]).params).is_none());
    }

    /// An `sfconfig` payload colours and scales the glyph it belongs to, and a
    /// colour that is not a colour is dropped.
    #[test]
    fn sfconfig_paints_the_symbol() {
        use base64::Engine;
        let cache = crate::icons::cache::PictureCache::new();
        let context = test_context(&cache);
        let payload = base64::engine::general_purpose::STANDARD
            .encode(r##"{"colors":["#ff0000","red;background:url(x)"],"scale":"large"}"##);
        let line = line_with(&[("sfimage", "star"), ("sfconfig", &payload)]);
        let view = row(&line, &context);
        assert!(matches!(view.picture, Some(Picture::Symbol { .. })));
        assert_eq!(view.symbol.palette, vec!["#ff0000".to_string()]);
        assert_eq!(view.symbol.scale, Some(1.5));
    }
}
