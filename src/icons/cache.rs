//! Decoded pictures, kept between builds of the same menu.
//!
//! A menu is rebuilt whenever a plugin's output changes, and the same rows come
//! back every time. Reading the file, decoding it and encoding it as a data URI
//! are the expensive part of that rebuild, so both are memoised here: the
//! picture by the file it came from (path, size and modification time), its
//! encoding by the pixels.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;

use crate::icons::Image;
use crate::theme::Theme;

/// Pictures kept at once.
const MAX_ENTRIES: usize = 64;
/// Bytes of decoded picture kept at once: a large SVG or a 96 px icon fills
/// this quickly, and a rebuild decodes the rest again.
const MAX_BYTES: usize = 32 * 1024 * 1024;
/// Page encodings kept at once. They are much larger than the decoded pictures
/// and each one belongs to exactly one image, so a plugin that draws a fresh
/// image on every refresh would otherwise keep a base64 string per refresh for
/// the process's lifetime.
const MAX_URIS: usize = 128;

/// The process-wide cache every renderer shares: two windows drawing the same
/// menu should not decode the same picture twice.
static SHARED: LazyLock<PictureCache> = LazyLock::new(PictureCache::new);

/// A shared, bounded cache of loaded and encoded pictures.
#[derive(Clone, Default)]
pub struct PictureCache {
    inner: Arc<Mutex<Inner>>,
}

impl PictureCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The cache every renderer uses.
    pub fn shared() -> &'static PictureCache {
        &SHARED
    }

    /// The picture a plugin value names, decoded once per file state.
    ///
    /// `value` is what the plugin wrote — a `data:` URI, a path relative to
    /// `base`, or an absolute one. A picture that cannot be read is logged and
    /// answered with `None`, because a row without its picture still works and
    /// the plugin's menu must still appear.
    pub fn get_loaded(
        &self,
        value: &str,
        base: Option<&Path>,
        theme: Theme,
        template: bool,
        size: Option<(u32, u32)>,
    ) -> Option<Image> {
        let key = LoadKey::new(value, base, theme, template, size);
        if let Some(image) = self.lookup(&key) {
            return Some(image);
        }
        match crate::icons::load_entry_image(value, base, theme, theme.text_color(), template, size)
        {
            Ok(image) => {
                self.store(key, image.clone());
                Some(image)
            }
            Err(e) => {
                log::warn!("cannot load picture {value:?}: {e}");
                None
            }
        }
    }

    /// The data URI a page draws this picture from, encoded once per image.
    ///
    /// An empty string means the picture has no page form (a raster the PNG
    /// encoder refuses).
    pub fn get_uri(&self, image: &Image) -> String {
        let key = UriKey::of(image);
        if let Ok(inner) = self.inner.lock() {
            if let Some(uri) = inner.uris.get(&key) {
                return uri.clone();
            }
        }
        let Some(uri) = encode(image) else {
            log::warn!("cannot encode a picture for the page");
            return String::new();
        };
        if let Ok(mut inner) = self.inner.lock() {
            if inner.uris.insert(key.clone(), uri.clone()).is_none() {
                inner.uri_order.push_back(key);
            }
            while inner.uri_order.len() > MAX_URIS {
                let Some(oldest) = inner.uri_order.pop_front() else {
                    break;
                };
                inner.uris.remove(&oldest);
            }
        }
        uri
    }

    fn lookup(&self, key: &LoadKey) -> Option<Image> {
        let mut inner = self.inner.lock().ok()?;
        let image = inner.entries.get(key)?.image.clone();
        // Most recently used last: a rebuild touches the rows it draws again.
        if let Some(position) = inner.order.iter().position(|held| held == key) {
            let key = inner.order.remove(position).unwrap_or_else(|| key.clone());
            inner.order.push_back(key);
        }
        Some(image)
    }

    fn store(&self, key: LoadKey, image: Image) {
        let bytes = weight(&image);
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        if let Some(previous) = inner.entries.insert(key.clone(), Held { image, bytes }) {
            inner.bytes = inner.bytes.saturating_sub(previous.bytes);
            if let Some(position) = inner.order.iter().position(|held| *held == key) {
                inner.order.remove(position);
            }
        }
        inner.order.push_back(key);
        inner.bytes += bytes;
        while inner.order.len() > MAX_ENTRIES || inner.bytes > MAX_BYTES {
            let Some(oldest) = inner.order.pop_front() else {
                break;
            };
            if let Some(dropped) = inner.entries.remove(&oldest) {
                inner.bytes = inner.bytes.saturating_sub(dropped.bytes);
            }
            if inner.entries.is_empty() {
                inner.bytes = 0;
            }
        }
    }

    /// How many pictures are held, for a test that a rebuild decodes once.
    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .map(|inner| inner.entries.len())
            .unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Default)]
struct Inner {
    entries: HashMap<LoadKey, Held>,
    order: VecDeque<LoadKey>,
    bytes: usize,
    uris: HashMap<UriKey, String>,
    /// Oldest first, the same policy as `order` for decoded pictures.
    uri_order: VecDeque<UriKey>,
}

struct Held {
    image: Image,
    bytes: usize,
}

/// What a decoded picture was made from, plus what the decode was asked for:
/// the same file at another size or theme is a different picture.
#[derive(Clone, PartialEq, Eq, Hash)]
struct LoadKey {
    source: Source,
    theme: Theme,
    template: bool,
    size: Option<(u32, u32)>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Source {
    /// A file, identified by its identity and the state that would change its
    /// bytes.
    File {
        path: PathBuf,
        modified: Option<SystemTime>,
        len: u64,
    },
    /// A `data:` URI or bare base64: the value itself is the identity.
    Inline { hash: u64, len: usize },
}

impl LoadKey {
    fn new(
        value: &str,
        base: Option<&Path>,
        theme: Theme,
        template: bool,
        size: Option<(u32, u32)>,
    ) -> Self {
        Self {
            source: source_of(value, base),
            theme,
            template,
            size,
        }
    }
}

/// The identity of the bytes a value names, without reading them.
fn source_of(value: &str, base: Option<&Path>) -> Source {
    let inline = value.trim_start().starts_with("data:") || value.contains(";base64,");
    if !inline {
        if let Some(path) = crate::icons::file_path(value, base) {
            if let Ok(metadata) = std::fs::metadata(&path) {
                if metadata.is_file() {
                    let canonical = std::fs::canonicalize(&path).unwrap_or(path);
                    return Source::File {
                        path: canonical,
                        modified: metadata.modified().ok(),
                        len: metadata.len(),
                    };
                }
            }
        }
    }
    Source::Inline {
        hash: fnv1a(value.as_bytes()),
        len: value.len(),
    }
}

/// The identity of decoded pixels, so the same picture is encoded once.
#[derive(Clone, PartialEq, Eq, Hash)]
enum UriKey {
    Raster { width: u32, height: u32, hash: u64 },
    Svg { hash: u64 },
}

impl UriKey {
    fn of(image: &Image) -> Self {
        match image {
            Image::Raster(raster) => Self::Raster {
                width: raster.width(),
                height: raster.height(),
                hash: fnv1a(raster.as_raw()),
            },
            Image::Svg { source, .. } => Self::Svg {
                hash: fnv1a(source),
            },
        }
    }
}

fn weight(image: &Image) -> usize {
    match image {
        Image::Raster(raster) => (raster.width() as usize)
            .saturating_mul(raster.height() as usize)
            .saturating_mul(4),
        Image::Svg { source, .. } => source.len(),
    }
}

fn encode(image: &Image) -> Option<String> {
    use base64::Engine;
    match image {
        Image::Raster(raster) => {
            let mut bytes = Vec::new();
            image::DynamicImage::ImageRgba8(raster.clone())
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
        Image::Svg { source, .. } => Some(format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(source)
        )),
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "trayscripter-pictures-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

    /// The same file is decoded when it is asked for once: the second build of
    /// the same menu reads the cache, not the disk.
    #[test]
    fn a_file_picture_is_loaded_once() {
        let dir = temp_dir("once");
        let path = dir.join("icon.png");
        let bytes = {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(PNG)
                .unwrap()
        };
        std::fs::write(&path, &bytes).unwrap();
        let cache = PictureCache::new();
        let first = cache.get_loaded(
            path.to_str().unwrap(),
            None,
            Theme::Light,
            false,
            Some((16, 16)),
        );
        assert!(first.is_some());
        let second = cache.get_loaded(
            path.to_str().unwrap(),
            None,
            Theme::Light,
            false,
            Some((16, 16)),
        );
        assert!(second.is_some());
        assert_eq!(cache.len(), 1, "the second load read the cache");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A changed file is a different picture: the size is part of the identity,
    /// so a plugin that rewrites its icon is not served the old one.
    #[test]
    fn a_rewritten_file_is_decoded_again() {
        let dir = temp_dir("rewritten");
        let path = dir.join("icon.png");
        let bytes = {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(PNG)
                .unwrap()
        };
        std::fs::write(&path, &bytes).unwrap();
        let cache = PictureCache::new();
        assert!(cache
            .get_loaded(
                path.to_str().unwrap(),
                None,
                Theme::Light,
                false,
                Some((8, 8))
            )
            .is_some());
        std::fs::write(&path, [bytes.clone(), bytes].concat()).unwrap();
        assert!(cache
            .get_loaded(
                path.to_str().unwrap(),
                None,
                Theme::Light,
                false,
                Some((8, 8))
            )
            .is_some());
        assert_eq!(cache.len(), 2, "the changed file is a new entry");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The page's data URI is remembered per picture, so drawing the same rows
    /// again does not encode them again.
    #[test]
    fn a_picture_is_encoded_once() {
        let cache = PictureCache::new();
        let image = cache
            .get_loaded(PNG, None, Theme::Light, false, None)
            .expect("the picture decodes");
        let first = cache.get_uri(&image);
        let second = cache.get_uri(&image);
        assert_eq!(first, second);
        assert!(first.starts_with("data:image/png;base64,"));
        assert_eq!(cache.inner.lock().unwrap().uris.len(), 1);
    }

    /// A plugin that draws a new image every refresh must not keep every
    /// encoding: the map is bounded, and the newest encoding survives.
    #[test]
    fn the_uri_map_is_bounded() {
        let cache = PictureCache::new();
        let mut last = None;
        for index in 0..(MAX_URIS as u32 + 16) {
            let mut rgba = image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 255]));
            rgba.put_pixel(0, 0, image::Rgba([index as u8, 1, 2, 255]));
            let uri = cache.get_uri(&Image::Raster(rgba));
            assert!(uri.starts_with("data:image/png;base64,"));
            last = Some(uri);
        }
        let inner = cache.inner.lock().expect("the cache");
        assert_eq!(inner.uris.len(), MAX_URIS, "the map is bounded");
        let last = last.expect("an encoding");
        assert!(
            inner.uris.values().any(|uri| *uri == last),
            "the newest encoding is kept"
        );
    }

    /// The cache is bounded: a menu with more pictures than it holds drops the
    /// oldest rather than growing without limit.
    #[test]
    fn the_cache_is_bounded() {
        let cache = PictureCache::new();
        for index in 0..(MAX_ENTRIES as u32 + 8) {
            let image = Image::Raster(image::RgbaImage::from_pixel(
                1,
                1,
                image::Rgba([index as u8, 0, 0, 255]),
            ));
            cache.store(
                LoadKey {
                    source: Source::Inline {
                        hash: u64::from(index),
                        len: 1,
                    },
                    theme: Theme::Light,
                    template: false,
                    size: None,
                },
                image,
            );
        }
        assert!(
            cache.len() <= MAX_ENTRIES,
            "the cache grew to {}",
            cache.len()
        );
        assert!(cache.len() >= MAX_ENTRIES - 1, "the cache emptied itself");
    }
}
