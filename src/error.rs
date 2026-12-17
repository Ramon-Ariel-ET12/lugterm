//! Structured application errors and exit-code mapping.

use std::io;

use thiserror::Error;

/// Exit code for successful execution.
pub const EXIT_SUCCESS: u8 = 0;
/// Exit code for a command that ran but failed, or failed a diagnostic check.
pub const EXIT_FAILURE: u8 = 1;
/// Exit code for invalid command-line usage (also used by clap).
pub const EXIT_USAGE: u8 = 2;
/// Exit code reserved for "server is not running".
pub const EXIT_UNAVAILABLE: u8 = 3;

/// Top-level error type used by the CLI and library entry points.
#[derive(Debug, Error)]
pub enum LugtermError {
    /// Filesystem or operating-system I/O failure.
    #[error("I/O error: {0}")]
    Io(#[from] io::Error),
    /// Invalid user input or configuration value.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A command or diagnostic check failed.
    #[error("{0}")]
    Failed(String),
    /// JSON encoding failure while producing structured output.
    #[error("failed to encode JSON output: {0}")]
    Serialization(#[from] serde_json::Error),
}

impl LugtermError {
    /// Returns a stable machine-readable error code for JSON output.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "io_error",
            Self::InvalidInput(_) => "invalid_input",
            Self::Failed(_) => "failed",
            Self::Serialization(_) => "serialization_error",
        }
    }

    /// Returns the process exit code associated with the error.
    pub const fn exit_code(&self) -> Option<u8> {
        Some(EXIT_FAILURE)
    }
}

/// Renders an application error for terminal output.
///
/// In JSON mode the error is a single JSON object suitable for stderr; in
/// human mode it is prefixed with `error:`.
pub fn render_error(err: &LugtermError, json: bool) -> String {
    if json {
        let payload = serde_json::json!({
            "error": {
                "code": err.code(),
                "message": err.to_string(),
                "exit": err.exit_code().unwrap_or(EXIT_FAILURE),
            }
        });
        serde_json::to_string(&payload).unwrap_or_else(|_| format!("error: {err}"))
    } else {
        format!("error: {err}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_map_to_failure_exit_code() {
        let err: LugtermError = io::Error::new(io::ErrorKind::NotFound, "missing").into();
        assert_eq!(err.exit_code(), Some(EXIT_FAILURE));
        assert_eq!(err.code(), "io_error");
    }

    #[test]
    fn invalid_input_has_stable_code() {
        let err = LugtermError::InvalidInput("bad value".to_owned());
        assert_eq!(err.code(), "invalid_input");
        assert_eq!(err.to_string(), "invalid input: bad value");
    }

    #[test]
    fn human_error_rendering_includes_prefix() {
        let err = LugtermError::Failed("cannot connect".to_owned());
        assert_eq!(render_error(&err, false), "error: cannot connect");
    }

    #[test]
    fn json_error_rendering_is_a_structured_object() {
        let err = LugtermError::InvalidInput("bad value".to_owned());
        let rendered = render_error(&err, true);
        let value: serde_json::Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(value["error"]["code"], "invalid_input");
        assert_eq!(value["error"]["message"], "invalid input: bad value");
        assert_eq!(value["error"]["exit"], EXIT_FAILURE);
    }
}
