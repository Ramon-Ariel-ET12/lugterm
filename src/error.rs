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
/// Exit code for commands whose application runtime is not implemented yet.
pub const EXIT_NOT_IMPLEMENTED: u8 = 9;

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
    /// JSON encoding failure while producing structured output.
    #[error("failed to encode JSON output: {0}")]
    Serialization(#[from] serde_json::Error),
    /// A registered command whose underlying runtime is not implemented yet.
    #[error(
        "'{command}' is planned but not available in this build: the {area} is not implemented yet"
    )]
    NotImplemented {
        /// Canonical command path, for example `session new`.
        command: String,
        /// Missing application subsystem, for example `session runtime`.
        area: &'static str,
    },
}

impl LugtermError {
    /// Returns a stable machine-readable error code for JSON output.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "io_error",
            Self::Usage(_) => "usage_error",
            Self::InvalidInput(_) => "invalid_input",
            Self::Failed(_) => "failed",
            Self::Serialization(_) => "serialization_error",
            Self::NotImplemented { .. } => "not_implemented",
        }
    }

    /// Returns the process exit code associated with the error.
    pub const fn exit_code(&self) -> Option<u8> {
        match self {
            Self::Usage(_) => Some(EXIT_USAGE),
            Self::NotImplemented { .. } => Some(EXIT_NOT_IMPLEMENTED),
            _ => Some(EXIT_FAILURE),
        }
    }

    /// Returns an actionable hint for the error, when one is available.
    pub fn hint(&self) -> Option<String> {
        match self {
            Self::NotImplemented { .. } => Some(
                "run 'lugterm commands --all' to inspect implemented and planned commands"
                    .to_owned(),
            ),
            Self::Usage(_) => Some("run 'lugterm --help' to see usage".to_owned()),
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
                "code": err.code(),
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
        assert!(value["error"].get("hint").is_none());
    }

    #[test]
    fn usage_errors_use_exit_code_two_and_json_hint() {
        let err = LugtermError::Usage("bad combination".to_owned());
        assert_eq!(err.code(), "usage_error");
        assert_eq!(err.exit_code(), Some(EXIT_USAGE));

        let rendered = render_error(&err, true);
        let value: serde_json::Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(value["error"]["exit"], EXIT_USAGE);
        assert!(value["error"]["hint"].as_str().unwrap().contains("--help"));
    }

    #[test]
    fn not_implemented_errors_use_dedicated_exit_code_and_hint() {
        let err = LugtermError::NotImplemented {
            command: "session new".to_owned(),
            area: "session runtime",
        };
        assert_eq!(err.code(), "not_implemented");
        assert_eq!(err.exit_code(), Some(EXIT_NOT_IMPLEMENTED));
        let human = render_error(&err, false);
        assert!(human.contains("session new"));
        assert!(human.contains("hint: run 'lugterm commands --all'"));
        let value: serde_json::Value = serde_json::from_str(&render_error(&err, true)).unwrap();
        assert_eq!(value["error"]["code"], "not_implemented");
        assert_eq!(value["error"]["exit"], EXIT_NOT_IMPLEMENTED);
        assert!(
            value["error"]["hint"]
                .as_str()
                .unwrap()
                .contains("commands --all")
        );
    }

    #[test]
    fn broken_pipe_detection() {
        let err: LugtermError = io::Error::new(io::ErrorKind::BrokenPipe, "closed").into();
        assert!(err.is_broken_pipe());
        let other: LugtermError = io::Error::new(io::ErrorKind::NotFound, "missing").into();
        assert!(!other.is_broken_pipe());
    }
}
