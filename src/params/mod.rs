//! The line parameters and metadata tags this program understands.
//!
//! One table each, so the parser, the diagnostics and the documentation cannot
//! disagree about what a plugin may write. `docs/plugin-reference.md` and
//! `docs/feature-matrix.md` are generated from these tables, and a test fails
//! when a file drifts.

pub mod render;

/// What a value is, which decides how the line parameters are checked and how a
/// settings page can edit them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Bool,
    Number,
    Colour,
    /// A length in pixels.
    Size,
    /// A font size in points.
    Points,
    Image,
    /// One of a fixed set, lower-cased before comparing.
    Enum(&'static [&'static str]),
}

/// Where a parameter shows. A bit set, so one parameter can serve several.
pub mod presenters {
    /// The rich page (`menu/html.rs`).
    pub const RICH: u32 = 1;
    /// A native menu (`muda` on macOS and Windows, the StatusNotifier menu on Linux).
    pub const NATIVE: u32 = 2;
    /// The tray item itself (`tray/render.rs`).
    pub const TRAY: u32 = 4;
    /// The tray icon on Linux, which draws its own pixmaps.
    pub const TRAY_LINUX: u32 = 8;

    pub const ALL: u32 = RICH | NATIVE | TRAY | TRAY_LINUX;
}

/// One line parameter.
#[derive(Debug, Clone, Copy)]
pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub presenters: u32,
    /// The sentence the reference prints.
    pub doc: &'static str,
}

/// One `<xbar.*>`/`<swiftbar.*>` metadata tag.
#[derive(Debug, Clone, Copy)]
pub struct Tag {
    pub name: &'static str,
    /// The sentence the reference prints.
    pub doc: &'static str,
}

const BOOL: Kind = Kind::Bool;

/// Every line parameter, in the order the reference lists them: the common
/// ones first, then the SwiftBar-only ones.
pub const PARAMS: &[Param] = &[
    Param { name: "param", kind: Kind::Text, presenters: presenters::ALL,
        doc: "`param1`…`paramN` are passed to a `bash=`/`shell=` action in numeric order; `param0` is not passed." },
    Param { name: "color", kind: Kind::Colour, presenters: presenters::ALL,
        doc: "Text colour: `red`, `#ff0000`, `rgba(255,0,0,1)` or the platform's own colour space." },
    Param { name: "href", kind: Kind::Text, presenters: presenters::ALL,
        doc: "Activates a URL instead of running an action; `trayscripter://` links run inside the tray." },
    Param { name: "refresh", kind: BOOL, presenters: presenters::ALL,
        doc: "Re-runs the plugin after this row's action." },
    Param { name: "terminal", kind: BOOL, presenters: presenters::ALL,
        doc: "Runs the action in a terminal window through the presentation templates." },
    Param { name: "bash", kind: Kind::Text, presenters: presenters::ALL,
        doc: "Runs a shell command as this row's action; `shell=` is the alias." },
    Param { name: "size", kind: Kind::Points, presenters: presenters::ALL,
        doc: "Font size for this row, in points." },
    Param { name: "image", kind: Kind::Image, presenters: presenters::ALL,
        doc: "A picture for this row: a path, a `file://` URI, a `data:` URI or bare base64." },
    Param { name: "width", kind: Kind::Size, presenters: presenters::ALL,
        doc: "The picture's width in pixels, with `height`; both are needed to size it." },
    Param { name: "height", kind: Kind::Size, presenters: presenters::ALL,
        doc: "The picture's height in pixels, with `width`." },
    Param { name: "badge", kind: Kind::Text, presenters: presenters::ALL,
        doc: "A short marker drawn beside the text." },
    Param { name: "templateimage", kind: Kind::Image, presenters: presenters::ALL,
        doc: "A picture drawn in the theme's text colour, for light and dark bars alike." },
    Param { name: "font", kind: Kind::Text, presenters: presenters::RICH,
        doc: "A font family or a full `CSS` font declaration; only the rich renderer draws it." },
    Param { name: "dropdown", kind: BOOL, presenters: presenters::ALL,
        doc: "`false` hides this row's submenu." },
    Param { name: "length", kind: Kind::Number, presenters: presenters::ALL,
        doc: "Truncates the text to this many characters." },
    Param { name: "alternate", kind: BOOL, presenters: presenters::ALL,
        doc: "Shows this row only while the Option key is held." },
    Param { name: "trim", kind: BOOL, presenters: presenters::ALL,
        doc: "Trims the whitespace around the text." },
    Param { name: "shell", kind: Kind::Text, presenters: presenters::ALL,
        doc: "The alias of `bash=`." },
    Param { name: "disabled", kind: BOOL, presenters: presenters::ALL,
        doc: "Draws the row greyed out; it cannot be activated." },
    Param { name: "key", kind: Kind::Text, presenters: presenters::ALL,
        doc: "A keyboard shortcut for the row, such as `cmd+shift+r`." },
    Param { name: "ansi", kind: BOOL, presenters: presenters::ALL,
        doc: "Reads ANSI escape sequences in the text as colours and emphasis." },
    Param { name: "emojize", kind: BOOL, presenters: presenters::ALL,
        doc: "Replaces `:shortcode:` tokens in the text with their emoji." },
    Param { name: "checked", kind: BOOL, presenters: presenters::ALL,
        doc: "Draws a checkmark in the icon column." },
    Param { name: "sfimage", kind: Kind::Text, presenters: presenters::ALL,
        doc: "An SF Symbol name, resolved to a bundled glyph; `sfsize`, `sfcolor` and `sfconfig` style it." },
    Param { name: "sfcolor", kind: Kind::Colour, presenters: presenters::ALL,
        doc: "The colour of an `sfimage=` glyph." },
    Param { name: "sfsize", kind: Kind::Size, presenters: presenters::ALL,
        doc: "The size of an `sfimage=` glyph." },
    Param { name: "sfvalue", kind: Kind::Number, presenters: presenters::ALL,
        doc: "How full a variable-value `sfimage=` glyph is drawn, from 0 to 1." },
    Param { name: "sfconfig", kind: Kind::Text, presenters: presenters::ALL,
        doc: "A palette for a multicolour `sfimage=` glyph: `palette=red,green,tertiaryLabel`." },
    Param { name: "stdin", kind: Kind::Text, presenters: presenters::ALL,
        doc: "Sends a line to a streamable plugin's process (`text | stdin=send`)." },
    Param { name: "webview", kind: Kind::Text, presenters: presenters::ALL,
        doc: "Opens a URL in the plugin's own window instead of the desktop's opener." },
    Param { name: "webvieww", kind: Kind::Size, presenters: presenters::ALL,
        doc: "That window's width, in points." },
    Param { name: "webviewh", kind: Kind::Size, presenters: presenters::ALL,
        doc: "That window's height, in points." },
    Param { name: "zoom", kind: Kind::Number, presenters: presenters::ALL,
        doc: "The zoom a `webview=` window and the rich page use." },
    Param { name: "md", kind: Kind::Text, presenters: presenters::ALL,
        doc: "Markdown emphasis in the text; off unless `md=true` is written." },
    Param { name: "symbolize", kind: Kind::Bool, presenters: presenters::ALL,
        doc: "Whether `:name:` tokens become symbols." },
    Param { name: "fold", kind: Kind::Bool, presenters: presenters::ALL,
        doc: "Draws the submenu folded into its parent's column." },
    Param { name: "alwaysvisible", kind: Kind::Bool, presenters: presenters::ALL,
        doc: "Keeps the row visible where a menu would hide it (Linux)." },
    Param { name: "droptypes", kind: Kind::Text, presenters: presenters::ALL,
        doc: "The types this row accepts as a drop target." },
    Param { name: "shortcut", kind: Kind::Text, presenters: presenters::ALL,
        doc: "The alias of `key=`." },
    Param { name: "tooltip", kind: Kind::Text, presenters: presenters::ALL,
        doc: "The hover text; on a compact tray item the line's own text is the default." },
];

/// Every metadata tag, matching `metadata.rs`.
pub const TAGS: &[Tag] = &[
    Tag {
        name: "title",
        doc: "The display name; shown beside the plugin in the settings page.",
    },
    Tag {
        name: "author",
        doc: "The author's name.",
    },
    Tag {
        name: "author.github",
        doc: "The author's GitHub handle.",
    },
    Tag {
        name: "version",
        doc: "The plugin's version.",
    },
    Tag {
        name: "desc",
        doc: "One sentence about what the plugin shows.",
    },
    Tag {
        name: "image",
        doc: "A picture for the plugin list.",
    },
    Tag {
        name: "dependencies",
        doc: "What the plugin needs, for the reader's information.",
    },
    Tag {
        name: "abouturl",
        doc: "A page about the plugin.",
    },
    Tag {
        name: "var",
        doc: "A variable the plugin reads, with its default.",
    },
    Tag {
        name: "schedule",
        doc: "Cron expressions that decide when the plugin runs.",
    },
    Tag {
        name: "type",
        doc: "`streamable` keeps the plugin running and reads frames.",
    },
    Tag {
        name: "environment",
        doc: "The environment the plugin runs in, as an entry name.",
    },
    Tag {
        name: "hideruninterminal",
        doc: "Hides the run-in-terminal row.",
    },
    Tag {
        name: "hideabout",
        doc: "Hides the About row.",
    },
    Tag {
        name: "hidelastupdated",
        doc: "Hides the last-updated row.",
    },
    Tag {
        name: "hidedisableplugin",
        doc: "Hides the disable row.",
    },
    Tag {
        name: "hideswiftbar",
        doc: "Hides the trayscripter row.",
    },
    Tag {
        name: "droptypes",
        doc: "The item types a plugin accepts as drops; this tray exposes no drop target.",
    },
    Tag {
        name: "runinbash",
        doc: "Runs the plugin through bash instead of the interpreter its shebang names.",
    },
    Tag {
        name: "refreshonopen",
        doc: "Runs the plugin each time its menu opens.",
    },
    Tag {
        name: "refreshdelay",
        doc: "Seconds to keep a menu readable before a refresh that is already due.",
    },
    Tag {
        name: "collapseonclose",
        doc: "Folds a submenu again when the menu closes.",
    },
    Tag {
        name: "persistentwebview",
        doc: "Keeps a `webview=true` window open when the menu closes.",
    },
    Tag {
        name: "usetrailingstreamseparator",
        doc: "Treats `--` at the end of a stream frame as a separator.",
    },
    Tag {
        name: "alwaysvisible",
        doc: "Keeps the item visible while the plugin has no header line.",
    },
];

/// Whether `name` is a parameter this program knows.
///
/// The numbered family is one entry in [`PARAMS`] and a prefix here: `param0`
/// through `paramN` are all known.
pub fn known(name: &str) -> bool {
    let name = name.trim().to_ascii_lowercase();
    if PARAMS.iter().any(|param| param.name == name) {
        return true;
    }
    for family in ["param", "sfcolor"] {
        if let Some(rest) = name.strip_prefix(family) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

/// The closest known name, for a typo worth pointing at: an edit distance of
/// one or two letters, and only when it is unambiguous.
pub fn suggestion(name: &str) -> Option<&'static str> {
    let name = name.trim().to_ascii_lowercase();
    let mut best: Option<(usize, &'static str)> = None;
    for param in PARAMS {
        let distance = edit_distance(&name, param.name);
        if distance > 2 {
            continue;
        }
        match best {
            Some((current, _)) if current <= distance => {}
            _ => best = Some((distance, param.name)),
        }
    }
    best.map(|(_, name)| name)
}

fn edit_distance(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current = vec![0usize; right.len() + 1];
    for (row, a) in left.iter().enumerate() {
        current[0] = row + 1;
        for (column, b) in right.iter().enumerate() {
            let substitution = previous[column] + usize::from(a != b);
            current[column + 1] = (current[column] + 1)
                .min(previous[column + 1] + 1)
                .min(substitution);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()]
}

#[cfg(test)]
mod tests {
    use super::{known, suggestion, PARAMS, TAGS};

    #[test]
    fn the_numbered_family_is_known_and_so_is_every_listed_name() {
        assert!(known("param0"));
        assert!(known("param42"));
        // The family entry itself is the documented name; `param` alone stands
        // for it and is not a numbered argument.
        assert!(known("param"));
        assert!(!known("paramx"));
        for param in PARAMS {
            assert!(known(param.name), "{}", param.name);
        }
    }

    /// A typed key stays a key (SwiftBar compatibility) but the diagnostic
    /// names the one it probably meant.
    #[test]
    fn a_typo_suggests_the_nearest_parameter() {
        assert_eq!(suggestion("colors"), Some("color"));
        assert_eq!(suggestion("bashh"), Some("bash"));
        assert_eq!(suggestion("refres"), Some("refresh"));
        assert_eq!(suggestion("subtitle"), None);
        assert_eq!(suggestion("zebra"), None);
    }

    #[test]
    fn the_tables_have_no_duplicates() {
        let mut names: Vec<&str> = PARAMS.iter().map(|param| param.name).collect();
        names.sort_unstable();
        let count = names.len();
        names.dedup();
        assert_eq!(names.len(), count, "a parameter is listed twice");
        let mut tags: Vec<&str> = TAGS.iter().map(|tag| tag.name).collect();
        tags.sort_unstable();
        let count = tags.len();
        tags.dedup();
        assert_eq!(tags.len(), count, "a tag is listed twice");
    }
}
