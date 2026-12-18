//! Public plugin API for Lugterm.
//!
//! `lugterm-sdk` is the stable boundary between Lugterm and plugins written in
//! Rust. The SDK types are transport-agnostic: they describe identifiers,
//! capabilities, metadata, and values exchanged between a plugin and the
//! Lugterm host without exposing internal application types.
//!
//! # Status
//!
//! This crate currently defines the API foundation (versioning, identifiers,
//! capabilities, metadata, and errors). The plugin runtime and host services
//! are introduced in the plugin phase; the types here are versioned so that
//! evolution is explicit.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod capability;
pub mod error;
pub mod ids;
pub mod metadata;
pub mod version;

pub use capability::Capability;
pub use error::SdkError;
pub use ids::{PaneId, SessionId, WindowId};
pub use metadata::PluginMetadata;
pub use version::{API_VERSION, ApiVersion};
