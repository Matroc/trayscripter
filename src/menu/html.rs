//! HTML rendering of a `MenuModel` for the rich menu.
//!
//! The menu is one document on one transparent, monitor-sized surface. Every
//! submenu is a panel nested inside its parent, so the pointer never crosses a
//! window boundary: opening, closing, positioning and highlighting happen in
//! this document, and the app only learns about an activated row or a
//! dismissal.

use crate::menu::{EntryStyle, MenuEntry, MenuNode};
use crate::model::Span;
use crate::plugin::Plugin;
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
) -> String {
    let mut html = String::new();
    let mut counter = 0usize;
    render_nodes(nodes, theme, scale, &mut counter, &mut html);
    format!(
        "<html><head><meta charset=\"utf-8\"><title>{}</title><style>{}</style></head>\
         <body class=\"{}\" style=\"{}\"><div class=\"shade\" id=\"menu-shade\">\
         <div class=\"surface\"></div></div>\
         <div class=\"panel root\" id=\"menu\"{}>{}</div>\
         <script>{}</script></body></html>",
        escape(&plugin.name),
        if opaque {
            css(font_px, shadow).replace(
                "html,body{margin:0;padding:0;width:100%;height:100%;background:transparent;",
                "html,body{margin:0;padding:0;width:100%;height:100%;background:var(--bg);",
            )
        } else {
            css(font_px, shadow)
        },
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
pub fn body(nodes: &[MenuNode], theme: Theme, scale: f32) -> String {
    let mut html = String::new();
    let mut counter = 0usize;
    render_nodes(nodes, theme, scale, &mut counter, &mut html);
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

fn render_nodes(
    nodes: &[MenuNode],
    theme: Theme,
    scale: f32,
    counter: &mut usize,
    html: &mut String,
) {
    for node in nodes {
        match node {
            MenuNode::Separator => html.push_str("<div class=\"sep\"></div>"),
            MenuNode::Entry(entry) => entry_html(entry, &entry.style, theme, scale, html),
            MenuNode::Submenu(submenu) => {
                let id = format!("panel{}", *counter);
                let fold = format!("fold{}", *counter);
                *counter += 1;
                if !submenu.style.fold {
                    // Before the row, so the panel's previous sibling stays the
                    // row that owns it, and still painted behind it.
                    html.push_str(&format!(
                        "<div class=\"shade\" id=\"{id}-shade\" hidden>\
                         <div class=\"surface\"></div></div>"
                    ));
                }
                html.push_str("<div class=\"row sub");
                if !submenu.enabled {
                    html.push_str(" disabled");
                }
                if submenu.style.fold {
                    html.push_str(" fold");
                }
                html.push('"');
                if submenu.style.fold {
                    // A folded group expands inside the root panel, so it owns
                    // no panel of its own.
                    html.push_str(&format!(" data-fold=\"{fold}\""));
                } else {
                    html.push_str(&format!(" data-panel=\"{id}\""));
                }
                if let Some(tooltip) = &submenu.style.tooltip {
                    html.push_str(&format!(" title=\"{}\"", escape(tooltip)));
                }
                let style = row_style(&submenu.style, theme);
                if !style.is_empty() {
                    html.push_str(&format!(" style=\"{style}\""));
                }
                html.push('>');
                html.push_str("<div class=\"check\"></div>");
                if let Some(image) = &submenu.icon {
                    push_icon(image, html);
                }
                push_label(&submenu.text, &submenu.style, theme, scale, html);
                html.push_str("<span class=\"arrow\"></span>");
                push_extras(&submenu.style, html);
                html.push_str("</div>");
                // The panel is the row's next sibling, so a whole chain is one
                // subtree and `previousElementSibling` finds the row that owns
                // a panel.
                let (class, target) = if submenu.style.fold {
                    ("folded", fold.as_str())
                } else {
                    ("panel", id.as_str())
                };
                html.push_str(&format!("<div class=\"{class}\" id=\"{target}\" hidden>"));
                render_nodes(&submenu.children, theme, scale, counter, html);
                html.push_str("</div>");
            }
        }
    }
}

fn entry_html(entry: &MenuEntry, style: &EntryStyle, theme: Theme, scale: f32, html: &mut String) {
    html.push_str("<div class=\"row");
    if !entry.enabled {
        html.push_str(" disabled");
    }
    if style.alternate {
        html.push_str(" alt");
    }
    html.push('"');
    if let Some(id) = &entry.id {
        if entry.enabled {
            html.push_str(&format!(" data-id=\"{}\"", escape(id)));
            if let Some(chord) = &style.shortcut_chord {
                html.push_str(&format!(" data-key=\"{}\"", escape(chord)));
            }
        }
    }
    if let Some(tooltip) = &style.tooltip {
        html.push_str(&format!(" title=\"{}\"", escape(tooltip)));
    }
    let style_attribute = row_style(style, theme);
    if !style_attribute.is_empty() {
        html.push_str(&format!(" style=\"{style_attribute}\""));
    }
    html.push('>');
    html.push_str(&format!(
        "<div class=\"check\">{}</div>",
        if entry.checked { "\u{2713}" } else { "" }
    ));
    push_row_icon(entry, style, theme, scale, html);
    push_label(&entry.text, style, theme, scale, html);
    push_extras(style, html);
    html.push_str("</div>");
}

fn push_icon(image: &image::RgbaImage, html: &mut String) {
    if let Some(uri) = png_data_uri(image) {
        html.push_str(&format!("<img class=\"icon\" src=\"{uri}\">"));
    }
}

/// The leading icon of a row: a mask span when the line named a symbol, so
/// `sfcolor` can tint it, else the rasterised image.
fn push_row_icon(
    entry: &MenuEntry,
    style: &EntryStyle,
    theme: Theme,
    scale: f32,
    html: &mut String,
) {
    if let Some((name, filled)) = &style.symbol {
        let colour = style
            .sfcolor
            .as_deref()
            .and_then(|value| theme_value(value, theme))
            .unwrap_or_else(|| "var(--fg)".to_string());
        push_symbol(name, *filled, style, &colour, scale, html);
        return;
    }
    if let Some(image) = &entry.icon {
        push_icon(image, html);
    }
}

/// The row's text: spans when the line carried any, else the escaped label.
fn push_label(text: &str, style: &EntryStyle, theme: Theme, scale: f32, html: &mut String) {
    html.push_str("<span class=\"text\">");
    if style.spans.is_empty() {
        html.push_str(&escape(text));
    } else {
        spans(&style.spans, style, theme, scale, html);
    }
    html.push_str("</span>");
}

fn push_extras(style: &EntryStyle, html: &mut String) {
    if let Some(badge) = &style.badge {
        html.push_str(&format!("<span class=\"badge\">{}</span>", escape(badge)));
    }
    if let Some(shortcut) = &style.shortcut {
        html.push_str(&format!(
            "<span class=\"shortcut\">{}</span>",
            escape(shortcut)
        ));
    }
}

fn spans(spans: &[Span], style: &EntryStyle, theme: Theme, scale: f32, html: &mut String) {
    let mut symbol_index = 0;
    for span in spans {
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
                let colour = style
                    .sfcolor_inline
                    .get(symbol_index)
                    .and_then(|value| value.as_deref())
                    .or(style.sfcolor.as_deref())
                    .or(style.color.as_deref())
                    .and_then(|value| theme_value(value, theme))
                    .unwrap_or_else(|| "var(--fg)".to_string());
                symbol_index += 1;
                push_symbol(name, *filled, style, &colour, scale, html);
            }
        }
    }
}

/// An inline symbol as a CSS mask over a solid colour or a gradient: the
/// rasterised glyph is white, so the background decides how it appears.
///
/// `sfconfig` turns the paint into a gradient, `sfvalue` fills only part of the
/// glyph, and `sfconfig`'s `scale` resizes the box.
fn push_symbol(
    name: &str,
    filled: bool,
    style: &EntryStyle,
    colour: &str,
    scale: f32,
    html: &mut String,
) {
    let Some(uri) = crate::icons::symbol_image_white(name, filled, 18.0 * scale)
        .as_ref()
        .and_then(png_data_uri)
    else {
        return;
    };
    let mut declarations = String::new();
    let mut size = String::new();
    if let Some(factor) = style.symbol_scale {
        let edge = number(1.23 * factor);
        size = format!("width:{edge}em;height:{edge}em;");
    }
    match style.symbol_palette.len() {
        0 => declarations.push_str(&format!("background-color:{colour};")),
        1 => declarations.push_str(&format!("background-color:{};", style.symbol_palette[0])),
        count => {
            let stops: Vec<String> = style
                .symbol_palette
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
    let mask_image = match style.symbol_variable {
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
    if style.symbol_variable.is_some() {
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

fn png_data_uri(image: &image::RgbaImage) -> Option<String> {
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
fn row_style(style: &EntryStyle, theme: Theme) -> String {
    let mut declarations = String::new();
    if let Some(color) = style
        .color
        .as_deref()
        .and_then(|value| theme_value(value, theme))
    {
        declarations.push_str(&format!("color:{};", escape(&color)));
    }
    if let Some(font) = style.font.as_deref().and_then(css_font_family) {
        declarations.push_str(&format!("font-family:{};", escape(&font)));
    }
    if let Some(size) = style.size {
        declarations.push_str(&format!("font-size:{size}px;"));
    }
    declarations.trim_end_matches(';').to_string()
}

/// A font family list: names, spaces and commas. A CSS declaration needs `;`
/// and `url(` to escape its slot, and neither can appear here.
pub(crate) fn css_font_family(value: &str) -> Option<String> {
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
pub(crate) fn theme_value(value: &str, theme: Theme) -> Option<String> {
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

/// A CSS colour a plugin may set: a hex literal, an `rgb`/`rgba`/`hsl`
/// function over digits, or a named colour. Colours come from plugin output, so
/// the grammar is what a colour needs and nothing more — no quotes, semicolons
/// or braces can reach the attribute, and an unknown name is dropped by CSS
/// itself.
pub(crate) fn css_color(value: &str) -> Option<String> {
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
    let valid = value.chars().all(|c| c.is_ascii_alphabetic());
    valid.then(|| value.to_string())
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

fn css(font_px: f32, shadow: bool) -> String {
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
         html,body{{margin:0;padding:0;width:100%;height:100%;background:transparent;\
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
         .row:hover,.row.open{{background:var(--accent);color:#fff}}\
         .row.disabled{{opacity:.45}}\
         .row.disabled:hover{{background:none;color:var(--fg)}}\
         .row[hidden]{{display:none}}\
         .row.alt{{display:none}}\
         body.option .row.alt{{display:flex}}\
         .folded{{margin-left:1.08em}}\
         .folded[hidden]{{display:none}}\
         .check{{width:1.08em;flex:none}}\
         .icon{{width:1.23em;height:1.23em;flex:none;display:inline-block}}\
         .row .text{{overflow:hidden;text-overflow:ellipsis;flex:1;min-width:0}}\
         .badge{{margin-left:auto;padding:0 .46em;border-radius:.62em;\
         background:var(--accent);color:#fff;font-size:.85em}}\
         .row:hover .badge,.row.open .badge{{background:#fff;color:var(--accent)}}\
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
     root.innerHTML=html;\
     open.forEach((id)=>{const panel=document.getElementById(id);\
     const row=panel&&panel.previousElementSibling;\
     if(panel&&row){placePanel(row,panel);row.classList.add('open');}});\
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
     placeRoot();\
     /* Layout can still settle after the script runs (a surface gets its\
        size, fonts finish loading): place again rather than showing an\
        unplaced panel. */\
     [0,50,150,400,900].forEach((t)=>setTimeout(()=>placeRoot(),t));\
     document.addEventListener('mouseover',(e)=>{clearTimeout(hoverTimer);\
     const row=e.target.closest('.row');\
     if(!row||!row.closest('.panel'))return;\
     if(row.dataset.panel){if(row.classList.contains('disabled'))return;\
     hoverTimer=setTimeout(()=>openAt(row),150);return;}\
     closeBelow(row.parentElement);});\
     document.documentElement.addEventListener('mouseleave',()=>{clearTimeout(hoverTimer);\
     closeBelow(root);});\
     document.addEventListener('click',(e)=>{clearTimeout(hoverTimer);\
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
    use crate::menu::{EntryStyle, MenuSubmenu};

    fn plugin() -> Plugin {
        crate::plugin::fixture_plugin("/tmp/p.1m.sh", std::path::Path::new("/tmp"), None)
    }

    fn entry(id: Option<&str>, text: &str, enabled: bool, style: EntryStyle) -> MenuNode {
        MenuNode::Entry(MenuEntry {
            id: id.map(str::to_string),
            text: text.to_string(),
            enabled,
            checked: false,
            icon: None,
            accelerator: None,
            style,
        })
    }

    fn submenu(text: &str, children: Vec<MenuNode>) -> MenuNode {
        MenuNode::Submenu(MenuSubmenu {
            id: None,
            text: text.to_string(),
            enabled: true,
            icon: None,
            children,
            style: EntryStyle::default(),
        })
    }

    fn rich(spans: Vec<Span>) -> EntryStyle {
        EntryStyle {
            spans,
            rich: true,
            ..EntryStyle::default()
        }
    }

    fn rendered(nodes: &[MenuNode]) -> String {
        body(nodes, Theme::Light, 2.0)
    }

    #[test]
    fn text_is_escaped() {
        let html = rendered(&[entry(None, "<b>", false, EntryStyle::default())]);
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
        );
        assert!(
            transparent_page.contains("background:transparent"),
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
            transparent_page.contains(&format!("<title>{}</title>", plugin.name)),
            "{transparent_page}"
        );
    }

    #[test]
    fn rich_style_reaches_the_markup() {
        let mut style = rich(vec![Span::Text {
            text: "bold".into(),
            color: None,
            bold: true,
            italic: false,
            underline: false,
            code: false,
        }]);
        style.color = Some("#ff0000".into());
        style.badge = Some("3".into());
        style.size = Some(15.0);
        style.tooltip = Some("why".into());
        style.shortcut = Some("ctrl+k".into());
        let html = rendered(&[entry(Some("a:1"), "x", true, style)]);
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
        let style = EntryStyle {
            rich: true,
            color: Some("x\"><svg onload=alert(1)>".into()),
            ..EntryStyle::default()
        };
        let html = rendered(&[entry(None, "x", false, style)]);
        assert!(!html.contains("<svg"), "{html}");
        assert!(!html.contains("onload"), "{html}");

        // The same for a per-symbol colour.
        let mut style = rich(vec![Span::Symbol {
            name: "bell".into(),
            filled: false,
        }]);
        style.sfcolor_inline = vec![Some("1;background:url(https://e/x)".into())];
        let html = rendered(&[entry(None, "x", false, style)]);
        assert!(!html.contains("background:url"), "{html}");

        // Valid colours survive, in every accepted form.
        for (value, expected) in [
            ("#ff0000", "color:#ff0000"),
            ("#f00", "color:#f00"),
            ("rgb(1, 2, 3)", "color:rgb(1, 2, 3)"),
            ("red", "color:red"),
        ] {
            let style = EntryStyle {
                rich: true,
                color: Some(value.into()),
                ..EntryStyle::default()
            };
            let html = rendered(&[entry(None, "x", false, style)]);
            assert!(html.contains(expected), "{value}: {html}");
        }
    }

    #[test]
    fn a_font_that_is_a_css_declaration_is_dropped() {
        // Regression: `font` reached a CSS declaration, so a semicolon let a
        // plugin add its own declarations (including a remote `url`).
        let style = EntryStyle {
            rich: true,
            font: Some("x;background-image:url(https://e/x)".into()),
            ..EntryStyle::default()
        };
        let html = rendered(&[entry(None, "x", false, style)]);
        assert!(!html.contains("background-image"), "{html}");

        let style = EntryStyle {
            rich: true,
            font: Some("SF Mono, Menlo".into()),
            ..EntryStyle::default()
        };
        let html = rendered(&[entry(None, "x", false, style)]);
        assert!(html.contains("font-family:SF Mono, Menlo"), "{html}");
    }

    #[test]
    fn theme_pairs_pick_the_dark_value() {
        let mut style = rich(vec![Span::Text {
            text: "x".into(),
            color: Some("#111111,#222222".into()),
            bold: false,
            italic: false,
            underline: false,
            code: false,
        }]);
        style.color = Some("red,blue".into());
        let nodes = [entry(None, "x", false, style)];
        let dark = body(&nodes, Theme::Dark, 2.0);
        assert!(dark.contains("color:blue"), "{dark}");
        assert!(dark.contains("color:#222222"), "{dark}");
        let light = rendered(&nodes);
        assert!(light.contains("color:red"), "{light}");
        assert!(light.contains("color:#111111"), "{light}");
    }

    #[test]
    fn disabled_rows_carry_no_action() {
        let html = rendered(&[entry(Some("a:1"), "x", false, EntryStyle::default())]);
        assert!(!html.contains("data-id"), "{html}");
        assert!(html.contains("row disabled"), "{html}");
    }

    #[test]
    fn checked_rows_show_the_glyph() {
        let mut node = entry(Some("a:1"), "x", true, EntryStyle::default());
        if let MenuNode::Entry(item) = &mut node {
            item.checked = true;
        }
        assert!(rendered(&[node]).contains('\u{2713}'));
    }

    #[test]
    fn inline_symbols_use_their_own_colour() {
        let mut style = rich(vec![
            Span::text("a"),
            Span::Symbol {
                name: "bell".into(),
                filled: false,
            },
        ]);
        style.color = Some("#00ff00".into());
        style.sfcolor_inline = vec![Some("#ff00ff".into())];
        let html = rendered(&[entry(None, "a", false, style)]);
        assert!(html.contains("background-color:#ff00ff"), "{html}");
        assert!(
            html.contains("mask-image:url(data:image/png;base64,"),
            "{html}"
        );
    }

    #[test]
    fn a_submenu_is_a_panel_inside_its_row() {
        let nodes = vec![
            submenu(
                "Group",
                vec![entry(Some("a:2"), "Child", true, EntryStyle::default())],
            ),
            entry(None, "After", false, EntryStyle::default()),
        ];
        let html = rendered(&nodes);
        // The row names the panel it opens; the panel is its next sibling, so
        // the whole chain is one subtree.
        assert!(
            html.contains("class=\"row sub\" data-panel=\"panel0\""),
            "{html}"
        );
        assert!(
            html.contains("<div class=\"panel\" id=\"panel0\" hidden>"),
            "{html}"
        );
        assert!(html.contains("Child"), "{html}");
        assert!(html.contains("class=\"arrow\"></span>"), "{html}");
        // Nested submenus get their own panel inside the parent panel.
        let nested = rendered(&[submenu(
            "Outer",
            vec![submenu(
                "Inner",
                vec![entry(Some("a:3"), "Leaf", true, EntryStyle::default())],
            )],
        )]);
        assert!(nested.contains("id=\"panel0\" hidden"), "{nested}");
        assert!(nested.contains("data-panel=\"panel1\""), "{nested}");
        assert!(nested.contains("id=\"panel1\" hidden"), "{nested}");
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
