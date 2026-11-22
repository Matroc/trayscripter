//! One plugin's identity.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// A plugin, by the path discovery found it at.
///
/// The path is the identity: it is canonical by the time discovery builds it,
/// so the same script reached through a symlink or a relative root is one
/// plugin, and a plugin whose file is renamed is a different plugin.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PluginId(String);

impl PluginId {
    /// The id of a plugin file: its canonical path, lossily as text.
    pub fn from_path(path: &Path) -> Self {
        Self(path.to_string_lossy().to_string())
    }

    /// The id of a script no directory holds: `setephemeralplugin` writes it
    /// outside the plugin directories, so its name is its identity.
    pub fn ephemeral(name: &str) -> Self {
        Self(format!("ephemeral:{name}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The eight hex digits that prefix this plugin's menu action ids and name
    /// its tray item's autosave slot.
    pub fn fnv8(&self) -> String {
        format!("{:08x}", crate::plugin::fnv1a64(self.0.as_bytes()) as u32)
    }
}

impl From<&str> for PluginId {
    fn from(id: &str) -> Self {
        Self(id.to_string())
    }
}

impl From<PluginId> for String {
    fn from(id: PluginId) -> Self {
        id.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for PluginId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for PluginId {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl std::borrow::Borrow<str> for PluginId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for PluginId {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for PluginId {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for PluginId {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wire form is the bare string, so the control protocol and the page
    /// never learn about the wrapper.
    #[test]
    fn an_id_is_a_string_on_the_wire() {
        let id = PluginId::from_path(Path::new("/tmp/a.1m.sh"));
        assert_eq!(id.as_str(), "/tmp/a.1m.sh");
        let json = serde_json::to_string(&id).unwrap();
        assert_eq!(json, "\"/tmp/a.1m.sh\"");
        assert_eq!(serde_json::from_str::<PluginId>(&json).unwrap(), id);
        assert_eq!(json, serde_json::to_string("/tmp/a.1m.sh").unwrap());
    }

    /// An ephemeral plugin has no path of its own, so its name is the id.
    #[test]
    fn an_ephemeral_id_names_the_script() {
        assert_eq!(PluginId::ephemeral("note").as_str(), "ephemeral:note");
        assert_ne!(PluginId::ephemeral("note"), PluginId::ephemeral("other"));
    }

    /// The action prefix is stable across runs, because a menu that is rebuilt
    /// must keep the ids its open rows were given.
    #[test]
    fn the_action_prefix_is_stable() {
        assert_eq!(PluginId::from_path(Path::new("/tmp/a.sh")).fnv8().len(), 8);
        assert_eq!(
            PluginId::from_path(Path::new("/tmp/a.sh")).fnv8(),
            PluginId::from_path(Path::new("/tmp/a.sh")).fnv8()
        );
    }
}
