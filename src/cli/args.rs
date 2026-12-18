//! Canonical Clap command definitions for Lugterm.
//!
//! This module is the single source of truth for parsing, help, aliases,
//! completions, man pages, and command discovery. Commands whose application
//! runtime is not implemented yet are still registered here so their syntax
//! and validation contract is stable, but they are explicitly marked planned
//! and fail with `not_implemented` when invoked.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use clap::{Args, Parser, Subcommand, ValueEnum};

use super::output::{ColorChoice, OutputFormat};

/// Shortcut commands that map to a canonical command path.
///
/// The shortcut itself is registered in clap so parsing, help, and completions
/// include it; the canonical path is used for status and error reporting.
pub const QUICK_COMMANDS: &[(&str, &[&str])] = &[
    ("new", &["session", "new"]),
    ("ls", &["session", "list"]),
    ("attach", &["session", "attach"]),
    ("detach", &["session", "detach"]),
    ("kill", &["session", "close"]),
    ("split", &["pane", "split"]),
];

/// Commands that are implemented and operational in this build.
pub const IMPLEMENTED_PATHS: &[&[&str]] = &[
    &["doctor"],
    &["completion"],
    &["commands"],
    &["help"],
    &["man"],
];

/// Returns the canonical target path for a top-level quick command name.
pub fn quick_command_target(name: &str) -> Option<&'static [&'static str]> {
    QUICK_COMMANDS
        .iter()
        .find(|(quick, _)| *quick == name)
        .map(|(_, target)| *target)
}

/// Returns `true` when a canonical command path is implemented in this build.
pub fn is_implemented_path(tokens: &[String]) -> bool {
    let parts: Vec<&str> = tokens.iter().map(String::as_str).collect();
    is_implemented_parts(&parts)
}

/// Returns `true` when canonical path segments name an implemented command.
pub fn is_implemented_parts(parts: &[&str]) -> bool {
    IMPLEMENTED_PATHS.contains(&parts)
}

/// Returns the missing application subsystem for a canonical command path.
pub fn planned_area_for_parts(parts: &[&str]) -> &'static str {
    match parts.first().copied() {
        Some("session" | "window" | "pane" | "buffer" | "status") => "session runtime",
        Some("config") => "configuration system",
        Some("server" | "hook") => "server runtime",
        _ => "application runtime",
    }
}

/// Top-level command-line parser for Lugterm.
#[derive(Debug, Parser)]
#[command(
    name = "lugterm",
    version,
    about = "A modern, keyboard-first terminal multiplexer",
    long_about = None,
    disable_help_subcommand = true,
    arg_required_else_help = false,
    infer_subcommands = false
)]
pub struct Cli {
    /// Global options accepted before or after any subcommand.
    #[command(flatten)]
    pub global: GlobalArgs,
    /// Subcommand to execute. Omit to display help.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Global options accepted before or after subcommands.
#[derive(Debug, Clone, Args)]
pub struct GlobalArgs {
    /// Select a session, window, pane, or other target (repeatable)
    #[arg(short = 't', long, value_name = "TARGET", global = true)]
    pub target: Vec<String>,
    /// Output format: human, json, or jsonl
    #[arg(
        short = 'o',
        long,
        value_enum,
        value_name = "FORMAT",
        global = true,
        conflicts_with = "json"
    )]
    pub output: Option<OutputFormat>,
    /// Shorthand for --output json
    #[arg(long, global = true)]
    pub json: bool,
    /// Suppress informational diagnostics and startup notices
    #[arg(short = 'q', long, global = true)]
    pub quiet: bool,
    /// Increase diagnostic verbosity (-v debug, -vv trace)
    #[arg(short = 'v', long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,
    /// Skip confirmation prompts
    #[arg(short = 'y', long, global = true)]
    pub yes: bool,
    /// Override applicable safety checks
    #[arg(short = 'f', long, global = true)]
    pub force: bool,
    /// Preview an operation without executing it
    #[arg(long, global = true)]
    pub dry_run: bool,
    /// Control color output: auto, always, never
    #[arg(long, value_enum, value_name = "WHEN", global = true)]
    pub color: Option<ColorChoice>,
    /// Override the configuration file path
    #[arg(long, value_name = "PATH", global = true)]
    pub config: Option<PathBuf>,
    /// Override the server control socket path
    #[arg(long, value_name = "PATH", global = true)]
    pub socket: Option<PathBuf>,
    /// Operation timeout (for example 500ms, 5s, 2m)
    #[arg(long, value_name = "TIME", global = true)]
    pub timeout: Option<OperationTimeout>,
}

impl GlobalArgs {
    /// Resolves the requested output format, honoring `--json` shorthand.
    pub fn output_format(&self) -> OutputFormat {
        if self.json {
            OutputFormat::Json
        } else {
            self.output.unwrap_or(OutputFormat::Human)
        }
    }
}

/// Top-level commands and aliases.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create, manage, and switch sessions
    #[command(visible_alias = "s")]
    Session {
        /// Session operation to run
        #[command(subcommand)]
        command: SessionCommand,
    },
    /// Manage windows within sessions
    #[command(visible_alias = "w")]
    Window {
        /// Window operation to run
        #[command(subcommand)]
        command: WindowCommand,
    },
    /// Split, resize, and navigate panes
    #[command(visible_alias = "p")]
    Pane {
        /// Pane operation to run
        #[command(subcommand)]
        command: PaneCommand,
    },
    /// Manage text buffers
    #[command(visible_alias = "b")]
    Buffer {
        /// Buffer operation to run
        #[command(subcommand)]
        command: BufferCommand,
    },
    /// Inspect and validate configuration
    #[command(visible_alias = "cfg")]
    Config {
        /// Configuration operation to run
        #[command(subcommand)]
        command: ConfigCommand,
    },
    /// Control the background server
    #[command(visible_alias = "srv")]
    Server {
        /// Server operation to run
        #[command(subcommand)]
        command: ServerCommand,
    },
    /// Manage automation hooks
    #[command(visible_alias = "hk")]
    Hook {
        /// Hook operation to run
        #[command(subcommand)]
        command: HookCommand,
    },
    /// Inspect current state and focused context
    #[command(
        visible_alias = "st",
        after_help = "EXAMPLES:\n  lugterm status\n  lugterm status --json"
    )]
    Status,
    /// Diagnose environment and installation
    #[command(
        visible_alias = "doc",
        after_help = "EXAMPLES:\n  lugterm doctor\n  lugterm doctor --json\n  lugterm doctor --config ./config.kdl --socket /tmp/lugterm.sock\n  lugterm doc --color never"
    )]
    Doctor,
    /// Generate shell completion scripts
    #[command(
        visible_alias = "comp",
        after_help = "EXAMPLES:\n  lugterm completion bash > /tmp/lugterm.bash\n  lugterm comp zsh > ~/.zfunc/_lugterm\n  lugterm completion fish > ~/.config/fish/completions/lugterm.fish\n  lugterm completion nushell > lugterm.nu"
    )]
    Completion {
        /// Target shell
        #[arg(value_enum, value_name = "SHELL")]
        shell: CompletionShell,
    },
    /// List registered commands for humans and scripts
    #[command(
        after_help = "EXAMPLES:\n  lugterm commands\n  lugterm commands --all\n  lugterm commands --all --json"
    )]
    Commands {
        /// Include planned commands that are not operational yet
        #[arg(long)]
        all: bool,
    },
    /// Display help for lugterm or a specific command
    #[command(
        after_help = "EXAMPLES:\n  lugterm help\n  lugterm help session new\n  lugterm help --all"
    )]
    Help {
        /// Show the complete command reference, including planned commands
        #[arg(long)]
        all: bool,
        /// Command path to display help for (for example: session new)
        #[arg(value_name = "COMMAND", num_args = 0..)]
        command: Vec<String>,
    },
    /// Generate a roff man page for lugterm or a command
    #[command(
        after_help = "EXAMPLES:\n  lugterm man\n  lugterm man pane split > lugterm-pane-split.1"
    )]
    Man {
        /// Command path to render (omit for the root man page)
        #[arg(value_name = "COMMAND", num_args = 0..)]
        command: Vec<String>,
    },

    /// Create a new session (shortcut for `session new`)
    #[command(
        after_help = "EXAMPLES:\n  lugterm new dev\n  lugterm new dev -d\n  lugterm new dev --cwd ~/src --cmd hx ."
    )]
    New(SessionNewArgs),
    /// List sessions (shortcut for `session list`)
    #[command(
        after_help = "EXAMPLES:\n  lugterm ls\n  lugterm ls --json\n  lugterm ls --group work"
    )]
    Ls(SessionListArgs),
    /// Attach to a session (shortcut for `session attach`)
    #[command(
        visible_alias = "a",
        after_help = "EXAMPLES:\n  lugterm attach dev\n  lugterm a dev\n  lugterm attach -t dev"
    )]
    Attach(SessionAttachArgs),
    /// Detach the current client (shortcut for `session detach`)
    #[command(after_help = "EXAMPLES:\n  lugterm detach\n  lugterm detach client-2")]
    Detach(SessionDetachArgs),
    /// Close sessions (shortcut for `session close`)
    #[command(
        after_help = "EXAMPLES:\n  lugterm kill dev\n  lugterm kill -t dev\n  lugterm kill dev staging --yes"
    )]
    Kill(SessionCloseArgs),
    /// Split the active pane (shortcut for `pane split`)
    #[command(
        after_help = "EXAMPLES:\n  lugterm split\n  lugterm split --direction down\n  lugterm split --direction right --size 30%"
    )]
    Split(PaneSplitArgs),
}

/// Session management commands.
#[derive(Debug, Subcommand)]
pub enum SessionCommand {
    /// Create a new session
    #[command(
        visible_alias = "n",
        after_help = "EXAMPLES:\n  lugterm session new dev\n  lugterm s n dev\n  lugterm new dev -d\n\nRELATED:\n  lugterm session list, lugterm session attach"
    )]
    New(SessionNewArgs),
    /// List sessions
    #[command(
        visible_alias = "ls",
        after_help = "EXAMPLES:\n  lugterm session list\n  lugterm s ls\n  lugterm ls --json"
    )]
    List(SessionListArgs),
    /// Attach to a session
    #[command(
        visible_alias = "a",
        after_help = "EXAMPLES:\n  lugterm session attach dev\n  lugterm s a dev\n  lugterm attach -t dev"
    )]
    Attach(SessionAttachArgs),
    /// Detach the current client from its session
    #[command(after_help = "EXAMPLES:\n  lugterm session detach\n  lugterm detach")]
    Detach(SessionDetachArgs),
    /// Switch the attached client to another session
    #[command(
        visible_alias = "sw",
        after_help = "EXAMPLES:\n  lugterm session switch -t dev\n  lugterm s sw staging"
    )]
    Switch(SessionSwitchArgs),
    /// Rename a session
    #[command(
        visible_alias = "rn",
        after_help = "EXAMPLES:\n  lugterm session rename production -t dev\n  lugterm s rn production -t dev"
    )]
    Rename(SessionRenameArgs),
    /// Close sessions and disconnect their clients
    #[command(
        visible_alias = "rm",
        after_help = "EXAMPLES:\n  lugterm session close -t dev\n  lugterm session close dev --yes\n  lugterm kill dev"
    )]
    Close(SessionCloseArgs),
    /// Export session topology and state
    #[command(
        after_help = "EXAMPLES:\n  lugterm session export -t dev\n  lugterm session export -t dev --to dev.lugterm --scrollback"
    )]
    Export(SessionExportArgs),
    /// Import a session from an export file
    #[command(
        after_help = "EXAMPLES:\n  lugterm session import dev.lugterm\n  lugterm session import dev.lugterm --name dev"
    )]
    Import(SessionImportArgs),
    /// Manage named session groups
    Group {
        /// Session group operation to run
        #[command(subcommand)]
        command: SessionGroupCommand,
    },
}

/// Session group subcommands.
#[derive(Debug, Subcommand)]
pub enum SessionGroupCommand {
    /// Add sessions to a group
    Add {
        /// Group name
        name: String,
        /// Sessions to add (repeatable)
        #[arg(value_name = "SESSION")]
        sessions: Vec<String>,
    },
    /// Remove sessions from a group
    Remove {
        /// Group name
        name: String,
        /// Sessions to remove (repeatable)
        #[arg(value_name = "SESSION")]
        sessions: Vec<String>,
    },
    /// List session groups
    List,
    /// Delete a session group
    Delete {
        /// Group name
        name: String,
    },
}

/// Arguments for creating a session.
#[derive(Debug, Clone, Args)]
pub struct SessionNewArgs {
    /// Name for the new session
    #[arg(value_name = "NAME")]
    pub name: Option<String>,
    /// Create the session without attaching
    #[arg(short = 'd', long)]
    pub detach: bool,
    /// Working directory for the initial pane
    #[arg(long, value_name = "PATH")]
    pub cwd: Option<PathBuf>,
    /// Command to run in the initial pane instead of the default shell
    #[arg(long = "cmd", value_name = "COMMAND")]
    pub cmd: Option<String>,
}

/// Arguments for listing sessions.
#[derive(Debug, Clone, Args)]
pub struct SessionListArgs {
    /// Only list sessions in this group
    #[arg(long, value_name = "GROUP")]
    pub group: Option<String>,
}

/// Arguments for attaching to a session.
#[derive(Debug, Clone, Args)]
pub struct SessionAttachArgs {
    /// Session name or ID (alternative to --target)
    #[arg(value_name = "SESSION")]
    pub session: Option<String>,
}

/// Arguments for detaching a client.
#[derive(Debug, Clone, Args)]
pub struct SessionDetachArgs {
    /// Client ID (defaults to the calling client)
    #[arg(value_name = "CLIENT")]
    pub client: Option<String>,
}

/// Arguments for switching sessions.
#[derive(Debug, Clone, Args)]
pub struct SessionSwitchArgs {
    /// Session name or ID (alternative to --target)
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
    /// Sessions to close (also accepts repeatable --target)
    #[arg(value_name = "SESSION")]
    pub sessions: Vec<String>,
}

/// Arguments for exporting a session.
#[derive(Debug, Clone, Args)]
pub struct SessionExportArgs {
    /// Destination file (defaults to stdout)
    #[arg(long, value_name = "FILE")]
    pub to: Option<PathBuf>,
    /// Include scrollback content
    #[arg(long)]
    pub scrollback: bool,
    /// Export format identifier
    #[arg(long, value_name = "FORMAT", default_value = "lugterm-v1")]
    pub format: String,
}

/// Arguments for importing a session.
#[derive(Debug, Clone, Args)]
pub struct SessionImportArgs {
    /// Import file, or `-` for stdin
    #[arg(value_name = "FILE")]
    pub file: Option<String>,
    /// Name for the imported session
    #[arg(long, value_name = "NAME")]
    pub name: Option<String>,
}

/// Window management commands.
#[derive(Debug, Subcommand)]
pub enum WindowCommand {
    /// Create a new window
    #[command(
        visible_alias = "n",
        after_help = "EXAMPLES:\n  lugterm window new backend -t dev\n  lugterm w n backend -t dev\n  lugterm window new backend --cwd ~/src --cmd hx ."
    )]
    New(WindowNewArgs),
    /// List windows in a session
    #[command(
        visible_alias = "ls",
        after_help = "EXAMPLES:\n  lugterm window list -t dev\n  lugterm w ls -t dev"
    )]
    List(WindowListArgs),
    /// Select a window by target or direction keyword
    #[command(
        visible_alias = "sel",
        after_help = "EXAMPLES:\n  lugterm window select -t dev:2\n  lugterm window select next\n  lugterm w sel last"
    )]
    Select(WindowSelectArgs),
    /// Rename a window
    #[command(
        visible_alias = "rn",
        after_help = "EXAMPLES:\n  lugterm window rename logs -t dev:2\n  lugterm w rn logs -t dev:2"
    )]
    Rename(WindowRenameArgs),
    /// Close windows
    #[command(
        visible_alias = "rm",
        after_help = "EXAMPLES:\n  lugterm window close -t dev:2\n  lugterm window close -t dev:2 --yes"
    )]
    Close(WindowCloseArgs),
    /// Reorder a window within its session
    #[command(
        after_help = "EXAMPLES:\n  lugterm window reorder -t dev:3 --index 1\n  lugterm window reorder -t dev:3 --before dev:1"
    )]
    Reorder(WindowReorderArgs),
    /// Move a window to another session
    #[command(
        visible_alias = "mv",
        after_help = "EXAMPLES:\n  lugterm window move -t dev:2 --to-session staging\n  lugterm w mv -t dev:2 --to-session staging --index 1"
    )]
    Move(WindowMoveArgs),
}

/// Arguments for creating a window.
#[derive(Debug, Clone, Args)]
pub struct WindowNewArgs {
    /// Name for the new window
    #[arg(value_name = "NAME")]
    pub name: Option<String>,
    /// Working directory for the initial pane
    #[arg(long, value_name = "PATH")]
    pub cwd: Option<PathBuf>,
    /// Command to run in the initial pane
    #[arg(long = "cmd", value_name = "COMMAND")]
    pub cmd: Option<String>,
    /// Explicit window index within the session
    #[arg(long, value_name = "N")]
    pub index: Option<u32>,
    /// Create the window without focusing it
    #[arg(long)]
    pub no_focus: bool,
}

/// Arguments for listing windows.
#[derive(Debug, Clone, Args)]
pub struct WindowListArgs {}

/// Arguments for selecting a window.
#[derive(Debug, Clone, Args)]
pub struct WindowSelectArgs {
    /// Window target or keyword: next, prev, last
    #[arg(value_name = "TARGET")]
    pub target: String,
}

/// Arguments for renaming a window.
#[derive(Debug, Clone, Args)]
pub struct WindowRenameArgs {
    /// New window name
    #[arg(value_name = "NAME")]
    pub name: String,
}

/// Arguments for closing windows.
#[derive(Debug, Clone, Args)]
pub struct WindowCloseArgs {
    /// Windows to close via --target
    #[arg(value_name = "WINDOW")]
    pub windows: Vec<String>,
}

/// Arguments for reordering a window.
#[derive(Debug, Clone, Args)]
#[command(group = clap::ArgGroup::new("reorder_anchor").required(true).multiple(false).args(["index", "before", "after"]))]
pub struct WindowReorderArgs {
    /// New index for the window
    #[arg(long, value_name = "N")]
    pub index: Option<u32>,
    /// Place the window before this window
    #[arg(long, value_name = "TARGET")]
    pub before: Option<String>,
    /// Place the window after this window
    #[arg(long, value_name = "TARGET")]
    pub after: Option<String>,
}

/// Arguments for moving a window.
#[derive(Debug, Clone, Args)]
pub struct WindowMoveArgs {
    /// Destination session
    #[arg(long, value_name = "SESSION")]
    pub to_session: String,
    /// Optional index in the destination session
    #[arg(long, value_name = "N")]
    pub index: Option<u32>,
}

/// Pane management commands.
#[derive(Debug, Subcommand)]
pub enum PaneCommand {
    /// Split a pane horizontally or vertically in placement terms
    #[command(
        visible_alias = "sp",
        after_help = "EXAMPLES:\n  lugterm pane split --direction right\n  lugterm pane split --direction down --size 30%\n  lugterm p sp --direction up\n  lugterm split --direction left"
    )]
    Split(PaneSplitArgs),
    /// Close panes
    #[command(
        visible_alias = "rm",
        after_help = "EXAMPLES:\n  lugterm pane close -t dev:1.%4\n  lugterm p rm -t dev:1.%4 --yes"
    )]
    Close(PaneCloseArgs),
    /// Move focus between panes
    #[command(
        visible_alias = "f",
        after_help = "EXAMPLES:\n  lugterm pane focus left\n  lugterm p f right\n  lugterm pane focus next"
    )]
    Focus(PaneFocusArgs),
    /// Swap two panes
    #[command(
        visible_alias = "sw",
        after_help = "EXAMPLES:\n  lugterm pane swap -t dev:1.%4 --with dev:1.%6"
    )]
    Swap(PaneSwapArgs),
    /// Move a pane to another window
    #[command(
        visible_alias = "mv",
        after_help = "EXAMPLES:\n  lugterm pane move -t dev:1.%4 --to dev:3 --index 1"
    )]
    Move(PaneMoveArgs),
    /// Zoom or unzoom the active pane
    #[command(
        visible_alias = "z",
        after_help = "EXAMPLES:\n  lugterm pane zoom\n  lugterm pane zoom --on\n  lugterm p z --off"
    )]
    Zoom(PaneZoomArgs),
    /// Resize a pane by growing or shrinking an edge
    #[command(
        visible_alias = "rs",
        after_help = "EXAMPLES:\n  lugterm pane resize --grow right --by 10%\n  lugterm pane resize --shrink down --by 2\n  lugterm p rs --grow left --by 5"
    )]
    Resize(PaneResizeArgs),
    /// List panes
    #[command(
        visible_alias = "ls",
        after_help = "EXAMPLES:\n  lugterm pane list -t dev:1\n  lugterm pane list --all\n  lugterm p ls --json"
    )]
    List(PaneListArgs),
    /// Capture pane content
    #[command(
        visible_alias = "cap",
        after_help = "EXAMPLES:\n  lugterm pane capture -t dev:api --scrollback --lines 500\n  lugterm pane capture -t dev:api --to-buffer log\n  lugterm p cap -t dev:api --to out.txt"
    )]
    Capture(PaneCaptureArgs),
    /// Send text or keys to a pane
    #[command(
        after_help = "EXAMPLES:\n  lugterm pane send -t dev:api 'cargo test' --enter\n  printf 'cargo test' | lugterm pane send -t dev:api --stdin --enter\n  lugterm pane send -t dev:api --keys C-c"
    )]
    Send(PaneSendArgs),
    /// Hide a pane without closing it
    Hide(PaneTargetArgs),
    /// Restore a hidden pane
    Show(PaneTargetArgs),
    /// Mark a pane for later operations
    Mark(PaneTargetArgs),
}

/// Arguments for splitting a pane.
#[derive(Debug, Clone, Args)]
pub struct PaneSplitArgs {
    /// Placement direction of the new pane
    #[arg(
        short = 'D',
        long,
        value_enum,
        value_name = "DIRECTION",
        default_value = "right"
    )]
    pub direction: Direction,
    /// Size of the new pane in cells or percent (for example 20 or 30%)
    #[arg(short = 's', long, value_name = "SIZE")]
    pub size: Option<PaneSize>,
    /// Working directory for the new pane
    #[arg(long, value_name = "PATH")]
    pub cwd: Option<PathBuf>,
    /// Command to run in the new pane
    #[arg(long = "cmd", value_name = "COMMAND")]
    pub cmd: Option<String>,
    /// Create the pane without focusing it
    #[arg(long)]
    pub no_focus: bool,
}

/// Split placement direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Direction {
    /// Place the new pane to the right
    Right,
    /// Place the new pane below
    Down,
    /// Place the new pane to the left
    Left,
    /// Place the new pane above
    Up,
}

/// Pane edge moved during a resize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ResizeEdge {
    /// Move the right edge
    Right,
    /// Move the left edge
    Left,
    /// Move the bottom edge
    Down,
    /// Move the top edge
    Up,
}

/// Focus movement direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FocusDirection {
    /// Move focus left
    Left,
    /// Move focus right
    Right,
    /// Move focus up
    Up,
    /// Move focus down
    Down,
    /// Move focus to the next pane
    Next,
    /// Move focus to the previous pane
    Prev,
    /// Move focus to the previously focused pane
    Last,
}

/// A pane size expressed in cells or as a percentage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneSize {
    /// Fixed size in terminal cells.
    Cells(u16),
    /// Percentage of the available dimension (1-100).
    Percent(u8),
}

impl fmt::Display for PaneSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cells(cells) => write!(f, "{cells}"),
            Self::Percent(percent) => write!(f, "{percent}%"),
        }
    }
}

/// Error parsing a pane size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseValueError(String);

impl fmt::Display for ParseValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseValueError {}

impl FromStr for PaneSize {
    type Err = ParseValueError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let input = input.trim();
        if let Some(percent) = input.strip_suffix('%') {
            let value: u8 = percent
                .parse()
                .map_err(|_| ParseValueError(format!("invalid percentage size '{input}'")))?;
            if !(1..=100).contains(&value) {
                return Err(ParseValueError(format!(
                    "percentage size must be between 1% and 100%, got '{input}'"
                )));
            }
            Ok(Self::Percent(value))
        } else {
            let cells: u16 = input.parse().map_err(|_| {
                ParseValueError(format!("invalid size '{input}' (expected N or N%)"))
            })?;
            if cells == 0 {
                return Err(ParseValueError("size must be greater than zero".to_owned()));
            }
            Ok(Self::Cells(cells))
        }
    }
}

/// A validated operation timeout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperationTimeout(std::time::Duration);

impl OperationTimeout {
    /// Returns the underlying duration.
    pub const fn duration(self) -> std::time::Duration {
        self.0
    }
}

impl fmt::Display for OperationTimeout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let millis = self.0.as_millis();
        if millis.is_multiple_of(1000) {
            write!(f, "{}s", millis / 1000)
        } else {
            write!(f, "{millis}ms")
        }
    }
}

impl FromStr for OperationTimeout {
    type Err = ParseValueError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let input = input.trim();
        if input.is_empty() {
            return Err(ParseValueError("timeout cannot be empty".to_owned()));
        }
        let (number, multiplier_ms) = if let Some(value) = input.strip_suffix("ms") {
            (value, 1u64)
        } else if let Some(value) = input.strip_suffix('s') {
            (value, 1_000u64)
        } else if let Some(value) = input.strip_suffix('m') {
            (value, 60_000u64)
        } else if let Some(value) = input.strip_suffix('h') {
            (value, 3_600_000u64)
        } else {
            return Err(ParseValueError(format!(
                "invalid timeout '{input}' (use a suffix such as ms, s, m, or h)"
            )));
        };
        let amount: u64 = number
            .parse()
            .map_err(|_| ParseValueError(format!("invalid timeout '{input}'")))?;
        if amount == 0 {
            return Err(ParseValueError(
                "timeout must be greater than zero".to_owned(),
            ));
        }
        let millis = amount
            .checked_mul(multiplier_ms)
            .ok_or_else(|| ParseValueError(format!("timeout '{input}' is too large")))?;
        Ok(Self(std::time::Duration::from_millis(millis)))
    }
}

/// Arguments for closing panes.
#[derive(Debug, Clone, Args)]
pub struct PaneCloseArgs {
    /// Panes to close via --target
    #[arg(value_name = "PANE")]
    pub panes: Vec<String>,
}

/// Arguments for focusing a pane.
#[derive(Debug, Clone, Args)]
pub struct PaneFocusArgs {
    /// Direction or keyword: left, right, up, down, next, prev, last
    #[arg(value_enum, value_name = "DIRECTION")]
    pub direction: FocusDirection,
}

/// Arguments for swapping panes.
#[derive(Debug, Clone, Args)]
pub struct PaneSwapArgs {
    /// Pane to swap with the target
    #[arg(long, value_name = "TARGET")]
    pub with: String,
}

/// Arguments for moving a pane.
#[derive(Debug, Clone, Args)]
#[command(group = clap::ArgGroup::new("pane_move_anchor").multiple(false).args(["index", "before", "after"]))]
pub struct PaneMoveArgs {
    /// Destination window
    #[arg(long, value_name = "WINDOW")]
    pub to: String,
    /// Optional index in the destination window
    #[arg(long, value_name = "N")]
    pub index: Option<u32>,
    /// Insert before this pane
    #[arg(long, value_name = "TARGET")]
    pub before: Option<String>,
    /// Insert after this pane
    #[arg(long, value_name = "TARGET")]
    pub after: Option<String>,
}

/// Arguments for zooming a pane.
#[derive(Debug, Clone, Args)]
pub struct PaneZoomArgs {
    /// Explicitly zoom the active pane
    #[arg(long, conflicts_with = "off")]
    pub on: bool,
    /// Explicitly unzoom the active pane
    #[arg(long)]
    pub off: bool,
}

/// Arguments for resizing a pane.
#[derive(Debug, Clone, Args)]
#[command(group = clap::ArgGroup::new("resize_operation").required(true).multiple(false).args(["grow", "shrink"]))]
pub struct PaneResizeArgs {
    /// Grow the pane by moving an edge outward
    #[arg(long, value_enum, value_name = "DIRECTION")]
    pub grow: Option<ResizeEdge>,
    /// Shrink the pane by moving an edge inward
    #[arg(long, value_enum, value_name = "DIRECTION")]
    pub shrink: Option<ResizeEdge>,
    /// Amount to resize in cells or percent
    #[arg(long, value_name = "AMOUNT")]
    pub by: PaneSize,
}

/// Arguments for listing panes.
#[derive(Debug, Clone, Args)]
pub struct PaneListArgs {
    /// List panes across all windows
    #[arg(long)]
    pub all: bool,
}

/// Arguments for capturing pane content.
#[derive(Debug, Clone, Args)]
pub struct PaneCaptureArgs {
    /// Include scrollback history
    #[arg(long)]
    pub scrollback: bool,
    /// Limit capture to the last N lines
    #[arg(long, value_name = "N")]
    pub lines: Option<u32>,
    /// Store the capture in a named buffer
    #[arg(long, value_name = "NAME")]
    pub to_buffer: Option<String>,
    /// Write the capture to a file
    #[arg(long, value_name = "FILE", conflicts_with = "to_buffer")]
    pub to: Option<PathBuf>,
}

/// Arguments for sending input to a pane.
#[derive(Debug, Clone, Args)]
#[command(group = clap::ArgGroup::new("send_payload").required(true).args(["text", "stdin", "keys"]))]
pub struct PaneSendArgs {
    /// Literal text to send (no implicit Enter)
    #[arg(value_name = "TEXT")]
    pub text: Vec<String>,
    /// Read raw text from stdin
    #[arg(long)]
    pub stdin: bool,
    /// Append an Enter key after the text
    #[arg(long)]
    pub enter: bool,
    /// Send key notation such as C-c or Enter
    #[arg(long, value_name = "KEYS")]
    pub keys: Option<String>,
}

/// Arguments taking only a pane target via --target.
#[derive(Debug, Clone, Args)]
pub struct PaneTargetArgs {}

/// Buffer management commands.
#[derive(Debug, Subcommand)]
pub enum BufferCommand {
    /// List buffers
    #[command(
        visible_alias = "ls",
        after_help = "EXAMPLES:\n  lugterm buffer list\n  lugterm b ls --json"
    )]
    List,
    /// Show buffer contents
    #[command(
        visible_alias = "cat",
        after_help = "EXAMPLES:\n  lugterm buffer show log\n  lugterm b cat log"
    )]
    Show {
        /// Buffer name
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Create or replace a buffer
    #[command(
        after_help = "EXAMPLES:\n  lugterm buffer set log < build.log\n  printf 'hello' | lugterm buffer set note -"
    )]
    Set {
        /// Buffer name
        #[arg(value_name = "NAME")]
        name: String,
        /// Source file, or - for stdin
        #[arg(value_name = "FILE")]
        file: Option<String>,
    },
    /// Paste a buffer into a pane
    #[command(
        after_help = "EXAMPLES:\n  lugterm buffer paste log -t dev:notes\n  lugterm buffer paste log -t dev:notes --enter"
    )]
    Paste {
        /// Buffer name
        #[arg(value_name = "NAME")]
        name: String,
        /// Submit the pasted text with Enter
        #[arg(long)]
        enter: bool,
    },
    /// Delete buffers
    #[command(
        visible_alias = "rm",
        after_help = "EXAMPLES:\n  lugterm buffer delete log\n  lugterm b rm log note"
    )]
    Delete {
        /// Buffer names to delete
        #[arg(value_name = "NAME", required = true)]
        names: Vec<String>,
    },
}

/// Configuration commands.
#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print the resolved configuration path
    #[command(after_help = "EXAMPLES:\n  lugterm config path\n  lugterm cfg path")]
    Path,
    /// Display configuration values
    #[command(
        after_help = "EXAMPLES:\n  lugterm config show\n  lugterm config show --effective\n  lugterm cfg show -o json"
    )]
    Show {
        /// Show the fully merged effective configuration
        #[arg(long)]
        effective: bool,
    },
    /// Read a single configuration key
    #[command(after_help = "EXAMPLES:\n  lugterm config get leader\n  lugterm cfg get theme.name")]
    Get {
        /// Configuration key (dot-separated)
        #[arg(value_name = "KEY")]
        key: String,
    },
    /// Validate configuration syntax and semantics
    #[command(
        after_help = "EXAMPLES:\n  lugterm config validate\n  lugterm config validate ./config.kdl\n  lugterm cfg validate --config ./config.kdl"
    )]
    Validate {
        /// Configuration file to validate (defaults to the resolved config)
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
    },
}

/// Server lifecycle commands.
#[derive(Debug, Subcommand)]
pub enum ServerCommand {
    /// Start the background server if it is not running
    #[command(after_help = "EXAMPLES:\n  lugterm server start\n  lugterm srv start")]
    Start,
    /// Run the server in the foreground
    #[command(after_help = "EXAMPLES:\n  lugterm server run")]
    Run,
    /// Stop the background server
    #[command(after_help = "EXAMPLES:\n  lugterm server stop\n  lugterm server stop --force")]
    Stop,
    /// Restart the background server (terminates live sessions)
    #[command(after_help = "EXAMPLES:\n  lugterm server restart\n  lugterm srv restart")]
    Restart,
    /// Reload configuration without dropping sessions
    #[command(after_help = "EXAMPLES:\n  lugterm server reload")]
    Reload,
    /// Show server status
    #[command(after_help = "EXAMPLES:\n  lugterm server status\n  lugterm srv status --json")]
    Status,
}

/// Hook management commands.
#[derive(Debug, Subcommand)]
pub enum HookCommand {
    /// List configured hooks
    #[command(
        visible_alias = "ls",
        after_help = "EXAMPLES:\n  lugterm hook list\n  lugterm hk ls --json"
    )]
    List,
    /// Register a hook for an event
    #[command(
        after_help = "EXAMPLES:\n  lugterm hook add session-created --run 'notify-send lugterm'\n  lugterm hk add pane-created --run ./on-pane.sh"
    )]
    Add {
        /// Event name (for example session-created or pane-created)
        #[arg(value_name = "EVENT")]
        event: String,
        /// Command to execute for the event
        #[arg(long, value_name = "COMMAND")]
        run: String,
    },
    /// Remove a hook
    #[command(
        visible_alias = "rm",
        after_help = "EXAMPLES:\n  lugterm hook remove hook-1"
    )]
    Remove {
        /// Hook identifier
        #[arg(value_name = "ID")]
        id: String,
    },
    /// Test-run hooks for an event
    #[command(after_help = "EXAMPLES:\n  lugterm hook test session-created")]
    Test {
        /// Event name
        #[arg(value_name = "EVENT")]
        event: String,
    },
}

/// Shells supported by `lugterm completion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    /// Bourne Again SHell
    Bash,
    /// Z shell
    Zsh,
    /// Friendly Interactive SHell
    Fish,
    /// Nushell
    Nushell,
}

impl Command {
    /// Returns the canonical command path, resolving quick commands.
    pub fn canonical_path(&self) -> Vec<&'static str> {
        match self {
            Self::Session { command } => command.path_parts(),
            Self::Window { command } => command.path_parts(),
            Self::Pane { command } => command.path_parts(),
            Self::Buffer { command } => command.path_parts(),
            Self::Config { command } => command.path_parts(),
            Self::Server { command } => command.path_parts(),
            Self::Hook { command } => command.path_parts(),
            Self::Status => vec!["status"],
            Self::Doctor => vec!["doctor"],
            Self::Completion { .. } => vec!["completion"],
            Self::Commands { .. } => vec!["commands"],
            Self::Help { .. } => vec!["help"],
            Self::Man { .. } => vec!["man"],
            Self::New(_) => vec!["session", "new"],
            Self::Ls(_) => vec!["session", "list"],
            Self::Attach(_) => vec!["session", "attach"],
            Self::Detach(_) => vec!["session", "detach"],
            Self::Kill(_) => vec!["session", "close"],
            Self::Split(_) => vec!["pane", "split"],
        }
    }

    /// Returns the canonical command path as a space-separated string.
    pub fn canonical_name(&self) -> String {
        self.canonical_path().join(" ")
    }

    /// Returns the missing application subsystem for planned commands.
    pub fn planned_area(&self) -> &'static str {
        planned_area_for_parts(&self.canonical_path())
    }
}

impl SessionCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::New(_) => vec!["session", "new"],
            Self::List(_) => vec!["session", "list"],
            Self::Attach(_) => vec!["session", "attach"],
            Self::Detach(_) => vec!["session", "detach"],
            Self::Switch(_) => vec!["session", "switch"],
            Self::Rename(_) => vec!["session", "rename"],
            Self::Close(_) => vec!["session", "close"],
            Self::Export(_) => vec!["session", "export"],
            Self::Import(_) => vec!["session", "import"],
            Self::Group { command } => command.path_parts(),
        }
    }
}

impl SessionGroupCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::Add { .. } => vec!["session", "group", "add"],
            Self::Remove { .. } => vec!["session", "group", "remove"],
            Self::List => vec!["session", "group", "list"],
            Self::Delete { .. } => vec!["session", "group", "delete"],
        }
    }
}

impl WindowCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::New(_) => vec!["window", "new"],
            Self::List(_) => vec!["window", "list"],
            Self::Select(_) => vec!["window", "select"],
            Self::Rename(_) => vec!["window", "rename"],
            Self::Close(_) => vec!["window", "close"],
            Self::Reorder(_) => vec!["window", "reorder"],
            Self::Move(_) => vec!["window", "move"],
        }
    }
}

impl PaneCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::Split(_) => vec!["pane", "split"],
            Self::Close(_) => vec!["pane", "close"],
            Self::Focus(_) => vec!["pane", "focus"],
            Self::Swap(_) => vec!["pane", "swap"],
            Self::Move(_) => vec!["pane", "move"],
            Self::Zoom(_) => vec!["pane", "zoom"],
            Self::Resize(_) => vec!["pane", "resize"],
            Self::List(_) => vec!["pane", "list"],
            Self::Capture(_) => vec!["pane", "capture"],
            Self::Send(_) => vec!["pane", "send"],
            Self::Hide(_) => vec!["pane", "hide"],
            Self::Show(_) => vec!["pane", "show"],
            Self::Mark(_) => vec!["pane", "mark"],
        }
    }
}

impl BufferCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::List => vec!["buffer", "list"],
            Self::Show { .. } => vec!["buffer", "show"],
            Self::Set { .. } => vec!["buffer", "set"],
            Self::Paste { .. } => vec!["buffer", "paste"],
            Self::Delete { .. } => vec!["buffer", "delete"],
        }
    }
}

impl ConfigCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::Path => vec!["config", "path"],
            Self::Show { .. } => vec!["config", "show"],
            Self::Get { .. } => vec!["config", "get"],
            Self::Validate { .. } => vec!["config", "validate"],
        }
    }
}

impl ServerCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::Start => vec!["server", "start"],
            Self::Run => vec!["server", "run"],
            Self::Stop => vec!["server", "stop"],
            Self::Restart => vec!["server", "restart"],
            Self::Reload => vec!["server", "reload"],
            Self::Status => vec!["server", "status"],
        }
    }
}

impl HookCommand {
    fn path_parts(&self) -> Vec<&'static str> {
        match self {
            Self::List => vec!["hook", "list"],
            Self::Add { .. } => vec!["hook", "add"],
            Self::Remove { .. } => vec!["hook", "remove"],
            Self::Test { .. } => vec!["hook", "test"],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn pane_size_parses_cells_and_percent() {
        assert_eq!("20".parse::<PaneSize>().unwrap(), PaneSize::Cells(20));
        assert_eq!("30%".parse::<PaneSize>().unwrap(), PaneSize::Percent(30));
        assert_eq!(PaneSize::Percent(30).to_string(), "30%");
        assert!("0".parse::<PaneSize>().is_err());
        assert!("0%".parse::<PaneSize>().is_err());
        assert!("101%".parse::<PaneSize>().is_err());
        assert!("abc".parse::<PaneSize>().is_err());
    }

    #[test]
    fn timeout_parses_supported_units() {
        assert_eq!(
            "500ms".parse::<OperationTimeout>().unwrap().duration(),
            std::time::Duration::from_millis(500)
        );
        assert_eq!(
            "5s".parse::<OperationTimeout>().unwrap().duration(),
            std::time::Duration::from_secs(5)
        );
        assert_eq!(
            "2m".parse::<OperationTimeout>().unwrap().duration(),
            std::time::Duration::from_secs(120)
        );
        assert!("0s".parse::<OperationTimeout>().is_err());
        assert!("5".parse::<OperationTimeout>().is_err());
        assert!("nope".parse::<OperationTimeout>().is_err());
    }

    #[test]
    fn quick_commands_target_canonical_paths() {
        assert_eq!(quick_command_target("new"), Some(&["session", "new"][..]));
        assert_eq!(quick_command_target("split"), Some(&["pane", "split"][..]));
        assert_eq!(quick_command_target("doctor"), None);
    }

    #[test]
    fn implemented_paths_match_the_explicit_set() {
        assert!(is_implemented_parts(&["doctor"]));
        assert!(is_implemented_parts(&["completion"]));
        assert!(is_implemented_parts(&["commands"]));
        assert!(is_implemented_parts(&["help"]));
        assert!(is_implemented_parts(&["man"]));
        assert!(!is_implemented_parts(&["session", "new"]));
        assert!(!is_implemented_parts(&["session"]));
    }

    #[test]
    fn subcommands_and_aliases_are_unique_per_level() {
        let root = Cli::command();
        assert_unique_children(&root);
        for child in root.get_subcommands() {
            assert_unique_children(child);
            for nested in child.get_subcommands() {
                assert_unique_children(nested);
            }
        }
    }

    fn assert_unique_children(command: &clap::Command) {
        let mut seen = std::collections::BTreeSet::new();
        for child in command.get_subcommands() {
            let mut names = vec![child.get_name().to_owned()];
            names.extend(child.get_all_aliases().map(str::to_owned));
            for name in names {
                assert!(
                    seen.insert(name.clone()),
                    "duplicate command name or alias '{name}' under '{}'",
                    command.get_name()
                );
            }
        }
    }

    #[test]
    fn implemented_paths_exist_in_clap_and_parse_to_themselves() {
        use crate::cli::parse_cli;

        let root = Cli::command();
        let mut expected = std::collections::BTreeSet::new();
        for path in IMPLEMENTED_PATHS {
            assert!(
                lookup_by_names(&root, path).is_some(),
                "implemented path {path:?} is missing from clap"
            );
            expected.insert(path.join(" "));
        }

        let mut actual = std::collections::BTreeSet::new();
        for entry in super::super::help::list_commands(&root, true) {
            if entry.status == super::super::help::CommandStatus::Implemented {
                actual.insert(entry.path);
            }
        }
        assert_eq!(actual, expected);

        let invocations: &[(&[&str], &str)] = &[
            (&["doctor"], "doctor"),
            (&["doc"], "doctor"),
            (&["completion", "bash"], "completion"),
            (&["comp", "zsh"], "completion"),
            (&["commands"], "commands"),
            (&["help"], "help"),
            (&["man"], "man"),
        ];
        for (args, expected_path) in invocations {
            let cli = parse_cli(args.iter().map(|arg| (*arg).to_owned()).collect()).unwrap();
            let command = cli.command.expect("command");
            assert_eq!(command.canonical_name(), *expected_path, "args: {args:?}");
            assert!(is_implemented_parts(&command.canonical_path()));
        }
    }

    #[test]
    fn every_root_command_is_classified_as_canonical_or_quick() {
        let root = Cli::command();
        let quick_names: std::collections::BTreeSet<&str> =
            QUICK_COMMANDS.iter().map(|(name, _)| *name).collect();
        let canonical = [
            "session",
            "window",
            "pane",
            "buffer",
            "config",
            "server",
            "hook",
            "status",
            "doctor",
            "completion",
            "commands",
            "help",
            "man",
        ];
        for child in root.get_subcommands() {
            let name = child.get_name();
            assert!(
                quick_names.contains(name) || canonical.contains(&name),
                "root command '{name}' is neither a canonical command nor a registered quick command"
            );
            if let Some(target) = quick_command_target(name) {
                assert!(
                    lookup_by_names(&root, target).is_some(),
                    "quick command '{name}' targets missing path {target:?}"
                );
            }
        }
        for (name, target) in QUICK_COMMANDS {
            let Some(child) = root
                .get_subcommands()
                .find(|child| child.get_name() == *name)
            else {
                panic!("quick command '{name}' is missing from clap");
            };
            assert!(
                !child.get_about().is_none(),
                "quick command '{name}' has no summary"
            );
            assert_eq!(
                quick_command_target(name).map(|parts| parts.to_vec()),
                Some(target.to_vec())
            );
        }
    }

    fn lookup_by_names<'a>(root: &'a clap::Command, parts: &[&str]) -> Option<&'a clap::Command> {
        let mut current = root;
        for part in parts {
            current = current
                .get_subcommands()
                .find(|child| child.get_name() == *part)?;
        }
        Some(current)
    }

    #[test]
    fn global_short_flags_are_unique_and_stable() {
        let root = Cli::command();
        let mut shorts = Vec::new();
        for arg in root.get_arguments() {
            if let Some(short) = arg.get_short() {
                shorts.push((short, arg.get_long().unwrap_or("").to_owned()));
            }
        }
        shorts.sort_unstable();
        let unique: std::collections::BTreeSet<char> = shorts.iter().map(|(c, _)| *c).collect();
        assert_eq!(unique.len(), shorts.len(), "short flags must be unique");
        assert!(shorts.contains(&('t', "target".to_owned())));
        assert!(shorts.contains(&('o', "output".to_owned())));
        assert!(shorts.contains(&('q', "quiet".to_owned())));
        assert!(shorts.contains(&('v', "verbose".to_owned())));
        assert!(shorts.contains(&('y', "yes".to_owned())));
        assert!(shorts.contains(&('f', "force".to_owned())));
    }
}
