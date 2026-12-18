//! Runtime and IPC error types.

use std::io;

use thiserror::Error;

use lugterm_config::ConfigError;

/// Failure in PTY, IPC transport, client, or server operations.
#[derive(Debug, Error)]
pub enum RuntimeError {
    /// Filesystem or operating-system I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// Invalid input supplied to a runtime operation.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A runtime operation failed.
    #[error("{0}")]
    Failed(String),
    /// Configuration loading or validation failure.
    #[error("{0}")]
    Config(String),
    /// Requested entity was not found.
    #[error("{0}")]
    NotFound(String),
    /// Operation conflicted with existing state.
    #[error("{0}")]
    Conflict(String),
    /// Server or runtime unavailable.
    #[error("{0}")]
    Unavailable(String),
    /// Remote server returned a structured error.
    #[error("{message}")]
    Remote {
        /// Machine-readable error code.
        code: String,
        /// Error message.
        message: String,
        /// Optional hint.
        hint: Option<String>,
    },
    /// JSON encoding or decoding failure.
    #[error("failed to encode JSON output: {0}")]
    Serialization(#[from] serde_json::Error),
}

impl From<ConfigError> for RuntimeError {
    fn from(err: ConfigError) -> Self {
        match err {
            ConfigError::InvalidInput(message) => Self::InvalidInput(message),
            ConfigError::Invalid(message) => Self::Config(message),
            ConfigError::Serialization(err) => Self::Serialization(err),
        }
    }
}
