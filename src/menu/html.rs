//! HTML rendering of a `MenuModel` for the rich menu.
//!
//! The menu is one document on one transparent, monitor-sized surface. Every
//! submenu is a panel nested inside its parent, so the pointer never crosses a
//! window boundary: opening, closing, positioning and highlighting happen in
//! this document, and the app only learns about an activated row or a
//! dismissal.

use crate::menu::{MenuEntry, MenuNode};
use crate::model::Span;
use crate::plugin::Plugin;
use crate::present::{css_font_family, theme_value, Picture, RowText, RowView};
use crate::theme::Theme;

impl MenuAnchor {
    pub fn x(self) -> f64 {
        match self {
            MenuAnchor::Tray { x, .. } | MenuAnchor::Click { x, .. } => x,
        }
    }

    pub fn y(self) -> f64 {
        match self {
            MenuAnchor::Tray { y, .. } | MenuAnchor::Click { y, .. } => y,
        }
    }

    /// The icon's width, or zero for a click anchor.
    pub fn width(self) -> f64 {
        match self {
            MenuAnchor::Tray { width, .. } => width,
            MenuAnchor::Click { .. } => 0.0,
        }
    }

    /// The icon's height, or zero for a click anchor.
    pub fn height(self) -> f64 {
        match self {
            MenuAnchor::Tray { height, .. } => height,
            MenuAnchor::Click { .. } => 0.0,
        }
    }
}

/// Where the menu panel starts, in page pixels inside the monitor-sized window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuAnchor {
    /// The tray icon's rect: the menu opens under it, or over it when there is
    /// no room below.
    Tray {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    /// A click position: the menu's top-left corner goes there.
    Click { x: f64, y: f64 },
}

impl MenuAnchor {
    /// The same anchor expressed in device pixels, for a surface whose page is
    /// not laid out in logical ones.
    pub fn scaled(&self, factor: f64) -> Self {
        match *self {
            Self::Tray {
                x,
                y,
                width,
                height,
            } => Self::Tray {
                x: x * factor,
                y: y * factor,
                width: width * factor,
                height: height * factor,
            },
            Self::Click { x, y } => Self::Click {
                x: x * factor,
                y: y * factor,
            },
        }
    }
}

/// Full document for a menu: a transparent page, the root panel and the script.
/// `opaque` says the page must paint a background of its own: the surface
/// cannot composite the desktop behind it (an X11 window with no compositor),
/// or it carries a backdrop picture instead of the live desktop.
#[allow(clippy::too_many_arguments)]
pub fn document(
    plugin: &Plugin,
    nodes: &[MenuNode],
    anchor: MenuAnchor,
    theme: Theme,
    scale: f32,
    zoom: f32,
    opaque: bool,
    font_px: f32,
    damage: bool,
    // Whether the panels cast a shadow: macOS's transparent windows render a
    // hairline at the edge of a faint one, so the caller can leave it out.
    shadow: bool,
    // Whether a panel without checkmarks or icons hides their column
    // (`hide_empty_icon_column`).
    hide_empty_column: bool,
) -> String {
    let mut html = String::new();
    let mut counter = 0usize;
    render_nodes(
        nodes,
        hide_empty_column,
        theme,
        scale,
        &mut counter,
        &mut html,
    );
    format!(
        "<html><head><meta charset=\"utf-8\"><title>{}</title><style>{}</style></head>\
         <body class=\"{}\" style=\"{}\"><div class=\"shade\" id=\"menu-shade\">\
         <div class=\"surface\"></div></div>\
         <div class=\"panel root\" id=\"menu\" role=\"menu\"{}>{}</div>\
         <script>{}</script></body></html>",
        escape(plugin.name()),
        css(font_px, shadow, opaque),
        if theme.is_dark() {
            "trayscripter-dark"
        } else {
            "trayscripter-light"
        },
        if (zoom - 1.0).abs() < 0.001 {
            String::new()
        } else {
            format!("zoom:{zoom}")
        },
        anchor_attribute(anchor),
        html,
        script(damage),
    )
}

/// The rows only (the inner HTML of the root panel), for live updates of an
/// open menu.
pub fn body(nodes: &[MenuNode], theme: Theme, scale: f32, hide_empty_column: bool) -> String {
    let mut html = String::new();
    let mut counter = 0usize;
    render_nodes(
        nodes,
        hide_empty_column,
        theme,
        scale,
        &mut counter,
        &mut html,
    );
    html
}

/// The root panel's anchor, written into the document so the page can place it.
pub fn anchor_attribute(anchor: MenuAnchor) -> String {
    match anchor {
        MenuAnchor::Tray {
            x,
            y,
            width,
            height,
        } => format!(
            " data-anchor=\"tray\" data-x=\"{x}\" data-y=\"{y}\" data-w=\"{width}\" data-h=\"{height}\""
        ),
        MenuAnchor::Click { x, y } => format!(" data-anchor=\"click\" data-x=\"{x}\" data-y=\"{y}\""),
    }
}

/// Whether a panel needs a leading column.
///
/// A row's tick and a row's picture both live at the left edge, so a panel that
/// has neither anywhere reclaims the space instead of indenting every label by
/// a column nothing ever fills. A folded submenu draws its children inside this
/// panel and counts with it; an ordinary submenu is a panel of its own. The
/// count is over the rows the model holds — a row the plugin hid with
/// `dropdown=false` is not part of the menu.
fn panel_lead(nodes: &[MenuNode]) -> bool {
    nodes.iter().any(|node| match node {
        MenuNode::Entry(entry) => entry.view.checked || row_picture_fits(&entry.view),
        MenuNode::Submenu(submenu) => {
            row_picture_fits(&submenu.view) || (submenu.view.fold && panel_lead(&submenu.children))
        }
        MenuNode::Separator => false,
    })
}

/// Whether a row's picture is drawn at the leading column's own size. The
/// answer is the row's, so the page and the native presenters agree.
fn row_picture_fits(view: &RowView) -> bool {
    view.picture_fits_column()
}

/// Render one panel's rows. `lead` is the panel's column decision, which a
/// folded group passes on to its children because they are drawn inside it.
fn render_nodes(
    nodes: &[MenuNode],
    hide_empty_column: bool,
    theme: Theme,
    scale: f32,
    counter: &mut usize,
    html: &mut String,
) {
    let lead = !hide_empty_column || panel_lead(nodes);
    render_rows(nodes, lead, hide_empty_column, theme, scale, counter, html);
}

fn render_rows(
    nodes: &[MenuNode],
    lead: bool,
    hide_empty_column: bool,
    theme: Theme,
    scale: f32,
    counter: &mut usize,
    html: &mut String,
) {
    for node in nodes {
        match node {
            MenuNode::Separator => html.push_str("<div class=\"sep\" role=\"separator\"></div>"),
            MenuNode::Entry(entry) => entry_html(entry, theme, scale, lead, html),
            MenuNode::Submenu(submenu) => {
                let id = format!("panel{}", *counter);
                let fold = format!("fold{}", *counter);
                *counter += 1;
                if !submenu.view.fold {
                    // Before the row, so the panel's previous sibling stays the
                    // row that owns it, and still painted behind it.
                    html.push_str(&format!(
                        "<div class=\"shade\" id=\"{id}-shade\" hidden>\
                         <div class=\"surface\"></div></div>"
                    ));
                }
                html.push_str("<div class=\"row sub");
                if !submenu.view.enabled {
                    html.push_str(" disabled");
                }
                if submenu.view.fold {
                    html.push_str(" fold");
                }
                html.push('"');
                if submenu.view.fold {
                    // A folded group expands inside the root panel, so it owns
                    // no panel of its own.
                    html.push_str(&format!(" data-fold=\"{fold}\""));
                } else {
                    html.push_str(&format!(" data-panel=\"{id}\""));
                }
                if let Some(tooltip) = &submenu.view.tooltip {
                    html.push_str(&format!(" title=\"{}\"", escape(tooltip)));
                }
                let style = row_style(&submenu.view, theme);
                if !style.is_empty() {
                    html.push_str(&format!(" style=\"{style}\""));
                }
                html.push_str(" role=\"menuitem\" tabindex=\"-1\" aria-haspopup=\"menu\"");
                html.push('>');
                // A submenu row is never checked, so its picture is the column's
                // only occupant when the panel has one.
                let in_column = row_picture_fits(&submenu.view);
                let mut picture = String::new();
                if let Some(view) = &submenu.view.picture {
                    push_picture(view, &submenu.view.symbol, scale, &mut picture);
                }
                if lead {
                    html.push_str("<div class=\"check\">");
                    if in_column {
                        html.push_str(&picture);
                    }
                    html.push_str("</div>");
                }
                if !in_column {
                    html.push_str(&picture);
                }
                push_label(&submenu.view.text, &submenu.view.symbol, theme, scale, html);
                html.push_str("<span class=\"arrow\"></span>");
                push_extras(&submenu.view, html);
                html.push_str("</div>");
                // The panel is the row's next sibling, so a whole chain is one
                // subtree and `previousElementSibling` finds the row that owns
                // a panel.
                let (class, target) = if submenu.view.fold {
                    ("folded", fold.as_str())
                } else {
                    ("panel", id.as_str())
                };
                html.push_str(&format!(
                    "<div class=\"{class}\" id=\"{target}\" hidden role=\"menu\">"
                ));
                if submenu.view.fold {
                    // Drawn inside this panel, so it shares this panel's column.
                    render_rows(
                        &submenu.children,
                        lead,
                        hide_empty_column,
                        theme,
                        scale,
                        counter,
                        html,
                    );
                } else {
                    render_nodes(
                        &submenu.children,
                        hide_empty_column,
                        theme,
                        scale,
                        counter,
                        html,
                    );
                }
                html.push_str("</div>");
            }
        }
    }
}

fn entry_html(entry: &MenuEntry, theme: Theme, scale: f32, lead: bool, html: &mut String) {
    let view = &entry.view;
    html.push_str("<div class=\"row");
    if !view.enabled {
        html.push_str(" disabled");
    }
    if view.alternate {
        html.push_str(" alt");
    }
    html.push('"');
    if let Some(id) = &entry.id {
        if view.enabled {
            html.push_str(&format!(" data-id=\"{}\"", escape(id)));
            if let Some(chord) = view
                .accelerator
                .as_ref()
                .and_then(|view| view.chord.as_ref())
            {
                html.push_str(&format!(" data-key=\"{}\"", escape(chord)));
            }
        }
    }
    if let Some(tooltip) = &view.tooltip {
        html.push_str(&format!(" title=\"{}\"", escape(tooltip)));
    }
    let style_attribute = row_style(view, theme);
    if !style_attribute.is_empty() {
        html.push_str(&format!(" style=\"{style_attribute}\""));
    }
    // The roles are last, so the attributes before them stay the ones the rest
    // of the page and the tests select by (`data-id`, `data-panel`).
    html.push_str(" role=\"menuitem\" tabindex=\"-1\"");
    if !view.enabled {
        html.push_str(" aria-disabled=\"true\"");
    }
    html.push('>');
    let mut picture = String::new();
    if let Some(image) = &view.picture {
        push_picture(image, &view.symbol, scale, &mut picture);
    }
    let in_column = row_picture_fits(view);
    // A row that is only a picture the line sized spans the whole width: there
    // is no label to line up with, and a chart belongs across the row rather
    // than in a label's column.
    let spanning = !in_column && !picture.is_empty() && view.text.label.trim().is_empty();
    if lead && !spanning {
        html.push_str("<div class=\"check\">");
        if view.checked {
            html.push('\u{2713}');
        } else if in_column {
            html.push_str(&picture);
        }
        html.push_str("</div>");
        // A checked row keeps its picture after the column, where it has always
        // been: the tick is what a state column is for. A picture the line sized
        // stays there too, because the column is one glyph wide.
        if view.checked || !in_column {
            html.push_str(&picture);
        }
    } else {
        // The panel has no column to fill, or the picture is the row: either way
        // it starts at the row's own edge.
        html.push_str(&picture);
    }
    // A picture-only row is the picture: an empty label would only add the
    // flex gap after it.
    if !view.text.label.is_empty() || !view.text.spans.is_empty() {
        push_label(&view.text, &view.symbol, theme, scale, html);
    }
    push_extras(view, html);
    html.push_str("</div>");
}

/// A row's picture: a raster re-encoded as PNG, or the SVG source itself, which
/// the page scales. `icon_box` is the box the line asked for, in the page's own
/// pixels: a plugin writes the size it wants on screen, and the page draws it
/// there at any device scale.
fn push_picture(
    picture: &Picture,
    paint: &crate::present::SymbolPaint,
    scale: f32,
    html: &mut String,
) {
    match picture {
        Picture::Raster {
            image, icon_box, ..
        } => {
            let uri = crate::icons::cache::PictureCache::shared()
                .get_uri(&crate::icons::Image::Raster(image.clone()));
            if uri.is_empty() {
                return;
            }
            match icon_box {
                Some((width, height)) => html.push_str(&format!(
                    "<img class=\"icon\" src=\"{uri}\" style=\"width:{}px;height:{}px\">",
                    number(*width as f32),
                    number(*height as f32)
                )),
                None => html.push_str(&format!("<img class=\"icon\" src=\"{uri}\">")),
            }
        }
        Picture::Svg { source, size } => {
            let uri =
                crate::icons::cache::PictureCache::shared().get_uri(&crate::icons::Image::Svg {
                    source: source.clone(),
                    size: *size,
                });
            if uri.is_empty() {
                return;
            }
            // The document says its own size, so the page draws it at that size
            // whatever the device scale is.
            html.push_str(&format!(
                "<img class=\"icon\" src=\"{uri}\" style=\"width:{}px;height:{}px\">",
                number(size.0 as f32),
                number(size.1 as f32)
            ));
        }
        Picture::Symbol {
            name,
            filled,
            colour,
        } => {
            let colour = colour.clone().unwrap_or_else(|| "var(--fg)".to_string());
            push_symbol(name, *filled, &colour, paint, 18.0 * scale, html);
        }
    }
}

/// The row's text: spans when the line carried any, else the escaped label.
fn push_label(
    text: &RowText,
    paint: &crate::present::SymbolPaint,
    theme: Theme,
    scale: f32,
    html: &mut String,
) {
    html.push_str("<span class=\"text\">");
    if text.spans.is_empty() {
        html.push_str(&escape(&text.label));
    } else {
        spans(text, paint, theme, scale, html);
    }
    html.push_str("</span>");
}

fn push_extras(view: &RowView, html: &mut String) {
    if let Some(badge) = &view.badge {
        html.push_str(&format!("<span class=\"badge\">{}</span>", escape(badge)));
    }
    if let Some(accelerator) = &view.accelerator {
        html.push_str(&format!(
            "<span class=\"shortcut\">{}</span>",
            escape(&accelerator.display)
        ));
    }
}

fn spans(
    text: &RowText,
    paint: &crate::present::SymbolPaint,
    theme: Theme,
    scale: f32,
    html: &mut String,
) {
    let mut symbol_index = 0;
    for span in &text.spans {
        match span {
            Span::Text {
                text,
                color,
                bold,
                italic,
                underline,
                code,
            } => {
                let mut declarations = String::new();
                if let Some(color) = color.as_deref().and_then(|value| theme_value(value, theme)) {
                    declarations.push_str(&format!("color:{};", escape(&color)));
                }
                if *bold {
                    declarations.push_str("font-weight:bold;");
                }
                if *italic {
                    declarations.push_str("font-style:italic;");
                }
                if *underline {
                    declarations.push_str("text-decoration:underline;");
                }
                if *code {
                    declarations.push_str("font-family:monospace;");
                }
                if declarations.is_empty() {
                    html.push_str(&escape(text));
                } else {
                    html.push_str(&format!(
                        "<span style=\"{}\">{}</span>",
                        declarations.trim_end_matches(';'),
                        escape(text)
                    ));
                }
            }
            Span::Symbol { name, filled } => {
                let colour = text
                    .inline_colours
                    .get(symbol_index)
                    .and_then(|value| value.as_deref())
                    .and_then(|value| theme_value(value, theme))
                    .unwrap_or_else(|| "var(--fg)".to_string());
                symbol_index += 1;
                push_symbol(name, *filled, &colour, paint, 18.0 * scale, html);
            }
        }
    }
}

/// A symbol as a CSS mask over a solid colour or a gradient: the rasterised
/// glyph is white, so the background decides how it appears.
///
/// `sfconfig` turns the paint into a gradient, `sfvalue` fills only part of the
/// glyph, and `sfconfig`'s `scale` resizes the box. Every glyph on a row is
/// painted with the row's [`SymbolPaint`](crate::present::SymbolPaint), whether
/// it leads the row or sits inside its text.
fn push_symbol(
    name: &str,
    filled: bool,
    colour: &str,
    paint: &crate::present::SymbolPaint,
    default_px: f32,
    html: &mut String,
) {
    // `sfsize` names the box in pixels, so the glyph is rasterised at that size
    // and the mask is sized in the page's own pixels.
    // Raster and page encoding both come from the process-wide cache: a menu
    // rebuilds on every run completion and every poll, and re-rasterising and
    // re-encoding each glyph per build was pure repeated work.
    let Some(uri) = crate::icons::symbol_image_white(name, filled, paint.px.unwrap_or(default_px))
        .as_ref()
        .map(|image| {
            crate::icons::cache::PictureCache::shared()
                .get_uri(&crate::icons::Image::Raster(image.clone()))
        })
        .filter(|uri| !uri.is_empty())
    else {
        return;
    };
    let mut declarations = String::new();
    let mut size = String::new();
    if let Some(px) = paint.px {
        // `sfsize` is the size the line asks for on screen, so it is the page's
        // pixels and not the device's.
        let edge = number(px);
        size = format!("width:{edge}px;height:{edge}px;");
    } else if let Some(factor) = paint.scale {
        let edge = number(1.23 * factor);
        size = format!("width:{edge}em;height:{edge}em;");
    }
    match paint.palette.len() {
        0 => declarations.push_str(&format!("background-color:{colour};")),
        1 => declarations.push_str(&format!("background-color:{};", paint.palette[0])),
        count => {
            let stops: Vec<String> = paint
                .palette
                .iter()
                .enumerate()
                .map(|(index, colour)| {
                    format!("{colour} {:.0}%", index as f32 * 100.0 / (count - 1) as f32)
                })
                .collect();
            declarations.push_str(&format!(
                "background-image:linear-gradient(180deg,{});",
                stops.join(",")
            ));
        }
    }
    let mask_image = match paint.fill {
        // Two layers: the glyph, and a hard stop that hides the part of it
        // past `sfvalue`.
        Some(value) => format!(
            "url({uri}),linear-gradient(90deg,#000 {}%,transparent {}%)",
            number(value * 100.0),
            number(value * 100.0)
        ),
        None => format!("url({uri})"),
    };
    declarations.push_str(&format!(
        "{size}-webkit-mask-image:{mask_image};mask-image:{mask_image};mask-size:100% 100%"
    ));
    if paint.fill.is_some() {
        declarations.push_str(";-webkit-mask-composite:source-in;mask-composite:intersect");
    }
    html.push_str(&format!(
        "<span class=\"icon\" style=\"{declarations}\"></span>"
    ));
}

/// A CSS number: four decimals at most, and no trailing zeros.
fn number(value: f32) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub(crate) fn png_data_uri(image: &image::RgbaImage) -> Option<String> {
    use base64::Engine;
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgba8(image.clone())
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    ))
}

/// Row-level styling: `color`, `font-family` and `font-size` when the line set
/// them.
fn row_style(view: &RowView, theme: Theme) -> String {
    let mut declarations = String::new();
    if let Some(color) = view
        .colour
        .as_deref()
        .and_then(|value| theme_value(value, theme))
    {
        declarations.push_str(&format!("color:{};", escape(&color)));
    }
    if let Some(font) = view.font.as_deref().and_then(css_font_family) {
        declarations.push_str(&format!("font-family:{};", escape(&font)));
    }
    if let Some(size) = view.size {
        declarations.push_str(&format!("font-size:{size}px;"));
    }
    declarations.trim_end_matches(';').to_string()
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn css(font_px: f32, shadow: bool, opaque: bool) -> String {
    // An opaque menu paints the theme's background on the page itself, so the
    // whole window is one surface; every other menu is a transparent page with
    // the panel as its only opaque part.
    let page_background = if opaque { "var(--bg)" } else { "transparent" };
    let shadow = if shadow {
        "box-shadow:0 1.08em 2.9em rgba(0,0,0,.5);"
    } else {
        ""
    };
    // The page is transparent: the panel is the only opaque part, so the rest
    // of the screen keeps showing what is behind it. Every metric is in `em`
    // around the desktop's own font size, so one setting (the user's) decides
    // how large the whole menu is at any resolution and scale.
    format!(
        ":root{{--fg:#fff;--bg:#1e1e1e;--accent:#3b82f6;--muted:rgba(255,255,255,.6);\
         --edge:rgba(255,255,255,.18)}}\
         body.trayscripter-light{{--fg:#000;--bg:#f5f5f5;--muted:rgba(0,0,0,.6);\
         --edge:rgba(0,0,0,.18)}}\
         html,body{{margin:0;padding:0;width:100%;height:100%;background:{page_background};\
         overflow:hidden;user-select:none}}\
         body{{font:{font_px}px/1.4 system-ui;color:var(--fg)}}\
         /* The surface and its shadow live on a `.shade` behind the panel, not
            on the panel itself: WebKit's `box-shadow` on a rounded box leaves a
            thin line where the blur is cut, and `filter: drop-shadow` is its
            fix — but a filter on the panel would make it the containing block
            of the submenu panels nested in it, which are `position: fixed`.
            The shade has no children, so the filter is safe there. The panel is
            rows only, and its overflow keeps them inside the rounded corners. */
         .panel{{position:fixed;min-width:15em;max-width:43em;background:var(--bg);\
         border-radius:.54em;padding:.3em 0;max-height:calc(100vh - .62em);\
         overflow-y:auto;overscroll-behavior:contain}}\
         .panel[hidden],.shade[hidden]{{display:none}}\
         /* The surface is a plain element of its own: no `overflow`, no
            scrolling, no filter. It carries the theme hairline and the shadow,
            and the panel above it is rows only — a shadow on the scrolling
            panel, or behind a filter, is what WebKit rendered with a thin
            rounded line where the blur met its bound. */
         .shade{{position:fixed;pointer-events:none}}\
         .shade>.surface{{position:absolute;box-sizing:border-box;\
         border:1px solid var(--edge);border-radius:.54em;background:var(--bg);{shadow}}}\
         .row{{display:flex;align-items:center;gap:.62em;min-height:2.15em;\
         padding:0 .77em;white-space:nowrap;cursor:default}}\
         .row.open{{background:var(--accent);color:#fff}}\
         /* One highlight, and only from the input method that was used last:\
            a keyboard row and a hovered row lit at the same time read as two\
            selections. `body.kbd` is set by a navigation key and cleared by a\
            real pointer move. */\
         body.kbd .row:focus{{background:var(--accent);color:#fff;outline:none}}\
         body:not(.kbd) .row:hover{{background:var(--accent);color:#fff}}\
         .row.disabled{{opacity:.45}}\
         body:not(.kbd) .row.disabled:hover{{background:none;color:var(--fg)}}\
         .row[hidden]{{display:none}}\
         .row.alt{{display:none}}\
         body.option .row.alt{{display:flex}}\
         .folded{{margin-left:1.08em}}\
         .folded[hidden]{{display:none}}\
         .check{{width:1.23em;flex:none;display:flex;align-items:center}}\
         .icon{{width:1.23em;height:1.23em;flex:none;display:inline-block}}\
         .row .text{{overflow:hidden;text-overflow:ellipsis;flex:1;min-width:0}}\
         .badge{{margin-left:auto;padding:0 .46em;border-radius:.62em;\
         background:var(--accent);color:#fff;font-size:.85em}}\
         body:not(.kbd) .row:hover .badge,.row.open .badge{{background:#fff;color:var(--accent)}}\
         .shortcut{{margin-left:auto;opacity:.6;font-size:.85em}}\
         .arrow{{display:inline-block;opacity:.55;font-size:.85em;margin-left:.3em}}\
         .arrow::before{{content:'\\25B8'}}\
         .row.open .arrow::before{{content:'\\25BE'}}\
         .sep{{height:1px;margin:.3em .62em;background:rgba(127,127,127,.35)}}"
    )
}

/// The menu page script.
///
/// Panels are nested inside their parent row, so a chain is one subtree: the
/// pointer moving from a row into its panel never leaves the menu, and there is
/// no cross-window event to lose. Positioning is done here, where the rendered
/// size is known.
/// The navigation helpers, exactly as `tests/page/nav.test.mjs` imports them.
fn navigation() -> String {
    include_str!("../../assets/menu/nav.mjs").replace("export ", "")
}

fn script(damage: bool) -> String {
    let mut base = "const post=(m)=>{location.href='trayscripter://message/'+\
     encodeURIComponent(JSON.stringify(m));};\
     const root=document.getElementById('menu');\
     const MARGIN=4,GAP=0;\
     let hoverTimer=null;\
     const unmark=(panel)=>{const row=panel.previousElementSibling;\
     if(row&&row.classList)row.classList.remove('open');};\
     /* The surface and its shadow are drawn by a `.shade` behind each panel,
        because a filter on the panel itself would become the containing block
        of the submenu panels nested in it. A shade follows its panel's box. */\
     const shadeOf=(panel)=>document.getElementById(panel.id+'-shade');\
     const syncShade=(panel)=>{const shade=shadeOf(panel);if(!shade)return;\
     if(panel.hidden){shade.hidden=true;return;}\
     shade.hidden=false;\
     /* The shadow reaches ~4em; the surface sits that far inside the shade so\
        the engine's filter region is never in the shadow's way. */\
     const pad=80,r=panel.getBoundingClientRect();\
     shade.style.left=(r.left-pad)+'px';shade.style.top=(r.top-pad)+'px';\
     shade.style.width=(r.width+2*pad)+'px';shade.style.height=(r.height+2*pad)+'px';\
     const surface=shade.firstElementChild;\
     if(surface){surface.style.left=pad+'px';surface.style.top=pad+'px';\
     surface.style.width=r.width+'px';surface.style.height=r.height+'px';}};\
     const hide=(panel)=>{if(!panel)return;\
     panel.querySelectorAll('.panel').forEach((child)=>{if(!child.hidden)hide(child);});\
     panel.hidden=true;syncShade(panel);unmark(panel);};\
     const closeBelow=(level)=>{if(!level)return;\
     level.querySelectorAll(':scope > .panel').forEach((child)=>{if(!child.hidden)hide(child);});};\
     const placeRoot=()=>{const a=root.dataset.anchor;\
     const x=parseFloat(root.dataset.x)||0,y=parseFloat(root.dataset.y)||0;\
     if(!a){root.style.left='0px';root.style.top='0px';syncShade(root);return;}\
     let left,top;\
     if(a==='tray'){const w=parseFloat(root.dataset.w)||0,h=parseFloat(root.dataset.h)||0;\
     left=x+w/2-root.offsetWidth/2;\
     top=(y+h+root.offsetHeight<=innerHeight-MARGIN)?y+h-GAP:y-root.offsetHeight+GAP;}\
     else{left=x;top=y;}\
     root.style.left=Math.max(MARGIN,Math.min(left,innerWidth-root.offsetWidth-MARGIN))+'px';\
     root.style.top=Math.max(MARGIN,Math.min(top,innerHeight-root.offsetHeight-MARGIN))+'px';\
     syncShade(root);};\
     const placePanel=(row,panel)=>{panel.hidden=false;panel.style.visibility='hidden';\
     panel.style.left='0px';panel.style.top='0px';syncShade(panel);\
     const r=row.getBoundingClientRect();let left=r.right+GAP;\
     if(left+panel.offsetWidth>innerWidth-MARGIN){left=r.left-panel.offsetWidth-GAP;}\
     const top=Math.max(MARGIN,Math.min(r.top,innerHeight-panel.offsetHeight-MARGIN));\
     panel.style.left=Math.max(MARGIN,Math.min(left,innerWidth-panel.offsetWidth-MARGIN))+'px';\
     panel.style.top=top+'px';panel.style.visibility='';syncShade(panel);};\
     const openAt=(row)=>{if(row.classList.contains('disabled'))return;\
     const panel=document.getElementById(row.dataset.panel);if(!panel)return;\
     if(!panel.hidden)return;\
     row.parentElement.querySelectorAll(':scope > .row.sub').forEach((sibling)=>{if(sibling!==row){\
     const other=document.getElementById(sibling.dataset.panel);if(other)hide(other);}});\
     placePanel(row,panel);row.classList.add('open');};\
     /* A live update replaces the rows; an open submenu is part of what the
        reader is looking at, so it is reopened after the replacement. */\
     window.trayscripterSetRows=(html)=>{const open=[...document.querySelectorAll('.panel')]\
     .filter((panel)=>panel!==root&&!panel.hidden).map((panel)=>panel.id);\
     /* The rows are replaced wholesale, so the row that had the keyboard is\
        remembered by its id and focused again afterwards: a refresh every few\
        seconds must not throw the reader back to the first row. */\
     const focused=document.activeElement&&document.activeElement.closest?\
     document.activeElement.closest('.row'):null;\
     const key=focused?(focused.dataset.id||focused.dataset.panel||''):'';\
     root.innerHTML=html;\
     open.forEach((id)=>{const panel=document.getElementById(id);\
     const row=panel&&panel.previousElementSibling;\
     if(panel&&row){placePanel(row,panel);row.classList.add('open');}});\
     if(key){const back=root.querySelector('[data-id=\"'+key+'\"]')\
     ||root.querySelector('[data-panel=\"'+key+'\"]');\
     if(back){back.tabIndex=0;back.focus({preventScroll:true});}}\
     placeRoot();};\
     const toggleFold=(row)=>{const block=document.getElementById(row.dataset.fold);\
     if(!block)return;block.hidden=!block.hidden;\
     row.classList.toggle('open',!block.hidden);syncShade(root);};\
     /* Option-held rows: the alternate row replaces the one above it. */\
     const optionMode=(on)=>{document.body.classList.toggle('option',on);\
     root.querySelectorAll('.row.alt').forEach((alt)=>{const previous=alt.previousElementSibling;\
     if(previous&&previous.classList&&previous.classList.contains('row'))previous.hidden=on;});\
     syncShade(root);};\
     document.addEventListener('keydown',(e)=>{if(e.key==='Alt'){e.preventDefault();optionMode(true);}});\
     document.addEventListener('keyup',(e)=>{if(e.key==='Alt')optionMode(false);});\
     window.addEventListener('blur',()=>optionMode(false));\
     /* Keyboard navigation. Focus moves between the rows a panel can reach,
        and the row holding focus is the one Enter activates: the tab order
        never enters a panel, so the arrows are the only way in. */\
     const NAV_KEYS=['ArrowDown','ArrowUp','Home','End','ArrowRight','ArrowLeft','Enter',' ','Escape','Tab'];\
     document.body.classList.add('kbd');\
     const focusRow=(row)=>{if(!row)return;\
     root.querySelectorAll('.row[tabindex=\"0\"]').forEach((other)=>{if(other!==row)other.tabIndex=-1;});\
     row.tabIndex=0;row.focus({preventScroll:true});};\
     const focusedRow=()=>document.activeElement&&document.activeElement.closest?\
     document.activeElement.closest('.row'):null;\
     const panelOf=(row)=>row?row.parentElement:null;\
     const openFor=(row)=>{if(row.classList.contains('fold')){toggleFold(row);return;}\
     if(row.dataset.panel&&!row.classList.contains('disabled'))openAt(row);};\
     /* The panel a row opens is its next sibling. */\
     const panelBelongingTo=(row)=>{const next=row?row.nextElementSibling:null;\
     return next&&next.classList&&(next.classList.contains('panel')\
     ||next.classList.contains('folded'))?next:null;};\
     document.addEventListener('keydown',(e)=>{if(!NAV_KEYS.includes(e.key))return;\
     document.body.classList.add('kbd');\
     if(e.key==='Escape'||e.key==='Tab'){e.preventDefault();post({close:true});return;}\
     const current=focusedRow();\
     const panel=(current&&panelOf(current))||root;\
     if(e.key==='ArrowDown'){e.preventDefault();focusRow(nextRow(panel,current,1));return;}\
     if(e.key==='ArrowUp'){e.preventDefault();focusRow(nextRow(panel,current,-1));return;}\
     if(e.key==='Home'){e.preventDefault();focusRow(firstRow(panel));return;}\
     if(e.key==='End'){e.preventDefault();focusRow(lastRow(panel));return;}\
     if(e.key==='ArrowRight'){e.preventDefault();if(!current)return;\
     openFor(current);const opened=panelBelongingTo(current);\
     if(opened)setTimeout(()=>focusRow(firstRow(opened)),0);return;}\
     if(e.key==='ArrowLeft'){e.preventDefault();\
     if(panel!==root){hide(panel);const owner=parentRow(panel);focusRow(owner);}return;}\
     if(e.key==='Enter'||e.key===' '){e.preventDefault();\
     if(!current)return;\
     if(current.dataset.panel||current.classList.contains('fold')){openFor(current);return;}\
     if(current.classList.contains('sub')){openAt(current);return;}\
     if(current.dataset.id){post({activate:current.getAttribute('data-id')});return;}\
     current.click();}});\
     /* The pointer highlights a row through CSS only: it never takes the\
        keyboard's place. A repaint fires a synthetic `mouseover` for whatever\
        now sits under the pointer, so following it would pull the cursor back\
        to the mouse after every refresh while the reader navigates. */\
     focusRow(firstRow(root));\
     placeRoot();\
     /* Layout can still settle after the script runs (a surface gets its\
        size, fonts finish loading): place again rather than showing an\
        unplaced panel. */\
     [0,50,150,400,900].forEach((t)=>setTimeout(()=>placeRoot(),t));\
     /* A repaint replaces the rows, and the engine then fires a synthetic\
        `mouseover` for whatever now sits under a pointer that has not moved.\
        Acting on it closed the submenu the reader had opened and dropped the\
        keyboard's row. Only a pointer that actually moved counts: a real move\
        always carries new coordinates. */\
     let pointerMoved=false;\
     document.addEventListener('mousemove',()=>{pointerMoved=true;\
     document.body.classList.remove('kbd');},true);\
     document.addEventListener('mouseover',(e)=>{if(!pointerMoved)return;\
     pointerMoved=false;\
     clearTimeout(hoverTimer);\
     const row=e.target.closest('.row');\
     if(!row||!row.closest('.panel'))return;\
     if(row.dataset.panel){if(row.classList.contains('disabled'))return;\
     hoverTimer=setTimeout(()=>openAt(row),150);return;}\
     closeBelow(row.parentElement);});\
     document.documentElement.addEventListener('mouseleave',()=>{clearTimeout(hoverTimer);\
     closeBelow(root);});\
     document.addEventListener('click',(e)=>{clearTimeout(hoverTimer);\
     document.body.classList.remove('kbd');\
     const folded=e.target.closest('.row.fold');\
     if(folded){toggleFold(folded);return;}\
     const sub=e.target.closest('.row.sub');\
     if(sub){openAt(sub);return;}\
     const row=e.target.closest('[data-id]');\
     if(row){post({activate:row.getAttribute('data-id')});return;}\
     if(!e.target.closest('.panel'))post({close:true});});\
     /* A row that carries `key=` answers that chord while the menu is open; the
        native renderer hands it to the toolkit, the page matches it itself. */\
     const chordOf=(e)=>{const parts=[];\
     if(e.shiftKey)parts.push('shift');if(e.ctrlKey)parts.push('ctrl');\
     if(e.altKey)parts.push('alt');if(e.metaKey)parts.push('cmd');\
     const named={' ':'space',enter:'return',tab:'tab',backspace:'backspace',delete:'delete',\
     home:'home',end:'end',pageup:'pageup',pagedown:'pagedown',\
     arrowup:'up',arrowdown:'down',arrowleft:'left',arrowright:'right'};\
     const key=named[(e.key||'').toLowerCase()]||(e.key||'').toLowerCase();\
     if(key.length>1&&!/^f[0-9]{1,2}$/.test(key)&&!Object.values(named).includes(key))return null;\
     parts.push(key);return parts.join('+');};\
     document.addEventListener('keydown',(e)=>{if(e.key==='Escape'){post({close:true});return;}\
     const chord=chordOf(e);if(!chord)return;\
     const row=root.querySelector('[data-key=\"'+chord+'\"]');\
     if(row&&row.dataset.id){e.preventDefault();post({activate:row.dataset.id});}});\
     document.addEventListener('contextmenu',(e)=>e.preventDefault());\
     /* A surface can change size after the page loads (a window going\
        fullscreen, a panel moving): place the menu again when it does. */\
     document.addEventListener('resize',()=>placeRoot());"
        .to_string();
    // The pure navigation helpers, the same file the node test imports.
    base.push_str(&navigation());
    base.push('\n');
    if !damage {
        return base;
    }
    // An X11 window under a compositor is shown from the rectangles the engine
    // damaged, so a hover that repaints two rows hides every row it did not
    // touch. Damage the whole viewport when the hovered row changes — the
    // moment it matters — rather than on a timer.
    base.push_str(
        "let hoveredRow=null;\
         const damageViewport=()=>{let d=document.getElementById('trayscripter-repaint');\
           if(!d){d=document.createElement('div');d.id='trayscripter-repaint';\
             d.style.cssText='position:fixed;left:0;top:0;width:100%;height:100%;\
             pointer-events:none;opacity:0.001';document.body.appendChild(d);}\
           d.style.opacity=d.style.opacity==='0.002'?'0.001':'0.002';};\
         window.trayscripterDamage=damageViewport;\
         document.addEventListener('mouseover',(e)=>{const row=e.target.closest('.row');\
           if(row===hoveredRow)return;hoveredRow=row;damageSoon();},true);\
         document.addEventListener('mousemove',(e)=>{if(e.target.closest('.panel'))damageSoon();},true);\
         document.addEventListener('mouseleave',(e)=>{if(e.target.closest('.row')){\
           hoveredRow=null;damageSoon();}},true);\
         /* A pointer warp can skip a row so fast that only the last position\
            is delivered; scheduling the damage on the next frame coalesces a\
            burst of moves into one full repaint instead of one per event. */\
         let pendingDamage=false;\
         const damageSoon=()=>{if(pendingDamage)return;pendingDamage=true;\
           requestAnimationFrame(()=>{pendingDamage=false;damageViewport();});};",
    );
    base
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::MenuSubmenu;
    use crate::present::{AcceleratorView, SymbolPaint};

    fn plugin() -> Plugin {
        crate::plugin::fixture_plugin("/tmp/p.1m.sh", std::path::Path::new("/tmp"), None)
    }

    /// A row, with its state set the way the presenter sees it.
    fn row(text: &str, enabled: bool) -> RowView {
        let mut view = if enabled {
            RowView::action(text)
        } else {
            RowView::label(text)
        };
        view.enabled = enabled;
        view
    }

    fn entry(id: Option<&str>, text: &str, enabled: bool) -> MenuNode {
        MenuNode::Entry(MenuEntry {
            id: id.map(str::to_string),
            view: row(text, enabled),
        })
    }

    /// The same row after a test has shaped its view.
    fn shaped(
        id: Option<&str>,
        text: &str,
        enabled: bool,
        f: impl FnOnce(&mut RowView),
    ) -> MenuNode {
        let mut view = row(text, enabled);
        f(&mut view);
        MenuNode::Entry(MenuEntry {
            id: id.map(str::to_string),
            view,
        })
    }

    fn submenu(text: &str, children: Vec<MenuNode>) -> MenuNode {
        MenuNode::Submenu(MenuSubmenu {
            id: None,
            view: row(text, true),
            children,
        })
    }

    fn rendered(nodes: &[MenuNode]) -> String {
        body(nodes, Theme::Light, 2.0, false)
    }

    /// The same with `hide_empty_icon_column` on: a panel whose rows have no
    /// tick and no column-sized picture drops the column.
    fn rendered_compact(nodes: &[MenuNode]) -> String {
        body(nodes, Theme::Light, 2.0, true)
    }

    #[test]
    fn text_is_escaped() {
        let html = rendered(&[entry(None, "<b>", false)]);
        assert!(html.contains("&lt;b&gt;"), "{html}");
        assert!(!html.contains("<b>"), "{html}");
    }

    /// The viewport-damaging script is a workaround for X11 compositors; a page
    /// for a Wayland surface must not carry it.
    #[test]
    fn only_the_x11_page_damages_its_whole_viewport() {
        let plugin = plugin();
        let without = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
            1.0,
            false,
            13.0,
            false,
            true,
            false,
        );
        assert!(!without.contains("trayscripter-repaint"), "{without}");
        let with = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
            1.0,
            false,
            13.0,
            true,
            true,
            false,
        );
        assert!(with.contains("trayscripter-repaint"), "{with}");
        // It fires when the hovered row changes, not on a clock.
        assert!(with.contains("mouseover"), "{with}");
        assert!(!with.contains("setInterval"), "{with}");
    }

    #[test]
    fn a_menu_scale_becomes_a_page_zoom() {
        let plugin = plugin();
        let plain = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
            1.0,
            false,
            13.0,
            false,
            true,
            false,
        );
        assert!(!plain.contains("zoom:"), "{plain}");
        let scaled = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
            1.5,
            false,
            13.0,
            false,
            true,
            false,
        );
        assert!(scaled.contains("zoom:1.5"), "{scaled}");
    }

    #[test]
    fn the_page_is_transparent_and_the_panel_is_not() {
        let plugin = plugin();
        let transparent_page = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
            1.0,
            false,
            13.0,
            false,
            true,
            false,
        );
        assert!(
            transparent_page.contains("background:transparent"),
            "{transparent_page}"
        );
        // The root panel is a menu to the keyboard and a screen reader.
        assert!(
            transparent_page.contains("id=\"menu\" role=\"menu\""),
            "{transparent_page}"
        );
        // The same document drawn on a surface that cannot composite the
        // desktop carries the theme background instead.
        let opaque = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
            1.0,
            true,
            13.0,
            false,
            true,
            false,
        );
        assert!(!opaque.contains("background:transparent"), "{opaque}");
        assert!(opaque.contains("background:var(--bg)"), "{opaque}");
        assert!(opaque.contains(".panel{"), "{opaque}");
        // The surface and its shadow are on the shade behind the panel: a
        // filter on the panel would become the containing block of the submenu
        // panels nested in it. `drop-shadow` respects the rounded shape, which
        // `box-shadow` in WebKit does not (it cuts the blur at its extent).
        assert!(
            transparent_page.contains(".shade>.surface{position:absolute;box-sizing:border-box;"),
            "{transparent_page}"
        );
        assert!(
            transparent_page.contains("box-shadow:0 1.08em 2.9em rgba(0,0,0,.5)"),
            "{transparent_page}"
        );
        // `menu_shadow = "off"` (the macOS default through `auto`) leaves the
        // panels with their hairline border only.
        let unshadowed = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
            1.0,
            false,
            13.0,
            false,
            false,
            false,
        );
        assert!(!unshadowed.contains("box-shadow:"), "{unshadowed}");
        assert!(unshadowed.contains("border:1px solid var(--edge)"));
        // The panel scrolls and holds the nested panels: it must not be the
        // element carrying the shadow.
        assert!(
            !transparent_page.contains(".panel{position:fixed;min-width:15em;max-width:43em;background:var(--bg);border-radius:.54em;padding:.3em 0;max-height:calc(100vh - .62em);overflow-y:auto;overscroll-behavior:contain;box-shadow"),
            "{transparent_page}"
        );
        // One shade per panel, the root's included, each holding its surface.
        assert!(
            transparent_page.contains(
                "<div class=\"shade\" id=\"menu-shade\"><div class=\"surface\"></div></div>"
            ),
            "{transparent_page}"
        );
        assert!(
            transparent_page.contains(&format!("<title>{}</title>", plugin.name())),
            "{transparent_page}"
        );
    }

    #[test]
    fn rich_style_reaches_the_markup() {
        let html = rendered(&[shaped(Some("a:1"), "x", true, |view| {
            view.text.spans = vec![Span::Text {
                text: "bold".into(),
                color: None,
                bold: true,
                italic: false,
                underline: false,
                code: false,
            }];
            view.rich = true;
            view.colour = Some("#ff0000".into());
            view.badge = Some("3".into());
            view.size = Some(15.0);
            view.tooltip = Some("why".into());
            view.accelerator = Some(AcceleratorView {
                display: "ctrl+k".into(),
                chord: None,
            });
        })]);
        assert!(html.contains("color:#ff0000"), "{html}");
        assert!(html.contains("font-size:15px"), "{html}");
        assert!(html.contains("class=\"badge\">3<"), "{html}");
        assert!(html.contains("title=\"why\""), "{html}");
        assert!(html.contains("font-weight:bold"), "{html}");
        assert!(html.contains("data-id=\"a:1\""), "{html}");
        assert!(html.contains("class=\"shortcut\">ctrl+k<"), "{html}");
    }

    #[test]
    fn a_colour_that_is_not_a_colour_is_dropped() {
        // Regression: `color` and `sfcolorN` are plugin output and used to be
        // interpolated into a style attribute verbatim, so a quote in the value
        // ended the attribute and injected markup into the menu page.
        let html = rendered(&[shaped(None, "x", false, |view| {
            view.rich = true;
            view.colour = Some("x\"><svg onload=alert(1)>".into());
        })]);
        assert!(!html.contains("<svg"), "{html}");
        assert!(!html.contains("onload"), "{html}");

        // The same for a per-symbol colour.
        let html = rendered(&[shaped(None, "x", false, |view| {
            view.text.spans = vec![Span::Symbol {
                name: "bell".into(),
                filled: false,
            }];
            view.rich = true;
            view.text.inline_colours = vec![Some("1;background:url(https://e/x)".into())];
        })]);
        assert!(!html.contains("background:url"), "{html}");

        // Valid colours survive, in every accepted form.
        for (value, expected) in [
            ("#ff0000", "color:#ff0000"),
            ("#f00", "color:#f00"),
            ("rgb(1, 2, 3)", "color:rgb(1, 2, 3)"),
            ("red", "color:red"),
        ] {
            let value = value.to_string();
            let html = rendered(&[shaped(None, "x", false, move |view| {
                view.rich = true;
                view.colour = Some(value);
            })]);
            assert!(html.contains(expected), "{expected}: {html}");
        }
    }

    #[test]
    fn a_font_that_is_a_css_declaration_is_dropped() {
        // Regression: `font` reached a CSS declaration, so a semicolon let a
        // plugin add its own declarations (including a remote `url`).
        let html = rendered(&[shaped(None, "x", false, |view| {
            view.rich = true;
            view.font = Some("x;background-image:url(https://e/x)".into());
        })]);
        assert!(!html.contains("background-image"), "{html}");

        let html = rendered(&[shaped(None, "x", false, |view| {
            view.rich = true;
            view.font = Some("SF Mono, Menlo".into());
        })]);
        assert!(html.contains("font-family:SF Mono, Menlo"), "{html}");
    }

    #[test]
    fn theme_pairs_pick_the_dark_value() {
        let nodes = [shaped(None, "x", false, |view| {
            view.text.spans = vec![Span::Text {
                text: "x".into(),
                color: Some("#111111,#222222".into()),
                bold: false,
                italic: false,
                underline: false,
                code: false,
            }];
            view.rich = true;
            view.colour = Some("red,blue".into());
        })];
        let dark = body(&nodes, Theme::Dark, 2.0, false);
        assert!(dark.contains("color:blue"), "{dark}");
        assert!(dark.contains("color:#222222"), "{dark}");
        let light = rendered(&nodes);
        assert!(light.contains("color:red"), "{light}");
        assert!(light.contains("color:#111111"), "{light}");
    }

    #[test]
    fn disabled_rows_carry_no_action() {
        let html = rendered(&[entry(Some("a:1"), "x", false)]);
        assert!(!html.contains("data-id"), "{html}");
        assert!(html.contains("row disabled"), "{html}");
    }

    /// A row with a picture: two pixels, encoded like any other raster.
    fn picturing(mut node: MenuNode) -> MenuNode {
        let image = image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 40, 40, 255]));
        if let MenuNode::Entry(entry) = &mut node {
            entry.view.picture = Some(Picture::Raster {
                image,
                icon_box: None,
                template: false,
            });
        }
        node
    }

    fn checking(mut node: MenuNode) -> MenuNode {
        if let MenuNode::Entry(entry) = &mut node {
            entry.view.checked = true;
        }
        node
    }

    /// A plain panel keeps its column by default: the setting that drops it is
    /// off, because the column is what lines a plugin's labels up.
    #[test]
    fn a_panel_keeps_its_column_by_default() {
        let html = rendered(&[
            entry(Some("p:0"), "one", true),
            entry(Some("p:1"), "two", true),
        ]);
        assert_eq!(html.matches("<div class=\"check\"").count(), 2, "{html}");
        assert!(html.contains("<div class=\"check\"></div>"), "{html}");
    }

    /// With `hide_empty_icon_column` on, a panel whose rows have neither a tick
    /// nor a column-sized picture emits no column at all.
    #[test]
    fn a_panel_without_ticks_or_pictures_drops_the_column_when_asked() {
        let html = rendered_compact(&[
            entry(Some("p:0"), "one", true),
            entry(Some("p:1"), "two", true),
        ]);
        assert!(!html.contains("class=\"check\""), "{html}");
    }

    /// A picture is the column's occupant when the row is unchecked: one
    /// leading slot, text right after it.
    #[test]
    fn an_unchecked_row_puts_its_picture_in_the_column() {
        let html = rendered(&[picturing(entry(Some("p:0"), "x", true))]);
        assert!(
            html.contains("class=\"check\"><img class=\"icon\""),
            "{html}"
        );
        assert_eq!(html.matches("<img class=\"icon\"").count(), 1, "{html}");
    }

    /// A picture the line sized with `width=`/`height=` never fills the
    /// one-glyph column: it keeps its own box, after the column when the panel
    /// has one and at the row's edge when the setting drops it.
    #[test]
    fn a_sized_picture_stays_out_of_the_column() {
        let sized = shaped(Some("p:0"), "chart", true, |view| {
            view.picture = Some(Picture::Raster {
                image: image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 40, 40, 255])),
                icon_box: Some((120, 40)),
                template: false,
            });
        });
        let compact = rendered_compact(std::slice::from_ref(&sized));
        assert!(!compact.contains("class=\"check\""), "{compact}");
        assert!(compact.contains("width:120px;height:40px"), "{compact}");

        let with_check = rendered(&[checking(entry(Some("p:1"), "plain", true)), sized]);
        assert!(
            with_check.contains("<div class=\"check\"></div><img class=\"icon\""),
            "{with_check}"
        );
        assert!(
            with_check.contains("width:120px;height:40px"),
            "{with_check}"
        );
    }

    /// A row that is only a picture spans the whole width: no empty column, no
    /// empty label, whichever way the setting is set.
    #[test]
    fn a_picture_only_row_spans_the_width() {
        let sized = shaped(Some("p:0"), "", true, |view| {
            view.picture = Some(Picture::Raster {
                image: image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 40, 40, 255])),
                icon_box: Some((300, 110)),
                template: false,
            });
        });
        let alone = rendered_compact(std::slice::from_ref(&sized));
        assert!(alone.contains("data-id=\"p:0\""), "{alone}");
        assert!(alone.contains("role=\"menuitem\""), "{alone}");
        assert!(alone.contains("<img class=\"icon\""), "{alone}");
        assert!(!alone.contains("class=\"text\""), "no empty label: {alone}");

        // In a panel that keeps its column (a checked sibling), the picture
        // still spans rather than sitting after an empty slot.
        let with_check = rendered(&[checking(entry(Some("p:1"), "plain", true)), sized]);
        let spanning = with_check
            .split("data-id=\"p:0\"")
            .nth(1)
            .expect("the sized row is there");
        assert!(spanning.contains("<img class=\"icon\""), "{with_check}");
    }

    /// A symbol the line enlarged with `sfsize` or `sfconfig` keeps its own size
    /// and stays out of the one-glyph column, like any other sized picture.
    #[test]
    fn an_enlarged_symbol_stays_out_of_the_column() {
        let warm = |px: Option<f32>, scale: Option<f32>| {
            shaped(Some("p:0"), "warm", true, move |view| {
                view.picture = Some(Picture::Symbol {
                    name: "thermometer".into(),
                    filled: false,
                    colour: None,
                });
                view.rich = true;
                view.symbol = SymbolPaint {
                    px,
                    scale,
                    ..SymbolPaint::default()
                };
            })
        };
        let compact = rendered_compact(&[warm(Some(24.0), None)]);
        assert!(!compact.contains("class=\"check\""), "{compact}");

        // With the column present, the enlarged mask sits after it, not in it.
        let wide = rendered(&[shaped(Some("p:1"), "warm", true, |view| {
            view.picture = Some(Picture::Symbol {
                name: "thermometer".into(),
                filled: false,
                colour: None,
            });
            view.symbol.px = Some(24.0);
        })]);
        assert!(
            wide.contains("<div class=\"check\"></div><span class=\"icon\""),
            "{wide}"
        );

        let html = rendered(&[warm(None, Some(1.0))]);
        assert!(
            html.contains("class=\"check\"><span class=\"icon\""),
            "{html}"
        );
    }

    /// A checked row keeps its picture where it always was — after the tick —
    /// so a state column is not asked to show two things at once.
    #[test]
    fn a_checked_row_keeps_its_picture_after_the_column() {
        let html = rendered(&[checking(picturing(entry(Some("p:0"), "x", true)))]);
        assert!(
            html.contains("<div class=\"check\">\u{2713}</div><img class=\"icon\""),
            "{html}"
        );
        assert_eq!(html.matches("<div class=\"check\"").count(), 1, "{html}");
    }

    /// One checked row gives the whole panel a column, so its plain neighbours
    /// line up instead of starting further left.
    #[test]
    fn a_panel_column_aligns_every_row() {
        let html = rendered_compact(&[
            checking(entry(Some("p:0"), "checked", true)),
            entry(Some("p:1"), "plain", true),
        ]);
        assert_eq!(html.matches("<div class=\"check\"").count(), 2, "{html}");
        assert!(html.contains("<div class=\"check\"></div>"), "{html}");
    }

    /// A submenu is a panel of its own: a tick inside it does not indent the
    /// panel that opens it.
    #[test]
    fn a_submenu_decides_its_column_for_itself() {
        let html = rendered_compact(&[
            entry(Some("p:0"), "plain", true),
            submenu("child", vec![checking(entry(Some("p:0.0"), "inner", true))]),
        ]);
        let root = html.split("class=\"panel\"").next().unwrap_or_default();
        assert!(!root.contains("class=\"check\""), "root row: {html}");
        assert_eq!(html.matches("<div class=\"check\"").count(), 1, "{html}");
    }

    /// A folded group draws its children inside the parent panel, so their
    /// ticks belong to that panel's column and the parent's rows align with
    /// them.
    #[test]
    fn a_folded_submenu_shares_its_parents_column() {
        let mut folded = submenu("group", vec![checking(entry(Some("p:0.0"), "inner", true))]);
        if let MenuNode::Submenu(item) = &mut folded {
            item.view.fold = true;
        }
        let html = rendered_compact(&[entry(Some("p:0"), "plain", true), folded]);
        // The plain row, the folded row, and the checked child: the first two
        // slots are empty, which is what "the panel has a column" means.
        assert_eq!(html.matches("<div class=\"check\"").count(), 3, "{html}");
        assert!(html.contains("<div class=\"check\"></div>"), "{html}");
    }

    #[test]
    fn checked_rows_show_the_glyph() {
        let node = checking(entry(Some("a:1"), "x", true));
        assert!(rendered(&[node]).contains('\u{2713}'));
    }

    #[test]
    fn inline_symbols_use_their_own_colour() {
        let html = rendered(&[shaped(None, "a", false, |view| {
            view.text.spans = vec![
                Span::text("a"),
                Span::Symbol {
                    name: "bell".into(),
                    filled: false,
                },
            ];
            view.rich = true;
            view.colour = Some("#00ff00".into());
            view.text.inline_colours = vec![Some("#ff00ff".into())];
        })]);
        assert!(html.contains("background-color:#ff00ff"), "{html}");
        assert!(
            html.contains("mask-image:url(data:image/png;base64,"),
            "{html}"
        );
    }

    /// The page is a menu to assistive technology and to the keyboard: panels
    /// are menus, rows are menu items, separators are separators, and the arrow
    /// keys need a focus target that does not come from the tab order.
    #[test]
    fn the_page_is_a_menu_for_the_keyboard_and_a_screen_reader() {
        let html = rendered(&[
            entry(Some("a:1"), "One", true),
            submenu("Group", vec![entry(Some("a:2"), "Child", true)]),
            entry(None, "Off", false),
        ]);
        assert!(html.contains("role=\"menuitem\" tabindex=\"-1\""), "{html}");
        assert!(
            html.contains("role=\"menuitem\" tabindex=\"-1\" aria-haspopup=\"menu\""),
            "{html}"
        );
        assert!(
            html.contains("role=\"menuitem\" tabindex=\"-1\" aria-disabled=\"true\""),
            "{html}"
        );
        let separators = rendered(&[entry(Some("a:1"), "One", true), MenuNode::Separator]);
        assert!(separators.contains("role=\"separator\""), "{separators}");
    }

    #[test]
    fn a_submenu_is_a_panel_inside_its_row() {
        let nodes = vec![
            submenu("Group", vec![entry(Some("a:2"), "Child", true)]),
            entry(None, "After", false),
        ];
        let html = rendered(&nodes);
        // The row names the panel it opens; the panel is its next sibling, so
        // the whole chain is one subtree.
        assert!(
            html.contains("class=\"row sub\" data-panel=\"panel0\""),
            "{html}"
        );
        assert!(
            html.contains("id=\"panel0\" hidden role=\"menu\""),
            "{html}"
        );
        assert!(html.contains("Child"), "{html}");
        assert!(html.contains("class=\"arrow\"></span>"), "{html}");
        // Nested submenus get their own panel inside the parent panel.
        let nested = rendered(&[submenu(
            "Outer",
            vec![submenu("Inner", vec![entry(Some("a:3"), "Leaf", true)])],
        )]);
        assert!(nested.contains("id=\"panel0\" hidden"), "{nested}");
        assert!(nested.contains("data-panel=\"panel1\""), "{nested}");
        assert!(nested.contains("id=\"panel1\" hidden"), "{nested}");
    }

    /// A refresh replaces every row, so the page has to remember which row had
    /// the keyboard: without it an idle plugin's next frame sends the reader
    /// back to the first row every few seconds.
    #[test]
    fn replacing_the_rows_keeps_the_keyboard_on_its_row() {
        let script = script(false);
        // The id of the focused row, captured before the replacement…
        assert!(
            script.contains("document.activeElement.closest('.row')"),
            "{script}"
        );
        // …and used to focus the same row again afterwards.
        assert!(
            script.contains("back.tabIndex=0;back.focus({preventScroll:true})"),
            "{script}"
        );
    }

    /// Two lit rows read as two selections. The keyboard's row is shown only
    /// while the keyboard is what is being used; the pointer's row only while
    /// the pointer is.
    #[test]
    fn one_input_method_lights_one_row() {
        let style = css(13.0, true, false);
        assert!(style.contains("body.kbd .row:focus"), "{style}");
        assert!(style.contains("body:not(.kbd) .row:hover"), "{style}");
        assert!(
            !style.contains(".row:hover,.row.open,.row:focus"),
            "the unqualified rule lights both methods at once\n{style}"
        );
        let script = script(false);
        // Opens in keyboard mode, so Enter acts on a row the reader can see.
        assert!(
            script.contains("document.body.classList.add('kbd')"),
            "{script}"
        );
        // A real pointer move, and a click, hand the highlight to the pointer.
        assert!(
            script.contains("pointerMoved=true;document.body.classList.remove('kbd')"),
            "{script}"
        );
        assert!(
            script.contains("clearTimeout(hoverTimer);document.body.classList.remove('kbd');"),
            "{script}"
        );
    }

    /// The pointer must not move the keyboard's row. A repaint fires a
    /// synthetic `mouseover` for whatever is under the pointer, so a handler
    /// that focused the hovered row pulled the cursor back to the mouse after
    /// every refresh, while the reader was navigating with the keys.
    #[test]
    fn the_pointer_never_takes_the_keyboard_row() {
        let script = script(false);
        let focus_on_hover = script.contains("document.activeElement.closest('.row')");
        assert!(focus_on_hover, "the restore still reads the focused row");
        // The only `focusRow(` calls are the keyboard's own, the panel open and
        // the first row: none is inside a `mouseover` handler.
        let hover_focus = script
            .split("document.addEventListener('mouseover'")
            .skip(1)
            .any(|rest| {
                rest.split(");")
                    .next()
                    .unwrap_or_default()
                    .contains("focusRow")
            });
        assert!(!hover_focus, "{script}");
    }

    /// A repaint fires `mouseover` for whatever sits under a pointer that has
    /// not moved. Acting on it closed the submenu the reader had opened and
    /// dropped the keyboard's row — the case that survived the first fix on
    /// macOS and Windows, where the popup rewrites its rows in-process.
    #[test]
    fn a_synthetic_mouse_over_is_ignored() {
        let script = script(false);
        assert!(script.contains("let pointerMoved=false"), "{script}");
        assert!(
            script.contains(
                "document.addEventListener('mousemove',()=>{pointerMoved=true;\
                 document.body.classList.remove('kbd');},true)"
            ),
            "{script}"
        );
        assert!(
            script.contains("document.addEventListener('mouseover',(e)=>{if(!pointerMoved)return;"),
            "{script}"
        );
    }

    #[test]
    fn the_script_opens_panels_in_the_page_and_dismisses_on_a_backdrop_click() {
        let script = script(false);
        // Opening is in-page: position from the row's own rect.
        assert!(script.contains("getBoundingClientRect"), "{script}");
        assert!(script.contains("innerWidth"), "{script}");
        // A click outside every panel asks for dismissal; an item activates.
        assert!(script.contains("post({close:true})"), "{script}");
        assert!(script.contains("activate:"), "{script}");
        // The parent row stays marked while its panel is open.
        assert!(script.contains("classList.add('open')"), "{script}");
    }

    #[test]
    fn anchors_are_written_into_the_document() {
        let tray = anchor_attribute(MenuAnchor::Tray {
            x: 10.0,
            y: 0.0,
            width: 20.0,
            height: 22.0,
        });
        assert!(tray.contains("data-anchor=\"tray\""), "{tray}");
        assert!(tray.contains("data-h=\"22\""), "{tray}");
        let click = anchor_attribute(MenuAnchor::Click { x: 5.0, y: 7.5 });
        assert!(click.contains("data-anchor=\"click\""), "{click}");
        assert!(click.contains("data-y=\"7.5\""), "{click}");
    }
}
