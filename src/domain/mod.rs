//! Domain model.
//!
//! The domain layer holds stable identifiers and, in later phases, the
//! authoritative session/window/pane/layout/buffer state. It must not depend
//! on the CLI, TUI, IPC transport, or persistence subsystems.

/// Stable identifiers shared with the plugin SDK.
pub mod ids {
    pub use lugterm_sdk::{PaneId, SessionId, WindowId};
}
