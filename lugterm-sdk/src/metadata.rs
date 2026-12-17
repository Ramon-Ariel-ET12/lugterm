//! Plugin manifest metadata.

use serde::{Deserialize, Serialize};

use crate::capability::Capability;
use crate::version::ApiVersion;

/// Descriptive metadata a plugin declares to the host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginMetadata {
    /// Stable plugin identifier, for example `git-status`.
    pub name: String,
    /// Human-readable plugin version.
    pub version: String,
    /// SDK API version the plugin was built against.
    pub api_version: ApiVersion,
    /// Capabilities the plugin requests.
    #[serde(default)]
    pub capabilities: Vec<Capability>,
}

impl PluginMetadata {
    /// Returns `true` when this metadata is valid for the given host API version.
    ///
    /// A plugin is acceptable when its name is non-empty, its version is
    /// non-empty, and its API version is compatible with the host.
    pub fn is_acceptable_for(&self, host_api: ApiVersion) -> bool {
        !self.name.trim().is_empty()
            && !self.version.trim().is_empty()
            && self.api_version.is_compatible_with(host_api)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> PluginMetadata {
        PluginMetadata {
            name: "git-status".to_owned(),
            version: "0.1.0".to_owned(),
            api_version: ApiVersion::new(1, 0),
            capabilities: vec![Capability::Events, Capability::StatusBar],
        }
    }

    #[test]
    fn valid_metadata_is_acceptable() {
        assert!(metadata().is_acceptable_for(ApiVersion::new(1, 2)));
    }

    #[test]
    fn incompatible_api_is_rejected() {
        assert!(!metadata().is_acceptable_for(ApiVersion::new(2, 0)));
        assert!(!metadata().is_acceptable_for(ApiVersion::new(0, 9)));
    }

    #[test]
    fn blank_name_or_version_is_rejected() {
        let mut invalid = metadata();
        invalid.name = "  ".to_owned();
        assert!(!invalid.is_acceptable_for(ApiVersion::new(1, 0)));

        let mut invalid = metadata();
        invalid.version.clear();
        assert!(!invalid.is_acceptable_for(ApiVersion::new(1, 0)));
    }

    #[test]
    fn round_trips_through_json() {
        let original = metadata();
        let json = serde_json::to_string(&original).unwrap();
        let decoded: PluginMetadata = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn api_version_projects_to_major_and_minor_fields() {
        let json = serde_json::to_value(metadata()).unwrap();
        assert_eq!(json["api_version"]["major"], 1);
        assert_eq!(json["api_version"]["minor"], 0);
        assert_eq!(json["capabilities"][0], "events");
    }
}
