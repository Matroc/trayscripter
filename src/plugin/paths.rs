//! Everything about a plugin's place, derived once.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::metadata;

use super::id::PluginId;

/// A plugin's paths and the name its file gives it.
///
/// Discovery knows all of this when it walks the directories; deriving it again
/// at every use is how the vars file, the data directory and the environment
/// mapping could disagree about which plugin they meant.
#[derive(Debug, Clone)]
pub struct PluginPaths {
    /// The script or bundle entry that runs.
    pub entry: PathBuf,
    /// The path the user sees: the file's own name and location.
    pub display: PathBuf,
    /// The plugin directory the walk started from.
    pub root: PathBuf,
    /// The `.vars.json` sidecar.
    pub vars: PathBuf,
    /// Per-plugin data, `$XDG_DATA_HOME`-rooted.
    pub data: PathBuf,
    /// Per-plugin cache, `$XDG_CACHE_HOME`-rooted.
    pub cache: PathBuf,
    /// The name a user knows the plugin by.
    pub name: String,
    /// The part of the file name before the interval, which is what an
    /// environment mapping is keyed on.
    pub name_part: String,
    /// The interval the file name carries.
    pub interval: Option<Duration>,
    /// The same interval as it appears in the name (`1m`, empty when none).
    pub interval_part: String,
}

impl PluginPaths {
    pub fn new(
        id: &PluginId,
        entry: PathBuf,
        display: PathBuf,
        root: PathBuf,
        bundle: Option<&Path>,
        _metadata: &crate::metadata::Metadata,
    ) -> Self {
        let (name_part, interval_part) = super::name_parts(&display);
        let interval = super::interval_from_name(
            &display
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
        );
        // The same derivation `name_parts` uses: the several-dot name is the
        // rule SwiftBar applies, and a second split here made `my.weather.1m.sh`
        // "my" in every label and "my.weather" in its environment key.
        let name = name_part.clone();
        Self {
            vars: metadata::variables_path(&entry, bundle),
            data: data_dir(id, None),
            cache: cache_dir(id, None),
            entry,
            display,
            root,
            name,
            name_part,
            interval,
            interval_part,
        }
    }
}

impl PluginPaths {
    /// Point the paths at another entry file, keeping the vars file beside it.
    ///
    /// A rename changes the entry and the sidecar together; setting one
    /// without the other is what left a menu reading a file that no longer
    /// exists.
    pub fn set_entry(&mut self, entry: std::path::PathBuf, bundle: Option<&Path>) {
        self.vars = crate::metadata::variables_path(&entry, bundle);
        self.entry = entry;
    }
}

/// Where a plugin's data lives.
/// Where a plugin's own data lives, under `root` when a caller overrides the
/// platform's location.
pub fn data_dir(id: &PluginId, root: Option<&Path>) -> PathBuf {
    root.map(Path::to_path_buf)
        .or_else(crate::platform::data_root)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-data")
        .join(id.fnv8())
}

/// Where a plugin's cache lives, under `root` when a caller overrides the
/// platform's location.
pub fn cache_dir(id: &PluginId, root: Option<&Path>) -> PathBuf {
    root.map(Path::to_path_buf)
        .or_else(dirs::cache_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("trayscripter")
        .join("plugin-cache")
        .join(id.fnv8())
}
