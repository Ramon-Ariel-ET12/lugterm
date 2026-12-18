//! Lugterm application engine.
//!
//! Owns the authoritative in-memory state for sessions, windows, panes,
//! buffers, groups, hooks, and terminal screens. Mutations return [`engine::Effect`]
//! values that the runtime executes; the engine never touches PTYs, sockets,
//! timers, or operating-system processes directly.
//!
//! Process activity inspection lives in [`activity`] and is independent of
//! presentation layers.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod activity;
pub mod engine;
