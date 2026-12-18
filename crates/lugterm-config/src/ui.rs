//! Visual, status bar, manager, and activity configuration.

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use kdl::{KdlNode, KdlValue};

use super::keymap::{KeybindingsConfig, parse_keybindings};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::ConfigError;

use super::{positional_entries, semantic_error};

/// Border rendering style for panes and the manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderStyle {
    /// Rounded light box drawing.
    #[default]
    Rounded,
    /// Square light box drawing.
    Square,
    /// Minimal header rule with no side or bottom borders.
    Minimal,
    /// No border or header chrome.
    Hidden,
}

impl BorderStyle {
    /// Parses a border style token.
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "rounded" => Some(Self::Rounded),
            "square" => Some(Self::Square),
            "minimal" => Some(Self::Minimal),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }

    /// Stable configuration name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rounded => "rounded",
            Self::Square => "square",
            Self::Minimal => "minimal",
            Self::Hidden => "hidden",
        }
    }
}

/// Contextual field that can appear in a pane header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderField {
    /// 1-based pane index.
    Index,
    /// Pane title.
    Title,
    /// Foreground process or command name.
    Process,
    /// Activity state label.
    State,
    /// Matched coding agent name when known.
    Agent,
    /// Working directory.
    Cwd,
    /// Marked state indicator.
    Marked,
}

impl HeaderField {
    /// Parses a header field token.
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "index" => Some(Self::Index),
            "title" => Some(Self::Title),
            "process" => Some(Self::Process),
            "state" => Some(Self::State),
            "agent" => Some(Self::Agent),
            "cwd" => Some(Self::Cwd),
            "marked" => Some(Self::Marked),
            _ => None,
        }
    }

    /// Stable configuration name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Index => "index",
            Self::Title => "title",
            Self::Process => "process",
            Self::State => "state",
            Self::Agent => "agent",
            Self::Cwd => "cwd",
            Self::Marked => "marked",
        }
    }
}

/// Configurable indicator icon or symbol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolsConfig {
    /// Focused pane indicator.
    pub focused: String,
    /// Unfocused pane indicator.
    pub unfocused: String,
    /// Selection marker in lists.
    pub selected: String,
    /// Separator between header fields.
    #[serde(rename = "header-separator")]
    pub header_separator: String,
    /// Marked pane indicator.
    pub marked: String,
    /// Zoom badge text.
    pub zoomed: String,
    /// Active session/window marker.
    pub active: String,
    /// Inactive session/window marker.
    pub inactive: String,
}

impl Default for SymbolsConfig {
    fn default() -> Self {
        Self {
            focused: "●".to_owned(),
            unfocused: "○".to_owned(),
            selected: "▸".to_owned(),
            header_separator: " · ".to_owned(),
            marked: "◆".to_owned(),
            zoomed: "zoom".to_owned(),
            active: "●".to_owned(),
            inactive: "○".to_owned(),
        }
    }
}

/// Mode label customization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeLabels {
    /// Normal mode label.
    pub normal: String,
    /// Manager mode label.
    pub manager: String,
    /// Search input mode label.
    pub search: String,
    /// Prompt input mode label.
    pub prompt: String,
    /// Confirmation prompt label.
    pub confirm: String,
    /// Help overlay mode label.
    pub help: String,
    /// Pending leader-key mode label.
    pub leader: String,
    /// Command-line mode label.
    pub command: String,
    /// Pane visual-selection mode label.
    pub visual: String,
    /// Scrollback copy mode label.
    pub copy: String,
    /// Pane resize mode label.
    pub resize: String,
    /// Session selector mode label.
    #[serde(rename = "session-select")]
    pub session_select: String,
    /// Window selector mode label.
    #[serde(rename = "window-select")]
    pub window_select: String,
}

impl Default for ModeLabels {
    fn default() -> Self {
        Self {
            normal: "NORMAL".to_owned(),
            manager: "MANAGER".to_owned(),
            search: "SEARCH".to_owned(),
            prompt: "PROMPT".to_owned(),
            confirm: "CONFIRM".to_owned(),
            help: "HELP".to_owned(),
            leader: "LEADER".to_owned(),
            command: "COMMAND".to_owned(),
            visual: "VISUAL".to_owned(),
            copy: "COPY".to_owned(),
            resize: "RESIZE".to_owned(),
            session_select: "SESSION SELECT".to_owned(),
            window_select: "WINDOW SELECT".to_owned(),
        }
    }
}

/// Position of the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusPosition {
    /// Bottom edge (default).
    #[default]
    Bottom,
    /// Top edge.
    Top,
    /// Status bar hidden.
    Hidden,
}

impl StatusPosition {
    /// Parses a status position token.
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "bottom" => Some(Self::Bottom),
            "top" => Some(Self::Top),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }

    /// Stable configuration name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Hidden => "hidden",
        }
    }
}

/// Status bar component token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusComponent {
    /// Current interaction mode.
    Mode,
    /// Current session name.
    Session,
    /// Active window index and name.
    Window,
    /// Compact list of windows.
    WindowList,
    /// Active pane index and title.
    Pane,
    /// Visible pane count.
    PaneCount,
    /// Running/error activity summary.
    Activity,
    /// Connection state indicator.
    Connection,
    /// Configured leader key.
    Leader,
}

impl StatusComponent {
    /// Parses a component token.
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "mode" => Some(Self::Mode),
            "session" => Some(Self::Session),
            "window" => Some(Self::Window),
            "window-list" => Some(Self::WindowList),
            "pane" => Some(Self::Pane),
            "pane-count" => Some(Self::PaneCount),
            "activity" => Some(Self::Activity),
            "connection" => Some(Self::Connection),
            "leader" => Some(Self::Leader),
            _ => None,
        }
    }

    /// Stable configuration name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mode => "mode",
            Self::Session => "session",
            Self::Window => "window",
            Self::WindowList => "window-list",
            Self::Pane => "pane",
            Self::PaneCount => "pane-count",
            Self::Activity => "activity",
            Self::Connection => "connection",
            Self::Leader => "leader",
        }
    }
}

/// Status bar labels and icon text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusLabels {
    /// Connected indicator label.
    pub connected: String,
    /// Disconnected indicator label.
    pub disconnected: String,
    /// Singular pane label.
    pub pane: String,
    /// Plural pane label.
    pub panes: String,
    /// Running activity label.
    pub running: String,
    /// Idle activity label.
    pub idle: String,
    /// Waiting activity label.
    pub waiting: String,
    /// Error activity label.
    pub error: String,
    /// Exited activity label.
    pub exited: String,
    /// Running-window marker in the window list.
    #[serde(rename = "window-running")]
    pub window_running: String,
}

impl Default for StatusLabels {
    fn default() -> Self {
        Self {
            connected: "● connected".to_owned(),
            disconnected: "○ disconnected".to_owned(),
            pane: "pane".to_owned(),
            panes: "panes".to_owned(),
            running: "running".to_owned(),
            idle: "idle".to_owned(),
            waiting: "waiting".to_owned(),
            error: "error".to_owned(),
            exited: "exited".to_owned(),
            window_running: "*".to_owned(),
        }
    }
}

/// Status bar configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusConfig {
    /// Placement or hidden.
    pub position: StatusPosition,
    /// Maximum number of windows shown in the window list (1..=32).
    #[serde(rename = "max-windows")]
    pub max_windows: usize,
    /// Compact presentation (index-only window list).
    pub compact: bool,
    /// Left-aligned components.
    pub left: Vec<StatusComponent>,
    /// Center-aligned components.
    pub center: Vec<StatusComponent>,
    /// Right-aligned components.
    pub right: Vec<StatusComponent>,
    /// Separator between components.
    pub separator: String,
    /// Labels and icons.
    pub labels: StatusLabels,
}

impl Default for StatusConfig {
    fn default() -> Self {
        Self {
            position: StatusPosition::Bottom,
            max_windows: 4,
            compact: false,
            left: vec![
                StatusComponent::Mode,
                StatusComponent::Session,
                StatusComponent::WindowList,
            ],
            center: Vec::new(),
            right: vec![
                StatusComponent::Activity,
                StatusComponent::PaneCount,
                StatusComponent::Connection,
            ],
            separator: "│".to_owned(),
            labels: StatusLabels::default(),
        }
    }
}

/// Floating manager appearance configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagerConfig {
    /// Preferred width percentage (30..=100).
    pub width: u16,
    /// Preferred height percentage (30..=100).
    pub height: u16,
    /// Manager panel border style.
    pub border: BorderStyle,
    /// Dim the workspace behind the manager.
    pub backdrop: bool,
}

impl Default for ManagerConfig {
    fn default() -> Self {
        Self {
            width: 74,
            height: 68,
            border: BorderStyle::Rounded,
            backdrop: true,
        }
    }
}

/// One agent detection rule: display name and matching process names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRule {
    /// Display name shown in pane headers and manager details.
    pub name: String,
    /// Process names (comm or argv0 basename) considered matches.
    pub matches: Vec<String>,
}

/// Activity detection configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityConfig {
    /// Whether process/activity inspection is enabled.
    pub enabled: bool,
    /// Configurable agent process rules.
    pub agents: Vec<AgentRule>,
}

impl Default for ActivityConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            agents: vec![
                AgentRule {
                    name: "Claude Code".to_owned(),
                    matches: vec!["claude".to_owned(), "claude-code".to_owned()],
                },
                AgentRule {
                    name: "Codex".to_owned(),
                    matches: vec!["codex".to_owned()],
                },
                AgentRule {
                    name: "Gemini CLI".to_owned(),
                    matches: vec!["gemini".to_owned()],
                },
            ],
        }
    }
}

/// Pane configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneUiConfig {
    /// Border style.
    pub border: BorderStyle,
    /// Whether the header text is shown on the border.
    pub header: bool,
    /// Ordered header fields.
    pub header_fields: Vec<HeaderField>,
}

impl Default for PaneUiConfig {
    fn default() -> Self {
        Self {
            border: BorderStyle::Rounded,
            header: true,
            header_fields: vec![
                HeaderField::Index,
                HeaderField::Title,
                HeaderField::Process,
                HeaderField::State,
            ],
        }
    }
}

/// A validated color specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorSpec {
    /// Terminal default color.
    Default,
    /// ANSI palette index 0..=255.
    Ansi(u8),
    /// 24-bit RGB color.
    Rgb(u8, u8, u8),
}

impl ColorSpec {
    /// Parses a named color, `default`, `ansi:N`, or `#rrggbb`.
    pub fn parse(input: &str) -> Result<Self, String> {
        let value = input.trim();
        if value.is_empty() {
            return Err("color cannot be empty".to_owned());
        }
        let lower = value.to_ascii_lowercase();
        match lower.as_str() {
            "default" | "none" => return Ok(Self::Default),
            "black" => return Ok(Self::Ansi(0)),
            "red" => return Ok(Self::Ansi(1)),
            "green" => return Ok(Self::Ansi(2)),
            "yellow" => return Ok(Self::Ansi(3)),
            "blue" => return Ok(Self::Ansi(4)),
            "magenta" | "purple" => return Ok(Self::Ansi(5)),
            "cyan" => return Ok(Self::Ansi(6)),
            "white" => return Ok(Self::Ansi(7)),
            "gray" | "grey" | "bright-black" => return Ok(Self::Ansi(8)),
            "bright-red" => return Ok(Self::Ansi(9)),
            "bright-green" => return Ok(Self::Ansi(10)),
            "bright-yellow" => return Ok(Self::Ansi(11)),
            "bright-blue" => return Ok(Self::Ansi(12)),
            "bright-magenta" => return Ok(Self::Ansi(13)),
            "bright-cyan" => return Ok(Self::Ansi(14)),
            "bright-white" => return Ok(Self::Ansi(15)),
            _ => {}
        }
        if let Some(rest) = lower.strip_prefix("ansi:") {
            let index: u8 = rest
                .parse()
                .map_err(|_| format!("invalid ANSI color '{input}' (expected ansi:0..255)"))?;
            return Ok(Self::Ansi(index));
        }
        if let Some(hex) = lower.strip_prefix('#') {
            if hex.len() != 6 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
                return Err(format!(
                    "invalid color '{input}' (expected #rrggbb, ansi:N, or a named color)"
                ));
            }
            let red = u8::from_str_radix(&hex[0..2], 16)
                .map_err(|_| format!("invalid color '{input}'"))?;
            let green = u8::from_str_radix(&hex[2..4], 16)
                .map_err(|_| format!("invalid color '{input}'"))?;
            let blue = u8::from_str_radix(&hex[4..6], 16)
                .map_err(|_| format!("invalid color '{input}'"))?;
            return Ok(Self::Rgb(red, green, blue));
        }
        Err(format!(
            "invalid color '{input}' (expected #rrggbb, ansi:N, default, or a named color)"
        ))
    }
}

impl fmt::Display for ColorSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Default => f.write_str("default"),
            Self::Ansi(index) => write!(f, "ansi:{index}"),
            Self::Rgb(red, green, blue) => write!(f, "#{red:02x}{green:02x}{blue:02x}"),
        }
    }
}

impl FromStr for ColorSpec {
    type Err = String;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::parse(input)
    }
}

impl Serialize for ColorSpec {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for ColorSpec {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Self::parse(&value).map_err(serde::de::Error::custom)
    }
}

/// Built-in theme presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemePreset {
    /// Transparent terminal-default foreground/background with ANSI accents.
    #[default]
    Default,
    /// Lower-chrome transparent terminal-default variant with inverted selection.
    Minimal,
    /// Explicit blue-gray dark palette.
    Dark,
    /// Explicit light palette for light terminals.
    Light,
    /// Maximum contrast explicit palette.
    HighContrast,
}

impl ThemePreset {
    /// Parses a preset token.
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "default" => Some(Self::Default),
            "minimal" => Some(Self::Minimal),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "high-contrast" => Some(Self::HighContrast),
            _ => None,
        }
    }

    /// Stable configuration name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Minimal => "minimal",
            Self::Dark => "dark",
            Self::Light => "light",
            Self::HighContrast => "high-contrast",
        }
    }

    /// Returns the palette for this preset.
    pub fn palette(self) -> ThemePalette {
        match self {
            Self::Default => palette(
                "default", "default", "ansi:4", "ansi:5", "ansi:8", "ansi:8", "ansi:4", "ansi:8",
                "default", "default", "ansi:4", "ansi:5", "ansi:3", "ansi:6", "ansi:1", "ansi:1",
                "ansi:3", "ansi:2", "ansi:4", "ansi:3", "ansi:4", "ansi:15", "default", "default",
                "ansi:8",
            ),
            Self::Minimal => palette(
                "default", "default", "ansi:4", "ansi:6", "ansi:8", "ansi:8", "ansi:4", "ansi:8",
                "default", "default", "ansi:4", "ansi:6", "ansi:3", "ansi:4", "ansi:1", "ansi:1",
                "ansi:3", "ansi:2", "ansi:4", "ansi:3", "ansi:7", "ansi:0", "default", "default",
                "ansi:8",
            ),
            Self::Dark => palette(
                "#05070a", "#e6edf3", "#58a6ff", "#bc8cff", "#8b949e", "#30363d", "#58a6ff",
                "#30363d", "#0d1117", "#c9d1d9", "#58a6ff", "#bc8cff", "#d29922", "#58a6ff",
                "#f85149", "#f85149", "#d29922", "#3fb950", "#58a6ff", "#d29922", "#1f6feb",
                "#ffffff", "#0d1117", "#e6edf3", "#30363d",
            ),
            Self::Light => palette(
                "#f6f8fa", "#1f2328", "#0969da", "#8250df", "#6e7781", "#d0d7de", "#0969da",
                "#afb8c1", "#eef2f6", "#1f2328", "#0969da", "#8250df", "#9a6700", "#0969da",
                "#cf222e", "#cf222e", "#9a6700", "#1a7f37", "#0969da", "#9a6700", "#b6e3ff",
                "#0a3069", "#ffffff", "#1f2328", "#d0d7de",
            ),
            Self::HighContrast => palette(
                "#000000", "#ffffff", "#00ffff", "#ffff00", "#c0c0c0", "#ffffff", "#00ffff",
                "#c0c0c0", "#000000", "#ffffff", "#00ffff", "#ffff00", "#ffff00", "#00ffff",
                "#ff0000", "#ff0000", "#ffff00", "#00ff00", "#00ffff", "#ffff00", "#ffff00",
                "#000000", "#000000", "#ffffff", "#ffffff",
            ),
        }
    }
}

/// Effective theme colors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemePalette {
    /// Overall background.
    pub background: ColorSpec,
    /// Overall foreground.
    pub foreground: ColorSpec,
    /// Primary accent.
    pub primary: ColorSpec,
    /// Secondary accent.
    pub secondary: ColorSpec,
    /// Muted metadata text.
    pub muted: ColorSpec,
    /// Default border.
    pub border: ColorSpec,
    /// Focused pane border.
    pub border_focused: ColorSpec,
    /// Unfocused pane border.
    pub border_unfocused: ColorSpec,
    /// Status bar background.
    pub status_background: ColorSpec,
    /// Status bar foreground.
    pub status_foreground: ColorSpec,
    /// Normal mode indicator.
    pub mode_normal: ColorSpec,
    /// Manager mode indicator.
    pub mode_manager: ColorSpec,
    /// Search mode indicator.
    pub mode_search: ColorSpec,
    /// Prompt mode indicator.
    pub mode_prompt: ColorSpec,
    /// Confirmation mode indicator.
    pub mode_confirm: ColorSpec,
    /// Error color.
    pub error: ColorSpec,
    /// Warning color.
    pub warning: ColorSpec,
    /// Running activity indicator.
    pub running: ColorSpec,
    /// Idle activity indicator.
    pub idle: ColorSpec,
    /// Waiting activity indicator.
    pub waiting: ColorSpec,
    /// Selection background.
    pub selection_background: ColorSpec,
    /// Selection foreground.
    pub selection_foreground: ColorSpec,
    /// Floating panel background.
    pub panel_background: ColorSpec,
    /// Floating panel foreground.
    pub panel_foreground: ColorSpec,
    /// Floating panel border.
    pub panel_border: ColorSpec,
}

#[allow(clippy::too_many_arguments)]
fn palette(
    background: &str,
    foreground: &str,
    primary: &str,
    secondary: &str,
    muted: &str,
    border: &str,
    border_focused: &str,
    border_unfocused: &str,
    status_background: &str,
    status_foreground: &str,
    mode_normal: &str,
    mode_manager: &str,
    mode_search: &str,
    mode_prompt: &str,
    mode_confirm: &str,
    error: &str,
    warning: &str,
    running: &str,
    idle: &str,
    waiting: &str,
    selection_background: &str,
    selection_foreground: &str,
    panel_background: &str,
    panel_foreground: &str,
    panel_border: &str,
) -> ThemePalette {
    let color = |value: &str| ColorSpec::parse(value).unwrap_or(ColorSpec::Default);
    ThemePalette {
        background: color(background),
        foreground: color(foreground),
        primary: color(primary),
        secondary: color(secondary),
        muted: color(muted),
        border: color(border),
        border_focused: color(border_focused),
        border_unfocused: color(border_unfocused),
        status_background: color(status_background),
        status_foreground: color(status_foreground),
        mode_normal: color(mode_normal),
        mode_manager: color(mode_manager),
        mode_search: color(mode_search),
        mode_prompt: color(mode_prompt),
        mode_confirm: color(mode_confirm),
        error: color(error),
        warning: color(warning),
        running: color(running),
        idle: color(idle),
        waiting: color(waiting),
        selection_background: color(selection_background),
        selection_foreground: color(selection_foreground),
        panel_background: color(panel_background),
        panel_foreground: color(panel_foreground),
        panel_border: color(panel_border),
    }
}

/// Theme configuration: a preset plus optional color overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeConfig {
    /// Base preset.
    pub preset: ThemePreset,
    /// Optional background override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<ColorSpec>,
    /// Optional foreground override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foreground: Option<ColorSpec>,
    /// Optional primary accent override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary: Option<ColorSpec>,
    /// Optional secondary accent override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary: Option<ColorSpec>,
    /// Optional muted text override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muted: Option<ColorSpec>,
    /// Optional border override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<ColorSpec>,
    /// Optional focused border override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_focused: Option<ColorSpec>,
    /// Optional unfocused border override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_unfocused: Option<ColorSpec>,
    /// Optional status background override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_background: Option<ColorSpec>,
    /// Optional status foreground override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status_foreground: Option<ColorSpec>,
    /// Optional normal mode color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_normal: Option<ColorSpec>,
    /// Optional manager mode color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_manager: Option<ColorSpec>,
    /// Optional search mode color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_search: Option<ColorSpec>,
    /// Optional prompt mode color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_prompt: Option<ColorSpec>,
    /// Optional confirm mode color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_confirm: Option<ColorSpec>,
    /// Optional error color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ColorSpec>,
    /// Optional warning color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<ColorSpec>,
    /// Optional running indicator override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub running: Option<ColorSpec>,
    /// Optional idle indicator override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle: Option<ColorSpec>,
    /// Optional waiting indicator override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub waiting: Option<ColorSpec>,
    /// Optional selection background override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_background: Option<ColorSpec>,
    /// Optional selection foreground override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection_foreground: Option<ColorSpec>,
    /// Optional panel background override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_background: Option<ColorSpec>,
    /// Optional panel foreground override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_foreground: Option<ColorSpec>,
    /// Optional panel border override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_border: Option<ColorSpec>,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self::from_preset(ThemePreset::Default)
    }
}

impl ThemeConfig {
    /// Creates a configuration with only a preset selected.
    pub fn from_preset(preset: ThemePreset) -> Self {
        Self {
            preset,
            background: None,
            foreground: None,
            primary: None,
            secondary: None,
            muted: None,
            border: None,
            border_focused: None,
            border_unfocused: None,
            status_background: None,
            status_foreground: None,
            mode_normal: None,
            mode_manager: None,
            mode_search: None,
            mode_prompt: None,
            mode_confirm: None,
            error: None,
            warning: None,
            running: None,
            idle: None,
            waiting: None,
            selection_background: None,
            selection_foreground: None,
            panel_background: None,
            panel_foreground: None,
            panel_border: None,
        }
    }

    /// Resolves the preset with overrides applied.
    pub fn resolve(&self) -> ThemePalette {
        let mut palette = self.preset.palette();
        let overrides = [
            (self.background, &mut palette.background),
            (self.foreground, &mut palette.foreground),
            (self.primary, &mut palette.primary),
            (self.secondary, &mut palette.secondary),
            (self.muted, &mut palette.muted),
            (self.border, &mut palette.border),
            (self.border_focused, &mut palette.border_focused),
            (self.border_unfocused, &mut palette.border_unfocused),
            (self.status_background, &mut palette.status_background),
            (self.status_foreground, &mut palette.status_foreground),
            (self.mode_normal, &mut palette.mode_normal),
            (self.mode_manager, &mut palette.mode_manager),
            (self.mode_search, &mut palette.mode_search),
            (self.mode_prompt, &mut palette.mode_prompt),
            (self.mode_confirm, &mut palette.mode_confirm),
            (self.error, &mut palette.error),
            (self.warning, &mut palette.warning),
            (self.running, &mut palette.running),
            (self.idle, &mut palette.idle),
            (self.waiting, &mut palette.waiting),
            (self.selection_background, &mut palette.selection_background),
            (self.selection_foreground, &mut palette.selection_foreground),
            (self.panel_background, &mut palette.panel_background),
            (self.panel_foreground, &mut palette.panel_foreground),
            (self.panel_border, &mut palette.panel_border),
        ];
        for (value, slot) in overrides {
            if let Some(value) = value {
                *slot = value;
            }
        }
        palette
    }
}

/// Complete UI configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UiConfig {
    /// Pane border, header, and metadata settings.
    pub pane: PaneUiConfig,
    /// Activity and agent detection settings.
    pub activity: ActivityConfig,
    /// Status bar settings.
    pub status: StatusConfig,
    /// Mode labels.
    pub modes: ModeLabels,
    /// Symbols and icons.
    pub symbols: SymbolsConfig,
    /// Floating manager settings.
    pub manager: ManagerConfig,
    /// Theme settings.
    pub theme: ThemeConfig,
    /// Configurable leader-prefix keybindings and timeout.
    pub keybindings: KeybindingsConfig,
}

impl UiConfig {
    /// Looks up a dot-separated UI configuration key.
    pub fn get_value(&self, key: &str) -> Option<String> {
        let palette = self.theme.resolve();
        let value = match key {
            "pane.border" | "border" => self.pane.border.as_str().to_owned(),
            "pane.header" | "header" => self.pane.header.to_string(),
            "pane.header-fields" | "header-fields" => self
                .pane
                .header_fields
                .iter()
                .map(|field| field.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            "activity.enabled" => self.activity.enabled.to_string(),
            "status.position" => self.status.position.as_str().to_owned(),
            "status.left" => component_list(&self.status.left),
            "status.center" => component_list(&self.status.center),
            "status.right" => component_list(&self.status.right),
            "status.separator" => self.status.separator.clone(),
            "status.max-windows" => self.status.max_windows.to_string(),
            "status.compact" => self.status.compact.to_string(),
            "status.labels.connected" => self.status.labels.connected.clone(),
            "status.labels.disconnected" => self.status.labels.disconnected.clone(),
            "status.labels.pane" => self.status.labels.pane.clone(),
            "status.labels.panes" => self.status.labels.panes.clone(),
            "status.labels.running" => self.status.labels.running.clone(),
            "status.labels.idle" => self.status.labels.idle.clone(),
            "status.labels.waiting" => self.status.labels.waiting.clone(),
            "status.labels.error" => self.status.labels.error.clone(),
            "status.labels.exited" => self.status.labels.exited.clone(),
            "status.labels.window-running" => self.status.labels.window_running.clone(),
            "manager.width" => self.manager.width.to_string(),
            "manager.height" => self.manager.height.to_string(),
            "manager.border" => self.manager.border.as_str().to_owned(),
            "manager.backdrop" => self.manager.backdrop.to_string(),
            "modes.normal" => self.modes.normal.clone(),
            "modes.manager" => self.modes.manager.clone(),
            "modes.search" => self.modes.search.clone(),
            "modes.prompt" => self.modes.prompt.clone(),
            "modes.confirm" => self.modes.confirm.clone(),
            "modes.help" => self.modes.help.clone(),
            "modes.leader" => self.modes.leader.clone(),
            "modes.command" => self.modes.command.clone(),
            "modes.visual" => self.modes.visual.clone(),
            "modes.copy" => self.modes.copy.clone(),
            "modes.resize" => self.modes.resize.clone(),
            "modes.session-select" => self.modes.session_select.clone(),
            "modes.window-select" => self.modes.window_select.clone(),
            "keybindings.timeout-ms" => self.keybindings.timeout_ms.to_string(),
            "symbols.focused" => self.symbols.focused.clone(),
            "symbols.unfocused" => self.symbols.unfocused.clone(),
            "symbols.selected" => self.symbols.selected.clone(),
            "symbols.header-separator" => self.symbols.header_separator.clone(),
            "symbols.marked" => self.symbols.marked.clone(),
            "symbols.zoomed" => self.symbols.zoomed.clone(),
            "symbols.active" => self.symbols.active.clone(),
            "symbols.inactive" => self.symbols.inactive.clone(),
            "theme.preset" => self.theme.preset.as_str().to_owned(),
            "theme.background" => palette.background.to_string(),
            "theme.foreground" => palette.foreground.to_string(),
            "theme.primary" => palette.primary.to_string(),
            "theme.secondary" => palette.secondary.to_string(),
            "theme.muted" => palette.muted.to_string(),
            "theme.border" => palette.border.to_string(),
            "theme.border-focused" => palette.border_focused.to_string(),
            "theme.border-unfocused" => palette.border_unfocused.to_string(),
            "theme.status-background" => palette.status_background.to_string(),
            "theme.status-foreground" => palette.status_foreground.to_string(),
            "theme.mode-normal" => palette.mode_normal.to_string(),
            "theme.mode-manager" => palette.mode_manager.to_string(),
            "theme.mode-search" => palette.mode_search.to_string(),
            "theme.mode-prompt" => palette.mode_prompt.to_string(),
            "theme.mode-confirm" => palette.mode_confirm.to_string(),
            "theme.error" => palette.error.to_string(),
            "theme.warning" => palette.warning.to_string(),
            "theme.running" => palette.running.to_string(),
            "theme.idle" => palette.idle.to_string(),
            "theme.waiting" => palette.waiting.to_string(),
            "theme.selection-background" => palette.selection_background.to_string(),
            "theme.selection-foreground" => palette.selection_foreground.to_string(),
            "theme.panel-background" => palette.panel_background.to_string(),
            "theme.panel-foreground" => palette.panel_foreground.to_string(),
            "theme.panel-border" => palette.panel_border.to_string(),
            key if key.starts_with("keybindings.") => self
                .keybindings
                .get_value(key.trim_start_matches("keybindings."))?,
            _ => return None,
        };
        Some(value)
    }

    /// Renders the UI block for `config show`.
    pub fn render_kdl(&self) -> String {
        let mut out = String::new();
        out.push_str("ui {\n");
        out.push_str(&format!("    border \"{}\"\n", self.pane.border.as_str()));
        out.push_str(&format!("    header {}\n", kdl_bool(self.pane.header)));
        if self.pane.header_fields.is_empty() {
            out.push_str("    header-fields\n");
        } else {
            out.push_str("    header-fields");
            for field in &self.pane.header_fields {
                out.push_str(&format!(" \"{}\"", field.as_str()));
            }
            out.push('\n');
        }
        out.push_str("    activity {\n");
        out.push_str(&format!(
            "        enabled {}\n",
            kdl_bool(self.activity.enabled)
        ));
        out.push_str("        agents {\n");
        for rule in &self.activity.agents {
            out.push_str(&format!("            agent \"{}\"", escape(&rule.name)));
            for pattern in &rule.matches {
                out.push_str(&format!(" \"{}\"", escape(pattern)));
            }
            out.push('\n');
        }
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("    status {\n");
        out.push_str(&format!(
            "        position \"{}\"\n",
            self.status.position.as_str()
        ));
        out.push_str(&format!(
            "        max-windows {}\n",
            self.status.max_windows
        ));
        out.push_str(&format!(
            "        compact {}\n",
            kdl_bool(self.status.compact)
        ));
        render_component_list(&mut out, "left", &self.status.left);
        render_component_list(&mut out, "center", &self.status.center);
        render_component_list(&mut out, "right", &self.status.right);
        out.push_str(&format!(
            "        separator \"{}\"\n",
            escape(&self.status.separator)
        ));
        out.push_str("        labels {\n");
        out.push_str(&format!(
            "            connected \"{}\"\n",
            escape(&self.status.labels.connected)
        ));
        out.push_str(&format!(
            "            disconnected \"{}\"\n",
            escape(&self.status.labels.disconnected)
        ));
        out.push_str(&format!(
            "            pane \"{}\"\n",
            escape(&self.status.labels.pane)
        ));
        out.push_str(&format!(
            "            panes \"{}\"\n",
            escape(&self.status.labels.panes)
        ));
        out.push_str(&format!(
            "            running \"{}\"\n",
            escape(&self.status.labels.running)
        ));
        out.push_str(&format!(
            "            idle \"{}\"\n",
            escape(&self.status.labels.idle)
        ));
        out.push_str(&format!(
            "            waiting \"{}\"\n",
            escape(&self.status.labels.waiting)
        ));
        out.push_str(&format!(
            "            error \"{}\"\n",
            escape(&self.status.labels.error)
        ));
        out.push_str(&format!(
            "            exited \"{}\"\n",
            escape(&self.status.labels.exited)
        ));
        out.push_str(&format!(
            "            window-running \"{}\"\n",
            escape(&self.status.labels.window_running)
        ));
        out.push_str("        }\n");
        out.push_str("    }\n");
        out.push_str("    modes {\n");
        out.push_str(&format!(
            "        normal \"{}\"\n",
            escape(&self.modes.normal)
        ));
        out.push_str(&format!(
            "        manager \"{}\"\n",
            escape(&self.modes.manager)
        ));
        out.push_str(&format!(
            "        search \"{}\"\n",
            escape(&self.modes.search)
        ));
        out.push_str(&format!(
            "        prompt \"{}\"\n",
            escape(&self.modes.prompt)
        ));
        out.push_str(&format!(
            "        confirm \"{}\"\n",
            escape(&self.modes.confirm)
        ));
        out.push_str(&format!("        help \"{}\"\n", escape(&self.modes.help)));
        out.push_str(&format!(
            "        leader \"{}\"\n",
            escape(&self.modes.leader)
        ));
        out.push_str(&format!(
            "        command \"{}\"\n",
            escape(&self.modes.command)
        ));
        out.push_str(&format!(
            "        visual \"{}\"\n",
            escape(&self.modes.visual)
        ));
        out.push_str(&format!("        copy \"{}\"\n", escape(&self.modes.copy)));
        out.push_str(&format!(
            "        resize \"{}\"\n",
            escape(&self.modes.resize)
        ));
        out.push_str(&format!(
            "        session-select \"{}\"\n",
            escape(&self.modes.session_select)
        ));
        out.push_str(&format!(
            "        window-select \"{}\"\n",
            escape(&self.modes.window_select)
        ));
        out.push_str("    }\n");
        out.push_str("    symbols {\n");
        render_symbol(&mut out, "focused", &self.symbols.focused);
        render_symbol(&mut out, "unfocused", &self.symbols.unfocused);
        render_symbol(&mut out, "selected", &self.symbols.selected);
        render_symbol(&mut out, "header-separator", &self.symbols.header_separator);
        render_symbol(&mut out, "marked", &self.symbols.marked);
        render_symbol(&mut out, "zoomed", &self.symbols.zoomed);
        render_symbol(&mut out, "active", &self.symbols.active);
        render_symbol(&mut out, "inactive", &self.symbols.inactive);
        out.push_str("    }\n");
        out.push_str("    manager {\n");
        out.push_str(&format!("        width {}\n", self.manager.width));
        out.push_str(&format!("        height {}\n", self.manager.height));
        out.push_str(&format!(
            "        border \"{}\"\n",
            self.manager.border.as_str()
        ));
        out.push_str(&format!(
            "        backdrop {}\n",
            kdl_bool(self.manager.backdrop)
        ));
        out.push_str("    }\n");
        out.push_str("    theme {\n");
        out.push_str(&format!(
            "        preset \"{}\"\n",
            self.theme.preset.as_str()
        ));
        for (name, value) in theme_overrides(&self.theme) {
            out.push_str(&format!("        {name} \"{value}\"\n"));
        }
        out.push_str("    }\n");
        out.push_str("    ");
        out.push_str(&self.keybindings.render_kdl());
        out.push_str("}\n");
        out
    }
}

fn component_list(components: &[StatusComponent]) -> String {
    components
        .iter()
        .map(|component| component.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn theme_overrides(theme: &ThemeConfig) -> Vec<(&'static str, ColorSpec)> {
    let mut out = Vec::new();
    let fields: [(&str, Option<ColorSpec>); 25] = [
        ("background", theme.background),
        ("foreground", theme.foreground),
        ("primary", theme.primary),
        ("secondary", theme.secondary),
        ("muted", theme.muted),
        ("border", theme.border),
        ("border-focused", theme.border_focused),
        ("border-unfocused", theme.border_unfocused),
        ("status-background", theme.status_background),
        ("status-foreground", theme.status_foreground),
        ("mode-normal", theme.mode_normal),
        ("mode-manager", theme.mode_manager),
        ("mode-search", theme.mode_search),
        ("mode-prompt", theme.mode_prompt),
        ("mode-confirm", theme.mode_confirm),
        ("error", theme.error),
        ("warning", theme.warning),
        ("running", theme.running),
        ("idle", theme.idle),
        ("waiting", theme.waiting),
        ("selection-background", theme.selection_background),
        ("selection-foreground", theme.selection_foreground),
        ("panel-background", theme.panel_background),
        ("panel-foreground", theme.panel_foreground),
        ("panel-border", theme.panel_border),
    ];
    for (name, value) in fields {
        if let Some(value) = value {
            out.push((name, value));
        }
    }
    out
}

fn kdl_bool(value: bool) -> &'static str {
    if value { "#true" } else { "#false" }
}

pub(super) fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn render_component_list(out: &mut String, name: &str, components: &[StatusComponent]) {
    out.push_str(&format!("        {name}"));
    for component in components {
        out.push_str(&format!(" \"{}\"", component.as_str()));
    }
    out.push('\n');
}

fn render_symbol(out: &mut String, name: &str, value: &str) {
    out.push_str(&format!("        {name} \"{}\"\n", escape(value)));
}

pub(super) fn entries(node: &KdlNode) -> Vec<&KdlValue> {
    positional_entries(node)
}

pub(super) fn string_argument(
    text: &str,
    path: &Path,
    node: &KdlNode,
    name: &str,
) -> Result<String, ConfigError> {
    let values = entries(node);
    if values.len() != 1 {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("{name} expects one string argument"),
        ));
    }
    values[0]
        .as_string()
        .map(str::to_owned)
        .ok_or_else(|| semantic_error(text, path, node, &format!("{name} must be a string")))
}

fn bool_argument(text: &str, path: &Path, node: &KdlNode, name: &str) -> Result<bool, ConfigError> {
    let values = entries(node);
    if values.len() != 1 {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("{name} expects one boolean argument"),
        ));
    }
    if let Some(value) = values[0].as_bool() {
        return Ok(value);
    }
    if let Some(raw) = values[0].as_string() {
        return match raw.trim().to_ascii_lowercase().as_str() {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(semantic_error(
                text,
                path,
                node,
                &format!("{name} must be a boolean (#true or #false)"),
            )),
        };
    }
    Err(semantic_error(
        text,
        path,
        node,
        &format!("{name} must be a boolean (#true or #false)"),
    ))
}

pub(super) fn integer_argument(
    text: &str,
    path: &Path,
    node: &KdlNode,
    name: &str,
    min: i128,
    max: i128,
) -> Result<i128, ConfigError> {
    let values = entries(node);
    if values.len() != 1 {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("{name} expects one integer argument"),
        ));
    }
    let value = values[0]
        .as_integer()
        .ok_or_else(|| semantic_error(text, path, node, &format!("{name} must be an integer")))?;
    if !(min..=max).contains(&value) {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("{name} must be between {min} and {max}"),
        ));
    }
    Ok(value)
}

pub(super) fn no_children(text: &str, path: &Path, node: &KdlNode) -> Result<(), ConfigError> {
    if node.children().is_some() {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("'{}' does not accept child nodes", node.name().value()),
        ));
    }
    Ok(())
}

pub(super) fn no_arguments(text: &str, path: &Path, node: &KdlNode) -> Result<(), ConfigError> {
    if !entries(node).is_empty() {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!(
                "'{}' does not take positional arguments",
                node.name().value()
            ),
        ));
    }
    Ok(())
}

pub(super) fn see_once(
    seen: &mut Vec<String>,
    text: &str,
    path: &Path,
    node: &KdlNode,
) -> Result<(), ConfigError> {
    let name = node.name().value().to_owned();
    if seen.iter().any(|item| item == &name) {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("duplicate '{name}'"),
        ));
    }
    seen.push(name);
    Ok(())
}

fn component_arguments(
    text: &str,
    path: &Path,
    node: &KdlNode,
) -> Result<Vec<StatusComponent>, ConfigError> {
    no_children(text, path, node)?;
    let mut components = Vec::new();
    for value in entries(node) {
        let Some(raw) = value.as_string() else {
            return Err(semantic_error(
                text,
                path,
                node,
                "status components must be strings",
            ));
        };
        let Some(component) = StatusComponent::parse(raw) else {
            return Err(semantic_error(
                text,
                path,
                node,
                &format!("unknown status component '{raw}'"),
            ));
        };
        components.push(component);
    }
    Ok(components)
}

fn color_node(
    text: &str,
    path: &Path,
    node: &KdlNode,
    name: &str,
) -> Result<ColorSpec, ConfigError> {
    let raw = string_argument(text, path, node, name)?;
    ColorSpec::parse(&raw)
        .map_err(|message| semantic_error(text, path, node, &format!("{name}: {message}")))
}

fn parse_theme(text: &str, path: &Path, node: &KdlNode) -> Result<ThemeConfig, ConfigError> {
    let values = entries(node);
    if values.len() == 1 && node.children().is_none() {
        let Some(raw) = values[0].as_string() else {
            return Err(semantic_error(
                text,
                path,
                node,
                "theme expects a preset string or child nodes",
            ));
        };
        let Some(preset) = ThemePreset::parse(raw) else {
            return Err(semantic_error(
                text,
                path,
                node,
                &format!(
                    "unknown theme preset '{raw}' (expected default, minimal, dark, light, or high-contrast)"
                ),
            ));
        };
        return Ok(ThemeConfig::from_preset(preset));
    }
    if !values.is_empty() {
        return Err(semantic_error(
            text,
            path,
            node,
            "theme accepts either one preset string or child nodes",
        ));
    }
    let children = node.children().ok_or_else(|| {
        semantic_error(
            text,
            path,
            node,
            "theme must contain a preset or color nodes",
        )
    })?;
    let mut config = ThemeConfig::default();
    let mut seen = Vec::new();
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        no_children(text, path, child)?;
        match name {
            "preset" => {
                let raw = string_argument(text, path, child, "preset")?;
                let Some(preset) = ThemePreset::parse(&raw) else {
                    return Err(semantic_error(
                        text,
                        path,
                        child,
                        &format!(
                            "unknown theme preset '{raw}' (expected default, minimal, dark, light, or high-contrast)"
                        ),
                    ));
                };
                config.preset = preset;
            }
            "background" => config.background = Some(color_node(text, path, child, name)?),
            "foreground" => config.foreground = Some(color_node(text, path, child, name)?),
            "primary" => config.primary = Some(color_node(text, path, child, name)?),
            "secondary" => config.secondary = Some(color_node(text, path, child, name)?),
            "muted" => config.muted = Some(color_node(text, path, child, name)?),
            "border" => config.border = Some(color_node(text, path, child, name)?),
            "border-focused" => config.border_focused = Some(color_node(text, path, child, name)?),
            "border-unfocused" => {
                config.border_unfocused = Some(color_node(text, path, child, name)?)
            }
            "status-background" => {
                config.status_background = Some(color_node(text, path, child, name)?)
            }
            "status-foreground" => {
                config.status_foreground = Some(color_node(text, path, child, name)?)
            }
            "mode-normal" => config.mode_normal = Some(color_node(text, path, child, name)?),
            "mode-manager" => config.mode_manager = Some(color_node(text, path, child, name)?),
            "mode-search" => config.mode_search = Some(color_node(text, path, child, name)?),
            "mode-prompt" => config.mode_prompt = Some(color_node(text, path, child, name)?),
            "mode-confirm" => config.mode_confirm = Some(color_node(text, path, child, name)?),
            "error" => config.error = Some(color_node(text, path, child, name)?),
            "warning" => config.warning = Some(color_node(text, path, child, name)?),
            "running" => config.running = Some(color_node(text, path, child, name)?),
            "idle" => config.idle = Some(color_node(text, path, child, name)?),
            "waiting" => config.waiting = Some(color_node(text, path, child, name)?),
            "selection-background" => {
                config.selection_background = Some(color_node(text, path, child, name)?)
            }
            "selection-foreground" => {
                config.selection_foreground = Some(color_node(text, path, child, name)?)
            }
            "panel-background" => {
                config.panel_background = Some(color_node(text, path, child, name)?)
            }
            "panel-foreground" => {
                config.panel_foreground = Some(color_node(text, path, child, name)?)
            }
            "panel-border" => config.panel_border = Some(color_node(text, path, child, name)?),
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    child,
                    &format!("unknown theme property '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}

fn parse_activity(text: &str, path: &Path, node: &KdlNode) -> Result<ActivityConfig, ConfigError> {
    no_arguments(text, path, node)?;
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "activity must contain child nodes"))?;
    let mut config = ActivityConfig::default();
    let mut seen = Vec::new();
    let mut configured_agents = false;
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        match name {
            "enabled" => {
                config.enabled = bool_argument(text, path, child, "enabled")?;
            }
            "agents" => {
                no_arguments(text, path, child)?;
                let rules = child.children().ok_or_else(|| {
                    semantic_error(text, path, child, "agents must contain agent nodes")
                })?;
                if configured_agents {
                    return Err(semantic_error(text, path, child, "duplicate 'agents'"));
                }
                configured_agents = true;
                config.agents.clear();
                for rule_node in rules.nodes() {
                    if rule_node.name().value() != "agent" {
                        return Err(semantic_error(
                            text,
                            path,
                            rule_node,
                            "expected 'agent \"<display name>\" \"<process>\" ...' inside agents",
                        ));
                    }
                    if rule_node.children().is_some() {
                        return Err(semantic_error(
                            text,
                            path,
                            rule_node,
                            "agent does not accept child nodes",
                        ));
                    }
                    let values = entries(rule_node);
                    if values.len() < 2 {
                        return Err(semantic_error(
                            text,
                            path,
                            rule_node,
                            "agent requires a display name and at least one process match",
                        ));
                    }
                    let mut strings = Vec::new();
                    for value in values {
                        let Some(raw) = value.as_string() else {
                            return Err(semantic_error(
                                text,
                                path,
                                rule_node,
                                "agent values must be strings",
                            ));
                        };
                        if raw.trim().is_empty() {
                            return Err(semantic_error(
                                text,
                                path,
                                rule_node,
                                "agent values cannot be empty",
                            ));
                        }
                        strings.push(raw.to_owned());
                    }
                    let display = strings.remove(0);
                    config.agents.push(AgentRule {
                        name: display,
                        matches: strings,
                    });
                }
            }
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    child,
                    &format!("unknown activity node '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}

fn parse_status(text: &str, path: &Path, node: &KdlNode) -> Result<StatusConfig, ConfigError> {
    no_arguments(text, path, node)?;
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "status must contain child nodes"))?;
    let mut config = StatusConfig::default();
    let mut seen = Vec::new();
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        match name {
            "position" => {
                no_children(text, path, child)?;
                let raw = string_argument(text, path, child, "position")?;
                let Some(position) = StatusPosition::parse(&raw) else {
                    return Err(semantic_error(
                        text,
                        path,
                        child,
                        &format!(
                            "unknown status position '{raw}' (expected bottom, top, or hidden)"
                        ),
                    ));
                };
                config.position = position;
            }
            "left" => config.left = component_arguments(text, path, child)?,
            "center" => config.center = component_arguments(text, path, child)?,
            "right" => config.right = component_arguments(text, path, child)?,
            "max-windows" => {
                no_children(text, path, child)?;
                let value = integer_argument(text, path, child, "max-windows", 1, 32)?;
                config.max_windows = usize::try_from(value).unwrap_or(4);
            }
            "compact" => {
                no_children(text, path, child)?;
                config.compact = bool_argument(text, path, child, "compact")?;
            }
            "separator" => {
                no_children(text, path, child)?;
                config.separator = string_argument(text, path, child, "separator")?;
            }
            "labels" => {
                no_arguments(text, path, child)?;
                let labels = child.children().ok_or_else(|| {
                    semantic_error(text, path, child, "labels must contain child nodes")
                })?;
                let mut label_seen = Vec::new();
                for label_node in labels.nodes() {
                    let key = label_node.name().value();
                    see_once(&mut label_seen, text, path, label_node)?;
                    no_children(text, path, label_node)?;
                    let value = string_argument(text, path, label_node, key)?;
                    match key {
                        "connected" => config.labels.connected = value,
                        "disconnected" => config.labels.disconnected = value,
                        "pane" => config.labels.pane = value,
                        "panes" => config.labels.panes = value,
                        "running" => config.labels.running = value,
                        "idle" => config.labels.idle = value,
                        "waiting" => config.labels.waiting = value,
                        "error" => config.labels.error = value,
                        "exited" => config.labels.exited = value,
                        "window-running" => config.labels.window_running = value,
                        other => {
                            return Err(semantic_error(
                                text,
                                path,
                                label_node,
                                &format!("unknown status label '{other}'"),
                            ));
                        }
                    }
                }
            }
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    child,
                    &format!("unknown status node '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}

fn parse_modes(text: &str, path: &Path, node: &KdlNode) -> Result<ModeLabels, ConfigError> {
    no_arguments(text, path, node)?;
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "modes must contain child nodes"))?;
    let mut config = ModeLabels::default();
    let mut seen = Vec::new();
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        no_children(text, path, child)?;
        let value = string_argument(text, path, child, name)?;
        if value.trim().is_empty() {
            return Err(semantic_error(
                text,
                path,
                child,
                "mode label cannot be empty",
            ));
        }
        match name {
            "normal" => config.normal = value,
            "manager" => config.manager = value,
            "search" => config.search = value,
            "prompt" => config.prompt = value,
            "confirm" => config.confirm = value,
            "help" => config.help = value,
            "leader" => config.leader = value,
            "command" => config.command = value,
            "visual" => config.visual = value,
            "copy" => config.copy = value,
            "resize" => config.resize = value,
            "session-select" => config.session_select = value,
            "window-select" => config.window_select = value,
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    child,
                    &format!("unknown mode label '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}

fn parse_symbols(text: &str, path: &Path, node: &KdlNode) -> Result<SymbolsConfig, ConfigError> {
    no_arguments(text, path, node)?;
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "symbols must contain child nodes"))?;
    let mut config = SymbolsConfig::default();
    let mut seen = Vec::new();
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        no_children(text, path, child)?;
        let value = string_argument(text, path, child, name)?;
        match name {
            "focused" => config.focused = value,
            "unfocused" => config.unfocused = value,
            "selected" => config.selected = value,
            "header-separator" => config.header_separator = value,
            "marked" => config.marked = value,
            "zoomed" => config.zoomed = value,
            "active" => config.active = value,
            "inactive" => config.inactive = value,
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    child,
                    &format!("unknown symbol '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}

fn parse_manager(text: &str, path: &Path, node: &KdlNode) -> Result<ManagerConfig, ConfigError> {
    no_arguments(text, path, node)?;
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "manager must contain child nodes"))?;
    let mut config = ManagerConfig::default();
    let mut seen = Vec::new();
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        no_children(text, path, child)?;
        match name {
            "width" => {
                let value = integer_argument(text, path, child, "width", 30, 100)?;
                config.width = u16::try_from(value).unwrap_or(74);
            }
            "height" => {
                let value = integer_argument(text, path, child, "height", 30, 100)?;
                config.height = u16::try_from(value).unwrap_or(68);
            }
            "border" => {
                let raw = string_argument(text, path, child, "border")?;
                let Some(border) = BorderStyle::parse(&raw) else {
                    return Err(semantic_error(
                        text,
                        path,
                        child,
                        &format!(
                            "unknown border style '{raw}' (expected rounded, square, minimal, or hidden)"
                        ),
                    ));
                };
                config.border = border;
            }
            "backdrop" => {
                config.backdrop = bool_argument(text, path, child, "backdrop")?;
            }
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    child,
                    &format!("unknown manager node '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}

/// Parses a `ui { ... }` node.
pub(crate) fn parse_ui(text: &str, path: &Path, node: &KdlNode) -> Result<UiConfig, ConfigError> {
    if !entries(node).is_empty() {
        return Err(semantic_error(
            text,
            path,
            node,
            "ui does not take positional arguments",
        ));
    }
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "ui must contain child nodes"))?;
    let mut config = UiConfig::default();
    let mut seen = Vec::new();
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        match name {
            "border" => {
                no_children(text, path, child)?;
                let raw = string_argument(text, path, child, "border")?;
                let Some(border) = BorderStyle::parse(&raw) else {
                    return Err(semantic_error(
                        text,
                        path,
                        child,
                        &format!(
                            "unknown border style '{raw}' (expected rounded, square, minimal, or hidden)"
                        ),
                    ));
                };
                config.pane.border = border;
            }
            "header" => {
                no_children(text, path, child)?;
                config.pane.header = bool_argument(text, path, child, "header")?;
            }
            "header-fields" => {
                no_children(text, path, child)?;
                let mut fields = Vec::new();
                for value in entries(child) {
                    let Some(raw) = value.as_string() else {
                        return Err(semantic_error(
                            text,
                            path,
                            child,
                            "header-fields values must be strings",
                        ));
                    };
                    let Some(field) = HeaderField::parse(raw) else {
                        return Err(semantic_error(
                            text,
                            path,
                            child,
                            &format!(
                                "unknown header field '{raw}' (expected index, title, process, state, agent, cwd, or marked)"
                            ),
                        ));
                    };
                    if fields.contains(&field) {
                        return Err(semantic_error(
                            text,
                            path,
                            child,
                            &format!("duplicate header field '{}'", field.as_str()),
                        ));
                    }
                    fields.push(field);
                }
                config.pane.header_fields = fields;
            }
            "activity" => config.activity = parse_activity(text, path, child)?,
            "status" => config.status = parse_status(text, path, child)?,
            "modes" => config.modes = parse_modes(text, path, child)?,
            "symbols" => config.symbols = parse_symbols(text, path, child)?,
            "manager" => config.manager = parse_manager(text, path, child)?,
            "theme" => config.theme = parse_theme(text, path, child)?,
            "keybindings" => config.keybindings = parse_keybindings(text, path, child)?,
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    child,
                    &format!("unknown ui node '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}
