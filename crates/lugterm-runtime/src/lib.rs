//! Lugterm runtime infrastructure.
//!
//! Implements PTY allocation and process management, framed JSON IPC transport,
//! the asynchronous Unix-socket server, and client connection helpers. The
//! runtime executes effects produced by the pure engine and transports
//! protocol requests, responses, and snapshots; it contains no TUI or CLI
//! presentation logic.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod error;
pub mod ipc;
pub mod pty;

pub use error::RuntimeError;

#[cfg(unix)]
pub mod client;
#[cfg(unix)]
pub mod server;

#[cfg(not(unix))]
pub mod server {
    use std::path::{Path, PathBuf};

    use lugterm_config::paths::LugtermPaths;

    use crate::RuntimeError;

    /// Resolves the socket path for CLI validation on non-Unix builds.
    pub fn resolve_socket_path(override_path: Option<&Path>) -> Result<PathBuf, RuntimeError> {
        let mut paths =
            LugtermPaths::resolve().map_err(|err| RuntimeError::Config(err.to_string()))?;
        if let Some(path) = override_path {
            paths.override_socket(path);
        }
        Ok(paths.socket_path().to_path_buf())
    }

    /// Server runtime is not available on non-Unix targets yet.
    pub async fn run_server(
        _socket_path: PathBuf,
        _config_override: Option<PathBuf>,
    ) -> Result<(), RuntimeError> {
        Err(RuntimeError::Unavailable(
            "server runtime is only supported on Unix in this build".to_owned(),
        ))
    }
}

#[cfg(not(unix))]
pub mod client {
    use std::path::{Path, PathBuf};

    use lugterm_protocol::{Request, ResponseData, ServerStatus};

    use crate::RuntimeError;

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
        ) -> Result<Self, RuntimeError> {
            Ok(Self {
                socket: crate::server::resolve_socket_path(socket)?,
                config: config.map(Path::to_path_buf),
                auto_start,
            })
        }
    }

    fn unavailable() -> RuntimeError {
        RuntimeError::Unavailable(
            "server runtime is only supported on Unix in this build".to_owned(),
        )
    }

    /// Sends one request (unsupported on non-Unix builds).
    pub async fn send_request(
        _options: &ConnectionOptions,
        _request: Request,
    ) -> Result<ResponseData, RuntimeError> {
        Err(unavailable())
    }

    /// Queries server status (unsupported on non-Unix builds).
    pub async fn server_status(_socket: &Path) -> Result<ServerStatus, RuntimeError> {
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
    ) -> Result<(), RuntimeError> {
        Err(unavailable())
    }

    /// Waits for a server (unsupported on non-Unix builds).
    pub async fn wait_for_server(_socket: &Path) -> Result<ServerStatus, RuntimeError> {
        Err(unavailable())
    }
}
