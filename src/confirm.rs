//! The prompt an external `trayscripter://` command must answer.
//!
//! A menu row runs code that is already installed, so it needs no prompt; a URL
//! from a browser, a shortcut or another program installs or runs code this
//! machine has never seen. What the reader must be shown before it runs lives
//! here, so the window and the browser fallback show the same thing.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How long a prompt waits for its answer before a later request may replace
/// it. A prompt nobody answers must not block the scheme for the whole session.
pub const PENDING_TTL: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmationKind {
    Install,
    Ephemeral,
    Variables,
}

/// What the prompt asks about, without the code itself: the window polls for
/// this, and asks for the body only while the prompt is on screen.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmationSummary {
    pub id: u64,
    pub kind: ConfirmationKind,
    /// The file name that will be created (not for `Variables`).
    pub name: String,
    /// The plugin whose run the variables affect (`Variables` only).
    pub plugin: Option<String>,
    /// The http(s) source; `None` when the code came with the link.
    pub source: Option<String>,
    /// A plugin already sits at `name`.
    pub overwrite: bool,
    /// The source is still being fetched; only Cancel is possible.
    pub preparing: bool,
    pub warnings: Vec<String>,
    /// `VAR -> value`, empty unless `kind == Variables`.
    pub variables: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Confirmation {
    pub summary: ConfirmationSummary,
    pub body: String,
}

/// The warnings a reader must see, in this order, for this request.
///
/// Each is a sentence that names what can go wrong, not a label: the prompt is
/// the only chance to say it before the code runs.
pub fn warnings(
    name: &str,
    source: Option<&str>,
    overwrite: bool,
    kind: ConfirmationKind,
) -> Vec<String> {
    let mut warnings = Vec::new();
    if let Some(source) = source {
        if source
            .get(..7)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
            && !crate::url::is_loopback(source)
        {
            warnings.push("This plugin is fetched over plain http, where anyone between you and the server can replace it. Ask whoever gave you the link to serve it over https.".to_string());
        }
    }
    if kind != ConfirmationKind::Variables && source.is_none() {
        warnings.push("The code came with the link. Read it below before installing.".to_string());
    }
    if overwrite {
        warnings.push(format!(
            "A plugin named \"{name}\" is already here and will be replaced."
        ));
    }
    if kind == ConfirmationKind::Ephemeral {
        warnings.push("An ephemeral plugin disappears when trayscripter restarts.".to_string());
    }
    if kind == ConfirmationKind::Variables {
        warnings.push("These variables change what the plugin runs. PATH, LD_PRELOAD or DYLD_INSERT_LIBRARIES can make it run other programs.".to_string());
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::{warnings, ConfirmationKind};
    use ConfirmationKind::{Ephemeral, Install, Variables};

    #[test]
    fn plain_http_outside_loopback_is_warned_about() {
        let plain = "This plugin is fetched over plain http, where anyone between you and the server can replace it. Ask whoever gave you the link to serve it over https.";
        assert_eq!(
            warnings(
                "x.1m.sh",
                Some("http://example.com/x.1m.sh"),
                false,
                Install
            ),
            vec![plain.to_string()]
        );
        assert!(warnings("x.1m.sh", Some("http://127.0.0.1:9/x"), false, Install).is_empty());
        assert!(warnings("x.1m.sh", Some("https://example.com/x"), false, Install).is_empty());
        assert!(warnings("x.1m.sh", Some("HTTP://example.com/x"), false, Install).len() == 1);
    }

    #[test]
    fn inline_content_says_it_came_with_the_link() {
        assert_eq!(
            warnings("x.1m.sh", None, false, Install),
            vec!["The code came with the link. Read it below before installing.".to_string()]
        );
        // Variables carry no code, so there is nothing to read.
        assert!(warnings("x", None, false, Variables).len() == 1);
    }

    #[test]
    fn replacement_and_ephemerality_are_named() {
        assert_eq!(
            warnings("x.1m.sh", Some("https://example.com/x"), true, Ephemeral),
            vec![
                "A plugin named \"x.1m.sh\" is already here and will be replaced.".to_string(),
                "An ephemeral plugin disappears when trayscripter restarts.".to_string(),
            ]
        );
        assert_eq!(
            warnings("x.1m.sh", Some("https://example.com/x"), false, Install),
            Vec::<String>::new()
        );
    }

    #[test]
    fn variables_warn_about_what_they_can_change() {
        assert_eq!(
            warnings("overview", None, false, Variables),
            vec!["These variables change what the plugin runs. PATH, LD_PRELOAD or DYLD_INSERT_LIBRARIES can make it run other programs.".to_string()]
        );
    }
}
