//! The configuration page: one HTML document that talks to the control
//! protocol over the loopback server.
//!
//! The page is served by the tray process and embedded in a `wry` window (its
//! own process on Linux). There is no browser carrier: a browser would need the
//! control token in a URL, so a build without the engine has no configuration
//! window and says so.
//!
//! Layout: a tab bar, then — on the plugins tab — a fixed-width plugin list on
//! the left and the selected plugin's detail on the right. The page polls once
//! a second and *patches* what it shows: the frame of the page is built once,
//! and every pane is a region replaced only when what it shows changed — never
//! while it holds the caret, an open dropdown or a text selection. Typing, a
//! scroll position and an open disclosure therefore survive a poll untouched.

pub fn page() -> String {
    // The window is a known size, so the layout viewport is stated instead of
    // left to the engine: with `width=device-width` (or none) some WebKitGTK
    // builds on scaled Wayland sessions report a viewport 48x the window and
    // draw every glyph at a fraction of a pixel. `initial-scale=1` keeps the
    // page from being zoomed to fit.
    "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
     <meta name=\"viewport\" content=\"width=1000, initial-scale=1\">\
     <title>trayscripter</title><link rel=\"stylesheet\" href=\"settings.css\">\
     </head><body><div id=\"app\"></div>\
     <script type=\"module\" src=\"settings.js\"></script></body></html>"
        .to_string()
}

/// The page with the control token in it, as the one response that redeems a
/// ticket serves it.
///
/// The token reaches no URL, no cookie and no command line: it exists in this
/// document only, and the page sends it as a header on its own requests. The
/// value is 64 hex characters, so it cannot break out of the attribute.
pub fn page_with_token(token: &str) -> String {
    // The token is 32 random bytes in hex; anything else is not one, and must
    // not be able to break out of the attribute it is written into.
    if !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        log::warn!("refusing to serve a page with a malformed control token");
        return page();
    }
    page().replace(
        "<meta charset=\"utf-8\">",
        &format!("<meta charset=\"utf-8\"><meta name=\"trayscripter-token\" content=\"{token}\">"),
    )
}

/// The stylesheet: one flat sheet, dark by default and light with the system.
pub const CSS: &str = include_str!("../assets/settings/app.css");

/// The page script.
///
/// Everything mutable lives in `state`; a poll replaces `state.snapshot` and
/// patches the DOM, and only a change of `shape()` (tab, selection, detail tab,
/// form epoch) rebuilds it.
pub const JS: &str = include_str!("../assets/settings/app.js");
/// The page's formatting module, served next to the script that imports it.
pub const PAGE_FORMAT: &str = include_str!("../assets/settings/page/format.mjs");
/// The page's draft module: the form becomes the configuration a save writes.
pub const PAGE_DRAFT: &str = include_str!("../assets/settings/page/draft.mjs");
/// The page's preset module: the rows that fill an environment or a window.
pub const PAGE_PRESETS: &str = include_str!("../assets/settings/page/presets.mjs");
/// The page's diff module: what a region shows, as one comparable string.
pub const PAGE_DIFF: &str = include_str!("../assets/settings/page/diff.mjs");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_loads_its_own_assets() {
        let page = page();
        assert!(page.contains("settings.css"), "{page}");
        assert!(page.contains("settings.js"), "{page}");
        assert!(page.contains("id=\"app\""));
    }

    /// The prompt an external URL command must answer: the whole source, the
    /// name check, the answer, and the allowance list it can record.
    #[test]
    fn the_page_shows_an_external_command_before_it_runs() {
        for needle in [
            "confirmationView",
            "confirm-source",
            "resolve_confirmation",
            "plugin_name",
            "confirm-always",
            "refresh_env_allowed",
            "state.confirmId",
        ] {
            assert!(JS.contains(needle), "{needle} is missing");
        }
        assert!(
            CSS.contains(".confirm-source"),
            "the source block has no rule"
        );
        // The page scrolls. A height cap on the source would put a box inside
        // it and leave the buttons below an inner scrollbar.
        let rule = CSS
            .split(".confirm-source{")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .expect("the source rule");
        assert!(!rule.contains("max-height"), "{rule}");
    }

    /// A status line is the app's own log sentence, carried back with the
    /// answer that caused it, and it clears itself: a sentence that stays on
    /// screen stops being news. The first frame's placeholder goes with the
    /// first snapshot.
    #[test]
    fn the_status_line_is_the_log_sentence_and_expires() {
        assert!(JS.contains("const STATUS_MS = 10000"));
        assert!(JS.contains("function setStatus("));
        assert!(JS.contains("clearTimeout(statusTimer)"));
        assert!(
            JS.contains("setTimeout(() => {"),
            "the status clears itself"
        );
        assert!(JS.contains("setStatus(body.message)"));
        assert!(
            JS.contains("getElementById(\"loading\")"),
            "the placeholder is removed"
        );
        assert!(JS.contains("loading.id = \"loading\""));
        for stale in [
            "state.status = \"added \"",
            "state.status = \"plugin list reloaded\"",
            "state.status = \"refreshing every plugin\"",
            "state.status = \"configuration saved\"",
            "state.status = \"removed \"",
            "state.status = accept ?",
        ] {
            assert!(!JS.contains(stale), "{stale} bypasses the timer");
        }
        // The prompt's answer reports what happened, not "done".
        assert!(JS.contains("state.confirmDone = { accept, message }"));
        assert!(JS.contains("const message = body.message"));
    }

    /// The plugin list and the detail pane are the layout the application had
    /// before the port: a fixed-width list on the left, the selection on the
    /// right.
    #[test]
    fn the_script_builds_the_split_layout() {
        assert!(JS.contains("pluginsView"));
        assert!(JS.contains("aside"));
        assert!(JS.contains("detailView"));
        assert!(
            CSS.contains("aside{"),
            "the plugin list is a fixed share of the viewport"
        );
    }

    /// A poll patches: every pane is a region, replaced only when what it shows
    /// changed and never while it holds the reader's caret or selection, so an
    /// idle poll costs nothing and a busy one leaves the view alone where it
    /// matters. What does get replaced is put back: focus, caret, scroll and
    /// open disclosures.
    #[test]
    fn polling_patches_a_pane_only_when_it_changed() {
        assert!(JS.contains("function region("));
        assert!(
            JS.contains("kept.mark === mark"),
            "an unchanged pane is kept"
        );
        assert!(
            PAGE_DIFF.contains("Array.from(item.attributes"),
            "the signature reads attribute nodes, which is how aria-selected counts"
        );
        assert!(
            JS.contains("parent.replaceChild(node, kept.node)"),
            "a changed pane replaces its own node, not the page"
        );
        assert!(
            JS.contains("function holdsReaderInput("),
            "a pane holding the caret or a selection must not be replaced"
        );
        assert!(
            JS.contains("function ensureSkeleton("),
            "the frame of the page is built once"
        );
        assert!(JS.contains("function captureView()"));
        assert!(JS.contains("function restoreView("));
        assert!(JS.contains("setSelectionRange"));
        assert!(JS.contains("focus({ preventScroll: true })"));
        assert!(JS.contains("node.scrollTop = saved.scroll[id]"));
        // The disclosures are opened before the scroll is put back: a collapsed
        // one clamps the value it would be restored to.
        let opens = JS.find("if (state.openDetails[node.dataset.detail]) node.open = true;");
        let scroll = JS.find(
            "if (sameTab && saved.scroll[id] !== undefined) node.scrollTop = saved.scroll[id];",
        );
        assert!(
            opens.is_some() && scroll.is_some() && opens < scroll,
            "the open disclosures must be restored before the scroll position"
        );
    }

    /// The page loads its script as a module and the formatting helpers come
    /// from a second file: both have to be served, and the tag has to say
    /// `module`, or the browser never runs the page at all.
    #[test]
    fn the_page_and_its_module_are_served_together() {
        assert!(page().contains("<script type=\"module\" src=\"settings.js\">"));
        assert!(PAGE_FORMAT.contains("export function formatInterval"));
        assert!(!PAGE_FORMAT.contains("export function pluginStatus"));
        assert!(JS.contains("from \"./page/format.mjs\""));
    }

    /// A plugin arrives from the snapshot as JSON, where `name`, `entry`,
    /// `display_path` and `root` are strings. Reading one as a function throws
    /// inside the list render, which empties the whole page — the failure this
    /// pins was exactly that, and the substring tests had blessed it.
    #[test]
    fn plugin_fields_are_read_as_values_not_calls() {
        for accessor in [
            "plugin.name()",
            "plugin.entry()",
            "plugin.display_path()",
            "plugin.root()",
        ] {
            assert!(!JS.contains(accessor), "{accessor} is not a function");
        }
        assert!(JS.contains("plugin.name"), "the list still reads the name");
    }

    /// The page holds the form, the variable drafts, the name being typed and the
    /// open disclosures, so a rebuild cannot discard an edit.
    #[test]
    fn editable_state_lives_outside_the_dom() {
        assert!(JS.contains("variableDrafts"));
        assert!(JS.contains("openDetails"));
        assert!(JS.contains("envNameDraft"));
    }

    /// The token reaches the page and nothing else changes: it is in no URL, no
    /// cookie and no command line.
    #[test]
    fn the_token_is_served_inside_the_page_only() {
        let token = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let plain = page();
        let served = page_with_token(token);
        let injected = format!("<meta name=\"trayscripter-token\" content=\"{token}\">");
        assert!(served.contains(&injected), "served: {served}");
        // Everything else is the same document: the token tag is the only
        // addition.
        assert_eq!(served.replace(&injected, ""), plain);
        assert!(!plain.contains("trayscripter-token"), "{plain}");

        // Only a hex token is a token: anything else cannot break out of the
        // attribute, and the page is served without it.
        let hostile = page_with_token("\"><script>alert(1)</script>");
        assert!(!hostile.contains("trayscripter-token"), "{hostile}");
        assert_eq!(hostile, plain);
    }

    /// The script never builds markup from plugin data.
    #[test]
    fn the_script_uses_text_content() {
        assert!(!JS.contains("innerHTML"), "script builds markup from data");
        assert!(JS.contains("textContent"));
    }

    /// A setting that means nothing on the machine it runs on must not be
    /// offered there: the rows name the platforms they apply to, and the
    /// builder skips the rest. The screenshot backdrop is the one exception —
    /// every platform can ask for it, and says so when the screen cannot be read.
    #[test]
    fn settings_rows_are_offered_only_where_they_apply() {
        assert!(JS.contains("platformName()"));
        // The row filter and the presets live in the module beside the page.
        assert!(PAGE_PRESETS.contains("function rowVisible"));
        // (needle, what it proves)
        let rows = [
            (
                r#"["auto", "layer-shell", "fullscreen", "x11"]"#,
                "the menu surface row",
            ),
            (
                r#""set it on plugin files that lack it", null, ["linux", "macos"]"#,
                "the executable bit row is gated to Unix",
            ),
            (
                r#"["auto", "screenshot", "transparent"], null]"#,
                "the menu backdrop row is not gated",
            ),
        ];
        for (needle, what) in rows {
            assert!(JS.contains(needle), "{what} is missing: {needle}");
        }
        // The platform lists themselves: the compositor surfaces belong to
        // Linux, the MSYS2 preset to Windows.
        assert!(
            JS.contains(r#""x11"], ["linux"]"#),
            "the menu surface row is not gated to Linux"
        );
        assert!(
            PAGE_PRESETS.contains(r#"fields: fill("C:/msys64/usr/bin/bash.exe {script}""#),
            "the MSYS2 preset is missing"
        );
        // The launch rows: the templates are text areas, and the action pair is
        // a condition on the environment being edited rather than a platform.
        assert!(JS.contains(r#""Environment script", "code""#));
        assert!(JS.contains(r#""presentation_script", "Presentation script", "code""#));
        assert!(JS.contains(r#"["@actions"]"#));
        // Named environments: a tab of their own, and the plugin's choice on
        // its Status page.
        assert!(JS.contains(r#"["environments", "Environments"]"#));
        assert!(JS.contains("set_plugin_environment"));
        // Compact items are a macOS choice: only a menu bar has a title to drop.
        assert!(
            JS.contains(r#""tray_compact", "Compact items to one icon", "toggle""#),
            "the compact-items row is missing"
        );
        assert!(JS.contains(r#"null, ["macos"]]"#), "it is gated to macOS");
    }

    /// The two OS integrations are ordinary rows: a toggle and a named choice,
    /// so a save is what applies them.
    #[test]
    fn the_page_offers_startup_and_url_access() {
        for needle in ["run_at_startup", "url_access"] {
            assert!(JS.contains(needle), "the {needle} row is missing");
        }
        assert!(
            JS.contains(r#"["all", "cli", "internal", "off"]"#),
            "the four access levels are missing"
        );
    }

    /// The Environments form is edited the way the rest of the page is: the
    /// one-second poll must not reset a name being typed, a body or a runner
    /// gets the whole width, and the draft's controls sit at the end of it.
    #[test]
    fn the_environments_form_keeps_edits_and_applies_at_the_end() {
        assert!(
            JS.contains("envNameDraft"),
            "a typed environment name has to survive a rebuild"
        );
        assert!(
            JS.contains(r#"active.tagName === "TEXTAREA""#),
            "a pane holding a body being edited must not be replaced"
        );
        assert!(
            JS.contains("focus({ preventScroll: true })"),
            "restoring focus must not scroll the form"
        );
        assert!(
            JS.contains("saved.focus.scrollTop"),
            "the box a body is scrolled to has to be put back"
        );
        assert!(
            JS.contains(r#"row.classList.add("stacked")"#),
            "a body or runner row spans the form"
        );
        assert!(CSS.contains(".setting.stacked .control>textarea{width:100%}"));
        assert!(CSS.contains(".detail-body .pane.wide{max-width:none}"));
        // The controls of a draft are at its end on both tabs that have one.
        assert!(JS.contains("function applySection("));
        assert!(JS.contains("applySection(pane)"));
        assert!(JS.contains("applySection(wrap)"));
    }
}
