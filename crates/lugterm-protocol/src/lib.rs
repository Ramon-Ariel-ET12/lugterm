//! Versioned IPC protocol shared by the CLI client, attach client, and server.
//!
//! Contains only serializable data types: requests, responses, live snapshots,
//! and process activity summaries. It performs no I/O and owns no mutable
//! state.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use lugterm_config::UiConfig;
use lugterm_layout::{Direction, FocusDirection, PaneSize};

/// Coarse pane activity state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityState {
    /// A foreground command is active.
    Running,
    /// The interactive shell is at its prompt.
    Idle,
    /// The pane process exited with a successful status.
    Exited,
    /// An explicit integration or detector reported waiting for interaction.
    Waiting,
    /// Work is active without a distinguishable foreground process.
    Busy,
    /// The pane process failed or exited non-zero.
    Error,
    /// State cannot be determined reliably.
    #[default]
    Unknown,
}

impl ActivityState {
    /// Uppercase label for headers and manager details.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Running => "RUNNING",
            Self::Idle => "IDLE",
            Self::Exited => "EXITED",
            Self::Waiting => "WAITING",
            Self::Busy => "BUSY",
            Self::Error => "ERROR",
            Self::Unknown => "UNKNOWN",
        }
    }
}

/// Activity information for one pane.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProcessActivity {
    /// Derived activity state.
    pub state: ActivityState,
    /// Root process name when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    /// Foreground process name when distinct from an idle shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<String>,
    /// Matched configured coding-agent display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Exit status when the pane process exited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
}

/// Protocol major/minor version.
pub const PROTOCOL_VERSION: u32 = 1;

/// Message sent from client to server.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Initial handshake message.
    Hello {
        /// Protocol version requested by client.
        version: u32,
    },
    /// A numbered request awaiting a response.
    Request {
        /// Correlation id.
        id: u64,
        /// Request payload.
        request: Request,
    },
}

/// Message sent from server to client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    /// Handshake accepted.
    Welcome {
        /// Negotiated protocol version.
        version: u32,
    },
    /// Handshake rejected (for example protocol mismatch).
    Reject {
        /// Why the connection was rejected.
        reason: String,
    },
    /// Response to a numbered request.
    Response {
        /// Correlation id echoed from the request.
        id: u64,
        /// Success or error payload.
        result: RpcResult,
    },
    /// Live attach snapshot update.
    Update {
        /// Rendered snapshot of the attached session.
        snapshot: Snapshot,
    },
    /// Server closed the client connection (detach or session closed).
    Closed {
        /// Reason for closing.
        reason: String,
    },
}

/// Result wrapper for request responses.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum RpcResult {
    /// Successful result.
    Ok(ResponseData),
    /// Structured error.
    Error(RpcError),
}

/// Structured IPC error.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    /// Stable machine-readable code.
    pub code: String,
    /// Human-readable message.
    pub message: String,
    /// Optional actionable hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl RpcError {
    /// Creates an error with a code and message.
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_owned(),
            message: message.into(),
            hint: None,
        }
    }

    /// Attaches a hint.
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// Client request routed to the application engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    /// Server and session summary.
    Status,
    /// Ping for readiness checks.
    Ping,
    /// Create a session.
    SessionNew {
        /// Session name (generated when omitted).
        name: Option<String>,
        /// Working directory for the initial pane.
        cwd: Option<PathBuf>,
        /// Command to run instead of the default shell.
        command: Option<String>,
    },
    /// List sessions.
    SessionList,
    /// Attach the calling connection to a session.
    SessionAttach {
        /// Session target (name/id); latest session when omitted.
        target: Option<String>,
        /// Client terminal columns.
        cols: u16,
        /// Client terminal rows.
        rows: u16,
        /// Optional explicit client label.
        label: Option<String>,
    },
    /// Detach attached clients from a session (or all sessions).
    SessionDetach {
        /// Target session.
        target: Option<String>,
    },
    /// Switch attached clients to another session.
    SessionSwitch {
        /// Original session context.
        from: Option<String>,
        /// Destination session.
        target: String,
    },
    /// Rename a session.
    SessionRename {
        /// Target session.
        target: Option<String>,
        /// New name.
        name: String,
    },
    /// Close one or more sessions.
    SessionClose {
        /// Explicit targets; falls back to context/default session.
        targets: Vec<String>,
    },
    /// Export a session as JSON data.
    SessionExport {
        /// Target session.
        target: Option<String>,
        /// Include scrollback content.
        scrollback: bool,
    },
    /// Import a session from exported JSON data.
    SessionImport {
        /// Exported JSON payload.
        data: String,
        /// Optional override name.
        name: Option<String>,
    },
    /// Add sessions to a group.
    SessionGroupAdd {
        /// Group name.
        group: String,
        /// Session targets.
        targets: Vec<String>,
    },
    /// Remove sessions from a group.
    SessionGroupRemove {
        /// Group name.
        group: String,
        /// Session targets.
        targets: Vec<String>,
    },
    /// List session groups.
    SessionGroupList,
    /// Delete a session group.
    SessionGroupDelete {
        /// Group name.
        group: String,
    },
    /// Create a window.
    WindowNew {
        /// Session context.
        target: Option<String>,
        /// Window name.
        name: Option<String>,
        /// Working directory.
        cwd: Option<PathBuf>,
        /// Initial command.
        command: Option<String>,
        /// Explicit window index.
        index: Option<u32>,
        /// Do not focus the new window.
        no_focus: bool,
    },
    /// List windows.
    WindowList {
        /// Session context.
        target: Option<String>,
    },
    /// Select a window by target or `next`/`prev`/`last`.
    WindowSelect {
        /// Session context for relative selections.
        session: Option<String>,
        /// Window target or `next`/`prev`/`last`.
        selection: String,
    },
    /// Rename a window.
    WindowRename {
        /// Window/session target.
        target: Option<String>,
        /// New name.
        name: String,
    },
    /// Close windows or the current window.
    WindowClose {
        /// Session context.
        target: Option<String>,
        /// Explicit window targets.
        targets: Vec<String>,
    },
    /// Reorder a window.
    WindowReorder {
        /// Window target.
        target: Option<String>,
        /// New 1-based index.
        index: Option<u32>,
        /// Place before this window target.
        before: Option<String>,
        /// Place after this window target.
        after: Option<String>,
    },
    /// Shift a window by a relative offset in the window order.
    WindowShift {
        /// Window/session target; session targets resolve the active window.
        target: Option<String>,
        /// Relative index offset (-1 moves left, +1 moves right).
        offset: i32,
    },
    /// Move a window to another session.
    WindowMove {
        /// Window target.
        target: Option<String>,
        /// Destination session.
        to_session: String,
        /// Optional 1-based destination index.
        index: Option<u32>,
    },
    /// Split a pane.
    PaneSplit {
        /// Pane/window/session target.
        target: Option<String>,
        /// Placement direction.
        direction: Direction,
        /// Size of the new pane.
        size: Option<PaneSize>,
        /// Working directory.
        cwd: Option<PathBuf>,
        /// Command to run.
        command: Option<String>,
        /// Do not focus the new pane.
        no_focus: bool,
    },
    /// Close panes or the current pane.
    PaneClose {
        /// Context target.
        target: Option<String>,
        /// Explicit pane targets.
        targets: Vec<String>,
    },
    /// Move focus between panes.
    PaneFocus {
        /// Source pane context.
        target: Option<String>,
        /// Direction.
        direction: FocusDirection,
    },
    /// Swap two panes.
    PaneSwap {
        /// First pane target.
        target: Option<String>,
        /// Second pane target.
        with: String,
    },
    /// Move a pane to another window.
    PaneMove {
        /// Pane target.
        target: Option<String>,
        /// Destination window target.
        to_window: String,
        /// Destination index.
        index: Option<u32>,
        /// Insert before this pane.
        before: Option<String>,
        /// Insert after this pane.
        after: Option<String>,
    },
    /// Zoom or restore a pane.
    PaneZoom {
        /// Pane context.
        target: Option<String>,
        /// `Some(true)` zoom, `Some(false)` restore, `None` toggle.
        mode: Option<bool>,
    },
    /// Resize a pane.
    PaneResize {
        /// Pane target.
        target: Option<String>,
        /// Grow when true, shrink when false.
        grow: bool,
        /// Direction/edge orientation.
        direction: Direction,
        /// Amount.
        amount: PaneSize,
    },
    /// List panes.
    PaneList {
        /// Window/session target.
        target: Option<String>,
        /// Include panes from all sessions.
        all: bool,
    },
    /// Capture pane content.
    PaneCapture {
        /// Pane target.
        target: Option<String>,
        /// Include scrollback.
        scrollback: bool,
        /// Limit to last N lines.
        lines: Option<u32>,
    },
    /// Fetch structured terminal history (scrollback + visible screen rows)
    /// for SCROLL, VISUAL, and SEARCH.
    PaneHistory {
        /// Pane target.
        target: Option<String>,
    },
    /// Send text/keys to a pane.
    PaneSend {
        /// Pane target.
        target: Option<String>,
        /// Bytes to write to the pane PTY.
        data: Vec<u8>,
    },
    /// Hide a pane.
    PaneHide {
        /// Pane target.
        target: Option<String>,
    },
    /// Restore a hidden pane.
    PaneShow {
        /// Pane target.
        target: Option<String>,
    },
    /// Toggle the marked state of a pane.
    PaneMark {
        /// Pane target.
        target: Option<String>,
    },
    /// Focus a specific pane by target.
    PaneSelect {
        /// Pane target.
        target: Option<String>,
    },
    /// Build a full manager view of sessions, windows, panes, and activity.
    ManagerState,
    /// List buffers.
    BufferList,
    /// Show a buffer.
    BufferShow {
        /// Buffer name.
        name: String,
    },
    /// Create or replace a buffer.
    BufferSet {
        /// Buffer name.
        name: String,
        /// Buffer contents.
        data: String,
    },
    /// Paste a buffer into a pane.
    BufferPaste {
        /// Buffer name.
        name: String,
        /// Pane target.
        target: Option<String>,
        /// Append Enter.
        enter: bool,
    },
    /// Delete buffers.
    BufferDelete {
        /// Buffer names.
        names: Vec<String>,
    },
    /// List hooks.
    HookList,
    /// Register a runtime hook.
    HookAdd {
        /// Event name.
        event: String,
        /// Shell command to run.
        run: String,
    },
    /// Remove a hook.
    HookRemove {
        /// Hook id.
        id: String,
    },
    /// Test-run hooks for an event.
    HookTest {
        /// Event name.
        event: String,
    },
    /// Reload configuration from disk.
    ReloadConfig,
    /// Stop the server.
    ServerStop,
    /// Input bytes from an attached client.
    ClientInput {
        /// Raw bytes.
        data: Vec<u8>,
    },
    /// Resize notification from an attached client.
    ClientResize {
        /// Terminal columns.
        cols: u16,
        /// Terminal rows.
        rows: u16,
    },
    /// Detach the calling client.
    ClientDetach,
}

/// Successful responses.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ResponseData {
    /// Empty acknowledgement.
    Ok,
    /// Ping response.
    Pong {
        /// Protocol version.
        version: u32,
    },
    /// Server status.
    Status(ServerStatus),
    /// Created session.
    SessionCreated {
        /// Session information.
        session: SessionInfo,
    },
    /// Session list.
    Sessions {
        /// Sessions.
        sessions: Vec<SessionInfo>,
    },
    /// Attach acknowledgement.
    Attached {
        /// Connection/client id.
        client_id: u64,
        /// Attached session name.
        session: String,
    },
    /// Window information.
    Window {
        /// Window info.
        window: WindowInfo,
    },
    /// Window list.
    Windows {
        /// Windows.
        windows: Vec<WindowInfo>,
    },
    /// Pane information.
    Pane {
        /// Pane info.
        pane: Box<PaneInfo>,
    },
    /// Pane list.
    Panes {
        /// Panes.
        panes: Vec<PaneInfo>,
    },
    /// Captured pane text.
    Capture {
        /// Captured content.
        content: String,
    },
    /// Structured terminal history.
    PaneHistory {
        /// History snapshot.
        history: PaneHistory,
    },
    /// Manager overview of all sessions, windows, and panes.
    ManagerState {
        /// Sessions with nested windows and panes.
        sessions: Vec<ManagerSession>,
    },
    /// Buffer list.
    Buffers {
        /// Buffers.
        buffers: Vec<BufferInfo>,
    },
    /// Buffer content.
    BufferContent {
        /// Buffer name.
        name: String,
        /// Buffer contents.
        content: String,
    },
    /// Hook list.
    Hooks {
        /// Hooks.
        hooks: Vec<HookInfo>,
    },
    /// Single hook.
    Hook {
        /// Hook info.
        hook: HookInfo,
    },
    /// Hook test results.
    HookTest {
        /// Results.
        results: Vec<HookTestResult>,
    },
    /// Exported session data.
    Exported {
        /// Session name.
        session: String,
        /// Export format.
        format: String,
        /// JSON payload.
        data: String,
    },
    /// Imported session.
    Imported {
        /// Session info.
        session: SessionInfo,
    },
    /// Groups mapping.
    Groups {
        /// Groups.
        groups: Vec<GroupInfo>,
    },
    /// Config reload result.
    Reloaded {
        /// Configuration path.
        path: String,
        /// Leader key.
        leader: String,
        /// Configured hooks count.
        hooks: usize,
    },
    /// Server stopping.
    Stopping,
}

/// Session summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    /// Stable id such as `s1`.
    pub id: String,
    /// Session name.
    pub name: String,
    /// Window count.
    pub windows: usize,
    /// Attached client count.
    pub attached_clients: usize,
    /// Whether this is the default/active session.
    pub active: bool,
    /// Group name when assigned.
    pub group: Option<String>,
    /// Creation order sequence.
    pub created_seq: u64,
}

/// Window summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    /// Stable id such as `w1`.
    pub id: String,
    /// Session name.
    pub session: String,
    /// 1-based index.
    pub index: u32,
    /// Window name.
    pub name: String,
    /// Whether this is the active window.
    pub active: bool,
    /// Number of panes.
    pub pane_count: usize,
    /// Whether a pane is zoomed.
    pub zoomed: bool,
}

/// Pane summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneInfo {
    /// Stable id such as `p1`.
    pub id: String,
    /// Window id.
    pub window_id: String,
    /// Window index.
    pub window_index: u32,
    /// Window name.
    pub window_name: String,
    /// Session name.
    pub session: String,
    /// 1-based pane index within the window.
    pub index: u32,
    /// Pane title.
    pub title: String,
    /// Whether active in its window.
    pub active: bool,
    /// Whether zoomed.
    pub zoomed: bool,
    /// Whether hidden.
    pub hidden: bool,
    /// Whether marked.
    pub marked: bool,
    /// Working directory.
    pub cwd: Option<String>,
    /// Spawned command.
    pub command: Option<String>,
    /// Pane width.
    pub width: u16,
    /// Pane height.
    pub height: u16,
    /// Pane outer workspace x offset.
    #[serde(default)]
    pub x: u16,
    /// Pane outer workspace y offset.
    #[serde(default)]
    pub y: u16,
    /// Pane content viewport workspace x offset.
    #[serde(default)]
    pub content_x: u16,
    /// Pane content viewport workspace y offset.
    #[serde(default)]
    pub content_y: u16,
    /// Pane content viewport width in terminal cells.
    #[serde(default)]
    pub content_width: u16,
    /// Pane content viewport height in terminal cells.
    #[serde(default)]
    pub content_height: u16,
    /// Process id when available.
    pub pid: Option<u32>,
    /// Process and agent activity.
    #[serde(default)]
    pub activity: ProcessActivity,
}

/// Pane entry in a manager overview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagerPane {
    /// Stable pane id.
    pub id: String,
    /// 1-based index within the window layout.
    pub index: u32,
    /// Pane title.
    pub title: String,
    /// Whether active in its window.
    pub active: bool,
    /// Whether zoomed.
    pub zoomed: bool,
    /// Whether hidden.
    pub hidden: bool,
    /// Whether marked.
    pub marked: bool,
    /// Spawned command, when one was supplied.
    pub command: Option<String>,
    /// Working directory.
    pub cwd: Option<String>,
    /// Process id.
    pub pid: Option<u32>,
    /// Pane width.
    pub width: u16,
    /// Pane height.
    pub height: u16,
    /// Process activity.
    pub activity: ProcessActivity,
}

/// Window entry in a manager overview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagerWindow {
    /// Stable window id.
    pub id: String,
    /// 1-based window index.
    pub index: u32,
    /// Window name.
    pub name: String,
    /// Whether active in its session.
    pub active: bool,
    /// Whether a pane is zoomed.
    pub zoomed: bool,
    /// Panes in layout order.
    pub panes: Vec<ManagerPane>,
}

/// Session entry in a manager overview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagerSession {
    /// Stable session id.
    pub id: String,
    /// Session name.
    pub name: String,
    /// Whether this is the engine's active/default session.
    pub active: bool,
    /// Group name when assigned.
    pub group: Option<String>,
    /// Attached client count.
    pub attached_clients: usize,
    /// Windows in index order.
    pub windows: Vec<ManagerWindow>,
}

/// Buffer metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BufferInfo {
    /// Buffer name.
    pub name: String,
    /// Byte length.
    pub size: usize,
}

/// Hook metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookInfo {
    /// Hook id.
    pub id: String,
    /// Event name.
    pub event: String,
    /// Command.
    pub run: String,
    /// Source (`config` or `runtime`).
    pub source: String,
}

/// Hook test result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookTestResult {
    /// Hook id.
    pub id: String,
    /// Command.
    pub run: String,
    /// Exit code when successful.
    pub exit_code: Option<i32>,
    /// Captured output summary.
    pub output: String,
}

/// Session group summary.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupInfo {
    /// Group name.
    pub name: String,
    /// Session names.
    pub sessions: Vec<String>,
}

/// Server status payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus {
    /// Lugterm version.
    pub version: String,
    /// Protocol version.
    pub protocol: u32,
    /// Server process id.
    pub pid: u32,
    /// Uptime in milliseconds.
    pub uptime_ms: u64,
    /// Session count.
    pub sessions: usize,
    /// Attached client count.
    pub clients: usize,
    /// Unix socket path.
    pub socket: String,
    /// Configuration path.
    pub config: String,
    /// Leader key.
    pub leader: String,
}

/// Window entry in an attach snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSummary {
    /// Stable window id.
    #[serde(default)]
    pub id: String,
    /// Window index.
    pub index: u32,
    /// Window name.
    pub name: String,
    /// Whether active.
    pub active: bool,
    /// Number of panes.
    pub panes: usize,
    /// Number of panes currently running a foreground process.
    #[serde(default)]
    pub running: usize,
}

/// Rendered pane view inside an attach snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneView {
    /// Pane id.
    pub id: String,
    /// Absolute x offset.
    pub x: u16,
    /// Absolute y offset.
    pub y: u16,
    /// Width.
    pub width: u16,
    /// Height.
    pub height: u16,
    /// Whether active.
    pub active: bool,
    /// Whether zoomed.
    pub zoomed: bool,
    /// ANSI-styled rows.
    pub lines: Vec<String>,
    /// Cursor column relative to pane.
    pub cursor_x: u16,
    /// Cursor row relative to pane.
    pub cursor_y: u16,
    /// Cursor visible.
    pub cursor_visible: bool,
    /// Application cursor key mode.
    pub app_cursor: bool,
    /// 1-based pane index in the window.
    #[serde(default)]
    pub index: u32,
    /// Pane title.
    #[serde(default)]
    pub title: String,
    /// Pane working directory when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Whether the pane is marked.
    #[serde(default)]
    pub marked: bool,
    /// Process and agent activity.
    #[serde(default)]
    pub activity: ProcessActivity,
    /// Inner content x offset.
    #[serde(default)]
    pub content_x: u16,
    /// Inner content y offset.
    #[serde(default)]
    pub content_y: u16,
    /// Inner content width (terminal columns).
    #[serde(default)]
    pub content_width: u16,
    /// Inner content height (terminal rows).
    #[serde(default)]
    pub content_height: u16,
    /// Absolute terminal line shown at visible viewport row zero.
    #[serde(default)]
    pub viewport_top_line: u64,
    /// Monotonic terminal content revision.
    #[serde(default)]
    pub revision: u64,
    /// Number of retained scrollback rows before the visible grid.
    #[serde(default)]
    pub scrollback_len: u64,
    /// Total rows available in scrollback plus the visible grid.
    #[serde(default)]
    pub total_lines: u64,
}

/// One styled terminal row in scrollback order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryLine {
    /// Plain text with trailing blank cells trimmed.
    pub text: String,
    /// ANSI SGR styled row.
    pub ansi: String,
    /// Whether this row continues the previous logical row (terminal wrap).
    #[serde(default)]
    pub wrapped: bool,
}

/// Authoritative pane history used by SCROLL, VISUAL, and SEARCH.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneHistory {
    /// Stable pane id.
    pub pane_id: String,
    /// Terminal columns.
    pub cols: u16,
    /// Visible terminal rows.
    pub rows: u16,
    /// Scrollback rows before the visible grid.
    pub scrollback_len: usize,
    /// Absolute line number at the live viewport top.
    pub viewport_top_line: u64,
    /// Absolute line number of the first retained history row.
    #[serde(default)]
    pub base_line: u64,
    /// Monotonic content revision.
    pub revision: u64,
    /// Live PTY cursor column.
    pub cursor_x: u16,
    /// Live PTY cursor row.
    pub cursor_y: u16,
    /// Rows oldest to newest: scrollback followed by visible grid.
    pub lines: Vec<HistoryLine>,
}

/// Snapshot pushed to attached clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    /// Session id.
    pub session_id: String,
    /// Session name.
    pub session: String,
    /// Content width (terminal columns).
    pub width: u16,
    /// Content height (terminal rows excluding the client status bar).
    pub height: u16,
    /// Sessions known to the server (for session selection).
    #[serde(default)]
    pub sessions: Vec<SessionInfo>,
    /// Windows in the session.
    pub windows: Vec<WindowSummary>,
    /// Active window name.
    pub active_window: Option<String>,
    /// Active window index.
    #[serde(default)]
    pub active_window_index: Option<u32>,
    /// Visible panes in the active window.
    pub panes: Vec<PaneView>,
    /// Active pane id.
    pub active_pane: Option<String>,
    /// Leader key string (for the attach client).
    pub leader: String,
    /// Whether any pane is marked.
    pub marked: Vec<String>,
    /// UI configuration for the attached client.
    #[serde(default)]
    pub ui: Box<UiConfig>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_round_trips_through_json() {
        let request = Request::PaneSplit {
            target: Some("dev:1".to_owned()),
            direction: Direction::Down,
            size: Some(PaneSize::Percent(30)),
            cwd: None,
            command: Some("echo hi".to_owned()),
            no_focus: false,
        };
        let json = serde_json::to_string(&request).unwrap();
        let decoded: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(
            serde_json::to_value(&decoded).unwrap(),
            serde_json::to_value(&request).unwrap()
        );
    }

    #[test]
    fn messages_round_trip() {
        let message = ClientMessage::Request {
            id: 7,
            request: Request::SessionList,
        };
        let json = serde_json::to_string(&message).unwrap();
        assert!(json.contains("\"type\":\"request\""));
        let decoded: ClientMessage = serde_json::from_str(&json).unwrap();
        match decoded {
            ClientMessage::Request { id, .. } => assert_eq!(id, 7),
            _ => panic!("unexpected message"),
        }
    }
}
