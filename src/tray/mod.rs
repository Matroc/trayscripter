//! The tray icon of one plugin, and the app's own tray icon.
//!
//! macOS and Windows go through `tray-icon`, which owns an `NSStatusItem` or a
//! `Shell_NotifyIcon` item and lets the app present the menu itself. Linux goes
//! through [`sni`], which owns the `StatusNotifierItem` directly, because the
//! item must declare itself a menu so a left click opens it, and the icon is
//! published in several sizes for the host to choose from.

use std::sync::Arc;

use crate::config::Config;
use crate::model::MenuLine;
use crate::scheduler::PluginState;
use crate::theme::Theme;

pub mod render;

/// The click translation of the engine item, for the event loop that receives
/// the toolkit's events.
#[cfg(not(target_os = "linux"))]
pub(crate) use crate::present::item::trayicon::convert;
#[cfg(target_os = "linux")]
pub mod sni;

/// True where the platform cannot tell us that a menu was clicked before it
/// presents that menu (macOS, Windows): the app then presents menus itself,
/// which is what makes lazy menu updates possible. Linux hosts own
/// presentation, so its menus are installed eagerly.
pub const PRESENT_MENUS_OURSELVES: bool = cfg!(any(target_os = "macos", windows));

/// Which mouse button a tray event reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// Whether the button went down or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonState {
    Up,
    Down,
}

/// A screen rectangle of a tray icon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A click on a tray icon, in the coordinates the platform reports.
#[derive(Debug, Clone, PartialEq)]
pub struct ClickEvent {
    pub id: String,
    pub button: Button,
    pub state: ButtonState,
    pub x: f64,
    pub y: f64,
    pub rect: Option<Rect>,
}

/// What a tray icon reports to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Click(ClickEvent),
    /// The host is about to show the item's menu. Linux-only: its host opens
    /// the menu itself, so this is the moment a click would have happened.
    MenuOpened {
        id: String,
    },
}

/// Sink for tray events, wired to the app's event loop.
pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// Sink for activated menu entries: the action id of the clicked row.
pub type Activate = Arc<dyn Fn(String) + Send + Sync>;

/// A menu as the tray publishes it.
///
/// Linux needs the entries themselves: `ksni` builds the D-Bus menu from them.
/// The other platforms take `muda` widgets, which [`crate::menu::to_native`]
/// builds on the main thread.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, Default)]
pub struct Menu {
    pub entries: Vec<MenuEntrySpec>,
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
pub enum MenuEntrySpec {
    Separator,
    Entry(MenuItemSpec),
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone)]
pub struct MenuItemSpec {
    pub label: String,
    pub enabled: bool,
    pub checked: bool,
    /// `[["Control", "S"]]`, as the StatusNotifier menu spells accelerators.
    pub shortcut: Vec<Vec<String>>,
    /// Present for a submenu row: the entries of the submenu.
    pub children: Option<Vec<MenuEntrySpec>>,
    /// The action id to report when the row is activated; `None` for a row
    /// that only displays something.
    pub id: Option<String>,
}

/// How a plugin's item presents itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Presentation {
    /// One glyph rather than a line of text (see [`compact_items`]). A status
    /// area draws one bitmap anyway, so the Linux item never reads it.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub compact: bool,
    /// Whether the host is given the native menu: false where the webview popup
    /// replaces it, so the host has nothing to show and leaves the click to us.
    pub attach_menu: bool,
}

/// Whether this platform's items are compact: one glyph, no text.
///
/// Windows and Linux give an item a single small bitmap and no label, where a
/// line of text is illegible, so they are always compact. A macOS menu-bar item
/// carries a title beside its icon, where text is legible, so it keeps that
/// unless the configuration asks for compact items.
pub fn compact_items(config: &Config) -> bool {
    !cfg!(target_os = "macos") || config.tray_compact
}

pub fn tooltip(state: &PluginState) -> String {
    if let Some(header) = state.current_header() {
        if let Some(value) = header.params.get("tooltip") {
            if !value.is_empty() {
                return tooltip_text(value);
            }
        }
        // A compact item shows one glyph, so the text of the line behind it has
        // nowhere else to be read. A script that sets its own tooltip knows what
        // it wants that-hover to say, so its text wins.
        let text = header.title.trim();
        if !text.is_empty() {
            return tooltip_text(text);
        }
    }
    if !state.plugin.metadata.title.is_empty() {
        return state.plugin.metadata.title.clone();
    }
    state.plugin.paths.name.clone()
}

/// A tooltip the tray can hold.
///
/// `NOTIFYICONDATAW.szTip` is 128 UTF-16 units and `tray-icon` copies that many
/// and drops the rest without a word, so a longer tooltip is cut here, where the
/// reader gets an ellipsis instead of a sentence that stops in the middle.
fn tooltip_text(text: &str) -> String {
    #[cfg(target_os = "windows")]
    const LIMIT: usize = 127;
    #[cfg(not(target_os = "windows"))]
    const LIMIT: usize = usize::MAX;
    clip_to(text, LIMIT)
}

/// `text` cut to `limit` UTF-16 units, with an ellipsis when it was cut. The
/// ellipsis takes one of those units, so the result never exceeds `limit`.
fn clip_to(text: &str, limit: usize) -> String {
    let room = limit.saturating_sub(1);
    let mut units = 0;
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let size = ch.len_utf16();
        if units + size > room {
            break;
        }
        units += size;
        end = index + ch.len_utf8();
    }
    if end >= text.len() {
        return text.to_string();
    }
    let mut cut = text[..end].to_string();
    cut.push('\u{2026}');
    cut
}

/// The row a plugin's tray item shows: resolved once, at the size the item
/// publishes, so every presenter of this item draws the same picture.
pub(crate) fn row_for(
    line: &MenuLine,
    state: &PluginState,
    theme: Theme,
    scale: f32,
    compact: bool,
) -> crate::present::RowView {
    // A compact item publishes one glyph in a 22-pixel slot; an item with a
    // title draws its picture beside the text in a smaller box.
    let slot = if compact {
        (22.0 * scale).round().max(1.0)
    } else {
        (15.0 * scale).round().max(1.0)
    } as u32;
    crate::present::row(
        line,
        &crate::present::tray_context(
            theme,
            scale,
            Some(state.plugin.working_dir()),
            slot,
            &state.plugin.id,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_output;

    fn state_with(output: &str) -> PluginState {
        let plugin = crate::plugin::fixture_plugin(
            "/tmp/tooltip-test.sh",
            std::path::Path::new("/tmp"),
            None,
        );
        let mut state = PluginState::new(plugin, true);
        state.output = Some(parse_output(output));
        state
    }

    /// A compact item shows one glyph, so the text of the line behind it is what
    /// a hover reads — unless the script says what the hover should say.
    #[test]
    fn the_tooltip_carries_the_line_unless_the_script_sets_one() {
        assert_eq!(tooltip(&state_with("Test\n---\nA")), "Test");
        assert_eq!(
            tooltip(&state_with("Test | tooltip=\"Everything is fine\"\n---\nA")),
            "Everything is fine"
        );
        // An icon-only line has no text to show, so the plugin's name stands in.
        assert_eq!(tooltip(&state_with(":gear:\n---\nA")), "tooltip-test");
    }

    /// A tooltip is cut where the tray can hold it, with an ellipsis, rather than
    /// mid-sentence by the platform: Windows' field is 128 UTF-16 units.
    #[test]
    fn a_tooltip_is_cut_to_what_the_tray_holds() {
        let long = "x".repeat(400);
        let cut = clip_to(&long, 127);
        assert_eq!(cut.chars().count(), 127, "{cut}");
        assert!(cut.ends_with('\u{2026}'));
        // A wide character is two units, and is never split.
        let wide = clip_to(&"\u{1F680}".repeat(10), 5);
        assert_eq!(wide, "\u{1F680}\u{1F680}\u{2026}");
        assert_eq!(tooltip_text("Test"), "Test");
    }

    /// The platform rule: only macOS has the choice, because only it has a label
    /// beside the icon.
    #[test]
    fn compact_items_follow_the_platform() {
        let plain = Config::default();
        let compact = Config {
            tray_compact: true,
            ..Config::default()
        };
        if cfg!(target_os = "macos") {
            assert!(!compact_items(&plain));
            assert!(compact_items(&compact));
        } else {
            assert!(compact_items(&plain));
            assert!(compact_items(&compact));
        }
    }
}
