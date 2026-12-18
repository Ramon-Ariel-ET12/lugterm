//! Lugterm application composition layer.
//!
//! This package owns the user-facing `lugterm` binary and its presentation
//! modules: the Clap CLI, the interactive attach event loop, diagnostics, and
//! error rendering. All domain, engine, runtime, configuration, protocol, and
//! TUI responsibilities live in their own workspace crates.
//!
//! Dependency direction:
//!
//! ```text
//! apps/lugterm (cli, attach, diagnostics)
//!     ├── lugterm-tui        (pure presentation state and rendering)
//!     ├── lugterm-runtime    (PTY, IPC, server, client)
//!     └── lugterm-config / lugterm-protocol / lugterm-layout
//!             │
//!             └── lugterm-engine -> lugterm-terminal / lugterm-sdk
//! ```

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

/// Re-exported dependency crates used by application presentation modules.
pub use lugterm_config as config;
pub use lugterm_layout as layout;
pub use lugterm_protocol as protocol;
pub use lugterm_tui as tui;

/// Re-exported runtime modules used by CLI and attach presentation.
pub use lugterm_runtime::{client, ipc, server};

pub mod cli;
pub mod diagnostics;
pub mod error;
pub mod logging;

#[cfg(unix)]
pub mod attach;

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

/// Package version reported by the binary and diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
