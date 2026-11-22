//! The program's own icon: the app tray item and the icon of every window this
//! program opens.
//!
//! `SYMBOL` names the bundled Phosphor glyph all of them draw. To use artwork
//! Phosphor does not carry, replace `raster` with a function that draws it —
//! every caller goes through this module, so nothing else changes. The macOS
//! bundle's Finder and Dock icon is a separate asset (`assets/Trayscripter.icns`,
//! copied by `scripts/bundle-macos.sh`), not this one.

use crate::theme::Theme;

/// The glyph the tray item and every window draw.
pub const SYMBOL: &str = "gear";

/// The square a window icon is rasterised at.
pub const WINDOW_PX: u32 = 128;

/// The icon at `px`, in the theme's text colour.
pub fn raster(px: u32, theme: Theme) -> Option<image::RgbaImage> {
    crate::icons::symbol_image_filled(SYMBOL, false, px.max(1) as f32, theme)
}

/// The icon for a `tao` window. macOS ignores window icons; it still compiles.
pub fn window_icon(theme: Theme) -> Option<tao::window::Icon> {
    let image = raster(WINDOW_PX, theme)?;
    let (width, height) = image.dimensions();
    tao::window::Icon::from_rgba(image.into_raw(), width, height).ok()
}

/// The icon for the GTK settings process on Linux.
#[cfg(all(target_os = "linux", feature = "webview"))]
pub fn gtk_icon(theme: Theme) -> Option<gtk::gdk_pixbuf::Pixbuf> {
    let image = raster(WINDOW_PX, theme)?;
    let (width, height) = image.dimensions();
    Some(gtk::gdk_pixbuf::Pixbuf::from_mut_slice(
        image.into_raw(),
        gtk::gdk_pixbuf::Colorspace::Rgb,
        true,
        8,
        width as i32,
        height as i32,
        (width * 4) as i32,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_rasterises_with_ink() {
        // The glyph is cropped to its ink plus one pixel of border, so the
        // square is an upper bound and not an exact size.
        let image = raster(32, Theme::Dark).expect("the bundled glyph exists");
        assert!(image.width() > 0 && image.height() > 0);
        assert!(image.width() <= 34 && image.height() <= 34, "{image:?}");
        assert!(image.pixels().any(|pixel| pixel[3] > 0), "no ink");
    }

    #[test]
    fn a_window_icon_is_available() {
        assert!(window_icon(Theme::Dark).is_some());
        assert!(window_icon(Theme::Light).is_some());
    }
}
