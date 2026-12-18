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
//! Phase 0 provides the foundation: stable identifiers, path resolution,
//! diagnostics, structured errors, logging, and the modernized CLI framework
//! (command grammar, aliases, help/discovery, completions, man pages, and
//! explicit planned-command status). Server, domain runtime, PTY, IPC, TUI,
//! and plugin runtime modules are added in later phases as they are
//! implemented.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod cli;
pub mod config;
pub mod diagnostics;
pub mod domain;
pub mod error;
pub mod logging;

/// Package version reported by the binary and diagnostics.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
