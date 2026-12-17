//! Structured logging initialization.

use tracing_subscriber::EnvFilter;

use crate::error::LugtermError;

/// Environment variable controlling the log filter.
pub const LOG_ENV: &str = "LUGTERM_LOG";

/// Initializes structured logging to stderr.
///
/// The filter is read from `LUGTERM_LOG` (for example `debug` or
/// `lugterm=trace`). Without it, verbose mode uses `debug` and normal mode
/// uses `warn`. Logs always go to stderr so structured stdout output remains
/// machine-readable.
pub fn init(verbose: bool) -> Result<(), LugtermError> {
    let default_filter = if verbose { "debug" } else { "warn" };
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
