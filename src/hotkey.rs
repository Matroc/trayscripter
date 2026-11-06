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

pub fn parse(shortcut: &str) -> Result<HotKey, String> {
    shortcut.trim().parse::<HotKey>().map_err(|e| e.to_string())
}

pub struct Registry {
    manager: GlobalHotKeyManager,
    /// Hotkey id → shortcut, for dispatching a press.
    ids: BTreeMap<u32, String>,
    /// Shortcut → parsed hotkey, for unregistering.
    hotkeys: BTreeMap<String, HotKey>,
    /// Shortcut → menu action id.
    actions: BTreeMap<String, String>,
    /// Shortcuts that failed to parse or register, reported once.
    failed: BTreeSet<String>,
}

impl Registry {
    pub fn new() -> Result<Self, String> {
        // The Linux backend grabs keys on an X11 root window and reports a
        // successful registration even when that grab can never fire: with no
        // display at all, and on a Wayland session where native clients never
        // route keys to the X server. Both are reported instead of trusted.
        #[cfg(target_os = "linux")]
        {
            if std::env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
                return Err("no X11 display; global shortcuts need X11".to_string());
            }
            let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
                || std::env::var_os("XDG_SESSION_TYPE")
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("wayland"));
            if wayland {
                return Err("Wayland session; global shortcuts need an X11 session".to_string());
            }
        }
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        Ok(Self {
            manager,
            ids: BTreeMap::new(),
            hotkeys: BTreeMap::new(),
            actions: BTreeMap::new(),
            failed: BTreeSet::new(),
        })
    }

    /// Reconcile registrations with `normalized shortcut -> menu action id`.
    pub fn sync(&mut self, wanted: &BTreeMap<String, String>) {
        self.failed.retain(|shortcut| wanted.contains_key(shortcut));

        let stale: Vec<String> = self
            .hotkeys
            .keys()
            .filter(|shortcut| !wanted.contains_key(*shortcut))
            .cloned()
            .collect();
        for shortcut in stale {
            if let Some(hotkey) = self.hotkeys.remove(&shortcut) {
                if let Err(e) = self.manager.unregister(hotkey) {
                    log::warn!("cannot unregister global shortcut {shortcut}: {e}");
                }
                self.ids.remove(&hotkey.id);
            }
            self.actions.remove(&shortcut);
        }

        for (shortcut, action) in wanted {
            self.actions.insert(shortcut.clone(), action.clone());
            if self.hotkeys.contains_key(shortcut) || self.failed.contains(shortcut) {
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
            match self.manager.register(hotkey) {
                Ok(()) => {
                    log::info!("registered global shortcut {shortcut}");
                    self.ids.insert(hotkey.id, shortcut.clone());
                    self.hotkeys.insert(shortcut.clone(), hotkey);
                }
                Err(e) => {
                    log::warn!("cannot register global shortcut {shortcut}: {e}");
                    self.failed.insert(shortcut.clone());
                }
            }
        }
    }

    pub fn action_for(&self, hotkey_id: u32) -> Option<String> {
        self.actions.get(self.ids.get(&hotkey_id)?).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_resolves_to_the_action_of_its_registered_chord() {
        let registry = Registry {
            manager: GlobalHotKeyManager::new().expect("manager"),
            ids: BTreeMap::from([(7u32, "ctrl+alt+t".to_string())]),
            hotkeys: BTreeMap::new(),
            actions: BTreeMap::from([("ctrl+alt+t".to_string(), "abcd:h0".to_string())]),
            failed: BTreeSet::new(),
        };
        assert_eq!(registry.action_for(7), Some("abcd:h0".to_string()));
        assert_eq!(registry.action_for(8), None);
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
