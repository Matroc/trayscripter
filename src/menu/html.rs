//! HTML rendering of a `MenuModel` for the webview menu.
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

/// Full document for a menu: a transparent page, the root panel and the script.
pub fn document(
    plugin: &Plugin,
    nodes: &[MenuNode],
    anchor: MenuAnchor,
    theme: Theme,
    scale: f32,
) -> String {
    let mut html = String::new();
    let mut counter = 0usize;
    render_nodes(nodes, theme, scale, &mut counter, &mut html);
    format!(
        "<html><head><meta charset=\"utf-8\"><title>{}</title><style>{}</style></head>\
         <body class=\"{}\"><div class=\"panel root\" id=\"menu\"{}>{}</div>\
         <script>{}</script></body></html>",
        escape(&plugin.name),
        css(),
        if theme.is_dark() {
            "trayscripter-dark"
        } else {
            "trayscripter-light"
        },
        anchor_attribute(anchor),
        html,
        script(),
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
                *counter += 1;
                html.push_str("<div class=\"row sub");
                if !submenu.enabled {
                    html.push_str(" disabled");
                }
                html.push_str("\" data-panel=\"");
                html.push_str(&id);
                html.push('"');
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
                html.push_str("<div class=\"panel\" id=\"");
                html.push_str(&id);
                html.push_str("\" hidden>");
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
    html.push('"');
    if let Some(id) = &entry.id {
        if entry.enabled {
            html.push_str(&format!(" data-id=\"{}\"", escape(id)));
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
        push_symbol(name, *filled, &colour, scale, html);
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
        html.push_str(&escape(&text.replace("&&", "&")));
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
                push_symbol(name, *filled, &colour, scale, html);
            }
        }
    }
}

/// An inline symbol as a CSS mask over a solid colour: the rasterised glyph is
/// white, so `background-color` decides how it appears.
fn push_symbol(name: &str, filled: bool, colour: &str, scale: f32, html: &mut String) {
    let Some(uri) = crate::icons::symbol_image_white(name, filled, 18.0 * scale)
        .as_ref()
        .and_then(png_data_uri)
    else {
        return;
    };
    html.push_str(&format!(
        "<span class=\"icon\" style=\"background-color:{colour};\
         -webkit-mask-image:url({uri});mask-image:url({uri});mask-size:100% 100%\"></span>"
    ));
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
fn css_font_family(value: &str) -> Option<String> {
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
fn theme_value(value: &str, theme: Theme) -> Option<String> {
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
fn css_color(value: &str) -> Option<String> {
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

fn css() -> String {
    // The page is transparent: the panel is the only opaque part, so the rest
    // of the screen keeps showing what is behind it.
    ":root{--fg:#fff;--bg:#1e1e1e;--accent:#3b82f6;--muted:rgba(255,255,255,.6);\
     --edge:rgba(255,255,255,.28)}\
     body.trayscripter-light{--fg:#000;--bg:#f5f5f5;--muted:rgba(0,0,0,.6);\
     --edge:rgba(0,0,0,.32)}\
     html,body{margin:0;padding:0;width:100%;height:100%;background:transparent;\
     overflow:hidden;user-select:none}\
     body{font:13px/1.4 system-ui;color:var(--fg)}\
     .panel{position:fixed;min-width:200px;max-width:560px;background:var(--bg);\
     border:1px solid var(--edge);border-radius:7px;padding:4px 0;\
     box-shadow:0 14px 38px rgba(0,0,0,.5),0 0 0 1px rgba(0,0,0,.18);\
     max-height:calc(100vh - 8px);overflow-y:auto;overscroll-behavior:contain}\
     .panel[hidden]{display:none}\
     .row{display:flex;align-items:center;gap:8px;min-height:28px;padding:0 10px;\
     white-space:nowrap;cursor:default}\
     .row:hover,.row.open{background:var(--accent);color:#fff}\
     .row.disabled{opacity:.45}\
     .row.disabled:hover{background:none;color:var(--fg)}\
     .check{width:14px;flex:none}\
     .icon{width:16px;height:16px;flex:none;display:inline-block}\
     .row .text{overflow:hidden;text-overflow:ellipsis;flex:1;min-width:0}\
     .badge{margin-left:auto;padding:0 6px;border-radius:8px;background:var(--accent);\
     color:#fff;font-size:11px}\
     .row:hover .badge,.row.open .badge{background:#fff;color:var(--accent)}\
     .shortcut{margin-left:auto;opacity:.6;font-size:11px}\
     .arrow{display:inline-block;opacity:.55;font-size:11px;margin-left:4px}\
     .arrow::before{content:'\\25B8'}\
     .row.open .arrow::before{content:'\\25BE'}\
     .sep{height:1px;margin:4px 8px;background:rgba(127,127,127,.35)}"
        .to_string()
}

/// The menu page script.
///
/// Panels are nested inside their parent row, so a chain is one subtree: the
/// pointer moving from a row into its panel never leaves the menu, and there is
/// no cross-window event to lose. Positioning is done here, where the rendered
/// size is known.
fn script() -> String {
    "const post=(m)=>{location.href='trayscripter://message/'+\
     encodeURIComponent(JSON.stringify(m));};\
     const root=document.getElementById('menu');\
     const MARGIN=4,GAP=0;\
     let hoverTimer=null;\
     const unmark=(panel)=>{const row=panel.previousElementSibling;\
     if(row&&row.classList)row.classList.remove('open');};\
     const hide=(panel)=>{if(!panel)return;\
     panel.querySelectorAll('.panel').forEach((child)=>{if(!child.hidden)hide(child);});\
     panel.hidden=true;unmark(panel);};\
     const closeBelow=(level)=>{if(!level)return;\
     level.querySelectorAll(':scope > .panel').forEach((child)=>{if(!child.hidden)hide(child);});};\
     const placeRoot=()=>{const a=root.dataset.anchor;\
     const x=parseFloat(root.dataset.x)||0,y=parseFloat(root.dataset.y)||0;\
     if(!a){root.style.left='0px';root.style.top='0px';return;}\
     let left,top;\
     if(a==='tray'){const w=parseFloat(root.dataset.w)||0,h=parseFloat(root.dataset.h)||0;\
     left=x+w/2-root.offsetWidth/2;\
     top=(y+h+root.offsetHeight<=innerHeight-MARGIN)?y+h-GAP:y-root.offsetHeight+GAP;}\
     else{left=x;top=y;}\
     root.style.left=Math.max(MARGIN,Math.min(left,innerWidth-root.offsetWidth-MARGIN))+'px';\
     root.style.top=Math.max(MARGIN,Math.min(top,innerHeight-root.offsetHeight-MARGIN))+'px';};\
     const placePanel=(row,panel)=>{panel.hidden=false;panel.style.visibility='hidden';\
     panel.style.left='0px';panel.style.top='0px';\
     const r=row.getBoundingClientRect();let left=r.right+GAP;\
     if(left+panel.offsetWidth>innerWidth-MARGIN){left=r.left-panel.offsetWidth-GAP;}\
     const top=Math.max(MARGIN,Math.min(r.top,innerHeight-panel.offsetHeight-MARGIN));\
     panel.style.left=Math.max(MARGIN,Math.min(left,innerWidth-panel.offsetWidth-MARGIN))+'px';\
     panel.style.top=top+'px';panel.style.visibility='';};\
     const openAt=(row)=>{if(row.classList.contains('disabled'))return;\
     const panel=document.getElementById(row.dataset.panel);if(!panel)return;\
     if(!panel.hidden)return;\
     row.parentElement.querySelectorAll(':scope > .row.sub').forEach((sibling)=>{if(sibling!==row){\
     const other=document.getElementById(sibling.dataset.panel);if(other)hide(other);}});\
     placePanel(row,panel);row.classList.add('open');};\
     placeRoot();\
     document.addEventListener('mouseover',(e)=>{clearTimeout(hoverTimer);\
     const row=e.target.closest('.row');\
     if(!row||!row.closest('.panel'))return;\
     if(row.dataset.panel){if(row.classList.contains('disabled'))return;\
     hoverTimer=setTimeout(()=>openAt(row),150);return;}\
     closeBelow(row.parentElement);});\
     document.documentElement.addEventListener('mouseleave',()=>{clearTimeout(hoverTimer);\
     closeBelow(root);});\
     document.addEventListener('click',(e)=>{clearTimeout(hoverTimer);\
     const sub=e.target.closest('.row.sub');\
     if(sub){openAt(sub);return;}\
     const row=e.target.closest('[data-id]');\
     if(row){post({activate:row.getAttribute('data-id')});return;}\
     if(!e.target.closest('.panel'))post({close:true});});\
     document.addEventListener('keydown',(e)=>{if(e.key==='Escape')post({close:true});});\
     document.addEventListener('contextmenu',(e)=>e.preventDefault());"
        .to_string()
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

    #[test]
    fn the_page_is_transparent_and_the_panel_is_not() {
        let plugin = plugin();
        let document = document(
            &plugin,
            &[],
            MenuAnchor::Click { x: 0.0, y: 0.0 },
            Theme::Light,
            2.0,
        );
        assert!(document.contains("background:transparent"), "{document}");
        assert!(document.contains(".panel{"), "{document}");
        // Panels need a visible edge: stacked menus are otherwise hard to tell
        // apart.
        assert!(
            document.contains("border:1px solid var(--edge)"),
            "{document}"
        );
        assert!(
            document.contains("--edge:rgba(255,255,255,.28)"),
            "{document}"
        );
        assert!(document.contains("--edge:rgba(0,0,0,.32)"), "{document}");
        assert!(
            document.contains(&format!("<title>{}</title>", plugin.name)),
            "{document}"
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
        let script = script();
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
