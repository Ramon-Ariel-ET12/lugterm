//! Lugterm terminal UI presentation layer.
//!
//! Pure state machines and rendering for the attach interface: pane cards,
//! responsive headers, status bar, themes, keymap, helper overlay, Lugterm
//! Manager, and non-manager workspace modes. This crate performs no I/O and
//! has no dependency on runtime, server, IPC transport, or the CLI.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod ansi;
pub mod canvas;
pub mod geometry;
pub mod help;
pub mod keymap;
pub mod manager;
pub mod render;
pub mod text;
pub mod theme;
pub mod workspace;
