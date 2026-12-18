//! Non-manager workspace modes: leader, command line, selectors, prompts,
//! confirmations, visual pane selection, copy/scroll view, and resize.

use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use lugterm_sdk::PaneId;

use lugterm_layout::{Direction, FocusDirection, PaneSize, Rect, find_focus};
use lugterm_protocol::{PaneView, Snapshot};

use crate::keymap::{Keymap, PrefixAction, describe_key};
use crate::manager::{NoticeKind, TextInput};

const FLASH_DURATION: Duration = Duration::from_millis(2400);

/// Workspace-level interaction modes (excluding Manager and Help overlays).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceMode {
    /// Normal input forwarded to the active pane.
    Normal,
    /// Leader key pressed; waiting for a shortcut key.
    Leader,
    /// Command-line input.
    Command,
    /// Pane visual-selection mode.
    Visual,
    /// Scrollback copy view.
    Copy,
    /// Pane resizing mode.
    Resize,
    /// Session selector.
    SessionSelect,
    /// Window selector.
    WindowSelect,
    /// Text prompt for rename/create/move.
    Prompt,
    /// Destructive-action confirmation.
    Confirm,
}

impl WorkspaceMode {
    /// Whether the workspace owns keyboard input in this mode.
    pub const fn is_modal(self) -> bool {
        !matches!(self, Self::Normal)
    }
}

/// Selector scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectorKind {
    /// Session list.
    Sessions,
    /// Window list of the attached session.
    Windows,
}

/// Selector overlay state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    /// What is being selected.
    pub kind: SelectorKind,
    /// Selected row index.
    pub selected: usize,
}

/// Prompt purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptKind {
    /// Create a session.
    NewSession,
    /// Rename a session by target.
    RenameSession {
        /// Session target.
        target: String,
    },
    /// Create a window in a session target.
    NewWindow {
        /// Session target.
        session: String,
    },
    /// Rename a window by target.
    RenameWindow {
        /// Window target.
        target: String,
    },
    /// Move a window to another session.
    MoveWindow {
        /// Window target.
        target: String,
    },
    /// Move a pane to another window.
    MovePane {
        /// Pane target.
        target: String,
    },
}

/// Active workspace text prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePrompt {
    /// Purpose.
    pub kind: PromptKind,
    /// Display label.
    pub label: String,
    /// Editable text.
    pub input: TextInput,
}

/// Confirmation purpose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Close a session.
    CloseSession {
        /// Session target.
        target: String,
    },
    /// Close a window.
    CloseWindow {
        /// Window target.
        target: String,
    },
    /// Close a pane.
    ClosePane {
        /// Pane target.
        target: String,
    },
}

/// Active confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceConfirm {
    /// Purpose.
    pub kind: ConfirmKind,
    /// Question text.
    pub message: String,
}

/// Command-line state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandState {
    /// Input buffer.
    pub input: TextInput,
    /// Parse error for the current input, when any.
    pub error: Option<String>,
}

/// Visual pane-selection state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualState {
    /// Pane that was focused when visual mode started.
    pub original: String,
    /// Currently highlighted pane.
    pub selected: String,
}

/// Scrollback copy state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyState {
    /// Pane id (`pN`).
    pub target: String,
    /// Pane title shown in the overlay.
    pub title: String,
    /// Whether scrollback capture is still pending.
    pub loading: bool,
    /// Captured lines (oldest first).
    pub lines: Vec<String>,
    /// Cursor line index.
    pub cursor: usize,
    /// Optional selection anchor line.
    pub anchor: Option<usize>,
}

/// Transient feedback message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlashMessage {
    /// Severity.
    pub kind: NoticeKind,
    /// Message.
    pub text: String,
    /// Expiration time. `None` keeps the message visible until replaced.
    pub expires_at: Option<Instant>,
}

/// Semantic workspace action mapped onto shared IPC requests by the attach loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceAction {
    /// Detach from the session.
    Detach,
    /// Open the Lugterm Manager.
    OpenManager,
    /// Open the Lugterm Manager with search focused.
    OpenManagerSearch,
    /// Open the keyboard shortcut help overlay.
    OpenHelp,
    /// Enter pane visual selection.
    EnterVisual,
    /// Enter scrollback copy mode.
    EnterCopy,
    /// Enter resize mode.
    EnterResize,
    /// Enter command-line mode.
    EnterCommand,
    /// Open session selector.
    OpenSessionSelect,
    /// Open window selector.
    OpenWindowSelect,
    /// Create a session.
    NewSession {
        /// Optional name.
        name: Option<String>,
    },
    /// Switch the attached client to another session.
    SwitchSession {
        /// Session target.
        target: String,
    },
    /// Rename a session.
    RenameSession {
        /// Session target.
        target: String,
        /// New name.
        name: String,
    },
    /// Close a session.
    CloseSession {
        /// Session target.
        target: String,
    },
    /// Create a window.
    NewWindow {
        /// Session target.
        session: String,
        /// Optional name.
        name: Option<String>,
    },
    /// Select a window by target or next/prev/last.
    SelectWindow {
        /// Session target.
        session: String,
        /// Selection token.
        selection: String,
    },
    /// Rename a window.
    RenameWindow {
        /// Window target.
        target: String,
        /// New name.
        name: String,
    },
    /// Close a window.
    CloseWindow {
        /// Window target.
        target: String,
    },
    /// Reorder a window.
    ReorderWindow {
        /// Window target.
        target: String,
        /// New index.
        index: Option<u32>,
        /// Move before this window.
        before: Option<String>,
        /// Move after this window.
        after: Option<String>,
    },
    /// Shift a window by a relative offset, resolved server-side.
    ShiftWindow {
        /// Window/session target.
        target: String,
        /// Relative index offset.
        offset: i32,
    },
    /// Move a window to another session.
    MoveWindow {
        /// Window target.
        target: String,
        /// Destination session.
        to_session: String,
        /// Optional destination index.
        index: Option<u32>,
    },
    /// Split a pane.
    SplitPane {
        /// Pane/session target.
        target: String,
        /// Placement direction.
        direction: Direction,
        /// Optional size.
        size: Option<PaneSize>,
    },
    /// Close a pane.
    ClosePane {
        /// Pane/session target.
        target: String,
    },
    /// Move a pane to another window.
    MovePane {
        /// Pane target.
        target: String,
        /// Destination window target.
        to_window: String,
    },
    /// Zoom or restore a pane.
    ZoomPane {
        /// Pane/session target.
        target: String,
        /// Explicit zoom state or toggle.
        mode: Option<bool>,
    },
    /// Resize a pane.
    ResizePane {
        /// Pane/session target.
        target: String,
        /// Grow when true, shrink when false.
        grow: bool,
        /// Direction orientation.
        direction: Direction,
        /// Amount.
        amount: PaneSize,
    },
    /// Move pane focus.
    FocusPane {
        /// Pane/session target.
        target: String,
        /// Direction.
        direction: FocusDirection,
    },
    /// Swap two panes.
    SwapPanes {
        /// First pane target.
        target: String,
        /// Second pane target.
        with: String,
    },
    /// Focus a specific pane.
    SelectPane {
        /// Pane target.
        target: String,
    },
    /// Store copied text in a server buffer.
    CopyToBuffer {
        /// Buffer name.
        name: String,
        /// Buffer contents.
        data: String,
    },
}

/// Result of a workspace key/action handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceOutcome {
    /// No external action required.
    None,
    /// Execute a workspace action in the attach loop.
    Action(WorkspaceAction),
    /// Request scrollback capture for copy mode.
    CapturePane {
        /// Pane target.
        target: String,
        /// Pane title for the overlay.
        title: String,
    },
}

/// Workspace mode state.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceUi {
    leader_pending: bool,
    selector: Option<Selector>,
    prompt: Option<WorkspacePrompt>,
    confirm: Option<WorkspaceConfirm>,
    command: Option<CommandState>,
    visual: Option<VisualState>,
    copy: Option<CopyState>,
    resizing: bool,
    flash: Option<FlashMessage>,
}

/// Formats a session id/name for request targets.
pub fn session_ref(id: &str) -> String {
    if id.starts_with('$') {
        id.to_owned()
    } else if let Some(raw) = id.strip_prefix('s') {
        if !raw.is_empty() && raw.chars().all(|ch| ch.is_ascii_digit()) {
            format!("${raw}")
        } else {
            id.to_owned()
        }
    } else {
        id.to_owned()
    }
}

/// Formats a window id for request targets.
pub fn window_ref(id: &str) -> String {
    if id.starts_with('@') {
        id.to_owned()
    } else if let Some(raw) = id.strip_prefix('w') {
        if !raw.is_empty() && raw.chars().all(|ch| ch.is_ascii_digit()) {
            format!("@{raw}")
        } else {
            id.to_owned()
        }
    } else {
        id.to_owned()
    }
}

/// Formats a pane id for request targets.
pub fn pane_ref(id: &str) -> String {
    if id.starts_with('%') {
        id.to_owned()
    } else if let Some(raw) = id.strip_prefix('p') {
        if !raw.is_empty() && raw.chars().all(|ch| ch.is_ascii_digit()) {
            format!("%{raw}")
        } else {
            id.to_owned()
        }
    } else {
        id.to_owned()
    }
}

impl WorkspaceUi {
    /// Creates an idle workspace UI state.
    pub fn new() -> Self {
        Self::default()
    }

    /// Current workspace mode (ignoring Manager/Help overlays).
    pub fn mode(&self) -> WorkspaceMode {
        if self.prompt.is_some() {
            WorkspaceMode::Prompt
        } else if self.confirm.is_some() {
            WorkspaceMode::Confirm
        } else if self.command.is_some() {
            WorkspaceMode::Command
        } else if self.copy.is_some() {
            WorkspaceMode::Copy
        } else if self.visual.is_some() {
            WorkspaceMode::Visual
        } else if self.resizing {
            WorkspaceMode::Resize
        } else if let Some(selector) = &self.selector {
            match selector.kind {
                SelectorKind::Sessions => WorkspaceMode::SessionSelect,
                SelectorKind::Windows => WorkspaceMode::WindowSelect,
            }
        } else if self.leader_pending {
            WorkspaceMode::Leader
        } else {
            WorkspaceMode::Normal
        }
    }

    /// Active selector, if any.
    pub fn selector(&self) -> Option<&Selector> {
        self.selector.as_ref()
    }

    /// Active prompt, if any.
    pub fn prompt(&self) -> Option<&WorkspacePrompt> {
        self.prompt.as_ref()
    }

    /// Active confirmation, if any.
    pub fn confirm(&self) -> Option<&WorkspaceConfirm> {
        self.confirm.as_ref()
    }

    /// Active command line, if any.
    pub fn command(&self) -> Option<&CommandState> {
        self.command.as_ref()
    }

    /// Active visual selection, if any.
    pub fn visual(&self) -> Option<&VisualState> {
        self.visual.as_ref()
    }

    /// Active copy view, if any.
    pub fn copy(&self) -> Option<&CopyState> {
        self.copy.as_ref()
    }

    /// Whether resize mode is active.
    pub const fn resizing(&self) -> bool {
        self.resizing
    }

    /// Whether the leader is waiting for a key.
    pub const fn leader_pending(&self) -> bool {
        self.leader_pending
    }

    /// Current transient message, if any.
    pub fn flash(&self) -> Option<&FlashMessage> {
        self.flash.as_ref()
    }

    /// Whether any modal workspace mode owns input.
    pub const fn has_modal(&self) -> bool {
        self.prompt.is_some()
            || self.confirm.is_some()
            || self.command.is_some()
            || self.copy.is_some()
            || self.visual.is_some()
            || self.resizing
            || self.selector.is_some()
    }

    /// Shows a transient notice.
    pub fn show_flash(&mut self, kind: NoticeKind, text: impl Into<String>, now: Instant) {
        self.flash = Some(FlashMessage {
            kind,
            text: text.into(),
            expires_at: Some(now + FLASH_DURATION),
        });
    }

    /// Clears transient feedback.
    pub fn clear_flash(&mut self) {
        self.flash = None;
    }

    /// Expires transient flash messages. Leader state never expires on a timer;
    /// it waits for a valid key, an explicit Escape, or another leader press.
    /// Returns true when state changed.
    pub fn expire(&mut self, now: Instant) -> bool {
        if self
            .flash
            .as_ref()
            .and_then(|flash| flash.expires_at)
            .is_some_and(|expires_at| now >= expires_at)
        {
            self.flash = None;
            return true;
        }
        false
    }

    /// Enters leader-pending mode with immediate persistent visible feedback.
    pub fn begin_leader(&mut self, _now: Instant) {
        self.leader_pending = true;
        self.flash = Some(FlashMessage {
            kind: NoticeKind::Info,
            text: "LEADER: waiting for key (? for help · Esc cancel)".to_owned(),
            expires_at: None,
        });
    }

    /// Cancels a pending leader without forwarding the key.
    pub fn cancel_leader(&mut self, now: Instant) {
        self.leader_pending = false;
        self.show_flash(NoticeKind::Info, "Leader cancelled", now);
    }

    /// Handles the key pressed after the leader.
    pub fn handle_leader_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        keymap: &Keymap,
        now: Instant,
    ) -> WorkspaceOutcome {
        if !self.leader_pending {
            return WorkspaceOutcome::None;
        }
        self.leader_pending = false;
        self.clear_flash();
        if key.code == KeyCode::Esc {
            self.show_flash(NoticeKind::Info, "Leader cancelled", now);
            return WorkspaceOutcome::None;
        }
        if let Some(action) = keymap.resolve(key) {
            return self.activate_prefix(action, snapshot, now);
        }
        if let KeyCode::Char(ch) = key.code
            && ('1'..='9').contains(&ch)
            && let Some(snapshot) = snapshot
        {
            return WorkspaceOutcome::Action(WorkspaceAction::SelectWindow {
                session: session_ref(&snapshot.session_id),
                selection: ch.to_string(),
            });
        }
        self.show_flash(
            NoticeKind::Error,
            format!("Unknown leader key '{}'", describe_key(key)),
            now,
        );
        WorkspaceOutcome::None
    }

    /// Handles one key while a workspace modal mode owns input.
    pub fn handle_modal_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
        visible_rows: usize,
    ) -> WorkspaceOutcome {
        if key.kind == KeyEventKind::Release {
            return WorkspaceOutcome::None;
        }
        if self.prompt.is_none()
            && self.command.is_none()
            && key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return WorkspaceOutcome::None;
        }
        if self.prompt.is_some() {
            return self.handle_prompt_key(key, snapshot, now);
        }
        if self.confirm.is_some() {
            return self.handle_confirm_key(key, snapshot, now);
        }
        if self.command.is_some() {
            return self.handle_command_key(key, snapshot, now, visible_rows);
        }
        if self.visual.is_some() {
            return self.handle_visual_key(key, snapshot, now);
        }
        if self.copy.is_some() {
            return self.handle_copy_key(key, snapshot, now, visible_rows);
        }
        if self.resizing {
            return self.handle_resize_key(key, snapshot, now);
        }
        if self.selector.is_some() {
            return self.handle_selector_key(key, snapshot, now);
        }
        WorkspaceOutcome::None
    }

    /// Handles pasted text for workspace prompt/command inputs.
    pub fn handle_paste(&mut self, text: &str) {
        let cleaned: String = text
            .chars()
            .map(|ch| {
                if ch == '\n' || ch == '\r' || ch == '\t' {
                    ' '
                } else {
                    ch
                }
            })
            .filter(|ch| !ch.is_control())
            .collect();
        if let Some(prompt) = &mut self.prompt {
            prompt.input.insert(&cleaned);
        } else if let Some(command) = &mut self.command {
            command.input.insert(&cleaned);
            command.error = None;
        }
    }

    /// Updates state after an authoritative snapshot arrives.
    pub fn on_snapshot(&mut self, snapshot: &Snapshot, now: Instant) {
        if let Some(visual) = self.visual.clone() {
            let ids: Vec<&str> = snapshot.panes.iter().map(|pane| pane.id.as_str()).collect();
            let active = snapshot.active_pane.clone().or_else(|| {
                snapshot
                    .panes
                    .iter()
                    .find(|pane| pane.active)
                    .map(|pane| pane.id.clone())
            });
            if !ids.contains(&visual.original.as_str()) || !ids.contains(&visual.selected.as_str())
            {
                if let Some(active) = active
                    && ids.contains(&active.as_str())
                {
                    if let Some(visual) = &mut self.visual {
                        visual.original = active.clone();
                        visual.selected = active;
                    }
                    self.show_flash(
                        NoticeKind::Error,
                        "Pane changed during visual selection",
                        now,
                    );
                } else {
                    self.visual = None;
                    self.show_flash(
                        NoticeKind::Error,
                        "Pane closed during visual selection",
                        now,
                    );
                }
            }
        }
        if let Some(copy) = &self.copy
            && !snapshot.panes.iter().any(|pane| pane.id == copy.target)
        {
            self.copy = None;
            self.show_flash(NoticeKind::Error, "Pane closed while in copy mode", now);
        }
        if let Some(selector) = &mut self.selector {
            let len = match selector.kind {
                SelectorKind::Sessions => snapshot.sessions.len(),
                SelectorKind::Windows => snapshot.windows.len(),
            };
            if len == 0 {
                selector.selected = 0;
            } else if selector.selected >= len {
                selector.selected = len - 1;
            }
        }
        // Active-target confirmations resolve their target server-side; keep
        // their message in sync with the latest authoritative snapshot if the
        // user drove focus changes quickly just before pressing close.
        if let Some(confirm) = &mut self.confirm {
            let refreshed = match &confirm.kind {
                ConfirmKind::ClosePane { target } if target.starts_with('$') => {
                    active_pane(Some(snapshot))
                        .map(|pane| format!("Close pane {}: '{}'?", pane.index, pane.title))
                }
                ConfirmKind::CloseWindow { target } if target.starts_with('$') => snapshot
                    .windows
                    .iter()
                    .find(|window| window.active)
                    .or_else(|| snapshot.windows.first())
                    .map(|window| {
                        format!(
                            "Close window {}: '{}' and its panes?",
                            window.index, window.name
                        )
                    }),
                _ => None,
            };
            if let Some(message) = refreshed {
                confirm.message = message;
            }
        }
    }

    /// Applies fetched scrollback content to copy mode.
    pub fn set_copy_content(&mut self, pane_id: &str, content: &str) -> bool {
        let Some(copy) = &mut self.copy else {
            return false;
        };
        if copy.target != pane_id {
            return false;
        }
        let mut lines: Vec<String> = content
            .lines()
            .map(|line| line.trim_end().to_owned())
            .collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        copy.cursor = lines.len().saturating_sub(1);
        copy.lines = lines;
        copy.anchor = None;
        copy.loading = false;
        true
    }

    /// Reports a failed scrollback capture.
    pub fn copy_failed(&mut self, pane_id: &str, message: impl Into<String>, now: Instant) -> bool {
        if self
            .copy
            .as_ref()
            .is_some_and(|copy| copy.target == pane_id)
        {
            self.copy = None;
            self.show_flash(NoticeKind::Error, message, now);
            true
        } else {
            false
        }
    }

    /// Clears leader/modal state for a local overlay (Manager/Help).
    pub fn reset_for_overlay(&mut self) {
        self.leader_pending = false;
        self.selector = None;
        self.prompt = None;
        self.confirm = None;
        self.command = None;
        self.visual = None;
        self.copy = None;
        self.resizing = false;
    }

    fn handle_prompt_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        let Some(prompt) = &mut self.prompt else {
            return WorkspaceOutcome::None;
        };
        match edit_text_input(&mut prompt.input, key) {
            TextInputResult::Cancel => {
                self.prompt = None;
                WorkspaceOutcome::None
            }
            TextInputResult::Submit => self.submit_prompt(snapshot, now),
            _ => WorkspaceOutcome::None,
        }
    }

    fn submit_prompt(&mut self, snapshot: Option<&Snapshot>, now: Instant) -> WorkspaceOutcome {
        let Some(prompt) = self.prompt.take() else {
            return WorkspaceOutcome::None;
        };
        let raw = prompt.input.value();
        let trimmed = raw.trim();
        let action = match prompt.kind.clone() {
            PromptKind::NewSession => {
                if trimmed.is_empty() {
                    self.prompt = Some(prompt);
                    self.show_flash(NoticeKind::Error, "Session name cannot be empty", now);
                    return WorkspaceOutcome::None;
                }
                WorkspaceAction::NewSession { name: Some(raw) }
            }
            PromptKind::RenameSession { target } => {
                if trimmed.is_empty() {
                    self.prompt = Some(prompt);
                    self.show_flash(NoticeKind::Error, "Session name cannot be empty", now);
                    return WorkspaceOutcome::None;
                }
                WorkspaceAction::RenameSession { target, name: raw }
            }
            PromptKind::NewWindow { session } => {
                let name = if trimmed.is_empty() { None } else { Some(raw) };
                WorkspaceAction::NewWindow { session, name }
            }
            PromptKind::RenameWindow { target } => {
                if trimmed.is_empty() {
                    self.prompt = Some(prompt);
                    self.show_flash(NoticeKind::Error, "Window name cannot be empty", now);
                    return WorkspaceOutcome::None;
                }
                WorkspaceAction::RenameWindow { target, name: raw }
            }
            PromptKind::MoveWindow { target } => {
                if trimmed.is_empty() {
                    self.prompt = Some(prompt);
                    self.show_flash(
                        NoticeKind::Error,
                        "Destination session cannot be empty",
                        now,
                    );
                    return WorkspaceOutcome::None;
                }
                WorkspaceAction::MoveWindow {
                    target,
                    to_session: raw,
                    index: None,
                }
            }
            PromptKind::MovePane { target } => {
                if trimmed.is_empty() {
                    self.prompt = Some(prompt);
                    self.show_flash(NoticeKind::Error, "Destination window cannot be empty", now);
                    return WorkspaceOutcome::None;
                }
                WorkspaceAction::MovePane {
                    target,
                    to_window: raw,
                }
            }
        };
        let _ = snapshot;
        self.selector = None;
        WorkspaceOutcome::Action(action)
    }

    fn handle_confirm_key(
        &mut self,
        key: &KeyEvent,
        _snapshot: Option<&Snapshot>,
        _now: Instant,
    ) -> WorkspaceOutcome {
        match key.code {
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                self.confirm = None;
                WorkspaceOutcome::None
            }
            KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                let Some(confirm) = self.confirm.take() else {
                    return WorkspaceOutcome::None;
                };
                self.selector = None;
                let action = match confirm.kind {
                    ConfirmKind::CloseSession { target } => {
                        WorkspaceAction::CloseSession { target }
                    }
                    ConfirmKind::CloseWindow { target } => WorkspaceAction::CloseWindow { target },
                    ConfirmKind::ClosePane { target } => WorkspaceAction::ClosePane { target },
                };
                WorkspaceOutcome::Action(action)
            }
            _ => WorkspaceOutcome::None,
        }
    }

    fn handle_command_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
        visible_rows: usize,
    ) -> WorkspaceOutcome {
        let Some(command) = &mut self.command else {
            return WorkspaceOutcome::None;
        };
        match edit_text_input(&mut command.input, key) {
            TextInputResult::Cancel => {
                self.command = None;
                WorkspaceOutcome::None
            }
            TextInputResult::Submit => {
                let raw = command.input.value();
                if raw.trim().is_empty() {
                    self.command = None;
                    return WorkspaceOutcome::None;
                }
                match parse_command(&raw, snapshot) {
                    Ok(action) => {
                        self.command = None;
                        self.dispatch_action(action, snapshot, now, visible_rows)
                    }
                    Err(message) => {
                        if let Some(command) = &mut self.command {
                            command.error = Some(message);
                        }
                        WorkspaceOutcome::None
                    }
                }
            }
            TextInputResult::Changed => {
                if let Some(command) = &mut self.command {
                    command.error = None;
                }
                WorkspaceOutcome::None
            }
            TextInputResult::Ignored => WorkspaceOutcome::None,
        }
    }

    fn handle_visual_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.visual = None;
                self.clear_flash();
                WorkspaceOutcome::None
            }
            KeyCode::Char('h') | KeyCode::Left => {
                self.move_visual(snapshot, FocusDirection::Left, now);
                WorkspaceOutcome::None
            }
            KeyCode::Char('j') | KeyCode::Down => {
                self.move_visual(snapshot, FocusDirection::Down, now);
                WorkspaceOutcome::None
            }
            KeyCode::Char('k') | KeyCode::Up => {
                self.move_visual(snapshot, FocusDirection::Up, now);
                WorkspaceOutcome::None
            }
            KeyCode::Char('l') | KeyCode::Right => {
                self.move_visual(snapshot, FocusDirection::Right, now);
                WorkspaceOutcome::None
            }
            KeyCode::Tab => {
                self.move_visual(snapshot, FocusDirection::Next, now);
                WorkspaceOutcome::None
            }
            KeyCode::BackTab => {
                self.move_visual(snapshot, FocusDirection::Prev, now);
                WorkspaceOutcome::None
            }
            KeyCode::Enter => {
                let Some(visual) = self.visual.take() else {
                    return WorkspaceOutcome::None;
                };
                self.clear_flash();
                WorkspaceOutcome::Action(WorkspaceAction::SelectPane {
                    target: pane_ref(&visual.selected),
                })
            }
            KeyCode::Char('s') => {
                let Some(visual) = self.visual.as_ref() else {
                    return WorkspaceOutcome::None;
                };
                if visual.original == visual.selected {
                    self.show_flash(NoticeKind::Error, "Select a different pane to swap", now);
                    return WorkspaceOutcome::None;
                }
                let visual = self.visual.take().unwrap_or(VisualState {
                    original: String::new(),
                    selected: String::new(),
                });
                self.clear_flash();
                WorkspaceOutcome::Action(WorkspaceAction::SwapPanes {
                    target: pane_ref(&visual.original),
                    with: pane_ref(&visual.selected),
                })
            }
            KeyCode::Char('m') => {
                let Some(visual) = self.visual.take() else {
                    return WorkspaceOutcome::None;
                };
                let title = snapshot
                    .and_then(|snapshot| {
                        snapshot
                            .panes
                            .iter()
                            .find(|pane| pane.id == visual.selected)
                            .map(|pane| pane.title.clone())
                    })
                    .unwrap_or_else(|| visual.selected.clone());
                self.clear_flash();
                self.open_prompt(
                    PromptKind::MovePane {
                        target: pane_ref(&visual.selected),
                    },
                    format!("Move pane '{title}' to window (target)"),
                    "",
                );
                WorkspaceOutcome::None
            }
            _ => WorkspaceOutcome::None,
        }
    }

    fn move_visual(
        &mut self,
        snapshot: Option<&Snapshot>,
        direction: FocusDirection,
        now: Instant,
    ) {
        let Some(snapshot) = snapshot else {
            return;
        };
        let Some(visual) = &self.visual else {
            return;
        };
        let selected = visual.selected.clone();
        let next = match direction {
            FocusDirection::Next | FocusDirection::Prev => {
                let ids: Vec<&str> = snapshot.panes.iter().map(|pane| pane.id.as_str()).collect();
                let Some(pos) = ids.iter().position(|id| *id == selected) else {
                    self.show_flash(
                        NoticeKind::Error,
                        "Selected pane is no longer available",
                        now,
                    );
                    return;
                };
                if ids.is_empty() {
                    None
                } else if direction == FocusDirection::Next {
                    ids.get((pos + 1) % ids.len()).map(|id| (*id).to_owned())
                } else {
                    ids.get((pos + ids.len() - 1) % ids.len())
                        .map(|id| (*id).to_owned())
                }
            }
            other => {
                let rects: Vec<(PaneId, Rect)> = snapshot
                    .panes
                    .iter()
                    .filter_map(|pane| {
                        let raw = pane.id.strip_prefix('p')?.parse::<u64>().ok()?;
                        Some((
                            PaneId::from_raw(raw),
                            Rect::new(pane.x, pane.y, pane.width, pane.height),
                        ))
                    })
                    .collect();
                let Some(current_raw) = selected
                    .strip_prefix('p')
                    .and_then(|raw| raw.parse::<u64>().ok())
                else {
                    self.show_flash(
                        NoticeKind::Error,
                        "Selected pane is no longer available",
                        now,
                    );
                    return;
                };
                let current = PaneId::from_raw(current_raw);
                find_focus(&rects, current, other).map(|id| id.to_string())
            }
        };
        if let Some(next) = next {
            if let Some(visual) = &mut self.visual {
                visual.selected = next;
            }
            self.clear_flash();
        } else if matches!(
            direction,
            FocusDirection::Left
                | FocusDirection::Right
                | FocusDirection::Up
                | FocusDirection::Down
        ) {
            self.show_flash(NoticeKind::Error, "No pane in that direction", now);
        }
    }

    fn handle_copy_key(
        &mut self,
        key: &KeyEvent,
        _snapshot: Option<&Snapshot>,
        now: Instant,
        visible_rows: usize,
    ) -> WorkspaceOutcome {
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
            self.copy = None;
            self.clear_flash();
            return WorkspaceOutcome::None;
        }
        let Some(copy) = &mut self.copy else {
            return WorkspaceOutcome::None;
        };
        if copy.loading {
            return WorkspaceOutcome::None;
        }
        let total = copy.lines.len().max(1);
        let page = visible_rows.max(1);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                copy.cursor = copy.cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                copy.cursor = (copy.cursor + 1).min(total - 1);
            }
            KeyCode::PageUp => {
                copy.cursor = copy.cursor.saturating_sub(page);
            }
            KeyCode::PageDown => {
                copy.cursor = copy.cursor.saturating_add(page).min(total - 1);
            }
            KeyCode::Home | KeyCode::Char('g') => copy.cursor = 0,
            KeyCode::End | KeyCode::Char('G') => copy.cursor = total - 1,
            KeyCode::Char(' ') => {
                copy.anchor = if copy.anchor.is_some() {
                    None
                } else {
                    Some(copy.cursor)
                };
            }
            KeyCode::Char('y') | KeyCode::Enter | KeyCode::Char('c') => {
                let lines = copy.lines.clone();
                let cursor = copy.cursor.min(lines.len().saturating_sub(1));
                let (start, end) = match copy.anchor {
                    Some(anchor) => {
                        let anchor = anchor.min(lines.len().saturating_sub(1));
                        if anchor <= cursor {
                            (anchor, cursor)
                        } else {
                            (cursor, anchor)
                        }
                    }
                    None => (cursor, cursor),
                };
                let selected: Vec<&str> = lines[start..=end].iter().map(String::as_str).collect();
                let data = selected.join("\n");
                if data.is_empty() {
                    self.show_flash(NoticeKind::Error, "Nothing to copy", now);
                    return WorkspaceOutcome::None;
                }
                self.copy = None;
                return WorkspaceOutcome::Action(WorkspaceAction::CopyToBuffer {
                    name: "copy".to_owned(),
                    data,
                });
            }
            _ => {}
        }
        if let Some(copy) = &mut self.copy {
            copy.cursor = copy.cursor.min(copy.lines.len().saturating_sub(1));
        }
        WorkspaceOutcome::None
    }

    fn handle_resize_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
            self.resizing = false;
            return WorkspaceOutcome::None;
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let (direction, uppercase) = match key.code {
            KeyCode::Char('h') | KeyCode::Left => (Direction::Left, false),
            KeyCode::Char('j') | KeyCode::Down => (Direction::Down, false),
            KeyCode::Char('k') | KeyCode::Up => (Direction::Up, false),
            KeyCode::Char('l') | KeyCode::Right => (Direction::Right, false),
            KeyCode::Char('H') => (Direction::Left, true),
            KeyCode::Char('J') => (Direction::Down, true),
            KeyCode::Char('K') => (Direction::Up, true),
            KeyCode::Char('L') => (Direction::Right, true),
            _ => return WorkspaceOutcome::None,
        };
        let Some(snapshot) = snapshot else {
            self.show_flash(NoticeKind::Error, "No active session to resize", now);
            return WorkspaceOutcome::None;
        };
        // Resolve the active pane on the server when the request executes so
        // rapid successive focus + resize keys cannot target a stale pane.
        let target = session_ref(&snapshot.session_id);
        let grow = !(shift || uppercase);
        WorkspaceOutcome::Action(WorkspaceAction::ResizePane {
            target,
            grow,
            direction,
            amount: PaneSize::Percent(5),
        })
    }

    fn handle_selector_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        let Some(selector) = self.selector.clone() else {
            return WorkspaceOutcome::None;
        };
        let Some(snapshot) = snapshot else {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                self.selector = None;
            }
            return WorkspaceOutcome::None;
        };
        match selector.kind {
            SelectorKind::Sessions => {
                let len = snapshot.sessions.len();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.selector = None;
                        WorkspaceOutcome::None
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        self.set_selector_index(len, selector.selected.saturating_sub(1));
                        WorkspaceOutcome::None
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        let next = selector
                            .selected
                            .saturating_add(1)
                            .min(len.saturating_sub(1));
                        self.set_selector_index(len, next);
                        WorkspaceOutcome::None
                    }
                    KeyCode::Home => {
                        self.set_selector_index(len, 0);
                        WorkspaceOutcome::None
                    }
                    KeyCode::End => {
                        self.set_selector_index(len, len.saturating_sub(1));
                        WorkspaceOutcome::None
                    }
                    KeyCode::Enter => {
                        let Some(session) = snapshot.sessions.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        self.selector = None;
                        WorkspaceOutcome::Action(WorkspaceAction::SwitchSession {
                            target: session_ref(&session.id),
                        })
                    }
                    KeyCode::Char('n') => {
                        self.open_prompt(PromptKind::NewSession, "New session name".to_owned(), "");
                        WorkspaceOutcome::None
                    }
                    KeyCode::Char('r') => {
                        let Some(session) = snapshot.sessions.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        let label = format!("Rename session '{}'", session.name);
                        self.open_prompt(
                            PromptKind::RenameSession {
                                target: session_ref(&session.id),
                            },
                            label,
                            &session.name,
                        );
                        WorkspaceOutcome::None
                    }
                    KeyCode::Char('x') => {
                        let Some(session) = snapshot.sessions.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        self.confirm = Some(WorkspaceConfirm {
                            kind: ConfirmKind::CloseSession {
                                target: session_ref(&session.id),
                            },
                            message: format!(
                                "Close session '{}' and all of its windows?",
                                session.name
                            ),
                        });
                        WorkspaceOutcome::None
                    }
                    _ => WorkspaceOutcome::None,
                }
            }
            SelectorKind::Windows => {
                let len = snapshot.windows.len();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('q') => {
                        self.selector = None;
                        WorkspaceOutcome::None
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        self.set_selector_index(len, selector.selected.saturating_sub(1));
                        WorkspaceOutcome::None
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        let next = selector
                            .selected
                            .saturating_add(1)
                            .min(len.saturating_sub(1));
                        self.set_selector_index(len, next);
                        WorkspaceOutcome::None
                    }
                    KeyCode::Home => {
                        self.set_selector_index(len, 0);
                        WorkspaceOutcome::None
                    }
                    KeyCode::End => {
                        self.set_selector_index(len, len.saturating_sub(1));
                        WorkspaceOutcome::None
                    }
                    KeyCode::Enter => {
                        let Some(window) = snapshot.windows.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        self.selector = None;
                        WorkspaceOutcome::Action(WorkspaceAction::SelectWindow {
                            session: session_ref(&snapshot.session_id),
                            selection: window.index.to_string(),
                        })
                    }
                    KeyCode::Char('n') => {
                        self.open_prompt(
                            PromptKind::NewWindow {
                                session: session_ref(&snapshot.session_id),
                            },
                            "New window name (empty for shell)".to_owned(),
                            "",
                        );
                        WorkspaceOutcome::None
                    }
                    KeyCode::Char('r') => {
                        let Some(window) = snapshot.windows.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        let label = format!("Rename window '{}'", window.name);
                        self.open_prompt(
                            PromptKind::RenameWindow {
                                target: window_ref(&window.id),
                            },
                            label,
                            &window.name,
                        );
                        WorkspaceOutcome::None
                    }
                    KeyCode::Char('x') => {
                        let Some(window) = snapshot.windows.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        self.confirm = Some(WorkspaceConfirm {
                            kind: ConfirmKind::CloseWindow {
                                target: window_ref(&window.id),
                            },
                            message: format!(
                                "Close window {}: '{}' and its panes?",
                                window.index, window.name
                            ),
                        });
                        WorkspaceOutcome::None
                    }
                    KeyCode::Char('m') => {
                        let Some(window) = snapshot.windows.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        let label = format!("Move window '{}' to session", window.name);
                        self.open_prompt(
                            PromptKind::MoveWindow {
                                target: window_ref(&window.id),
                            },
                            label,
                            "",
                        );
                        WorkspaceOutcome::None
                    }
                    KeyCode::Char('[') => {
                        if selector.selected == 0 {
                            return WorkspaceOutcome::None;
                        }
                        let Some(window) = snapshot.windows.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        let Some(previous) = snapshot.windows.get(selector.selected - 1) else {
                            return WorkspaceOutcome::None;
                        };
                        WorkspaceOutcome::Action(WorkspaceAction::ReorderWindow {
                            target: window_ref(&window.id),
                            index: None,
                            before: Some(window_ref(&previous.id)),
                            after: None,
                        })
                    }
                    KeyCode::Char(']') => {
                        let Some(window) = snapshot.windows.get(selector.selected) else {
                            return WorkspaceOutcome::None;
                        };
                        let Some(next) = snapshot.windows.get(selector.selected + 1) else {
                            return WorkspaceOutcome::None;
                        };
                        WorkspaceOutcome::Action(WorkspaceAction::ReorderWindow {
                            target: window_ref(&window.id),
                            index: None,
                            before: None,
                            after: Some(window_ref(&next.id)),
                        })
                    }
                    _ => {
                        let _ = now;
                        WorkspaceOutcome::None
                    }
                }
            }
        }
    }

    fn set_selector_index(&mut self, len: usize, index: usize) {
        if let Some(selector) = &mut self.selector {
            selector.selected = if len == 0 { 0 } else { index.min(len - 1) };
        }
    }

    fn open_prompt(&mut self, kind: PromptKind, label: String, initial: &str) {
        self.prompt = Some(WorkspacePrompt {
            kind,
            label,
            input: TextInput::new(initial),
        });
    }

    fn dispatch_action(
        &mut self,
        action: WorkspaceAction,
        snapshot: Option<&Snapshot>,
        now: Instant,
        visible_rows: usize,
    ) -> WorkspaceOutcome {
        let _ = visible_rows;
        match action {
            WorkspaceAction::OpenManager
            | WorkspaceAction::OpenManagerSearch
            | WorkspaceAction::OpenHelp
            | WorkspaceAction::Detach => {
                self.reset_for_overlay();
                WorkspaceOutcome::Action(action)
            }
            WorkspaceAction::EnterVisual => {
                self.enter_visual(snapshot, now);
                WorkspaceOutcome::None
            }
            WorkspaceAction::EnterCopy => self.begin_copy(snapshot, now),
            WorkspaceAction::EnterResize => {
                self.enter_resize(now);
                WorkspaceOutcome::None
            }
            WorkspaceAction::EnterCommand => {
                self.enter_command();
                WorkspaceOutcome::None
            }
            WorkspaceAction::OpenSessionSelect => {
                self.open_session_selector(snapshot);
                WorkspaceOutcome::None
            }
            WorkspaceAction::OpenWindowSelect => {
                self.open_window_selector(snapshot);
                WorkspaceOutcome::None
            }
            other => WorkspaceOutcome::Action(other),
        }
    }

    fn enter_visual(&mut self, snapshot: Option<&Snapshot>, now: Instant) {
        let Some(pane) = active_pane(snapshot) else {
            self.show_flash(NoticeKind::Error, "No active pane for visual mode", now);
            return;
        };
        self.clear_modes();
        self.visual = Some(VisualState {
            original: pane.id.clone(),
            selected: pane.id.clone(),
        });
        self.show_flash(
            NoticeKind::Info,
            "VISUAL: h/j/k/l move · Enter focus · s swap · Esc cancel",
            now,
        );
    }

    fn begin_copy(&mut self, snapshot: Option<&Snapshot>, now: Instant) -> WorkspaceOutcome {
        let Some(pane) = active_pane(snapshot) else {
            self.show_flash(NoticeKind::Error, "No active pane for copy mode", now);
            return WorkspaceOutcome::None;
        };
        self.clear_modes();
        self.copy = Some(CopyState {
            target: pane.id.clone(),
            title: pane.title.clone(),
            loading: true,
            lines: Vec::new(),
            cursor: 0,
            anchor: None,
        });
        WorkspaceOutcome::CapturePane {
            target: pane_ref(&pane.id),
            title: pane.title.clone(),
        }
    }

    fn enter_command(&mut self) {
        self.clear_modes();
        self.command = Some(CommandState {
            input: TextInput::new(""),
            error: None,
        });
    }

    fn enter_resize(&mut self, now: Instant) {
        self.clear_modes();
        self.resizing = true;
        self.show_flash(
            NoticeKind::Info,
            "RESIZE: h/j/k/l or arrows grow toward direction · H/J/K/L or Shift+arrows shrink · Esc done",
            now,
        );
    }

    pub(crate) fn open_session_selector(&mut self, snapshot: Option<&Snapshot>) {
        let selected = snapshot
            .and_then(|snapshot| {
                snapshot
                    .sessions
                    .iter()
                    .position(|session| session.id == snapshot.session_id)
            })
            .unwrap_or(0);
        self.clear_modes();
        self.selector = Some(Selector {
            kind: SelectorKind::Sessions,
            selected,
        });
    }

    pub(crate) fn open_window_selector(&mut self, snapshot: Option<&Snapshot>) {
        let selected = snapshot
            .and_then(|snapshot| snapshot.windows.iter().position(|window| window.active))
            .unwrap_or(0);
        self.clear_modes();
        self.selector = Some(Selector {
            kind: SelectorKind::Windows,
            selected,
        });
    }

    fn clear_modes(&mut self) {
        self.leader_pending = false;
        self.selector = None;
        self.prompt = None;
        self.confirm = None;
        self.command = None;
        self.visual = None;
        self.copy = None;
        self.resizing = false;
    }
}

fn active_pane(snapshot: Option<&Snapshot>) -> Option<&PaneView> {
    let snapshot = snapshot?;
    if let Some(active) = snapshot.active_pane.as_deref()
        && let Some(pane) = snapshot.panes.iter().find(|pane| pane.id == active)
    {
        return Some(pane);
    }
    snapshot
        .panes
        .iter()
        .find(|pane| pane.active)
        .or_else(|| snapshot.panes.first())
}

impl WorkspaceUi {
    fn activate_prefix(
        &mut self,
        action: PrefixAction,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        let session = snapshot
            .map(|snapshot| session_ref(&snapshot.session_id))
            .unwrap_or_default();
        let active_pane_view = active_pane(snapshot);
        let active_window = snapshot
            .and_then(|snapshot| snapshot.windows.iter().find(|window| window.active))
            .or_else(|| snapshot.and_then(|snapshot| snapshot.windows.first()));
        let windows = snapshot
            .map(|snapshot| snapshot.windows.as_slice())
            .unwrap_or(&[]);
        let direct_action = |action: WorkspaceAction, ui: &mut Self| {
            let _ = ui;
            WorkspaceOutcome::Action(action)
        };
        match action {
            PrefixAction::Manager => {
                self.dispatch_action(WorkspaceAction::OpenManager, snapshot, now, 0)
            }
            PrefixAction::Help => self.dispatch_action(WorkspaceAction::OpenHelp, snapshot, now, 0),
            PrefixAction::Detach => self.dispatch_action(WorkspaceAction::Detach, snapshot, now, 0),
            PrefixAction::NewWindow => direct_action(
                WorkspaceAction::NewWindow {
                    session,
                    name: None,
                },
                self,
            ),
            PrefixAction::NextWindow => direct_action(
                WorkspaceAction::SelectWindow {
                    session,
                    selection: "next".to_owned(),
                },
                self,
            ),
            PrefixAction::PreviousWindow => direct_action(
                WorkspaceAction::SelectWindow {
                    session,
                    selection: "prev".to_owned(),
                },
                self,
            ),
            PrefixAction::LastWindow => {
                if windows.len() <= 1 {
                    self.show_flash(NoticeKind::Info, "No previous window", now);
                    return WorkspaceOutcome::None;
                }
                direct_action(
                    WorkspaceAction::SelectWindow {
                        session,
                        selection: "last".to_owned(),
                    },
                    self,
                )
            }
            PrefixAction::CloseWindow => {
                let Some(window) = active_window else {
                    self.show_flash(NoticeKind::Error, "No active window", now);
                    return WorkspaceOutcome::None;
                };
                self.confirm = Some(WorkspaceConfirm {
                    // Resolve the active window on the server when the
                    // confirmation executes so rapid key sequences never act
                    // on a stale snapshot.
                    kind: ConfirmKind::CloseWindow {
                        target: session.clone(),
                    },
                    message: format!(
                        "Close window {}: '{}' and its panes?",
                        window.index, window.name
                    ),
                });
                WorkspaceOutcome::None
            }
            PrefixAction::RenameWindow => {
                let Some(window) = active_window else {
                    self.show_flash(NoticeKind::Error, "No active window", now);
                    return WorkspaceOutcome::None;
                };
                self.open_prompt(
                    PromptKind::RenameWindow {
                        target: session.clone(),
                    },
                    format!("Rename window '{}'", window.name),
                    &window.name,
                );
                WorkspaceOutcome::None
            }
            PrefixAction::MoveWindowLeft => {
                if active_window.is_none() {
                    self.show_flash(NoticeKind::Error, "No active window", now);
                    return WorkspaceOutcome::None;
                }
                direct_action(
                    WorkspaceAction::ShiftWindow {
                        target: session,
                        offset: -1,
                    },
                    self,
                )
            }
            PrefixAction::MoveWindowRight => {
                if active_window.is_none() {
                    self.show_flash(NoticeKind::Error, "No active window", now);
                    return WorkspaceOutcome::None;
                }
                direct_action(
                    WorkspaceAction::ShiftWindow {
                        target: session,
                        offset: 1,
                    },
                    self,
                )
            }
            PrefixAction::SplitRight => direct_action(
                WorkspaceAction::SplitPane {
                    target: session,
                    direction: Direction::Right,
                    size: None,
                },
                self,
            ),
            PrefixAction::SplitDown => direct_action(
                WorkspaceAction::SplitPane {
                    target: session,
                    direction: Direction::Down,
                    size: None,
                },
                self,
            ),
            PrefixAction::FocusLeft => direct_action(
                WorkspaceAction::FocusPane {
                    target: session,
                    direction: FocusDirection::Left,
                },
                self,
            ),
            PrefixAction::FocusDown => direct_action(
                WorkspaceAction::FocusPane {
                    target: session,
                    direction: FocusDirection::Down,
                },
                self,
            ),
            PrefixAction::FocusUp => direct_action(
                WorkspaceAction::FocusPane {
                    target: session,
                    direction: FocusDirection::Up,
                },
                self,
            ),
            PrefixAction::FocusRight => direct_action(
                WorkspaceAction::FocusPane {
                    target: session,
                    direction: FocusDirection::Right,
                },
                self,
            ),
            PrefixAction::NextPane => direct_action(
                WorkspaceAction::FocusPane {
                    target: session,
                    direction: FocusDirection::Next,
                },
                self,
            ),
            PrefixAction::PreviousPane => direct_action(
                WorkspaceAction::FocusPane {
                    target: session,
                    direction: FocusDirection::Prev,
                },
                self,
            ),
            PrefixAction::LastPane => direct_action(
                WorkspaceAction::FocusPane {
                    target: session,
                    direction: FocusDirection::Last,
                },
                self,
            ),
            PrefixAction::MovePane => {
                let Some(pane) = active_pane_view else {
                    self.show_flash(NoticeKind::Error, "No active pane to move", now);
                    return WorkspaceOutcome::None;
                };
                self.open_prompt(
                    PromptKind::MovePane {
                        // Resolve the active pane server-side when the prompt
                        // is submitted; the label still shows the captured
                        // title for context.
                        target: session.clone(),
                    },
                    format!("Move pane '{}' to window (target)", pane.title),
                    "",
                );
                WorkspaceOutcome::None
            }
            PrefixAction::GrowLeft => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: true,
                    direction: Direction::Left,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::GrowDown => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: true,
                    direction: Direction::Down,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::GrowUp => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: true,
                    direction: Direction::Up,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::GrowRight => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: true,
                    direction: Direction::Right,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::ClosePane => {
                let Some(pane) = active_pane_view else {
                    self.show_flash(NoticeKind::Error, "No active pane to close", now);
                    return WorkspaceOutcome::None;
                };
                self.confirm = Some(WorkspaceConfirm {
                    kind: ConfirmKind::ClosePane {
                        target: session.clone(),
                    },
                    message: format!("Close pane {}: '{}'?", pane.index, pane.title),
                });
                WorkspaceOutcome::None
            }
            PrefixAction::ZoomPane => direct_action(
                WorkspaceAction::ZoomPane {
                    target: session.clone(),
                    mode: None,
                },
                self,
            ),
            PrefixAction::WindowSelect => {
                self.open_window_selector(snapshot);
                WorkspaceOutcome::None
            }
            PrefixAction::SessionSelect => {
                self.open_session_selector(snapshot);
                WorkspaceOutcome::None
            }
            PrefixAction::ResizePane => {
                self.dispatch_action(WorkspaceAction::EnterResize, snapshot, now, 0)
            }
            PrefixAction::Visual => {
                self.dispatch_action(WorkspaceAction::EnterVisual, snapshot, now, 0)
            }
            PrefixAction::Copy => {
                self.dispatch_action(WorkspaceAction::EnterCopy, snapshot, now, 0)
            }
            PrefixAction::Command => {
                self.dispatch_action(WorkspaceAction::EnterCommand, snapshot, now, 0)
            }
            PrefixAction::Search => {
                self.dispatch_action(WorkspaceAction::OpenManagerSearch, snapshot, now, 0)
            }
        }
    }
}

/// Text-input handling shared by prompt and command modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextInputResult {
    Submit,
    Cancel,
    Changed,
    Ignored,
}

fn edit_text_input(input: &mut TextInput, key: &KeyEvent) -> TextInputResult {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Enter => TextInputResult::Submit,
        KeyCode::Esc => TextInputResult::Cancel,
        KeyCode::Backspace => {
            input.backspace();
            TextInputResult::Changed
        }
        KeyCode::Delete => {
            input.delete();
            TextInputResult::Changed
        }
        KeyCode::Left => {
            input.left();
            TextInputResult::Ignored
        }
        KeyCode::Right => {
            input.right();
            TextInputResult::Ignored
        }
        KeyCode::Home => {
            input.home();
            TextInputResult::Ignored
        }
        KeyCode::End => {
            input.end();
            TextInputResult::Ignored
        }
        KeyCode::Char('u') | KeyCode::Char('U') if ctrl => {
            input.clear();
            TextInputResult::Changed
        }
        KeyCode::Char('a') | KeyCode::Char('A') if ctrl => {
            input.home();
            TextInputResult::Ignored
        }
        KeyCode::Char('e') | KeyCode::Char('E') if ctrl => {
            input.end();
            TextInputResult::Ignored
        }
        KeyCode::Char(ch) if !ctrl && !alt => {
            input.insert(&ch.to_string());
            TextInputResult::Changed
        }
        _ => TextInputResult::Ignored,
    }
}

fn current_session(snapshot: Option<&Snapshot>) -> Result<&Snapshot, String> {
    snapshot.ok_or_else(|| "no active session".to_owned())
}

fn current_pane_ref(snapshot: &Snapshot) -> String {
    snapshot
        .active_pane
        .as_deref()
        .map(pane_ref)
        .or_else(|| active_pane(Some(snapshot)).map(|pane| pane_ref(&pane.id)))
        .unwrap_or_else(|| session_ref(&snapshot.session_id))
}

fn current_window_ref(snapshot: &Snapshot) -> Option<String> {
    snapshot
        .windows
        .iter()
        .find(|window| window.active)
        .or_else(|| snapshot.windows.first())
        .map(|window| window_ref(&window.id))
}

/// Parses a command-mode line into a workspace action.
pub fn parse_command(input: &str, snapshot: Option<&Snapshot>) -> Result<WorkspaceAction, String> {
    let tokens = tokenize(input)?;
    let Some(command) = tokens.first().map(String::as_str) else {
        return Err("empty command".to_owned());
    };
    let args = &tokens[1..];
    let require_arg = |index: usize, name: &str| -> Result<&str, String> {
        args.get(index)
            .map(String::as_str)
            .ok_or_else(|| format!("'{command}' requires {name}"))
    };
    match command {
        "new-session" | "new-sess" => Ok(WorkspaceAction::NewSession {
            name: args.first().cloned(),
        }),
        "rename-session" | "rename" => {
            let snapshot = current_session(snapshot)?;
            let name = require_arg(0, "a new name")?.to_owned();
            Ok(WorkspaceAction::RenameSession {
                target: session_ref(&snapshot.session_id),
                name,
            })
        }
        "close-session" | "kill-session" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::CloseSession {
                target: session_ref(&snapshot.session_id),
            })
        }
        "session" | "switch-session" => {
            let target = require_arg(0, "a session target")?.to_owned();
            Ok(WorkspaceAction::SwitchSession { target })
        }
        "new-window" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::NewWindow {
                session: session_ref(&snapshot.session_id),
                name: args.first().cloned(),
            })
        }
        "next-window" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::SelectWindow {
                session: session_ref(&snapshot.session_id),
                selection: "next".to_owned(),
            })
        }
        "prev-window" | "previous-window" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::SelectWindow {
                session: session_ref(&snapshot.session_id),
                selection: "prev".to_owned(),
            })
        }
        "last-window" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::SelectWindow {
                session: session_ref(&snapshot.session_id),
                selection: "last".to_owned(),
            })
        }
        "window" | "select-window" => {
            let snapshot = current_session(snapshot)?;
            let selection = require_arg(0, "a window index or selection")?.to_owned();
            Ok(WorkspaceAction::SelectWindow {
                session: session_ref(&snapshot.session_id),
                selection,
            })
        }
        "rename-window" => {
            let snapshot = current_session(snapshot)?;
            let _ = current_window_ref(snapshot).ok_or_else(|| "no active window".to_owned())?;
            let name = require_arg(0, "a new name")?.to_owned();
            Ok(WorkspaceAction::RenameWindow {
                target: session_ref(&snapshot.session_id),
                name,
            })
        }
        "close-window" => {
            let snapshot = current_session(snapshot)?;
            let target =
                current_window_ref(snapshot).ok_or_else(|| "no active window".to_owned())?;
            Ok(WorkspaceAction::CloseWindow { target })
        }
        "move-window" => {
            let snapshot = current_session(snapshot)?;
            let target =
                current_window_ref(snapshot).ok_or_else(|| "no active window".to_owned())?;
            let to_session = require_arg(0, "a destination session")?.to_owned();
            let index = match args.get(1) {
                Some(raw) => Some(
                    raw.parse::<u32>()
                        .map_err(|_| format!("invalid window index '{raw}'"))?,
                ),
                None => None,
            };
            Ok(WorkspaceAction::MoveWindow {
                target,
                to_session,
                index,
            })
        }
        "reorder-window" => {
            let snapshot = current_session(snapshot)?;
            let target =
                current_window_ref(snapshot).ok_or_else(|| "no active window".to_owned())?;
            let index = require_arg(0, "a window index")?
                .parse::<u32>()
                .map_err(|_| "invalid window index".to_owned())?;
            Ok(WorkspaceAction::ReorderWindow {
                target,
                index: Some(index),
                before: None,
                after: None,
            })
        }
        "move-window-left" | "move-window-right" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::ShiftWindow {
                target: session_ref(&snapshot.session_id),
                offset: if command == "move-window-left" { -1 } else { 1 },
            })
        }
        "split" | "split-pane" | "split-window" => {
            let snapshot = current_session(snapshot)?;
            let direction = match args.first().map(String::as_str) {
                None | Some("right") => Direction::Right,
                Some("down") => Direction::Down,
                Some("left") => Direction::Left,
                Some("up") => Direction::Up,
                Some(other) => return Err(format!("invalid split direction '{other}'")),
            };
            let size = match args.get(1) {
                Some(raw) => Some(raw.parse::<PaneSize>().map_err(|err| err.to_string())?),
                None => None,
            };
            Ok(WorkspaceAction::SplitPane {
                target: current_pane_ref(snapshot),
                direction,
                size,
            })
        }
        "close-pane" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::ClosePane {
                target: current_pane_ref(snapshot),
            })
        }
        "move-pane" => {
            let snapshot = current_session(snapshot)?;
            let to_window = require_arg(0, "a destination window")?.to_owned();
            Ok(WorkspaceAction::MovePane {
                target: current_pane_ref(snapshot),
                to_window,
            })
        }
        "zoom" => {
            let snapshot = current_session(snapshot)?;
            let mode = match args.first().map(String::as_str) {
                None => None,
                Some("on") => Some(true),
                Some("off") => Some(false),
                Some(other) => return Err(format!("invalid zoom mode '{other}'")),
            };
            Ok(WorkspaceAction::ZoomPane {
                target: current_pane_ref(snapshot),
                mode,
            })
        }
        "resize" | "grow" | "shrink" => {
            let snapshot = current_session(snapshot)?;
            let direction = match require_arg(0, "a direction")? {
                "right" => Direction::Right,
                "down" => Direction::Down,
                "left" => Direction::Left,
                "up" => Direction::Up,
                other => return Err(format!("invalid resize direction '{other}'")),
            };
            let amount = match args.get(1) {
                Some(raw) => raw.parse::<PaneSize>().map_err(|err| err.to_string())?,
                None => PaneSize::Percent(5),
            };
            Ok(WorkspaceAction::ResizePane {
                target: current_pane_ref(snapshot),
                grow: command != "shrink",
                direction,
                amount,
            })
        }
        "focus" => {
            let snapshot = current_session(snapshot)?;
            let direction = parse_focus(require_arg(0, "a focus direction")?)?;
            Ok(WorkspaceAction::FocusPane {
                target: session_ref(&snapshot.session_id),
                direction,
            })
        }
        "next-pane" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::FocusPane {
                target: session_ref(&snapshot.session_id),
                direction: FocusDirection::Next,
            })
        }
        "prev-pane" | "previous-pane" | "last-pane" => {
            let snapshot = current_session(snapshot)?;
            Ok(WorkspaceAction::FocusPane {
                target: session_ref(&snapshot.session_id),
                direction: if command == "last-pane" {
                    FocusDirection::Last
                } else {
                    FocusDirection::Prev
                },
            })
        }
        "swap" => {
            let snapshot = current_session(snapshot)?;
            let raw = require_arg(0, "a pane target")?;
            let with = if raw.chars().all(|ch| ch.is_ascii_digit()) {
                raw.parse::<usize>()
                    .ok()
                    .and_then(|index| snapshot.panes.get(index.saturating_sub(1)))
                    .map(|pane| pane_ref(&pane.id))
                    .ok_or_else(|| format!("pane '{raw}' was not found"))?
            } else {
                raw.to_owned()
            };
            Ok(WorkspaceAction::SwapPanes {
                target: current_pane_ref(snapshot),
                with,
            })
        }
        "detach" => Ok(WorkspaceAction::Detach),
        "manager" | "menu" => Ok(WorkspaceAction::OpenManager),
        "search" => Ok(WorkspaceAction::OpenManagerSearch),
        "help" | "keys" => Ok(WorkspaceAction::OpenHelp),
        "visual" => Ok(WorkspaceAction::EnterVisual),
        "copy" | "scroll" => Ok(WorkspaceAction::EnterCopy),
        "resize-mode" => Ok(WorkspaceAction::EnterResize),
        "sessions" | "session-select" => Ok(WorkspaceAction::OpenSessionSelect),
        "windows" | "window-select" => Ok(WorkspaceAction::OpenWindowSelect),
        other => Err(format!("unknown command '{other}' (try 'help')")),
    }
}

fn parse_focus(raw: &str) -> Result<FocusDirection, String> {
    match raw {
        "left" => Ok(FocusDirection::Left),
        "right" => Ok(FocusDirection::Right),
        "up" => Ok(FocusDirection::Up),
        "down" => Ok(FocusDirection::Down),
        "next" => Ok(FocusDirection::Next),
        "prev" | "previous" => Ok(FocusDirection::Prev),
        "last" => Ok(FocusDirection::Last),
        other => Err(format!("invalid focus direction '{other}'")),
    }
}

fn tokenize(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = input.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_token = false;
    while let Some(ch) = chars.next() {
        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                current.push(ch);
            }
            continue;
        }
        if in_double {
            if ch == '"' {
                in_double = false;
            } else if ch == '\\' {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            } else {
                current.push(ch);
            }
            continue;
        }
        match ch {
            '\'' => {
                in_single = true;
                has_token = true;
            }
            '"' => {
                in_double = true;
                has_token = true;
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    has_token = true;
                }
            }
            ch if ch.is_whitespace() => {
                if has_token {
                    tokens.push(std::mem::take(&mut current));
                    has_token = false;
                }
            }
            other => {
                current.push(other);
                has_token = true;
            }
        }
    }
    if in_single || in_double {
        return Err("unterminated quote".to_owned());
    }
    if has_token {
        tokens.push(current);
    }
    Ok(tokens)
}

/// Builds a snapshot fixture need not be here; tests live in the module.
#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEvent;
    use lugterm_config::{KeybindingsConfig, UiConfig};
    use lugterm_protocol::{ProcessActivity, SessionInfo, WindowSummary};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn snapshot() -> Snapshot {
        let panes = vec![
            PaneView {
                id: "p1".to_owned(),
                x: 0,
                y: 0,
                width: 40,
                height: 20,
                active: true,
                zoomed: false,
                lines: Vec::new(),
                cursor_x: 0,
                cursor_y: 0,
                cursor_visible: true,
                app_cursor: false,
                index: 1,
                title: "editor".to_owned(),
                cwd: None,
                marked: false,
                activity: ProcessActivity::default(),
                content_x: 0,
                content_y: 0,
                content_width: 40,
                content_height: 20,
            },
            PaneView {
                id: "p2".to_owned(),
                x: 40,
                y: 0,
                width: 40,
                height: 20,
                active: false,
                zoomed: false,
                lines: Vec::new(),
                cursor_x: 0,
                cursor_y: 0,
                cursor_visible: false,
                app_cursor: false,
                index: 2,
                title: "tests".to_owned(),
                cwd: None,
                marked: false,
                activity: ProcessActivity::default(),
                content_x: 40,
                content_y: 0,
                content_width: 40,
                content_height: 20,
            },
        ];
        Snapshot {
            session_id: "s1".to_owned(),
            session: "development".to_owned(),
            width: 80,
            height: 23,
            sessions: vec![
                SessionInfo {
                    id: "s1".to_owned(),
                    name: "development".to_owned(),
                    windows: 2,
                    attached_clients: 1,
                    active: true,
                    group: None,
                    created_seq: 1,
                },
                SessionInfo {
                    id: "s2".to_owned(),
                    name: "production".to_owned(),
                    windows: 1,
                    attached_clients: 0,
                    active: false,
                    group: None,
                    created_seq: 2,
                },
            ],
            windows: vec![
                WindowSummary {
                    id: "w1".to_owned(),
                    index: 1,
                    name: "editor".to_owned(),
                    active: true,
                    panes: 2,
                    running: 1,
                },
                WindowSummary {
                    id: "w2".to_owned(),
                    index: 2,
                    name: "tests".to_owned(),
                    active: false,
                    panes: 0,
                    running: 0,
                },
            ],
            active_window: Some("editor".to_owned()),
            active_window_index: Some(1),
            panes,
            active_pane: Some("p1".to_owned()),
            leader: "M-space".to_owned(),
            marked: Vec::new(),
            ui: Box::new(UiConfig::default()),
        }
    }

    #[test]
    fn leader_mode_persists_until_action_escape_or_invalid_key() {
        let now = Instant::now();
        let mut ui = WorkspaceUi::new();
        let keymap = Keymap::from_config(&KeybindingsConfig::default());
        ui.begin_leader(now);
        assert_eq!(ui.mode(), WorkspaceMode::Leader);
        assert!(ui.leader_pending());
        assert!(ui.flash().is_some());
        // No arbitrary timeout: even a long idle wait keeps the leader pending.
        assert!(!ui.expire(now + Duration::from_secs(3600)));
        assert_eq!(ui.mode(), WorkspaceMode::Leader);
        assert!(ui.leader_pending());
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("waiting for key"))
        );

        // Escape explicitly cancels pending leader state.
        let outcome = ui.handle_leader_key(&key(KeyCode::Esc), Some(&snapshot()), &keymap, now);
        assert_eq!(outcome, WorkspaceOutcome::None);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("Leader cancelled"))
        );

        ui.begin_leader(now);
        let outcome =
            ui.handle_leader_key(&key(KeyCode::Char('Z')), Some(&snapshot()), &keymap, now);
        assert_eq!(outcome, WorkspaceOutcome::None);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("Unknown leader key")
                    && flash.kind == NoticeKind::Error)
        );
    }

    #[test]
    fn leader_actions_map_to_window_and_selector_operations() {
        let now = Instant::now();
        let mut ui = WorkspaceUi::new();
        let snapshot = snapshot();
        let keymap = Keymap::from_config(&KeybindingsConfig::default());
        ui.begin_leader(now);
        let outcome = ui.handle_leader_key(&key(KeyCode::Char('1')), Some(&snapshot), &keymap, now);
        assert_eq!(
            outcome,
            WorkspaceOutcome::Action(WorkspaceAction::SelectWindow {
                session: "$1".to_owned(),
                selection: "1".to_owned()
            })
        );
        ui.begin_leader(now);
        let outcome = ui.handle_leader_key(&key(KeyCode::Char('s')), Some(&snapshot), &keymap, now);
        assert_eq!(outcome, WorkspaceOutcome::None);
        assert_eq!(ui.mode(), WorkspaceMode::SessionSelect);
        assert_eq!(ui.selector().map(|s| s.selected), Some(0));
        // Enter switches to selected session.
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SwitchSession {
                target: "$1".to_owned()
            })
        );
        ui.begin_leader(now);
        ui.handle_leader_key(&key(KeyCode::Char('w')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::WindowSelect);
    }

    #[test]
    fn session_selector_supports_new_rename_close_and_switch() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        ui.open_session_selector(Some(&snapshot));
        ui.handle_modal_key(&key(KeyCode::Down), Some(&snapshot), now, 10);
        assert_eq!(ui.selector().map(|s| s.selected), Some(1));
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SwitchSession {
                target: "$2".to_owned()
            })
        );

        ui.open_session_selector(Some(&snapshot));
        ui.handle_modal_key(&key(KeyCode::Char('n')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Prompt);
        for ch in "new".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::NewSession {
                name: Some("new".to_owned())
            })
        );

        ui.open_session_selector(Some(&snapshot));
        ui.handle_modal_key(&key(KeyCode::Char('r')), Some(&snapshot), now, 10);
        assert!(ui.prompt().is_some());
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::SessionSelect);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
    }

    #[test]
    fn window_selector_rename_confirm_reorder_and_move() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        ui.open_window_selector(Some(&snapshot));
        ui.handle_modal_key(&key(KeyCode::Char('r')), Some(&snapshot), now, 10);
        assert!(ui.prompt().is_some());
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::WindowSelect);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char(']')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::ReorderWindow {
                target: "@1".to_owned(),
                index: None,
                before: None,
                after: Some("@2".to_owned())
            })
        );
        ui.handle_modal_key(&key(KeyCode::Char('x')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Confirm);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::CloseWindow {
                target: "@1".to_owned()
            })
        );
        ui.open_window_selector(Some(&snapshot));
        ui.handle_modal_key(&key(KeyCode::Char('m')), Some(&snapshot), now, 10);
        for ch in "production".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::MoveWindow {
                target: "@1".to_owned(),
                to_session: "production".to_owned(),
                index: None
            })
        );
    }

    #[test]
    fn visual_mode_navigates_swaps_and_focuses_selected_pane() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        ui.enter_visual(Some(&snapshot), now);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p1"));
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p2"));
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('s')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SwapPanes {
                target: "%1".to_owned(),
                with: "%2".to_owned()
            })
        );
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        ui.enter_visual(Some(&snapshot), now);
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SelectPane {
                target: "%2".to_owned()
            })
        );

        ui.enter_visual(Some(&snapshot), now);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
    }

    #[test]
    fn copy_mode_scrolls_and_copies_selected_lines() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        let outcome = ui.begin_copy(Some(&snapshot), now);
        assert_eq!(
            outcome,
            WorkspaceOutcome::CapturePane {
                target: "%1".to_owned(),
                title: "editor".to_owned()
            }
        );
        assert_eq!(ui.mode(), WorkspaceMode::Copy);
        assert!(ui.copy().is_some_and(|copy| copy.loading));
        assert!(ui.set_copy_content("p1", "one\ntwo\nthree\nfour"));
        let copy = ui.copy().expect("copy");
        assert_eq!(copy.cursor, 3);
        assert!(!copy.loading);
        ui.handle_modal_key(&key(KeyCode::Char('k')), Some(&snapshot), now, 2);
        ui.handle_modal_key(&key(KeyCode::Char(' ')), Some(&snapshot), now, 2);
        ui.handle_modal_key(&key(KeyCode::Up), Some(&snapshot), now, 2);
        let outcome = ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 2);
        assert_eq!(
            outcome,
            WorkspaceOutcome::Action(WorkspaceAction::CopyToBuffer {
                name: "copy".to_owned(),
                data: "two\nthree".to_owned()
            })
        );
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        ui.begin_copy(Some(&snapshot), now);
        ui.set_copy_content("p1", "one");
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 2);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
    }

    #[test]
    fn resize_mode_emits_grow_and_shrink_actions_and_exits() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        ui.enter_resize(now);
        assert_eq!(ui.mode(), WorkspaceMode::Resize);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::ResizePane {
                target: "$1".to_owned(),
                grow: true,
                direction: Direction::Right,
                amount: PaneSize::Percent(5)
            })
        );
        let shift_h = KeyEvent::new(KeyCode::Char('H'), KeyModifiers::SHIFT);
        assert_eq!(
            ui.handle_modal_key(&shift_h, Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::ResizePane {
                target: "$1".to_owned(),
                grow: false,
                direction: Direction::Left,
                amount: PaneSize::Percent(5)
            })
        );
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
    }

    #[test]
    fn command_mode_parses_actions_and_reports_errors() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        let keymap = Keymap::from_config(&KeybindingsConfig::default());
        ui.begin_leader(now);
        let outcome = ui.handle_leader_key(&key(KeyCode::Char(':')), Some(&snapshot), &keymap, now);
        assert_eq!(outcome, WorkspaceOutcome::None);
        assert_eq!(ui.mode(), WorkspaceMode::Command);
        for ch in "split down 30%".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SplitPane {
                target: "%1".to_owned(),
                direction: Direction::Down,
                size: Some(PaneSize::Percent(30))
            })
        );
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        // Invalid commands keep command mode open with an error.
        ui.dispatch_action(WorkspaceAction::EnterCommand, Some(&snapshot), now, 0);
        for ch in "bogus".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::None
        );
        assert_eq!(ui.mode(), WorkspaceMode::Command);
        assert!(
            ui.command()
                .and_then(|command| command.error.as_deref())
                .is_some_and(|error| error.contains("unknown command"))
        );
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        let action = parse_command("rename-window \"my window\"", Some(&snapshot)).expect("rename");
        assert_eq!(
            action,
            WorkspaceAction::RenameWindow {
                target: "$1".to_owned(),
                name: "my window".to_owned()
            }
        );
        assert_eq!(
            parse_command("detach", Some(&snapshot)).expect("detach"),
            WorkspaceAction::Detach
        );
        assert_eq!(
            parse_command("focus left", Some(&snapshot)).expect("focus"),
            WorkspaceAction::FocusPane {
                target: "$1".to_owned(),
                direction: FocusDirection::Left
            }
        );
        assert_eq!(
            parse_command("swap 2", Some(&snapshot)).expect("swap"),
            WorkspaceAction::SwapPanes {
                target: "%1".to_owned(),
                with: "%2".to_owned()
            }
        );
        assert_eq!(
            parse_command("move-pane 2", Some(&snapshot)).expect("move-pane"),
            WorkspaceAction::MovePane {
                target: "%1".to_owned(),
                to_window: "2".to_owned()
            }
        );
        assert_eq!(
            parse_command("shrink left 3", Some(&snapshot)).expect("shrink"),
            WorkspaceAction::ResizePane {
                target: "%1".to_owned(),
                grow: false,
                direction: Direction::Left,
                amount: PaneSize::Cells(3)
            }
        );
        assert_eq!(
            parse_command("last-window", Some(&snapshot)).expect("last-window"),
            WorkspaceAction::SelectWindow {
                session: "$1".to_owned(),
                selection: "last".to_owned()
            }
        );
        assert_eq!(
            parse_command("move-window-right", Some(&snapshot)).expect("move-window-right"),
            WorkspaceAction::ShiftWindow {
                target: "$1".to_owned(),
                offset: 1
            }
        );
        assert!(parse_command("bogus", Some(&snapshot)).is_err());
    }

    #[test]
    fn snapshot_sync_prunes_deleted_visual_or_copy_pane() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        ui.enter_visual(Some(&snapshot), now);
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        snapshot.panes.truncate(1);
        snapshot.panes[0].active = true;
        snapshot.active_pane = Some("p1".to_owned());
        ui.on_snapshot(&snapshot, now);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p1"));
        assert!(ui.flash().is_some());

        ui.begin_copy(Some(&snapshot), now);
        snapshot.panes.clear();
        snapshot.active_pane = None;
        ui.on_snapshot(&snapshot, now);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("copy mode"))
        );
    }

    #[test]
    fn window_management_bindings_cover_order_last_rename_and_confirmed_close() {
        let now = Instant::now();
        let snapshot = snapshot();
        let keymap = Keymap::default();
        let mut ui = WorkspaceUi::new();

        ui.begin_leader(now);
        assert_eq!(
            ui.handle_leader_key(&key(KeyCode::Char('b')), Some(&snapshot), &keymap, now),
            WorkspaceOutcome::Action(WorkspaceAction::SelectWindow {
                session: "$1".to_owned(),
                selection: "last".to_owned()
            })
        );

        ui.begin_leader(now);
        assert_eq!(
            ui.handle_leader_key(&key(KeyCode::Char('>')), Some(&snapshot), &keymap, now),
            WorkspaceOutcome::Action(WorkspaceAction::ShiftWindow {
                target: "$1".to_owned(),
                offset: 1
            })
        );
        ui.begin_leader(now);
        assert_eq!(
            ui.handle_leader_key(&key(KeyCode::Char('<')), Some(&snapshot), &keymap, now),
            WorkspaceOutcome::Action(WorkspaceAction::ShiftWindow {
                target: "$1".to_owned(),
                offset: -1
            })
        );
        let mut second = snapshot.clone();
        second.windows[0].active = false;
        second.windows[1].active = true;
        ui.begin_leader(now);
        assert_eq!(
            ui.handle_leader_key(&key(KeyCode::Char('<')), Some(&second), &keymap, now),
            WorkspaceOutcome::Action(WorkspaceAction::ShiftWindow {
                target: "$1".to_owned(),
                offset: -1
            })
        );

        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('t')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Prompt);
        assert!(
            ui.prompt()
                .is_some_and(|prompt| prompt.label.contains("Rename window"))
        );
        ui.handle_modal_key(&key(KeyCode::Char('n')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('e')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('w')), Some(&snapshot), now, 10);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::RenameWindow {
                target: "$1".to_owned(),
                name: "editornew".to_owned()
            })
        );

        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('&')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Confirm);
        assert!(
            ui.confirm()
                .is_some_and(|confirm| confirm.message.contains("Close window 1"))
        );
        ui.handle_modal_key(&key(KeyCode::Char('n')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('&')), Some(&snapshot), &keymap, now);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::CloseWindow {
                target: "$1".to_owned()
            })
        );
    }

    #[test]
    fn direct_pane_bindings_cover_cycle_move_confirm_close_and_grow() {
        let now = Instant::now();
        let snapshot = snapshot();
        let keymap = Keymap::default();
        let mut ui = WorkspaceUi::new();

        ui.begin_leader(now);
        assert_eq!(
            ui.handle_leader_key(&key(KeyCode::Char('o')), Some(&snapshot), &keymap, now),
            WorkspaceOutcome::Action(WorkspaceAction::FocusPane {
                target: "$1".to_owned(),
                direction: FocusDirection::Next
            })
        );
        ui.begin_leader(now);
        assert_eq!(
            ui.handle_leader_key(&key(KeyCode::Char('O')), Some(&snapshot), &keymap, now),
            WorkspaceOutcome::Action(WorkspaceAction::FocusPane {
                target: "$1".to_owned(),
                direction: FocusDirection::Prev
            })
        );

        for (ch, direction) in [
            ('H', Direction::Left),
            ('J', Direction::Down),
            ('K', Direction::Up),
            ('L', Direction::Right),
        ] {
            ui.begin_leader(now);
            assert_eq!(
                ui.handle_leader_key(&key(KeyCode::Char(ch)), Some(&snapshot), &keymap, now),
                WorkspaceOutcome::Action(WorkspaceAction::ResizePane {
                    target: "$1".to_owned(),
                    grow: true,
                    direction,
                    amount: PaneSize::Percent(5)
                })
            );
        }

        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('x')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Confirm);
        assert!(
            ui.confirm()
                .is_some_and(|confirm| confirm.message.contains("Close pane 1"))
        );
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('x')), Some(&snapshot), &keymap, now);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::ClosePane {
                target: "$1".to_owned()
            })
        );

        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('M')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Prompt);
        ui.handle_modal_key(&key(KeyCode::Char('2')), Some(&snapshot), now, 10);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::MovePane {
                target: "$1".to_owned(),
                to_window: "2".to_owned()
            })
        );
    }

    #[test]
    fn visual_mode_supports_cycling_move_cancel_and_single_pane_safeguards() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        ui.enter_visual(Some(&snapshot), now);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p1"));
        ui.handle_modal_key(&key(KeyCode::Tab), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p2"));
        ui.handle_modal_key(&key(KeyCode::BackTab), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p1"));
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p2"));
        ui.handle_modal_key(&key(KeyCode::Char('m')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Prompt);
        assert!(
            ui.prompt()
                .is_some_and(|prompt| prompt.label.contains("tests"))
        );
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        ui.enter_visual(Some(&snapshot), now);
        ui.handle_modal_key(&key(KeyCode::Char('s')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("different pane"))
        );
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(ui.visual().is_none());

        let mut single = snapshot.clone();
        single.panes.truncate(1);
        single.active_pane = Some("p1".to_owned());
        ui.enter_visual(Some(&single), now);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        ui.handle_modal_key(&key(KeyCode::Char('s')), Some(&single), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&single), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SelectPane {
                target: "%1".to_owned()
            })
        );
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
    }

    #[test]
    fn visual_selection_survives_resize_and_reports_impossible_direction() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        ui.enter_visual(Some(&snapshot), now);
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p2"));
        // Direction with no neighbor keeps the current selection and gives
        // non-intrusive feedback instead of silently moving or cancelling.
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p2"));
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("No pane in that direction"))
        );
        // A terminal resize / geometry-only snapshot update keeps both anchor
        // and selected pane valid in visual mode.
        snapshot.width = 120;
        snapshot.height = 34;
        snapshot.panes[0].width = 60;
        snapshot.panes[0].height = 34;
        snapshot.panes[1].x = 60;
        snapshot.panes[1].width = 60;
        snapshot.panes[1].height = 34;
        ui.on_snapshot(&snapshot, now);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        assert_eq!(ui.visual().map(|v| v.original.as_str()), Some("p1"));
        assert_eq!(ui.visual().map(|v| v.selected.as_str()), Some("p2"));
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('s')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SwapPanes {
                target: "%1".to_owned(),
                with: "%2".to_owned()
            })
        );
    }

    #[test]
    fn active_close_confirmation_refreshes_message_from_latest_snapshot() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        let keymap = Keymap::default();
        let mut ui = WorkspaceUi::new();
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('x')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Confirm);
        assert!(
            ui.confirm()
                .is_some_and(|confirm| confirm.message.contains("Close pane 1"))
        );
        // A delayed focus snapshot changes the active pane while the confirm
        // is open; the message tracks it while the server-side session target
        // stays authoritative.
        snapshot.panes[0].active = false;
        snapshot.panes[1].active = true;
        snapshot.active_pane = Some("p2".to_owned());
        ui.on_snapshot(&snapshot, now);
        assert!(
            ui.confirm()
                .is_some_and(|confirm| confirm.message.contains("Close pane 2"))
        );
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::ClosePane {
                target: "$1".to_owned()
            })
        );
    }
}
