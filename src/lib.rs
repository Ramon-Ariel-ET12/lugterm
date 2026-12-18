//! Lugterm — a modern, keyboard-first terminal multiplexer.
//!
//! This crate hosts the application binary and its internal modules. The
//! public plugin surface lives in the separate `lugterm-sdk` crate.
//!
//! Module dependency direction:
//!
//! ```text
//! presentation (cli, tui) -> application -> domain
//!                               ^
//! infrastructure (ipc, pty, persistence, terminal) -> domain
//! ```
//!
//! The crate contains the authoritative application engine (`engine`), pure
//! terminal model (`terminal`), layout solver (`layout`), versioned IPC
//! protocol (`protocol`, `ipc`), PTY infrastructure (`pty`), async server
//! (`server`), IPC client and attach UI (`client`, `attach`), KDL
//! configuration (`config`), and the Clap-based CLI (`cli`).

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod activity;
pub mod cli;
pub mod config;
pub mod diagnostics;
pub mod domain;
pub mod engine;
pub mod error;
pub mod ipc;
pub mod layout;
pub mod logging;
pub mod protocol;
pub mod pty;
pub mod terminal;
pub mod tui;

#[cfg(unix)]
pub mod attach;
#[cfg(unix)]
pub mod client;
#[cfg(unix)]
pub mod server;

#[cfg(not(unix))]
pub mod attach {
    /// Interactive attach is unavailable in non-Unix builds.
    pub async fn attach(
        _socket: Option<&std::path::Path>,
        _config: Option<&std::path::Path>,
        _target: Option<String>,
    ) -> Result<u8, crate::error::LugtermError> {
        Err(crate::error::LugtermError::Unavailable(
            "server runtime is only supported on Unix in this build".to_owned(),
        ))
    }
}

#[cfg(not(unix))]
pub mod server {
    use std::path::{Path, PathBuf};

    use crate::config::paths::LugtermPaths;
    use crate::error::LugtermError;

    /// Resolves the socket path for CLI validation on non-Unix builds.
    pub fn resolve_socket_path(override_path: Option<&Path>) -> Result<PathBuf, LugtermError> {
        let mut paths =
            LugtermPaths::resolve().map_err(|err| LugtermError::Config(err.to_string()))?;
        if let Some(path) = override_path {
            paths.override_socket(path);
        }
        Ok(paths.socket_path().to_path_buf())
    }

    /// Server runtime is not available on non-Unix targets yet.
    pub async fn run_server(
        _socket_path: PathBuf,
        _config_override: Option<PathBuf>,
    ) -> Result<(), LugtermError> {
        Err(LugtermError::Unavailable(
            "server runtime is only supported on Unix in this build".to_owned(),
        ))
    }
}

#[cfg(not(unix))]
pub mod client {
    use std::path::{Path, PathBuf};

    use crate::error::LugtermError;
    use crate::protocol::{Request, ResponseData, ServerStatus};

    /// Connection configuration for client requests.
    #[derive(Debug, Clone)]
    pub struct ConnectionOptions {
        /// Socket path.
        pub socket: PathBuf,
        /// Configuration override.
        pub config: Option<PathBuf>,
        /// Auto-start flag.
        pub auto_start: bool,
    }

    impl ConnectionOptions {
        /// Builds connection options from CLI globals.
        pub fn new(
            socket: Option<&Path>,
            config: Option<&Path>,
            auto_start: bool,
        ) -> Result<Self, LugtermError> {
            Ok(Self {
                socket: crate::server::resolve_socket_path(socket)?,
                config: config.map(Path::to_path_buf),
                auto_start,
            })
        }
    }

    fn unavailable() -> LugtermError {
        LugtermError::Unavailable(
            "server runtime is only supported on Unix in this build".to_owned(),
        )
    }

    /// Sends one request (unsupported on non-Unix builds).
    pub async fn send_request(
        _options: &ConnectionOptions,
        _request: Request,
    ) -> Result<ResponseData, LugtermError> {
        Err(unavailable())
    }

    /// Queries server status (unsupported on non-Unix builds).
    pub async fn server_status(_socket: &Path) -> Result<ServerStatus, LugtermError> {
        Err(unavailable())
    }

    /// Checks whether a server is running (always false on non-Unix builds).
    pub async fn server_is_running(_socket: &Path) -> bool {
        false
    }

    /// Spawns a server (unsupported on non-Unix builds).
    pub fn spawn_server_detached(
        _socket: &Path,
        _config_override: Option<&Path>,
    ) -> Result<(), LugtermError> {
        Err(unavailable())
    }

    /// Waits for a server (unsupported on non-Unix builds).
    pub async fn wait_for_server(_socket: &Path) -> Result<ServerStatus, LugtermError> {
        Err(unavailable())
    }
}

/// Package version reported by the binary and diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
