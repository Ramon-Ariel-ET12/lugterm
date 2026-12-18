//! Error types returned by SDK operations.

use std::fmt;

use crate::version::ApiVersion;

/// Errors that can occur at the plugin boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SdkError {
    /// The host speaks a different or older API version than the plugin needs.
    IncompatibleApi {
        /// API version the plugin requires.
        required: ApiVersion,
        /// API version the host provides.
        host: ApiVersion,
    },
    /// The plugin requested a capability the host did not grant.
    PermissionDenied {
        /// Name of the denied capability.
        capability: String,
    },
    /// A request referenced a session, window, pane, or other entity that does not exist.
    NotFound {
        /// Description of what was not found.
        entity: String,
    },
    /// A request was rejected because its input was invalid.
    InvalidInput {
        /// Explanation of the validation failure.
        message: String,
    },
    /// The host is unavailable or the transport failed.
    Unavailable {
        /// Explanation of the failure.
        message: String,
    },
    /// An unexpected internal failure occurred.
    Internal {
        /// Explanation of the failure.
        message: String,
    },
}

impl fmt::Display for SdkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IncompatibleApi { required, host } => write!(
                f,
                "plugin requires API {required}, but host provides API {host}"
            ),
            Self::PermissionDenied { capability } => {
                write!(f, "capability '{capability}' was not granted")
            }
            Self::NotFound { entity } => write!(f, "{entity} was not found"),
            Self::InvalidInput { message } => write!(f, "invalid input: {message}"),
            Self::Unavailable { message } => write!(f, "host unavailable: {message}"),
            Self::Internal { message } => write!(f, "internal error: {message}"),
        }
    }
}

impl std::error::Error for SdkError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_include_actionable_context() {
        let err = SdkError::IncompatibleApi {
            required: ApiVersion::new(2, 0),
            host: ApiVersion::new(1, 4),
        };
        assert_eq!(
            err.to_string(),
            "plugin requires API 2.0, but host provides API 1.4"
        );

        let denied = SdkError::PermissionDenied {
            capability: "automation".to_owned(),
        };
        assert!(denied.to_string().contains("automation"));
    }
}
