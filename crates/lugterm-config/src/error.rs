//! Typed configuration errors.

use thiserror::Error;

/// Failure while resolving paths, reading, parsing, or validating configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// Invalid configuration file, value, or semantic error.
    #[error("{0}")]
    Invalid(String),
    /// Invalid lookup key or option supplied by a caller.
    #[error("{0}")]
    InvalidInput(String),
    /// JSON projection failed while formatting a configuration value.
    #[error("failed to encode JSON output: {0}")]
    Serialization(#[from] serde_json::Error),
}
