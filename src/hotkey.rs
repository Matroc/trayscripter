//! Global `shortcut=` hotkeys.
//!
//! A shortcut is registered with the platform (X11, Carbon, `RegisterHotKey`)
//! and performs the same action as clicking its menu item. Registration is
//! best effort: a chord that is already taken or unsupported is reported once
//! and skipped.

use std::collections::{BTreeMap, BTreeSet};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::GlobalHotKeyManager;

/// Key identity of a shortcut: chords are case-insensitive, unaffected by
/// surrounding spaces, and independent of modifier order and of the
/// `cmd`/`super`/`meta` and `control`/`ctrl` aliases.
pub fn normalize(shortcut: &str) -> String {
    match parse(shortcut) {
        Ok(hotkey) => canonical(&hotkey),
        Err(_) => shortcut.trim().to_ascii_lowercase(),
    }
}

/// Canonical order and names of the modifiers a `key=` chord may carry.
pub const MODIFIERS: [&str; 4] = ["shift", "ctrl", "alt", "cmd"];

/// The canonical name of one written modifier, or `None` when the text is not
/// a modifier this program binds.
///
/// Every presenter reads `key=` through this table: the page chord, the
/// StatusNotifier accelerator and the global hotkey. A second copy of these
/// aliases is how `option` once meant Alt to one presenter and nothing to
/// another.
pub fn modifier(name: &str) -> Option<&'static str> {
    match name.trim().to_ascii_lowercase().as_str() {
        "shift" => Some("shift"),
        "ctrl" | "control" => Some("ctrl"),
        "alt" | "option" => Some("alt"),
        "cmd" | "command" | "super" | "meta" => Some("cmd"),
        _ => None,
    }
}

#[cfg(test)]
mod modifier_tests {
    use super::{accelerator_modifier, modifier, MODIFIERS};

    /// Every spelling the three presenters accepted now resolves to one name.
    #[test]
    fn aliases_resolve_to_the_canonical_names() {
        for (written, canonical) in [
            ("cmd", "cmd"),
            ("command", "cmd"),
            ("super", "cmd"),
            ("meta", "cmd"),
            (" Meta ", "cmd"),
            ("ctrl", "ctrl"),
            ("control", "ctrl"),
            ("alt", "alt"),
            ("option", "alt"),
            ("shift", "shift"),
        ] {
            assert_eq!(modifier(written), Some(canonical), "{written}");
        }
        assert_eq!(modifier("hyper"), None);
        assert_eq!(modifier("k"), None);
        assert_eq!(modifier(""), None);
        assert_eq!(MODIFIERS, ["shift", "ctrl", "alt", "cmd"]);
    }

    /// The host's spelling comes from the same table, so `option` is Alt for
    /// the accelerator too.
    #[test]
    fn the_accelerator_spelling_follows_the_table() {
        assert_eq!(accelerator_modifier("option"), Some("Alt"));
        assert_eq!(accelerator_modifier("super"), Some("Super"));
        assert_eq!(accelerator_modifier("control"), Some("Control"));
        assert_eq!(accelerator_modifier("hyper"), None);
    }
}

/// A canonical modifier in the spelling the StatusNotifier accelerator wants.
pub fn accelerator_modifier(name: &str) -> Option<&'static str> {
    match modifier(name)? {
        "shift" => Some("Shift"),
        "ctrl" => Some("Control"),
        "alt" => Some("Alt"),
        "cmd" => Some("Super"),
        _ => None,
    }
}

/// Rewrite a parsed chord in one fixed spelling, so `ALT+CTRL+T` and
/// `ctrl+alt+t` are the same key.
fn canonical(hotkey: &HotKey) -> String {
    let mut parts = Vec::new();
    for (flag, name) in [
        (Modifiers::SHIFT, "shift"),
        (Modifiers::CONTROL, "ctrl"),
        (Modifiers::ALT, "alt"),
        (Modifiers::META, "cmd"),
    ] {
        if hotkey.mods.contains(flag) {
            parts.push(name.to_string());
        }
    }
    parts.push(key_name(hotkey.key));
    parts.join("+")
}

fn key_name(code: Code) -> String {
    let debug = format!("{code:?}");
    for prefix in ["Key", "Digit"] {
        if let Some(rest) = debug.strip_prefix(prefix) {
            if rest.chars().count() == 1 {
                return rest.to_ascii_lowercase();
            }
        }
    }
    debug.to_ascii_lowercase()
}

/// The key's name as the shortcuts specification writes it (`Return`, `F5`,
/// `a`), or `None` for a key the specification has no name for.
///
/// Chords are our own spelling (`ctrl+alt+t`); the portal wants XKB keysym
/// names, which differ for the named keys (`Enter` is `Return`, arrows are
/// `Left`/`Up`, and `F5` keeps its capital).
pub fn xdg_key_name(code: Code) -> Option<String> {
    let debug = format!("{code:?}");
    let named = match debug.as_str() {
        "Enter" => "Return",
        "Space" => "space",
        "Tab" => "Tab",
        "Escape" => "Escape",
        "Backspace" => "BackSpace",
        "Delete" => "Delete",
        "Insert" => "Insert",
        "Home" => "Home",
        "End" => "End",
        "PageUp" => "Page_Up",
        "PageDown" => "Page_Down",
        "ArrowLeft" => "Left",
        "ArrowRight" => "Right",
        "ArrowUp" => "Up",
        "ArrowDown" => "Down",
        "Minus" => "minus",
        "Equal" => "equal",
        "BracketLeft" => "bracketleft",
        "BracketRight" => "bracketright",
        "Backslash" => "backslash",
        "Semicolon" => "semicolon",
        "Quote" => "apostrophe",
        "Comma" => "comma",
        "Period" => "period",
        "Slash" => "slash",
        "Backquote" => "grave",
        "PrintScreen" => "Print",
        "Pause" => "Pause",
        "CapsLock" => "Caps_Lock",
        "NumLock" => "Num_Lock",
        "ScrollLock" => "Scroll_Lock",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }
    if let Some(rest) = debug.strip_prefix("Key") {
        if rest.chars().count() == 1 {
            return Some(rest.to_ascii_lowercase());
        }
    }
    if let Some(rest) = debug.strip_prefix("Digit") {
        if rest.chars().count() == 1 {
            return Some(rest.to_string());
        }
    }
    if let Some(rest) = debug.strip_prefix('F') {
        if rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty() {
            return Some(debug);
        }
    }
    None
}

pub fn parse(shortcut: &str) -> Result<HotKey, String> {
    shortcut.trim().parse::<HotKey>().map_err(|e| e.to_string())
}

/// What a shortcut does, as the portal describes it to the person binding it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    /// The menu action the chord runs.
    pub action: String,
    /// `"<plugin>: <row>"`, for the binding dialog.
    pub description: String,
}

/// Where the chords are registered.
enum Backend {
    /// The platform's own grab: X11 on Linux, a system call elsewhere. It does
    /// not fire on a Wayland session — only while an X11 window has focus —
    /// which is why a Wayland session takes the portal instead.
    Native {
        manager: GlobalHotKeyManager,
        /// Hotkey id → chord, for dispatching a press.
        ids: BTreeMap<u32, String>,
        /// Chord → parsed hotkey, for unregistering.
        hotkeys: BTreeMap<String, HotKey>,
    },
    /// A Wayland session: the compositor owns the keyboard, so the chords are
    /// asked of it through the desktop portal and the person binding them
    /// decides what they become.
    #[cfg(target_os = "linux")]
    Portal(crate::portal::shortcuts::Bindings),
}

impl crate::platform::seams::HotkeyHost for Registry {
    fn sync(&mut self, wanted: &BTreeMap<String, Shortcut>) {
        Registry::sync(self, wanted);
    }

    fn action_for(&self, id: u32) -> Option<String> {
        Registry::action_for(self, id)
    }

    fn action_for_chord(&self, chord: &str) -> Option<String> {
        Registry::action_for_chord(self, chord)
    }
}

pub struct Registry {
    backend: Backend,
    /// chord → what it does, for both dispatch paths.
    actions: BTreeMap<String, Shortcut>,
    /// Chords that could not be parsed or registered, reported once.
    failed: BTreeSet<String>,
}

impl Registry {
    /// Start registering shortcuts on this platform.
    ///
    /// `notify` receives the chord of every activation on the portal path,
    /// which is the only path a Wayland session can offer.
    #[cfg(not(target_os = "linux"))]
    pub fn new(_notify: impl Fn(&str) + Send + Sync + 'static) -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        Ok(Self {
            backend: Backend::Native {
                manager,
                ids: BTreeMap::new(),
                hotkeys: BTreeMap::new(),
            },
            actions: BTreeMap::new(),
            failed: BTreeSet::new(),
        })
    }

    /// Start registering shortcuts on this platform.
    ///
    /// An X11 session is grabbed directly. A Wayland session cannot be: the
    /// compositor owns the keyboard and delivers keys only to the focused
    /// window, so an X11 grab there never fires. The portal is asked instead,
    /// which means the chords are a request the person can rebind or refuse.
    #[cfg(target_os = "linux")]
    pub fn new(notify: impl Fn(&str) + Send + Sync + 'static) -> Result<Self, String> {
        let display = std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty());
        let wayland = crate::webview::session_is_wayland();
        if wayland || !display {
            // Nothing to grab on a Wayland session; a session with no display
            // at all may still be one, and the portal is the only way to know.
            return Ok(Self {
                backend: Backend::Portal(crate::portal::shortcuts::Bindings::new(notify)),
                actions: BTreeMap::new(),
                failed: BTreeSet::new(),
            });
        }
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        Ok(Self {
            backend: Backend::Native {
                manager,
                ids: BTreeMap::new(),
                hotkeys: BTreeMap::new(),
            },
            actions: BTreeMap::new(),
            failed: BTreeSet::new(),
        })
    }

    /// Reconcile registrations with `chord -> shortcut`.
    pub fn sync(&mut self, wanted: &BTreeMap<String, Shortcut>) {
        self.failed.retain(|shortcut| wanted.contains_key(shortcut));
        self.actions = wanted.clone();
        match &mut self.backend {
            Backend::Native {
                manager,
                ids,
                hotkeys,
            } => {
                let stale: Vec<String> = hotkeys
                    .keys()
                    .filter(|shortcut| !wanted.contains_key(*shortcut))
                    .cloned()
                    .collect();
                for shortcut in stale {
                    if let Some(hotkey) = hotkeys.remove(&shortcut) {
                        if let Err(e) = manager.unregister(hotkey) {
                            log::warn!("cannot unregister global shortcut {shortcut}: {e}");
                        }
                        ids.remove(&hotkey.id);
                    }
                }
                for shortcut in wanted.keys() {
                    if hotkeys.contains_key(shortcut) || self.failed.contains(shortcut) {
                        continue;
                    }
                    let hotkey = match parse(shortcut) {
                        Ok(hotkey) => hotkey,
                        Err(e) => {
                            log::warn!("cannot parse shortcut {shortcut:?}: {e}");
                            self.failed.insert(shortcut.clone());
                            continue;
                        }
                    };
                    match manager.register(hotkey) {
                        Ok(()) => {
                            log::info!("registered global shortcut {shortcut}");
                            ids.insert(hotkey.id, shortcut.clone());
                            hotkeys.insert(shortcut.clone(), hotkey);
                        }
                        Err(e) => {
                            log::warn!("cannot register global shortcut {shortcut}: {e}");
                            self.failed.insert(shortcut.clone());
                        }
                    }
                }
            }
            #[cfg(target_os = "linux")]
            Backend::Portal(bindings) => {
                let wanted: Vec<crate::portal::shortcuts::Wanted> = wanted
                    .iter()
                    .map(|(chord, shortcut)| crate::portal::shortcuts::Wanted {
                        chord: chord.clone(),
                        description: shortcut.description.clone(),
                    })
                    .collect();
                bindings.sync(&wanted);
            }
        }
    }

    /// The action an X11 (or system) hotkey id stands for.
    pub fn action_for(&self, hotkey_id: u32) -> Option<String> {
        #[cfg(target_os = "linux")]
        let ids = match &self.backend {
            Backend::Native { ids, .. } => ids,
            // A portal activation names its chord, not an id.
            Backend::Portal(_) => return None,
        };
        #[cfg(not(target_os = "linux"))]
        let Backend::Native { ids, .. } = &self.backend;
        self.actions
            .get(ids.get(&hotkey_id)?)
            .map(|shortcut| shortcut.action.clone())
    }

    /// The action a portal activation stands for: the portal names the shortcut,
    /// and the name is the chord it was asked for.
    pub fn action_for_chord(&self, chord: &str) -> Option<String> {
        self.actions.get(chord).map(|s| s.action.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(action: &str) -> Shortcut {
        Shortcut {
            action: action.to_string(),
            description: format!("test: {action}"),
        }
    }

    #[test]
    fn a_press_resolves_to_the_action_of_its_registered_chord() {
        let registry = Registry {
            backend: Backend::Native {
                manager: GlobalHotKeyManager::new().expect("manager"),
                ids: BTreeMap::from([(7u32, "ctrl+alt+t".to_string())]),
                hotkeys: BTreeMap::new(),
            },
            actions: BTreeMap::from([("ctrl+alt+t".to_string(), shortcut("abcd:h0"))]),
            failed: BTreeSet::new(),
        };
        assert_eq!(registry.action_for(7), Some("abcd:h0".to_string()));
        assert_eq!(registry.action_for(8), None);
        // The portal names a shortcut by the chord it asked for, so the same
        // table answers both dispatch paths.
        assert_eq!(
            registry.action_for_chord("ctrl+alt+t"),
            Some("abcd:h0".into())
        );
        assert_eq!(registry.action_for_chord("ctrl+alt+y"), None);
    }

    /// The portal wants XKB keysym names, which are not our spelling.
    #[test]
    fn chords_travel_to_the_portal_as_the_specification_writes_them() {
        assert_eq!(
            crate::portal::xdg_trigger("ctrl+alt+t").as_deref(),
            Some("CTRL+ALT+t")
        );
        assert_eq!(
            crate::portal::xdg_trigger("cmd+k").as_deref(),
            Some("LOGO+k")
        );
        assert_eq!(
            crate::portal::xdg_trigger("shift+f5").as_deref(),
            Some("SHIFT+F5")
        );
        assert_eq!(
            crate::portal::xdg_trigger("ctrl+enter").as_deref(),
            Some("CTRL+Return")
        );
        assert_eq!(
            crate::portal::xdg_trigger("alt+left").as_deref(),
            Some("ALT+Left")
        );
        // A key the specification has no name for is left to the person
        // binding it rather than guessed wrong.
        assert_eq!(crate::portal::xdg_trigger("ctrl+add"), None);
    }

    #[test]
    fn chords_parse_with_common_modifier_spellings() {
        for shortcut in ["CMD+OPTION+T", "ctrl+alt+F5", "shift+alt+q", "T"] {
            parse(shortcut).unwrap_or_else(|e| panic!("{shortcut}: {e}"));
        }
    }

    #[test]
    fn malformed_chords_are_rejected() {
        assert!(parse("ctrl+").is_err());
        assert!(parse("hyper+t").is_err());
    }

    #[test]
    fn normalization_ignores_case_and_spaces() {
        assert_eq!(normalize("  CTRL+ALT+T "), "ctrl+alt+t");
    }

    #[test]
    fn equivalent_spellings_share_one_key() {
        for spelling in [
            "ctrl+alt+t",
            "CTRL+ALT+T",
            "ALT+CTRL+T",
            "control+option+T",
            "  ctrl + alt + t  ",
        ] {
            assert_eq!(normalize(spelling), "ctrl+alt+t", "{spelling}");
        }
        assert_eq!(normalize("SUPER+K"), normalize("cmd+k"));
        assert_eq!(normalize("shift+f5"), "shift+f5");
        // An unparsable chord still gets a stable identity.
        assert_eq!(normalize("  Hyper+T"), "hyper+t");
    }
}
