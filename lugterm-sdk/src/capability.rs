//! Capabilities a plugin may request from the host.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Permission-scoped group of host functionality.
///
/// Capabilities are declared in plugin metadata and granted (or denied) by the
/// host. They are intentionally coarse: one capability covers a coherent area
/// of the application rather than individual operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Read session, window, and pane state.
    StateRead,
    /// Mutate sessions, windows, and panes.
    StateWrite,
    /// Read and replace layouts.
    Layouts,
    /// Subscribe to application events.
    Events,
    /// Contribute status bar widgets.
    StatusBar,
    /// Register navigation commands and keybindings.
    Navigation,
    /// Read configuration values.
    Configuration,
    /// Run configured hooks and automation actions.
    Automation,
    /// Write structured plugin logs and diagnostics.
    Logging,
}

impl Capability {
    /// All capabilities known to this SDK version, in declaration order.
    pub const ALL: [Self; 9] = [
        Self::StateRead,
        Self::StateWrite,
        Self::Layouts,
        Self::Events,
        Self::StatusBar,
        Self::Navigation,
        Self::Configuration,
        Self::Automation,
        Self::Logging,
    ];

    /// Returns the canonical wire name of the capability.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StateRead => "state_read",
            Self::StateWrite => "state_write",
            Self::Layouts => "layouts",
            Self::Events => "events",
            Self::StatusBar => "status_bar",
            Self::Navigation => "navigation",
            Self::Configuration => "configuration",
            Self::Automation => "automation",
            Self::Logging => "logging",
        }
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when a capability name is not recognized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownCapability(pub String);

impl fmt::Display for UnknownCapability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown capability '{}'", self.0)
    }
}

impl std::error::Error for UnknownCapability {}

impl FromStr for Capability {
    type Err = UnknownCapability;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|capability| capability.as_str() == input)
            .ok_or_else(|| UnknownCapability(input.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_capability_round_trips_through_its_name() {
        for capability in Capability::ALL {
            assert_eq!(capability.as_str().parse::<Capability>(), Ok(capability));
        }
    }

    #[test]
    fn wire_names_are_unique() {
        let mut names: Vec<_> = Capability::ALL
            .into_iter()
            .map(Capability::as_str)
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Capability::ALL.len());
    }

    #[test]
    fn serde_uses_canonical_wire_names() {
        let json = serde_json::to_string(&Capability::StatusBar).unwrap();
        assert_eq!(json, "\"status_bar\"");
        let parsed: Capability = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, Capability::StatusBar);
    }

    #[test]
    fn unknown_name_is_rejected() {
        assert_eq!(
            "teleport".parse::<Capability>(),
            Err(UnknownCapability("teleport".to_owned()))
        );
    }
}
