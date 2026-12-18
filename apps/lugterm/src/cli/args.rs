//! Clap command definitions for Lugterm.

use std::path::PathBuf;

use clap::{ArgAction, ArgGroup, Args, Parser, Subcommand, ValueEnum};

use crate::layout::{Direction as WireDirection, FocusDirection as WireFocus, PaneSize};

/// A modern, keyboard-first terminal multiplexer.
#[derive(Debug, Parser)]
#[command(
    name = "lugterm",
    version,
    about = "A modern, keyboard-first terminal multiplexer",
    after_help = "EXAMPLES:\n  lugterm connect dev\n  lugterm session new dev\n  lugterm session list\n  lugterm attach dev\n  lugterm new dev -d\n  lugterm pane split --direction down\n  lugterm split --direction right\n\nUse 'lugterm <COMMAND> --help' for more information."
)]
pub struct Cli {
    /// Global options accepted before or after subcommands.
    #[command(flatten)]
    pub global: GlobalArgs,
    /// Command to run.
    #[command(subcommand)]
    pub command: Command,
}

/// Global CLI options.
#[derive(Debug, Clone, Args)]
pub struct GlobalArgs {
    /// Configuration file override
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,
    /// Server control socket override
    #[arg(long, global = true, value_name = "PATH")]
    pub socket: Option<PathBuf>,
    /// Emit machine-readable JSON output
    #[arg(long, global = true)]
    pub json: bool,
    /// Increase diagnostic verbosity (-v debug, -vv trace)
    #[arg(short = 'v', long, global = true, action = ArgAction::Count)]
    pub verbose: u8,
    /// Target session, window, pane, or group (repeatable)
    #[arg(short = 't', long, global = true, value_name = "TARGET")]
    pub target: Vec<String>,
    /// Skip interactive confirmation prompts
    #[arg(short = 'y', long, global = true)]
    pub yes: bool,
}

/// Top-level commands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Manage sessions
    #[command(visible_alias = "s")]
    Session {
        /// Session operation
        #[command(subcommand)]
        command: SessionCommand,
    },
    /// Manage windows
    #[command(visible_alias = "w")]
    Window {
        /// Window operation
        #[command(subcommand)]
        command: WindowCommand,
    },
    /// Manage panes
    #[command(visible_alias = "p")]
    Pane {
        /// Pane operation
        #[command(subcommand)]
        command: PaneCommand,
    },
    /// Manage internal buffers
    #[command(visible_alias = "b")]
    Buffer {
        /// Buffer operation
        #[command(subcommand)]
        command: BufferCommand,
    },
    /// Inspect and validate configuration
    #[command(visible_alias = "cfg")]
    Config {
        /// Configuration operation
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Control the background server
    #[command(visible_alias = "srv")]
    Server {
        /// Server operation
        #[command(subcommand)]
        command: ServerCommand,
    },
    /// Manage automation hooks
    #[command(visible_alias = "hk")]
    Hook {
        /// Hook operation
        #[command(subcommand)]
        command: HookCommand,
    },
    /// Inspect server and session state
    #[command(visible_alias = "st")]
    Status,
    /// Diagnose the environment and installation
    #[command(visible_alias = "doc")]
    Doctor,
    /// Generate shell completions
    #[command(visible_alias = "comp")]
    Completion {
        /// Shell to generate completions for
        #[arg(value_enum, value_name = "SHELL")]
        shell: CompletionShell,
    },

    /// Create a session (shortcut for `session new`)
    New(SessionNewArgs),
    /// List sessions (shortcut for `session list`)
    Ls,
    /// Connect to a session: attach if it exists, create it otherwise
    #[command(visible_alias = "c")]
    Connect(ConnectArgs),
    /// Attach to a session (shortcut for `session attach`)
    #[command(visible_alias = "a")]
    Attach(SessionAttachArgs),
    /// Detach clients from a session (shortcut for `session detach`)
    Detach(SessionDetachArgs),
    /// Close sessions (shortcut for `session close`)
    Kill(SessionCloseArgs),
    /// Split the active pane (shortcut for `pane split`)
    Split(PaneSplitArgs),
}

/// Session commands.
#[derive(Debug, Subcommand)]
pub enum SessionCommand {
    /// Create a new session
    #[command(visible_alias = "n")]
    New(SessionNewArgs),
    /// List sessions
    #[command(visible_alias = "ls")]
    List,
    /// Attach to a session
    #[command(visible_alias = "a")]
    Attach(SessionAttachArgs),
    /// Detach attached clients from a session
    Detach(SessionDetachArgs),
    /// Switch attached clients to another session
    #[command(visible_alias = "sw")]
    Switch(SessionSwitchArgs),
    /// Rename a session
    #[command(visible_alias = "rn")]
    Rename(SessionRenameArgs),
    /// Close sessions
    #[command(visible_alias = "rm")]
    Close(SessionCloseArgs),
    /// Export a session as JSON
    Export(SessionExportArgs),
    /// Import a session from JSON (file or stdin)
    Import(SessionImportArgs),
    /// Manage session groups
    Group(SessionGroupArgs),
}

/// Session group commands.
#[derive(Debug, Args)]
pub struct SessionGroupArgs {
    /// Group operation
    #[command(subcommand)]
    pub command: SessionGroupCommand,
}

/// Session group subcommands.
#[derive(Debug, Subcommand)]
pub enum SessionGroupCommand {
    /// Add sessions to a group
    Add {
        /// Group name
        group: String,
        /// Session targets
        #[arg(value_name = "SESSION", required = true)]
        sessions: Vec<String>,
    },
    /// Remove sessions from a group
    Remove {
        /// Group name
        group: String,
        /// Session targets
        #[arg(value_name = "SESSION", required = true)]
        sessions: Vec<String>,
    },
    /// List session groups
    List,
    /// Delete a group
    Delete {
        /// Group name
        group: String,
    },
}

/// Arguments for creating a session.
#[derive(Debug, Clone, Args)]
pub struct SessionNewArgs {
    /// Session name (generated when omitted)
    #[arg(value_name = "NAME")]
    pub name: Option<String>,
    /// Create the session without attaching
    #[arg(short = 'd', long)]
    pub detach: bool,
    /// Working directory for the initial pane
    #[arg(long, value_name = "PATH")]
    pub cwd: Option<PathBuf>,
    /// Command to run instead of the default shell
    #[arg(long = "cmd", value_name = "COMMAND")]
    pub command: Option<String>,
}

/// Arguments for connecting to (or creating) a session.
#[derive(Debug, Clone, Args)]
pub struct ConnectArgs {
    /// Session name (existing session to attach to, or new session to create;
    /// defaults to the active session, or a new session when none exist)
    #[arg(value_name = "SESSION")]
    pub session: Option<String>,
    /// Working directory when creating a new session
    #[arg(long, value_name = "PATH")]
    pub cwd: Option<PathBuf>,
    /// Command to run when creating a new session
    #[arg(long = "cmd", value_name = "COMMAND")]
    pub command: Option<String>,
}

/// Arguments for attaching to a session.
#[derive(Debug, Clone, Args)]
pub struct SessionAttachArgs {
    /// Session target (defaults to the latest session)
    #[arg(value_name = "SESSION")]
    pub session: Option<String>,
}

/// Arguments for detaching clients from a session.
#[derive(Debug, Clone, Args)]
pub struct SessionDetachArgs {
    /// Session target
    #[arg(value_name = "SESSION")]
    pub session: Option<String>,
}

/// Arguments for switching sessions.
#[derive(Debug, Clone, Args)]
pub struct SessionSwitchArgs {
    /// Destination session
    #[arg(value_name = "SESSION")]
    pub session: Option<String>,
}

/// Arguments for renaming a session.
#[derive(Debug, Clone, Args)]
pub struct SessionRenameArgs {
    /// New session name
    #[arg(value_name = "NAME")]
    pub name: String,
}

/// Arguments for closing sessions.
#[derive(Debug, Clone, Args)]
pub struct SessionCloseArgs {
    /// Session targets to close
    #[arg(value_name = "SESSION")]
    pub sessions: Vec<String>,
}

/// Arguments for exporting a session.
#[derive(Debug, Clone, Args)]
pub struct SessionExportArgs {
    /// Write export data to this file instead of stdout
    #[arg(long, value_name = "FILE")]
    pub to: Option<PathBuf>,
    /// Include scrollback content
    #[arg(long)]
    pub scrollback: bool,
}

/// Arguments for importing a session.
#[derive(Debug, Clone, Args)]
pub struct SessionImportArgs {
    /// Input file (defaults to stdin; '-' also reads stdin)
    #[arg(value_name = "FILE")]
    pub file: Option<String>,
    /// Name for the imported session
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
}

/// Window commands.
#[derive(Debug, Subcommand)]
pub enum WindowCommand {
    /// Create a new window
    #[command(visible_alias = "n")]
    New(WindowNewArgs),
    /// List windows
    #[command(visible_alias = "ls")]
    List,
    /// Select a window (target or next/prev/last)
    #[command(visible_alias = "sel")]
    Select {
        /// Window target or next/prev/last
        selection: String,
    },
    /// Rename a window
    #[command(visible_alias = "rn")]
    Rename {
        /// New name
        name: String,
    },
    /// Close windows
    #[command(visible_alias = "rm")]
    Close {
        /// Window targets
        #[arg(value_name = "WINDOW")]
        windows: Vec<String>,
    },
    /// Reorder a window
    #[command(group = ArgGroup::new("reorder_anchor").required(true).multiple(false).args(["index", "before", "after"]))]
    Reorder {
        /// New 1-based index
        #[arg(long, value_name = "N")]
        index: Option<u32>,
        /// Place before this window
        #[arg(long, value_name = "TARGET")]
        before: Option<String>,
        /// Place after this window
        #[arg(long, value_name = "TARGET")]
        after: Option<String>,
    },
    /// Move a window to another session
    #[command(visible_alias = "mv")]
    Move {
        /// Destination session
        #[arg(long = "to-session", value_name = "SESSION")]
        to_session: String,
        /// Destination index
        #[arg(long, value_name = "N")]
        index: Option<u32>,
    },
}

/// Arguments for creating a window.
#[derive(Debug, Clone, Args)]
pub struct WindowNewArgs {
    /// Window name
    #[arg(value_name = "NAME")]
    pub name: Option<String>,
    /// Working directory for the initial pane
    #[arg(long, value_name = "PATH")]
    pub cwd: Option<PathBuf>,
    /// Command to run instead of the default shell
    #[arg(long = "cmd", value_name = "COMMAND")]
    pub command: Option<String>,
    /// Explicit 1-based window index
    #[arg(long, value_name = "N")]
    pub index: Option<u32>,
    /// Create without focusing the new window
    #[arg(long)]
    pub no_focus: bool,
}

/// Pane commands.
#[derive(Debug, Subcommand)]
pub enum PaneCommand {
    /// Split a pane
    #[command(visible_alias = "sp")]
    Split(PaneSplitArgs),
    /// Close panes
    #[command(visible_alias = "rm")]
    Close {
        /// Pane targets
        #[arg(value_name = "PANE")]
        panes: Vec<String>,
    },
    /// Move focus between panes
    #[command(visible_alias = "f")]
    Focus {
        /// Direction: left, right, up, down, next, prev, last
        #[arg(value_enum, value_name = "DIRECTION")]
        direction: CliFocusDirection,
    },
    /// Swap two panes
    #[command(visible_alias = "sw")]
    Swap {
        /// Pane to swap with
        #[arg(long, value_name = "TARGET")]
        with: String,
    },
    /// Move a pane to another window
    #[command(visible_alias = "mv")]
    Move {
        /// Destination window
        #[arg(long = "to", value_name = "WINDOW")]
        to: String,
        /// Optional destination index
        #[arg(long, value_name = "N")]
        index: Option<u32>,
        /// Insert before this pane
        #[arg(long, value_name = "TARGET")]
        before: Option<String>,
        /// Insert after this pane
        #[arg(long, value_name = "TARGET")]
        after: Option<String>,
    },
    /// Zoom or restore the active pane
    #[command(visible_alias = "z")]
    Zoom {
        /// Zoom the active pane
        #[arg(long, conflicts_with = "off")]
        on: bool,
        /// Restore the active pane
        #[arg(long)]
        off: bool,
    },
    /// Resize a pane
    #[command(visible_alias = "rs", group = ArgGroup::new("resize_operation").required(true).multiple(false).args(["grow", "shrink"]))]
    Resize {
        /// Grow the pane
        #[arg(long, value_enum, value_name = "DIRECTION")]
        grow: Option<CliEdge>,
        /// Shrink the pane
        #[arg(long, value_enum, value_name = "DIRECTION")]
        shrink: Option<CliEdge>,
        /// Amount in cells or percent
        #[arg(long, value_name = "AMOUNT")]
        by: PaneSize,
    },
    /// List panes
    #[command(visible_alias = "ls")]
    List {
        /// List panes across all sessions
        #[arg(long)]
        all: bool,
    },
    /// Capture pane content
    #[command(visible_alias = "cap")]
    Capture {
        /// Include scrollback history
        #[arg(long)]
        scrollback: bool,
        /// Limit to the last N lines
        #[arg(long, value_name = "N")]
        lines: Option<u32>,
        /// Store the capture in a named buffer
        #[arg(long, value_name = "NAME")]
        to_buffer: Option<String>,
        /// Write the capture to a file
        #[arg(long, value_name = "FILE", conflicts_with = "to_buffer")]
        to: Option<PathBuf>,
    },
    /// Send text or keys to a pane
    #[command(group = ArgGroup::new("send_payload").required(true).args(["text", "stdin", "keys"]))]
    Send {
        /// Literal text to send
        #[arg(value_name = "TEXT")]
        text: Vec<String>,
        /// Read raw text from stdin
        #[arg(long)]
        stdin: bool,
        /// Append an Enter key after the text
        #[arg(long)]
        enter: bool,
        /// Send key notation such as C-c or Enter (space separated)
        #[arg(long, value_name = "KEYS")]
        keys: Option<String>,
    },
    /// Hide a pane without closing it
    Hide,
    /// Restore a hidden pane
    Show,
    /// Toggle the marked state of a pane
    Mark,
}

/// Arguments for splitting a pane.
#[derive(Debug, Clone, Args)]
pub struct PaneSplitArgs {
    /// Placement direction
    #[arg(
        short = 'D',
        long,
        value_enum,
        value_name = "DIRECTION",
        default_value = "right"
    )]
    pub direction: CliDirection,
    /// Size in cells or percent
    #[arg(short = 's', long, value_name = "SIZE")]
    pub size: Option<PaneSize>,
    /// Working directory for the new pane
    #[arg(long, value_name = "PATH")]
    pub cwd: Option<PathBuf>,
    /// Command to run instead of the default shell
    #[arg(long = "cmd", value_name = "COMMAND")]
    pub command: Option<String>,
    /// Create without focusing the new pane
    #[arg(long)]
    pub no_focus: bool,
}

/// Split placement direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliDirection {
    Right,
    Down,
    Left,
    Up,
}

impl From<CliDirection> for WireDirection {
    fn from(direction: CliDirection) -> Self {
        match direction {
            CliDirection::Right => Self::Right,
            CliDirection::Down => Self::Down,
            CliDirection::Left => Self::Left,
            CliDirection::Up => Self::Up,
        }
    }
}

/// Resize edge direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliEdge {
    Right,
    Left,
    Down,
    Up,
}

impl From<CliEdge> for WireDirection {
    fn from(direction: CliEdge) -> Self {
        match direction {
            CliEdge::Right => Self::Right,
            CliEdge::Left => Self::Left,
            CliEdge::Down => Self::Down,
            CliEdge::Up => Self::Up,
        }
    }
}

/// Focus movement direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliFocusDirection {
    Left,
    Right,
    Up,
    Down,
    Next,
    Prev,
    Last,
}

impl From<CliFocusDirection> for WireFocus {
    fn from(direction: CliFocusDirection) -> Self {
        match direction {
            CliFocusDirection::Left => Self::Left,
            CliFocusDirection::Right => Self::Right,
            CliFocusDirection::Up => Self::Up,
            CliFocusDirection::Down => Self::Down,
            CliFocusDirection::Next => Self::Next,
            CliFocusDirection::Prev => Self::Prev,
            CliFocusDirection::Last => Self::Last,
        }
    }
}

/// Buffer commands.
#[derive(Debug, Subcommand)]
pub enum BufferCommand {
    /// List buffers
    #[command(visible_alias = "ls")]
    List,
    /// Show a buffer
    #[command(visible_alias = "cat")]
    Show {
        /// Buffer name
        name: String,
    },
    /// Create or replace a buffer
    Set {
        /// Buffer name
        name: String,
        /// Source file, or - for stdin (stdin when omitted)
        #[arg(value_name = "FILE")]
        file: Option<String>,
    },
    /// Paste a buffer into a pane
    Paste {
        /// Buffer name
        name: String,
        /// Append Enter
        #[arg(long)]
        enter: bool,
    },
    /// Delete buffers
    #[command(visible_alias = "rm")]
    Delete {
        /// Buffer names
        #[arg(value_name = "NAME", required = true)]
        names: Vec<String>,
    },
}

/// Configuration commands.
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print the resolved configuration file path
    Path,
    /// Display effective configuration
    Show {
        /// Show the merged effective configuration (default)
        #[arg(long)]
        effective: bool,
    },
    /// Read one configuration key
    Get {
        /// Key: leader, shell, scrollback, hooks
        key: String,
    },
    /// Validate configuration syntax and values
    Validate {
        /// Configuration file to validate (defaults to configured path)
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
    },
}

/// Server lifecycle commands.
#[derive(Debug, Subcommand)]
pub enum ServerCommand {
    /// Start the background server
    Start,
    /// Run the server in the foreground
    Run,
    /// Stop the background server
    Stop,
    /// Restart the background server (terminates live sessions)
    Restart,
    /// Reload configuration without dropping sessions
    Reload,
    /// Show server status
    Status,
}

/// Hook commands.
#[derive(Debug, Subcommand)]
pub enum HookCommand {
    /// List hooks
    #[command(visible_alias = "ls")]
    List,
    /// Register a runtime hook
    Add {
        /// Hook event name
        event: String,
        /// Shell command to run
        #[arg(long, value_name = "COMMAND")]
        run: String,
    },
    /// Remove a runtime hook
    #[command(visible_alias = "rm")]
    Remove {
        /// Hook id
        id: String,
    },
    /// Run hooks for an event and show their output
    Test {
        /// Event name
        event: String,
    },
}

/// Supported completion shells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    Bash,
    Zsh,
    Fish,
    Nushell,
}

impl Command {
    /// Canonical command path used in tracing and error messages.
    pub fn canonical_name(&self) -> &'static str {
        match self {
            Self::Connect(_) => "connect",
            Self::Session { .. }
            | Self::New(_)
            | Self::Ls
            | Self::Attach(_)
            | Self::Detach(_)
            | Self::Kill(_) => "session",
            Self::Window { .. } => "window",
            Self::Pane { .. } | Self::Split(_) => "pane",
            Self::Buffer { .. } => "buffer",
            Self::Config { .. } => "config",
            Self::Server { .. } => "server",
            Self::Hook { .. } => "hook",
            Self::Status => "status",
            Self::Doctor => "doctor",
            Self::Completion { .. } => "completion",
        }
    }
}
