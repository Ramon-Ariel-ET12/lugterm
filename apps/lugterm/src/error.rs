//! Structured application errors and exit-code mapping.

use std::io;

use lugterm_config::ConfigError;
use lugterm_runtime::RuntimeError;
use thiserror::Error;

/// Exit code for successful execution.
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code for a command that ran but failed, or failed a diagnostic check.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage (also used by clap).
pub const EXIT_USAGE: u8 = 2;
/// Exit code when the server is not running or unavailable.
pub const EXIT_UNAVAILABLE: u8 = 3;
/// Exit code for invalid configuration.
pub const EXIT_CONFIG: u8 = 8;

/// Top-level error type used by the CLI and library entry points.
#[derive(Debug, Error)]
pub enum LugtermError {
    /// Filesystem or operating-system I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// Invalid command-line usage discovered after argument parsing.
    #[error("usage error: {0}")]
    Usage(String),
    /// Invalid user input or configuration value.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A command or diagnostic check failed.
    #[error("{0}")]
    Failed(String),
    /// Configuration validation or loading failure.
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
    /// JSON encoding failure while producing structured output.
    #[error("failed to encode JSON output: {0}")]
    Serialization(#[from] serde_json::Error),
}

impl From<ConfigError> for LugtermError {
    fn from(err: ConfigError) -> Self {
        match err {
            ConfigError::Invalid(message) => Self::Config(message),
            ConfigError::InvalidInput(message) => Self::InvalidInput(message),
            ConfigError::Serialization(err) => Self::Serialization(err),
        }
    }
}

impl From<RuntimeError> for LugtermError {
    fn from(err: RuntimeError) -> Self {
        match err {
            RuntimeError::Io(err) => Self::Io(err),
            RuntimeError::InvalidInput(message) => Self::InvalidInput(message),
            RuntimeError::Failed(message) => Self::Failed(message),
            RuntimeError::Config(message) => Self::Config(message),
            RuntimeError::NotFound(message) => Self::NotFound(message),
            RuntimeError::Conflict(message) => Self::Conflict(message),
            RuntimeError::Unavailable(message) => Self::Unavailable(message),
            RuntimeError::Remote {
                code,
                message,
                hint,
            } => Self::Remote {
                code,
                message,
                hint,
            },
            RuntimeError::Serialization(err) => Self::Serialization(err),
        }
    }
}

impl LugtermError {
    /// Returns a stable machine-readable error code for JSON output.
    pub fn code_string(&self) -> String {
        match self {
            Self::Io(_) => "io_error".to_owned(),
            Self::Usage(_) => "usage_error".to_owned(),
            Self::InvalidInput(_) => "invalid_input".to_owned(),
            Self::Failed(_) => "failed".to_owned(),
            Self::Config(_) => "config_error".to_owned(),
            Self::NotFound(_) => "not_found".to_owned(),
            Self::Conflict(_) => "conflict".to_owned(),
            Self::Unavailable(_) => "unavailable".to_owned(),
            Self::Remote { code, .. } => code.clone(),
            Self::Serialization(_) => "serialization_error".to_owned(),
        }
    }

    /// Returns the process exit code associated with the error.
    pub const fn exit_code(&self) -> Option<u8> {
        match self {
            Self::Usage(_) => Some(EXIT_USAGE),
            Self::Config(_) => Some(EXIT_CONFIG),
            Self::Unavailable(_) => Some(EXIT_UNAVAILABLE),
            _ => Some(EXIT_FAILURE),
        }
    }

    /// Returns an actionable hint for the error, when one is available.
    pub fn hint(&self) -> Option<String> {
        match self {
            Self::Usage(_) => Some("run 'lugterm --help' to see usage".to_owned()),
            Self::Config(_) => {
                Some("run 'lugterm config validate' to check the configuration".to_owned())
            }
            Self::Unavailable(_) => Some(
                "start the server with 'lugterm server start' or run 'lugterm doctor'".to_owned(),
            ),
            Self::Remote {
                hint: Some(hint), ..
            } => Some(hint.clone()),
            _ => None,
        }
    }

    /// Returns `true` when the error represents a closed output pipe.
    pub fn is_broken_pipe(&self) -> bool {
        matches!(self, Self::Io(err) if err.kind() == io::ErrorKind::BrokenPipe)
    }
}

/// Renders an application error for terminal output.
///
/// In JSON mode the error is a single JSON object suitable for stderr; in
/// human mode it is prefixed with `error:` and includes an optional hint on a
/// second line.
pub fn render_error(err: &LugtermError, json: bool) -> String {
    if json {
        let mut payload = serde_json::json!({
            "error": {
                "code": err.code_string(),
                "message": err.to_string(),
                "exit": err.exit_code().unwrap_or(EXIT_FAILURE),
            }
        });
        if let Some(hint) = err.hint()
            && let Some(error) = payload.get_mut("error")
        {
            error["hint"] = serde_json::Value::String(hint);
        }
        serde_json::to_string(&payload).unwrap_or_else(|_| format!("error: {err}"))
    } else {
        let mut text = format!("error: {err}");
        if let Some(hint) = err.hint() {
            text.push_str("\nhint: ");
            text.push_str(&hint);
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_map_to_failure_exit_code() {
        let err: LugtermError = io::Error::new(io::ErrorKind::NotFound, "missing").into();
        assert_eq!(err.exit_code(), Some(EXIT_FAILURE));
        assert_eq!(err.code_string(), "io_error");
    }

    #[test]
    fn error_exit_codes_are_stable() {
        assert_eq!(
            LugtermError::Usage("bad".to_owned()).exit_code(),
            Some(EXIT_USAGE)
        );
        assert_eq!(
            LugtermError::Config("bad".to_owned()).exit_code(),
            Some(EXIT_CONFIG)
        );
        assert_eq!(
            LugtermError::Unavailable("down".to_owned()).exit_code(),
            Some(EXIT_UNAVAILABLE)
        );
        assert_eq!(
            LugtermError::NotFound("x".to_owned()).exit_code(),
            Some(EXIT_FAILURE)
        );
        assert_eq!(
            LugtermError::Conflict("x".to_owned()).exit_code(),
            Some(EXIT_FAILURE)
        );
    }

    #[test]
    fn human_and_json_rendering_include_hints() {
        let err = LugtermError::Unavailable("server is down".to_owned());
        let human = render_error(&err, false);
        assert!(human.contains("error: server is down"));
        assert!(human.contains("hint: start the server"));
        let value: serde_json::Value = serde_json::from_str(&render_error(&err, true)).unwrap();
        assert_eq!(value["error"]["code"], "unavailable");
        assert_eq!(value["error"]["exit"], EXIT_UNAVAILABLE);
        assert!(
            value["error"]["hint"]
                .as_str()
                .unwrap()
                .contains("server start")
        );
    }

    #[test]
    fn remote_error_preserves_code() {
        let err = LugtermError::Remote {
            code: "custom_code".to_owned(),
            message: "failed".to_owned(),
            hint: Some("try again".to_owned()),
        };
        assert_eq!(err.code_string(), "custom_code");
        let value: serde_json::Value = serde_json::from_str(&render_error(&err, true)).unwrap();
        assert_eq!(value["error"]["code"], "custom_code");
        assert_eq!(value["error"]["hint"], "try again");
    }

    #[test]
    fn broken_pipe_detection() {
        let err: LugtermError = io::Error::new(io::ErrorKind::BrokenPipe, "closed").into();
        assert!(err.is_broken_pipe());
        let other: LugtermError = io::Error::new(io::ErrorKind::NotFound, "missing").into();
        assert!(!other.is_broken_pipe());
    }
}
