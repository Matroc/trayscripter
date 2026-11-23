//! What this session's presenters can do, and which one draws.
//!
//! Feature code asks these questions instead of branching on the platform:
//! "can a native item show a title", "does the host draw the menu", "must the
//! menu paint a picture of the screen". The `cfg` that answers them lives here
//! and in the backend modules, so a new platform is one place to add.

/// Which pictures a presenter can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureKind {
    /// Nothing beyond text.
    None,
    /// A bitmap.
    Raster,
    /// A page can embed the source itself.
    Svg,
    /// A bundled glyph, drawn as a mask so it can be tinted.
    Symbol,
}

/// How a native presenter shows a row's `key=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcceleratorKind {
    /// Not at all.
    None,
    /// As text in the row.
    Text,
    /// Through the toolkit's own accelerator.
    Native,
}

/// What a tray item of this platform is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemShape {
    /// One bitmap and no label.
    Pixmap,
    /// A picture beside text the host draws, so a title is legible.
    Title,
}

/// What the native menu on this platform is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeMenu {
    /// The engine's own menu widget (`muda` through `tray-icon`).
    Engine,
    /// A menu the app publishes itself (the Linux `StatusNotifierItem`).
    StatusNotifier,
}

/// The facts feature code asks about.
#[derive(Debug, Clone, Copy)]
pub struct Capabilities {
    pub pictures: PictureKind,
    /// Whether a native item says something at all.
    pub item: ItemShape,
    /// Whether the engine's menu or the app's own item publishes the rows.
    pub native_menu: NativeMenu,
    /// Whether the host, not the app, opens the menu on a click.
    pub host_opens_menu: bool,
    /// Whether a transparent window needs a compositor, so `auto` takes a
    /// picture of the screen instead.
    pub backdrop_needs_picture: bool,
}

impl Capabilities {
    /// Whether an item of this platform can show a line's text.
    pub fn item_shows_text(self) -> bool {
        self.item == ItemShape::Title
    }

    /// Whether the app draws a rich menu *instead of* installing a native one:
    /// the StatusNotifier item has no native form for rows only a page can
    /// draw, so it switches the item to "the app opens this".
    pub fn rich_replaces_native_menu(self) -> bool {
        self.native_menu == NativeMenu::StatusNotifier
    }
}

static CAPABILITIES: Capabilities = Capabilities {
    pictures: pictures(),
    item: item_shape(),
    native_menu: native_menu(),
    host_opens_menu: !cfg!(any(target_os = "macos", windows)),
    backdrop_needs_picture: cfg!(target_os = "linux"),
};

/// What the presenters on this platform can do.
pub fn capabilities() -> Capabilities {
    CAPABILITIES
}

const fn pictures() -> PictureKind {
    // Every presenter can draw a bitmap; SVG is the page's alone, and a symbol
    // is a glyph every presenter can rasterise.
    PictureKind::Symbol
}

const fn item_shape() -> ItemShape {
    if cfg!(target_os = "macos") {
        ItemShape::Title
    } else {
        ItemShape::Pixmap
    }
}

const fn native_menu() -> NativeMenu {
    if cfg!(target_os = "linux") {
        NativeMenu::StatusNotifier
    } else {
        NativeMenu::Engine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The capability table answers the questions feature code asks, and the
    /// platform-specific ones are not the same on every platform.
    #[test]
    fn capabilities_describe_this_platform() {
        let caps = capabilities();
        assert!(caps.pictures != PictureKind::None);
        if cfg!(target_os = "macos") {
            assert!(caps.item_shows_text());
            assert!(!caps.backdrop_needs_picture);
        } else {
            assert!(!caps.item_shows_text());
        }
        if cfg!(target_os = "linux") {
            assert!(caps.rich_replaces_native_menu());
            assert!(caps.backdrop_needs_picture);
        } else {
            assert!(!caps.rich_replaces_native_menu());
        }
    }
}
