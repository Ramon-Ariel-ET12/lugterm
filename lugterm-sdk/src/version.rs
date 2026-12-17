//! API versioning for the plugin boundary.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Version of the public plugin API compiled into this SDK.
pub const API_VERSION: ApiVersion = ApiVersion { major: 1, minor: 0 };

/// Semantic version of the `lugterm-sdk` API.
///
/// Compatibility follows the usual rule for host/plugin boundaries: a plugin
/// built against API version `X.Y` can talk to a host exposing the same major
/// version `X` and an equal or newer minor version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ApiVersion {
    /// Incremented for breaking changes.
    pub major: u16,
    /// Incremented for backwards-compatible additions.
    pub minor: u16,
}

impl ApiVersion {
    /// Creates a new API version.
    pub const fn new(major: u16, minor: u16) -> Self {
        Self { major, minor }
    }

    /// Returns `true` when a plugin built for `self` can run against `host`.
    ///
    /// A host is compatible when it has the same major version and is at least
    /// as new as the plugin's API version.
    pub const fn is_compatible_with(self, host: ApiVersion) -> bool {
        self.major == host.major && host.minor >= self.minor
    }
}

impl fmt::Display for ApiVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_version_is_compatible() {
        let v = ApiVersion::new(1, 2);
        assert!(v.is_compatible_with(v));
    }

    #[test]
    fn newer_minor_on_host_is_compatible() {
        assert!(ApiVersion::new(1, 2).is_compatible_with(ApiVersion::new(1, 3)));
    }

    #[test]
    fn older_minor_on_host_is_not_compatible() {
        assert!(!ApiVersion::new(1, 3).is_compatible_with(ApiVersion::new(1, 2)));
    }

    #[test]
    fn different_major_is_not_compatible() {
        assert!(!ApiVersion::new(1, 9).is_compatible_with(ApiVersion::new(2, 0)));
    }

    #[test]
    fn display_is_major_dot_minor() {
        assert_eq!(ApiVersion::new(2, 7).to_string(), "2.7");
    }
}
