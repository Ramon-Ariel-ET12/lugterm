//! Structured logging initialization.

use tracing_subscriber::EnvFilter;

use crate::error::LugtermError;

/// Environment variable controlling the log filter.
pub const LOG_ENV: &str = "LUGTERM_LOG";

/// Initializes structured logging to stderr.
///
/// The filter is read from `LUGTERM_LOG` (for example `debug` or
/// `lugterm=trace`). Without it, `--quiet` selects `error`, verbosity 0 uses
/// `warn`, 1 uses `debug`, and 2 or more uses `trace`; an explicit
/// `LUGTERM_LOG` takes precedence in all cases. Logs always go to stderr so
/// structured stdout output remains machine-readable.
pub fn init(verbosity: u8, quiet: bool) -> Result<(), LugtermError> {
    let default_filter = default_filter(verbosity, quiet);
    let filter = match std::env::var(LOG_ENV) {
        Ok(value) if !value.trim().is_empty() => EnvFilter::new(value),
        _ => EnvFilter::new(default_filter),
    };

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_target(false)
        .try_init()
        .map_err(|err| LugtermError::Failed(format!("failed to initialize logging: {err}")))
}

fn default_filter(verbosity: u8, quiet: bool) -> &'static str {
    if quiet {
        return "error";
    }
    match verbosity {
        0 => "warn",
        1 => "debug",
        _ => "trace",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbosity_and_quiet_select_filter() {
        assert_eq!(default_filter(0, false), "warn");
        assert_eq!(default_filter(1, false), "debug");
        assert_eq!(default_filter(2, false), "trace");
        assert_eq!(default_filter(9, false), "trace");
        assert_eq!(default_filter(0, true), "error");
        assert_eq!(default_filter(2, true), "error");
    }
}
