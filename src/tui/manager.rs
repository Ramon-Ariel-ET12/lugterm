//! Floating manager state machine: navigation, filtering, prompts, confirmations.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::layout::{Direction, FocusDirection};
use crate::protocol::{ManagerPane, ManagerSession, ManagerWindow};
use crate::tui::canvas::text_width;

/// Interaction mode shown in the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionMode {
    /// Normal workspace input forwarded to the active pane.
    Normal,
    /// Manager open in navigation mode.
    Manager,
    /// Manager search input focused.
    Search,
    /// Text prompt active.
    Prompt,
    /// Confirmation prompt active.
    Confirm,
    /// Help overlay active.
    Help,
    /// Leader key pending.
    Leader,
    /// Command-line input active.
    Command,
    /// Pane visual selection active.
    Visual,
    /// Scrollback copy view active.
    Copy,
    /// Pane resize mode active.
    Resize,
    /// Session selector active.
    SessionSelect,
    /// Window selector active.
    WindowSelect,
}

/// Manager tab/section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ManagerSection {
    /// Sessions list.
    #[default]
    Sessions,
    /// Windows of the selected session.
    Windows,
    /// Panes of the selected window.
    Panes,
    /// Quick actions.
    Actions,
}

impl ManagerSection {
    /// Sections in tab order.
    pub const ALL: [Self; 4] = [Self::Sessions, Self::Windows, Self::Panes, Self::Actions];

    /// Tab title.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Sessions => "Sessions",
            Self::Windows => "Windows",
            Self::Panes => "Panes",
            Self::Actions => "Actions",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::Sessions => 0,
            Self::Windows => 1,
            Self::Panes => 2,
            Self::Actions => 3,
        }
    }

    const fn next(self) -> Self {
        match self {
            Self::Sessions => Self::Windows,
            Self::Windows => Self::Panes,
            Self::Panes => Self::Actions,
            Self::Actions => Self::Sessions,
        }
    }

    const fn prev(self) -> Self {
        match self {
            Self::Sessions => Self::Actions,
            Self::Actions => Self::Panes,
            Self::Panes => Self::Windows,
            Self::Windows => Self::Sessions,
        }
    }
}

/// Single-line editable text input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextInput {
    chars: Vec<char>,
    cursor: usize,
}

impl TextInput {
    /// Creates an input with initial text and cursor at the end.
    pub fn new(initial: impl AsRef<str>) -> Self {
        let chars: Vec<char> = initial.as_ref().chars().collect();
        let cursor = chars.len();
        Self { chars, cursor }
    }

    /// Returns the current text.
    pub fn value(&self) -> String {
        self.chars.iter().collect()
    }

    /// Number of characters.
    pub fn len(&self) -> usize {
        self.chars.len()
    }

    /// Whether the input is empty.
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// Cursor character index.
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Cursor column in terminal cells.
    pub fn cursor_column(&self) -> usize {
        let prefix: String = self.chars[..self.cursor].iter().collect();
        text_width(&prefix)
    }

    /// Inserts text at the cursor.
    pub fn insert(&mut self, text: &str) {
        for ch in text.chars() {
            if ch == '\n' || ch == '\r' || ch.is_control() {
                continue;
            }
            self.chars.insert(self.cursor, ch);
            self.cursor += 1;
        }
    }

    /// Deletes the character before the cursor.
    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }

    /// Deletes the character at the cursor.
    pub fn delete(&mut self) {
        if self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
        }
    }

    /// Moves the cursor left.
    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    /// Moves the cursor right.
    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.chars.len());
    }

    /// Moves the cursor to the start.
    pub fn home(&mut self) {
        self.cursor = 0;
    }

    /// Moves the cursor to the end.
    pub fn end(&mut self) {
        self.cursor = self.chars.len();
    }

    /// Clears all text and resets the cursor.
    pub fn clear(&mut self) {
        self.chars.clear();
        self.cursor = 0;
    }
}

/// Prompt type for text input overlays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptKind {
    /// New session name.
    NewSession,
    /// New window name within a captured session target.
    NewWindow { session: String },
    /// Rename a captured session target.
    RenameSession { target: String },
    /// Rename a captured window target.
    RenameWindow { target: String },
}

/// Active text prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    /// Prompt purpose.
    pub kind: PromptKind,
    /// Human label.
    pub label: String,
    /// Editable input.
    pub input: TextInput,
}

/// Confirmation action type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Close a session.
    CloseSession { target: String },
    /// Close a window.
    CloseWindow { target: String },
    /// Close a pane.
    ClosePane { target: String },
}

/// Active confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirm {
    /// Action awaiting confirmation.
    pub kind: ConfirmKind,
    /// Human-readable question.
    pub message: String,
}

/// Notice severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// Informational status.
    Info,
    /// Error feedback.
    Error,
}

/// Feedback notice shown in the manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Severity.
    pub kind: NoticeKind,
    /// Message text.
    pub text: String,
}

/// Actionable quick action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionSpec {
    /// Stable action id.
    pub id: &'static str,
    /// Short label.
    pub label: &'static str,
    /// One-line description.
    pub description: &'static str,
}

/// Quick actions exposed by the manager.
pub const ACTIONS: [ActionSpec; 10] = [
    ActionSpec {
        id: "new-session",
        label: "New Session",
        description: "Create a detached session with a fresh shell",
    },
    ActionSpec {
        id: "new-window",
        label: "New Window",
        description: "Create a window in the selected session",
    },
    ActionSpec {
        id: "split-right",
        label: "Split Pane Right",
        description: "Split the active pane horizontally",
    },
    ActionSpec {
        id: "split-down",
        label: "Split Pane Down",
        description: "Split the active pane vertically",
    },
    ActionSpec {
        id: "focus-next",
        label: "Focus Next Pane",
        description: "Move pane focus in the active window",
    },
    ActionSpec {
        id: "zoom-toggle",
        label: "Toggle Pane Zoom",
        description: "Zoom or restore the active pane",
    },
    ActionSpec {
        id: "rename-session",
        label: "Rename Session",
        description: "Rename the selected session",
    },
    ActionSpec {
        id: "close-pane",
        label: "Close Pane",
        description: "Close the active pane with confirmation",
    },
    ActionSpec {
        id: "refresh",
        label: "Refresh State",
        description: "Reload sessions, windows, panes, and activity",
    },
    ActionSpec {
        id: "close-manager",
        label: "Close Manager",
        description: "Return focus to the active pane",
    },
];

/// Application commands emitted by the manager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerCommand {
    /// Create a session.
    NewSession { name: String },
    /// Create a window.
    NewWindow {
        session: String,
        name: Option<String>,
    },
    /// Switch the attached client to another session.
    SwitchSession { target: String },
    /// Rename a session.
    RenameSession { target: String, name: String },
    /// Close a session.
    CloseSession { target: String },
    /// Select a window in a session.
    SelectWindow { session: String, window: String },
    /// Rename a window.
    RenameWindow { target: String, name: String },
    /// Close a window.
    CloseWindow { target: String },
    /// Reorder a window before another window.
    ReorderWindowBefore { target: String, before: String },
    /// Reorder a window after another window.
    ReorderWindowAfter { target: String, after: String },
    /// Split a pane.
    SplitPane {
        target: String,
        direction: Direction,
    },
    /// Focus a specific pane in a session/window.
    FocusPane {
        session: String,
        window: String,
        target: String,
    },
    /// Move pane focus relative to a target.
    FocusRelative {
        target: Option<String>,
        direction: FocusDirection,
    },
    /// Close a pane.
    ClosePane { target: String },
    /// Zoom or restore a pane.
    ZoomPane { target: String, mode: Option<bool> },
    /// Resize a pane on its horizontal split boundary.
    ResizePane { target: String, grow: bool },
    /// Request fresh manager state.
    Refresh,
    /// Close the manager locally.
    CloseManager,
}

/// Result of handling one manager key event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManagerOutcome {
    /// No command.
    None,
    /// Execute an application command.
    Command(ManagerCommand),
}

/// Floating manager state.
#[derive(Debug, Clone, Default)]
pub struct Manager {
    open: bool,
    section: ManagerSection,
    sessions: Vec<ManagerSession>,
    query: String,
    search_active: bool,
    selected: [usize; 4],
    selected_ids: [Option<String>; 4],
    prompt: Option<Prompt>,
    confirm: Option<Confirm>,
    notice: Option<Notice>,
    current_session_id: Option<String>,
    current_active_pane: Option<String>,
}

impl Manager {
    /// Creates a closed manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether the manager is open and owns keyboard input.
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the manager, resetting transient state and selecting the current session.
    pub fn open(&mut self) {
        self.open = true;
        self.section = ManagerSection::Sessions;
        self.query.clear();
        self.search_active = false;
        self.prompt = None;
        self.confirm = None;
        self.notice = None;
        self.selected = [0; 4];
        self.selected_ids = [None, None, None, None];
        self.recover_selection(ManagerSection::Sessions, None, 0, true);
        self.stabilize_all();
    }

    /// Opens the manager directly in search mode.
    pub fn open_search(&mut self) {
        self.open();
        self.search_active = true;
        self.notice = None;
    }

    /// Closes the manager and clears transient state.
    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.search_active = false;
        self.prompt = None;
        self.confirm = None;
        self.notice = None;
    }

    /// Updates the authoritative attached session and active pane context.
    pub fn set_context(&mut self, session_id: Option<String>, active_pane: Option<String>) {
        self.current_session_id = session_id;
        self.current_active_pane = active_pane;
        if self.open {
            self.stabilize_all();
        }
    }

    /// Replaces the manager data from a server snapshot and recovers selection.
    pub fn set_state(&mut self, sessions: Vec<ManagerSession>) -> bool {
        let changed = self.sessions != sessions;
        let previous_ids = self.selected_ids.clone();
        let previous_selected = self.selected;
        self.sessions = sessions;
        for section in ManagerSection::ALL {
            let index = section.index();
            self.recover_selection(
                section,
                previous_ids[index].clone(),
                previous_selected[index],
                false,
            );
        }
        self.stabilize_all();
        changed
    }

    /// Current interaction mode.
    pub const fn mode(&self) -> InteractionMode {
        if !self.open {
            InteractionMode::Normal
        } else if self.search_active {
            InteractionMode::Search
        } else if self.prompt.is_some() {
            InteractionMode::Prompt
        } else if self.confirm.is_some() {
            InteractionMode::Confirm
        } else {
            InteractionMode::Manager
        }
    }

    /// Active section.
    pub const fn section(&self) -> ManagerSection {
        self.section
    }

    /// Current search query.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Whether search input is focused.
    pub const fn search_active(&self) -> bool {
        self.search_active
    }

    /// Active prompt, if any.
    pub fn prompt(&self) -> Option<&Prompt> {
        self.prompt.as_ref()
    }

    /// Active confirmation, if any.
    pub fn confirm(&self) -> Option<&Confirm> {
        self.confirm.as_ref()
    }

    /// Active notice, if any.
    pub fn notice(&self) -> Option<&Notice> {
        self.notice.as_ref()
    }

    /// Sets a feedback notice.
    pub fn set_notice(&mut self, kind: NoticeKind, text: impl Into<String>) {
        self.notice = Some(Notice {
            kind,
            text: text.into(),
        });
    }

    /// Clears feedback.
    pub fn clear_notice(&mut self) {
        self.notice = None;
    }

    /// Cached session data.
    pub fn sessions(&self) -> &[ManagerSession] {
        &self.sessions
    }

    /// Selected index in a section.
    pub fn selected_index(&self, section: ManagerSection) -> usize {
        self.selected[section.index()]
    }

    /// Filtered sessions for display, ranked when search is active.
    pub fn filtered_sessions(&self) -> Vec<&ManagerSession> {
        let filter = self.section == ManagerSection::Sessions;
        if !filter || self.query.trim().is_empty() {
            return self.sessions.iter().collect();
        }
        let mut ranked: Vec<(i64, usize, &ManagerSession)> = self
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(index, session)| {
                let score = self.session_score(session)?;
                Some((score, index, session))
            })
            .collect();
        ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        ranked.into_iter().map(|(_, _, session)| session).collect()
    }

    /// Filtered windows of the context session for display, ranked when searching.
    pub fn filtered_windows(&self) -> Vec<&ManagerWindow> {
        let Some(session) = self.context_session() else {
            return Vec::new();
        };
        let filter = self.section == ManagerSection::Windows;
        if !filter || self.query.trim().is_empty() {
            return session.windows.iter().collect();
        }
        let mut ranked: Vec<(i64, usize, &ManagerWindow)> = session
            .windows
            .iter()
            .enumerate()
            .filter_map(|(index, window)| {
                let score = self.window_score(window)?;
                Some((score, index, window))
            })
            .collect();
        ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        ranked.into_iter().map(|(_, _, window)| window).collect()
    }

    /// Filtered panes of the context window for display, ranked when searching.
    pub fn filtered_panes(&self) -> Vec<&ManagerPane> {
        let Some(window) = self.context_window() else {
            return Vec::new();
        };
        let filter = self.section == ManagerSection::Panes;
        if !filter || self.query.trim().is_empty() {
            return window.panes.iter().collect();
        }
        let mut ranked: Vec<(i64, usize, &ManagerPane)> = window
            .panes
            .iter()
            .enumerate()
            .filter_map(|(index, pane)| {
                let score = self.pane_score(pane)?;
                Some((score, index, pane))
            })
            .collect();
        ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        ranked.into_iter().map(|(_, _, pane)| pane).collect()
    }

    /// Filtered actions for display, ranked when search is active.
    pub fn filtered_actions(&self) -> Vec<&'static ActionSpec> {
        let filter = self.section == ManagerSection::Actions;
        if !filter || self.query.trim().is_empty() {
            return ACTIONS.iter().collect();
        }
        let mut ranked: Vec<(i64, usize, &'static ActionSpec)> = ACTIONS
            .iter()
            .enumerate()
            .filter_map(|(index, action)| {
                let score = query_score(
                    &self.query,
                    &[(action.label, 120), (action.description, 25)],
                )?;
                Some((score, index, action))
            })
            .collect();
        ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        ranked.into_iter().map(|(_, _, action)| action).collect()
    }

    /// Stable id of the currently attached session, when known.
    pub fn current_session_id(&self) -> Option<&str> {
        self.current_session_id.as_deref()
    }

    /// Current item count for the active section.
    pub fn filtered_count(&self, section: ManagerSection) -> usize {
        match section {
            ManagerSection::Sessions => self.filtered_sessions().len(),
            ManagerSection::Windows => self.filtered_windows().len(),
            ManagerSection::Panes => self.filtered_panes().len(),
            ManagerSection::Actions => self.filtered_actions().len(),
        }
    }

    /// Context session (selected, current attached, or first).
    pub fn context_session(&self) -> Option<&ManagerSession> {
        if let Some(id) = self.selected_ids[0].as_deref()
            && let Some(session) = self.sessions.iter().find(|session| session.id == id)
        {
            return Some(session);
        }
        if let Some(id) = self.current_session_id.as_deref()
            && let Some(session) = self.sessions.iter().find(|session| session.id == id)
        {
            return Some(session);
        }
        self.sessions.first()
    }

    /// Context window within the context session.
    pub fn context_window(&self) -> Option<&ManagerWindow> {
        let session = self.context_session()?;
        if let Some(id) = self.selected_ids[1].as_deref()
            && let Some(window) = session.windows.iter().find(|window| window.id == id)
        {
            return Some(window);
        }
        session
            .windows
            .iter()
            .find(|window| window.active)
            .or_else(|| session.windows.first())
    }

    /// Preferred target pane in the context window.
    fn context_visible_pane(&self) -> Option<&ManagerPane> {
        let window = self.context_window()?;
        window
            .panes
            .iter()
            .find(|pane| pane.active && !pane.hidden)
            .or_else(|| window.panes.iter().find(|pane| !pane.hidden))
            .or_else(|| {
                if let Some(id) = self.selected_ids[2].as_deref() {
                    window.panes.iter().find(|pane| pane.id == id)
                } else {
                    None
                }
            })
    }

    /// Handles one key event while the manager owns focus.
    pub fn handle_key(&mut self, key: &KeyEvent) -> ManagerOutcome {
        if !self.open || key.kind != KeyEventKind::Press {
            return ManagerOutcome::None;
        }
        let outcome = if self.prompt.is_some() {
            self.handle_prompt_key(key)
        } else if self.confirm.is_some() {
            self.handle_confirm_key(key)
        } else if self.search_active {
            self.handle_search_key(key)
        } else {
            self.handle_normal_key(key)
        };
        if self.open {
            self.stabilize_all();
        }
        outcome
    }

    /// Handles pasted text while the manager owns focus.
    pub fn handle_paste(&mut self, text: &str) {
        if !self.open {
            return;
        }
        if let Some(prompt) = &mut self.prompt {
            prompt.input.insert(&strip_controls(text));
        } else if self.search_active {
            self.query.push_str(&strip_controls(text));
            let section = self.section;
            if self.query.trim().is_empty() {
                let prev_index = self.selected[section.index()];
                self.recover_selection(section, None, prev_index, false);
            } else {
                self.select_best();
            }
            if self.open {
                self.stabilize_all();
            }
        }
    }

    fn handle_prompt_key(&mut self, key: &KeyEvent) -> ManagerOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if let Some(prompt) = &mut self.prompt {
            match key.code {
                KeyCode::Esc => {
                    self.prompt = None;
                    return ManagerOutcome::None;
                }
                KeyCode::Enter => return self.submit_prompt(),
                KeyCode::Backspace => prompt.input.backspace(),
                KeyCode::Delete => prompt.input.delete(),
                KeyCode::Left => prompt.input.left(),
                KeyCode::Right => prompt.input.right(),
                KeyCode::Home => prompt.input.home(),
                KeyCode::End => prompt.input.end(),
                KeyCode::Char('u') | KeyCode::Char('U') if ctrl => prompt.input.clear(),
                KeyCode::Char('a') | KeyCode::Char('A') if ctrl => prompt.input.home(),
                KeyCode::Char('e') | KeyCode::Char('E') if ctrl => prompt.input.end(),
                KeyCode::Char(ch) if !ctrl && !alt => prompt.input.insert(&ch.to_string()),
                _ => {}
            }
        }
        ManagerOutcome::None
    }

    fn submit_prompt(&mut self) -> ManagerOutcome {
        let Some(prompt) = self.prompt.take() else {
            return ManagerOutcome::None;
        };
        let raw = prompt.input.value();
        let trimmed = raw.trim();
        let command = match prompt.kind.clone() {
            PromptKind::NewSession => {
                if trimmed.is_empty() {
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: "Session name cannot be empty".to_owned(),
                    });
                    self.prompt = Some(prompt);
                    return ManagerOutcome::None;
                }
                ManagerCommand::NewSession { name: raw }
            }
            PromptKind::NewWindow { session } => {
                let name = if trimmed.is_empty() { None } else { Some(raw) };
                ManagerCommand::NewWindow { session, name }
            }
            PromptKind::RenameSession { target } => {
                if trimmed.is_empty() {
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: "Session name cannot be empty".to_owned(),
                    });
                    self.prompt = Some(prompt);
                    return ManagerOutcome::None;
                }
                ManagerCommand::RenameSession { target, name: raw }
            }
            PromptKind::RenameWindow { target } => {
                if trimmed.is_empty() {
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: "Window name cannot be empty".to_owned(),
                    });
                    self.prompt = Some(prompt);
                    return ManagerOutcome::None;
                }
                ManagerCommand::RenameWindow { target, name: raw }
            }
        };
        ManagerOutcome::Command(command)
    }

    fn handle_confirm_key(&mut self, key: &KeyEvent) -> ManagerOutcome {
        match key.code {
            KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('N') => {
                self.confirm = None;
                ManagerOutcome::None
            }
            KeyCode::Enter | KeyCode::Char('y') | KeyCode::Char('Y') => {
                let Some(confirm) = self.confirm.take() else {
                    return ManagerOutcome::None;
                };
                let command = match confirm.kind {
                    ConfirmKind::CloseSession { target } => ManagerCommand::CloseSession { target },
                    ConfirmKind::CloseWindow { target } => ManagerCommand::CloseWindow { target },
                    ConfirmKind::ClosePane { target } => ManagerCommand::ClosePane { target },
                };
                ManagerOutcome::Command(command)
            }
            _ => ManagerOutcome::None,
        }
    }

    fn handle_search_key(&mut self, key: &KeyEvent) -> ManagerOutcome {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Esc => {
                self.query.clear();
                self.search_active = false;
                let section = self.section;
                let prev_index = self.selected[section.index()];
                self.recover_selection(section, None, prev_index, false);
                ManagerOutcome::None
            }
            KeyCode::Enter => {
                self.search_active = false;
                ManagerOutcome::None
            }
            KeyCode::Tab => {
                self.search_active = false;
                self.query.clear();
                self.switch_section(self.section.next());
                ManagerOutcome::None
            }
            KeyCode::BackTab => {
                self.search_active = false;
                self.query.clear();
                self.switch_section(self.section.prev());
                ManagerOutcome::None
            }
            KeyCode::Up => {
                self.move_selection(-1);
                ManagerOutcome::None
            }
            KeyCode::Down => {
                self.move_selection(1);
                ManagerOutcome::None
            }
            KeyCode::Backspace => {
                self.query.pop();
                let section = self.section;
                if self.query.trim().is_empty() {
                    let prev_index = self.selected[section.index()];
                    self.recover_selection(section, None, prev_index, false);
                } else {
                    self.select_best();
                }
                ManagerOutcome::None
            }
            KeyCode::Char('u') | KeyCode::Char('U') if ctrl => {
                self.query.clear();
                self.search_active = false;
                let section = self.section;
                let prev_index = self.selected[section.index()];
                self.recover_selection(section, None, prev_index, false);
                ManagerOutcome::None
            }
            KeyCode::Char(ch) if !ctrl && !alt => {
                self.query.push(ch);
                self.select_best();
                ManagerOutcome::None
            }
            _ => ManagerOutcome::None,
        }
    }

    fn handle_normal_key(&mut self, key: &KeyEvent) -> ManagerOutcome {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return ManagerOutcome::None;
        }
        match key.code {
            KeyCode::Esc => {
                if self.query.is_empty() {
                    return ManagerOutcome::Command(ManagerCommand::CloseManager);
                }
                self.query.clear();
                let section = self.section;
                let prev_index = self.selected[section.index()];
                self.recover_selection(section, None, prev_index, false);
                ManagerOutcome::None
            }
            KeyCode::Char('/') => {
                self.search_active = true;
                self.notice = None;
                ManagerOutcome::None
            }
            KeyCode::Tab => {
                self.switch_section(self.section.next());
                ManagerOutcome::None
            }
            KeyCode::BackTab => {
                self.switch_section(self.section.prev());
                ManagerOutcome::None
            }
            KeyCode::Left => {
                self.switch_section(self.section.prev());
                ManagerOutcome::None
            }
            KeyCode::Right => {
                self.switch_section(self.section.next());
                ManagerOutcome::None
            }
            KeyCode::Up => {
                self.move_selection(-1);
                ManagerOutcome::None
            }
            KeyCode::Down => {
                self.move_selection(1);
                ManagerOutcome::None
            }
            KeyCode::Home => {
                self.select_index(0);
                ManagerOutcome::None
            }
            KeyCode::End => {
                let count = self.filtered_count(self.section);
                self.select_index(count.saturating_sub(1));
                ManagerOutcome::None
            }
            KeyCode::PageUp => {
                self.move_selection(-5);
                ManagerOutcome::None
            }
            KeyCode::PageDown => {
                self.move_selection(5);
                ManagerOutcome::None
            }
            KeyCode::Enter => self.activate_selected(),
            KeyCode::Char('n') => self.start_create(),
            KeyCode::Char('r') => self.start_rename(),
            KeyCode::Char('x') => self.start_close_confirm(),
            KeyCode::Char('s') if self.section == ManagerSection::Panes => {
                if let Some(pane) = self.context_visible_pane() {
                    let target = pane.id.clone();
                    ManagerOutcome::Command(ManagerCommand::SplitPane {
                        target,
                        direction: Direction::Right,
                    })
                } else {
                    self.missing_pane_notice();
                    ManagerOutcome::None
                }
            }
            KeyCode::Char('d') if self.section == ManagerSection::Panes => {
                if let Some(pane) = self.context_visible_pane() {
                    let target = pane.id.clone();
                    ManagerOutcome::Command(ManagerCommand::SplitPane {
                        target,
                        direction: Direction::Down,
                    })
                } else {
                    self.missing_pane_notice();
                    ManagerOutcome::None
                }
            }
            KeyCode::Char('z') if self.section == ManagerSection::Panes => {
                if let Some(pane) = self.selected_pane().or_else(|| self.context_visible_pane()) {
                    let target = pane.id.clone();
                    ManagerOutcome::Command(ManagerCommand::ZoomPane { target, mode: None })
                } else {
                    self.missing_pane_notice();
                    ManagerOutcome::None
                }
            }
            KeyCode::Char('+') | KeyCode::Char('=') if self.section == ManagerSection::Panes => {
                if let Some(pane) = self.selected_pane().or_else(|| self.context_visible_pane()) {
                    let target = pane.id.clone();
                    ManagerOutcome::Command(ManagerCommand::ResizePane { target, grow: true })
                } else {
                    self.missing_pane_notice();
                    ManagerOutcome::None
                }
            }
            KeyCode::Char('-') if self.section == ManagerSection::Panes => {
                if let Some(pane) = self.selected_pane().or_else(|| self.context_visible_pane()) {
                    let target = pane.id.clone();
                    ManagerOutcome::Command(ManagerCommand::ResizePane {
                        target,
                        grow: false,
                    })
                } else {
                    self.missing_pane_notice();
                    ManagerOutcome::None
                }
            }
            KeyCode::Char('[') if self.section == ManagerSection::Windows => {
                self.reorder_selected_window(false)
            }
            KeyCode::Char(']') if self.section == ManagerSection::Windows => {
                self.reorder_selected_window(true)
            }
            _ => ManagerOutcome::None,
        }
    }

    fn missing_pane_notice(&mut self) {
        self.notice = Some(Notice {
            kind: NoticeKind::Error,
            text: "No pane is available in the selected window".to_owned(),
        });
    }

    fn activate_selected(&mut self) -> ManagerOutcome {
        match self.section {
            ManagerSection::Sessions => {
                if let Some(session) = self.selected_session() {
                    ManagerOutcome::Command(ManagerCommand::SwitchSession {
                        target: session.id.clone(),
                    })
                } else {
                    ManagerOutcome::None
                }
            }
            ManagerSection::Windows => {
                let Some(session) = self.context_session() else {
                    return ManagerOutcome::None;
                };
                let Some(window) = self.selected_window() else {
                    return ManagerOutcome::None;
                };
                ManagerOutcome::Command(ManagerCommand::SelectWindow {
                    session: session.id.clone(),
                    window: window.id.clone(),
                })
            }
            ManagerSection::Panes => {
                let Some(session) = self.context_session() else {
                    return ManagerOutcome::None;
                };
                let Some(window) = self.context_window() else {
                    return ManagerOutcome::None;
                };
                let Some(pane) = self.selected_pane() else {
                    return ManagerOutcome::None;
                };
                ManagerOutcome::Command(ManagerCommand::FocusPane {
                    session: session.id.clone(),
                    window: window.id.clone(),
                    target: pane.id.clone(),
                })
            }
            ManagerSection::Actions => {
                let Some(action) = self.selected_action() else {
                    return ManagerOutcome::None;
                };
                let id = action.id;
                self.run_action(id)
            }
        }
    }

    fn selected_session(&self) -> Option<&ManagerSession> {
        let list = self.filtered_sessions();
        list.get(self.selected[0].min(list.len().saturating_sub(1)))
            .copied()
    }

    fn selected_window(&self) -> Option<&ManagerWindow> {
        let list = self.filtered_windows();
        list.get(self.selected[1].min(list.len().saturating_sub(1)))
            .copied()
    }

    fn selected_pane(&self) -> Option<&ManagerPane> {
        let list = self.filtered_panes();
        list.get(self.selected[2].min(list.len().saturating_sub(1)))
            .copied()
    }

    fn selected_action(&self) -> Option<&'static ActionSpec> {
        let list = self.filtered_actions();
        list.get(self.selected[3].min(list.len().saturating_sub(1)))
            .copied()
    }

    fn start_create(&mut self) -> ManagerOutcome {
        match self.section {
            ManagerSection::Sessions => {
                self.prompt = Some(Prompt {
                    kind: PromptKind::NewSession,
                    label: "New session name".to_owned(),
                    input: TextInput::new(""),
                });
            }
            ManagerSection::Windows => {
                let Some(session) = self.context_session() else {
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: "No session is selected".to_owned(),
                    });
                    return ManagerOutcome::None;
                };
                let session_id = session.id.clone();
                self.prompt = Some(Prompt {
                    kind: PromptKind::NewWindow {
                        session: session_id,
                    },
                    label: "New window name (empty for shell)".to_owned(),
                    input: TextInput::new(""),
                });
            }
            ManagerSection::Panes => {
                if let Some(pane) = self.context_visible_pane() {
                    let target = pane.id.clone();
                    return ManagerOutcome::Command(ManagerCommand::SplitPane {
                        target,
                        direction: Direction::Right,
                    });
                }
                self.missing_pane_notice();
            }
            ManagerSection::Actions => {}
        }
        ManagerOutcome::None
    }

    fn start_rename(&mut self) -> ManagerOutcome {
        match self.section {
            ManagerSection::Sessions => {
                let Some(session) = self.selected_session() else {
                    return ManagerOutcome::None;
                };
                let target = session.id.clone();
                let name = session.name.clone();
                self.prompt = Some(Prompt {
                    kind: PromptKind::RenameSession { target },
                    label: format!("Rename session '{name}'"),
                    input: TextInput::new(name),
                });
            }
            ManagerSection::Windows => {
                let Some(window) = self.selected_window() else {
                    return ManagerOutcome::None;
                };
                let target = window.id.clone();
                let name = window.name.clone();
                self.prompt = Some(Prompt {
                    kind: PromptKind::RenameWindow { target },
                    label: format!("Rename window '{name}'"),
                    input: TextInput::new(name),
                });
            }
            ManagerSection::Panes | ManagerSection::Actions => {}
        }
        ManagerOutcome::None
    }

    fn start_close_confirm(&mut self) -> ManagerOutcome {
        match self.section {
            ManagerSection::Sessions => {
                let Some(session) = self.selected_session() else {
                    return ManagerOutcome::None;
                };
                let target = session.id.clone();
                let name = session.name.clone();
                self.confirm = Some(Confirm {
                    kind: ConfirmKind::CloseSession { target },
                    message: format!("Close session '{name}' and all of its windows?"),
                });
            }
            ManagerSection::Windows => {
                let Some(window) = self.selected_window() else {
                    return ManagerOutcome::None;
                };
                let target = window.id.clone();
                let name = window.name.clone();
                self.confirm = Some(Confirm {
                    kind: ConfirmKind::CloseWindow { target },
                    message: format!("Close window {}: '{}' and its panes?", window.index, name),
                });
            }
            ManagerSection::Panes => {
                let Some(pane) = self.selected_pane().or_else(|| self.context_visible_pane())
                else {
                    return ManagerOutcome::None;
                };
                let target = pane.id.clone();
                let title = pane.title.clone();
                let index = pane.index;
                self.confirm = Some(Confirm {
                    kind: ConfirmKind::ClosePane { target },
                    message: format!("Close pane {index} '{title}'?"),
                });
            }
            ManagerSection::Actions => {}
        }
        ManagerOutcome::None
    }

    fn reorder_selected_window(&mut self, down: bool) -> ManagerOutcome {
        let Some(session) = self.context_session() else {
            return ManagerOutcome::None;
        };
        let session_id = session.id.clone();
        let Some(window) = self.selected_window() else {
            return ManagerOutcome::None;
        };
        let window_id = window.id.clone();
        let Some(session) = self.sessions.iter().find(|item| item.id == session_id) else {
            return ManagerOutcome::None;
        };
        let position = session.windows.iter().position(|item| item.id == window_id);
        let Some(position) = position else {
            return ManagerOutcome::None;
        };
        if down {
            let Some(next) = session.windows.get(position + 1) else {
                return ManagerOutcome::None;
            };
            ManagerOutcome::Command(ManagerCommand::ReorderWindowAfter {
                target: window_id,
                after: next.id.clone(),
            })
        } else {
            if position == 0 {
                return ManagerOutcome::None;
            }
            let Some(previous) = session.windows.get(position - 1) else {
                return ManagerOutcome::None;
            };
            ManagerOutcome::Command(ManagerCommand::ReorderWindowBefore {
                target: window_id,
                before: previous.id.clone(),
            })
        }
    }

    fn run_action(&mut self, id: &str) -> ManagerOutcome {
        match id {
            "new-session" => {
                self.prompt = Some(Prompt {
                    kind: PromptKind::NewSession,
                    label: "New session name".to_owned(),
                    input: TextInput::new(""),
                });
                ManagerOutcome::None
            }
            "new-window" => {
                let Some(session) = self.context_session() else {
                    self.notice = Some(Notice {
                        kind: NoticeKind::Error,
                        text: "No session is selected".to_owned(),
                    });
                    return ManagerOutcome::None;
                };
                let session = session.id.clone();
                self.prompt = Some(Prompt {
                    kind: PromptKind::NewWindow { session },
                    label: "New window name (empty for shell)".to_owned(),
                    input: TextInput::new(""),
                });
                ManagerOutcome::None
            }
            "split-right" | "split-down" => {
                let Some(pane) = self.context_visible_pane() else {
                    self.missing_pane_notice();
                    return ManagerOutcome::None;
                };
                let target = pane.id.clone();
                let direction = if id == "split-right" {
                    Direction::Right
                } else {
                    Direction::Down
                };
                ManagerOutcome::Command(ManagerCommand::SplitPane { target, direction })
            }
            "focus-next" => {
                let target = self.context_visible_pane().map(|pane| pane.id.clone());
                ManagerOutcome::Command(ManagerCommand::FocusRelative {
                    target,
                    direction: FocusDirection::Next,
                })
            }
            "zoom-toggle" => {
                let Some(pane) = self.context_visible_pane() else {
                    self.missing_pane_notice();
                    return ManagerOutcome::None;
                };
                ManagerOutcome::Command(ManagerCommand::ZoomPane {
                    target: pane.id.clone(),
                    mode: None,
                })
            }
            "rename-session" => {
                let Some(session) = self.context_session() else {
                    return ManagerOutcome::None;
                };
                let target = session.id.clone();
                let name = session.name.clone();
                self.prompt = Some(Prompt {
                    kind: PromptKind::RenameSession { target },
                    label: format!("Rename session '{name}'"),
                    input: TextInput::new(name),
                });
                ManagerOutcome::None
            }
            "close-pane" => {
                let Some(pane) = self.context_visible_pane() else {
                    self.missing_pane_notice();
                    return ManagerOutcome::None;
                };
                let target = pane.id.clone();
                let title = pane.title.clone();
                let index = pane.index;
                self.confirm = Some(Confirm {
                    kind: ConfirmKind::ClosePane { target },
                    message: format!("Close pane {index} '{title}'?"),
                });
                ManagerOutcome::None
            }
            "refresh" => ManagerOutcome::Command(ManagerCommand::Refresh),
            "close-manager" => ManagerOutcome::Command(ManagerCommand::CloseManager),
            _ => ManagerOutcome::None,
        }
    }

    fn switch_section(&mut self, next: ManagerSection) {
        self.section = next;
        self.query.clear();
        self.search_active = false;
        self.stabilize_all();
    }

    fn move_selection(&mut self, delta: i32) {
        let count = self.filtered_count(self.section);
        if count == 0 {
            self.selected[self.section.index()] = 0;
            self.selected_ids[self.section.index()] = None;
            return;
        }
        let current = self.selected[self.section.index()].min(count - 1) as i32;
        let next = (current + delta).clamp(0, count as i32 - 1) as usize;
        self.select_index(next);
    }

    fn select_index(&mut self, index: usize) {
        let section = self.section;
        let ids = self.item_ids(section);
        if ids.is_empty() {
            self.selected[section.index()] = 0;
            self.selected_ids[section.index()] = None;
            return;
        }
        let index = index.min(ids.len() - 1);
        self.selected[section.index()] = index;
        self.selected_ids[section.index()] = Some(ids[index].clone());
    }

    fn stabilize_all(&mut self) {
        let previous_ids = self.selected_ids.clone();
        let previous_selected = self.selected;
        for section in ManagerSection::ALL {
            let index = section.index();
            self.recover_selection(
                section,
                previous_ids[index].clone(),
                previous_selected[index],
                false,
            );
        }
    }

    fn recover_selection(
        &mut self,
        section: ManagerSection,
        previous_id: Option<String>,
        previous_index: usize,
        prefer_current: bool,
    ) {
        let ids = self.item_ids(section);
        let index = section.index();
        if ids.is_empty() {
            self.selected[index] = 0;
            self.selected_ids[index] = None;
            return;
        }
        let preferred = self.preferred_id(section);
        if prefer_current
            && let Some(id) = preferred.as_deref()
            && let Some(position) = ids.iter().position(|item| item == id)
        {
            self.selected[index] = position;
            self.selected_ids[index] = Some(id.to_owned());
            return;
        }
        if let Some(id) = previous_id
            && let Some(position) = ids.iter().position(|item| item == &id)
        {
            self.selected[index] = position;
            self.selected_ids[index] = Some(id);
            return;
        }
        if let Some(id) = preferred
            && let Some(position) = ids.iter().position(|item| item == &id)
        {
            self.selected[index] = position;
            self.selected_ids[index] = Some(id);
            return;
        }
        let position = previous_index.min(ids.len() - 1);
        self.selected[index] = position;
        self.selected_ids[index] = Some(ids[position].clone());
    }

    fn preferred_id(&self, section: ManagerSection) -> Option<String> {
        match section {
            ManagerSection::Sessions => {
                if let Some(id) = self.current_session_id.as_deref()
                    && self.sessions.iter().any(|session| session.id == id)
                {
                    return Some(id.to_owned());
                }
                self.sessions
                    .iter()
                    .find(|session| session.active)
                    .map(|session| session.id.clone())
            }
            ManagerSection::Windows => self
                .context_session()
                .and_then(|session| session.windows.iter().find(|window| window.active))
                .map(|window| window.id.clone()),
            ManagerSection::Panes => self
                .context_window()
                .and_then(|window| window.panes.iter().find(|pane| pane.active))
                .map(|pane| pane.id.clone()),
            ManagerSection::Actions => Some("new-session".to_owned()),
        }
    }

    fn item_ids(&self, section: ManagerSection) -> Vec<String> {
        match section {
            ManagerSection::Sessions => self
                .filtered_sessions()
                .into_iter()
                .map(|session| session.id.clone())
                .collect(),
            ManagerSection::Windows => self
                .filtered_windows()
                .into_iter()
                .map(|window| window.id.clone())
                .collect(),
            ManagerSection::Panes => self
                .filtered_panes()
                .into_iter()
                .map(|pane| pane.id.clone())
                .collect(),
            ManagerSection::Actions => self
                .filtered_actions()
                .into_iter()
                .map(|action| action.id.to_owned())
                .collect(),
        }
    }

    fn session_score(&self, session: &ManagerSession) -> Option<i64> {
        let mut fields: Vec<(&str, i64)> =
            vec![(session.name.as_str(), 100), (session.id.as_str(), 30)];
        if let Some(group) = &session.group {
            fields.push((group.as_str(), 40));
        }
        if session.attached_clients > 0 {
            fields.push(("attached", 10));
        }
        query_score(&self.query, &fields)
    }

    fn window_score(&self, window: &ManagerWindow) -> Option<i64> {
        let index = window.index.to_string();
        let mut fields: Vec<(&str, i64)> = vec![
            (window.name.as_str(), 100),
            (window.id.as_str(), 30),
            (index.as_str(), 40),
        ];
        if window.active {
            fields.push(("active", 15));
        }
        if window.zoomed {
            fields.push(("zoom", 15));
        }
        query_score(&self.query, &fields)
    }

    fn pane_score(&self, pane: &ManagerPane) -> Option<i64> {
        let index = pane.index.to_string();
        let state = pane.activity.state.label();
        let mut fields: Vec<(&str, i64)> = vec![
            (pane.title.as_str(), 100),
            (pane.id.as_str(), 30),
            (index.as_str(), 30),
            (state, 20),
        ];
        if let Some(value) = pane.activity.process.as_deref() {
            fields.push((value, 50));
        }
        if let Some(value) = pane.activity.foreground.as_deref() {
            fields.push((value, 80));
        }
        if let Some(value) = pane.activity.agent.as_deref() {
            fields.push((value, 90));
        }
        if let Some(value) = pane.command.as_deref() {
            fields.push((value, 60));
        }
        if let Some(value) = pane.cwd.as_deref() {
            fields.push((value, 40));
        }
        if pane.marked {
            fields.push(("marked", 10));
        }
        if pane.zoomed {
            fields.push(("zoom", 10));
        }
        if pane.hidden {
            fields.push(("hidden", 10));
        }
        query_score(&self.query, &fields)
    }

    fn select_best(&mut self) {
        let section = self.section;
        let ids = self.item_ids(section);
        if let Some(first) = ids.first() {
            self.selected[section.index()] = 0;
            self.selected_ids[section.index()] = Some(first.clone());
        } else {
            self.selected[section.index()] = 0;
            self.selected_ids[section.index()] = None;
        }
    }
}

fn strip_controls(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch == '\n' || ch == '\r' || ch == '\t' {
                ' '
            } else {
                ch
            }
        })
        .filter(|ch| !ch.is_control())
        .collect()
}

/// Returns a relevance score when `query` is a case-insensitive subsequence of a field.
fn fuzzy_score(query: &str, field: &str) -> Option<i64> {
    let needle: Vec<char> = query
        .trim()
        .to_lowercase()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    if needle.is_empty() {
        return Some(0);
    }
    let hay: Vec<char> = field.to_lowercase().chars().collect();
    if hay.is_empty() {
        return None;
    }
    let mut score = 0i64;
    let mut position = 0usize;
    let mut first_match = None;
    let mut previous_match = None;
    for needle_char in needle {
        let mut found = None;
        let mut index = position;
        while index < hay.len() {
            if hay[index] == needle_char {
                found = Some(index);
                break;
            }
            index += 1;
        }
        let index = found?;
        if first_match.is_none() {
            first_match = Some(index);
        }
        score += 10;
        if index == 0 {
            score += 30;
        }
        if previous_match.is_some_and(|previous: usize| previous + 1 == index) {
            score += 20;
        } else if index == 0
            || !hay
                .get(index.saturating_sub(1))
                .is_some_and(|ch| ch.is_alphanumeric())
        {
            score += 12;
        }
        previous_match = Some(index);
        position = index + 1;
    }
    if let Some(first) = first_match {
        score -= i64::try_from(first).unwrap_or(0) * 2;
    }
    Some(score)
}

fn query_score(query: &str, fields: &[(&str, i64)]) -> Option<i64> {
    if query.trim().is_empty() {
        return Some(0);
    }
    fields
        .iter()
        .filter_map(|(field, weight)| fuzzy_score(query, field).map(|score| score + *weight))
        .max()
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::{ActivityState, ProcessActivity};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn key_mod(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    fn pane(id: &str, index: u32, title: &str, active: bool, state: ActivityState) -> ManagerPane {
        ManagerPane {
            id: id.to_owned(),
            index,
            title: title.to_owned(),
            active,
            zoomed: false,
            hidden: false,
            marked: false,
            command: None,
            cwd: None,
            pid: Some(1000 + index),
            width: 80,
            height: 23,
            activity: ProcessActivity {
                state,
                process: Some("sh".to_owned()),
                foreground: if state == ActivityState::Running {
                    Some("sleep".to_owned())
                } else {
                    None
                },
                agent: None,
                exit_code: None,
            },
        }
    }

    fn sample_state() -> Vec<ManagerSession> {
        vec![
            ManagerSession {
                id: "s1".to_owned(),
                name: "development".to_owned(),
                active: true,
                group: Some("work".to_owned()),
                attached_clients: 1,
                windows: vec![
                    ManagerWindow {
                        id: "w1".to_owned(),
                        index: 1,
                        name: "editor".to_owned(),
                        active: true,
                        zoomed: false,
                        panes: vec![
                            pane("p1", 1, "editor", true, ActivityState::Running),
                            pane("p2", 2, "tests", false, ActivityState::Idle),
                        ],
                    },
                    ManagerWindow {
                        id: "w2".to_owned(),
                        index: 2,
                        name: "logs".to_owned(),
                        active: false,
                        zoomed: false,
                        panes: vec![pane("p3", 1, "logs", true, ActivityState::Idle)],
                    },
                ],
            },
            ManagerSession {
                id: "s2".to_owned(),
                name: "production".to_owned(),
                active: false,
                group: None,
                attached_clients: 0,
                windows: vec![ManagerWindow {
                    id: "w3".to_owned(),
                    index: 1,
                    name: "shell".to_owned(),
                    active: true,
                    zoomed: false,
                    panes: vec![pane("p4", 1, "shell", true, ActivityState::Idle)],
                }],
            },
        ]
    }

    fn open_manager() -> Manager {
        let mut manager = Manager::new();
        manager.set_context(Some("s1".to_owned()), Some("p1".to_owned()));
        manager.set_state(sample_state());
        manager.open();
        manager
    }

    #[test]
    fn open_close_resets_transient_state_without_leaking() {
        let mut manager = open_manager();
        assert!(manager.is_open());
        assert_eq!(manager.section(), ManagerSection::Sessions);
        manager.handle_key(&key(KeyCode::Char('/')));
        manager.handle_key(&key(KeyCode::Char('p')));
        manager.handle_key(&key(KeyCode::Esc));
        manager.handle_key(&key(KeyCode::Char('n')));
        assert!(manager.prompt().is_some());
        manager.close();
        assert!(!manager.is_open());
        assert!(manager.prompt().is_none());
        assert!(manager.notice().is_none());
        assert_eq!(manager.query(), "");
        manager.open();
        assert_eq!(manager.section(), ManagerSection::Sessions);
        assert_eq!(manager.mode(), InteractionMode::Manager);
        assert!(manager.query().is_empty());
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 0);
    }

    #[test]
    fn navigation_clamps_and_never_leaves_invalid_indices() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Up));
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 0);
        manager.handle_key(&key(KeyCode::Down));
        manager.handle_key(&key(KeyCode::Down));
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 1);
        manager.handle_key(&key(KeyCode::Home));
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 0);
        manager.handle_key(&key(KeyCode::End));
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 1);
        manager.handle_key(&key(KeyCode::Home));
        manager.handle_key(&key(KeyCode::Tab));
        assert_eq!(manager.section(), ManagerSection::Windows);
        assert_eq!(manager.selected_index(ManagerSection::Windows), 0);
        manager.handle_key(&key(KeyCode::Tab));
        assert_eq!(manager.section(), ManagerSection::Panes);
        manager.handle_key(&key(KeyCode::Down));
        assert_eq!(manager.selected_index(ManagerSection::Panes), 1);
        manager.handle_key(&key(KeyCode::BackTab));
        assert_eq!(manager.section(), ManagerSection::Windows);
    }

    #[test]
    fn empty_lists_are_safe_for_navigation_and_actions() {
        let mut manager = Manager::new();
        manager.set_context(None, None);
        manager.set_state(Vec::new());
        manager.open();
        for code in [
            KeyCode::Up,
            KeyCode::Down,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::Enter,
            KeyCode::Char('x'),
            KeyCode::Char('r'),
            KeyCode::Char('n'),
            KeyCode::Tab,
            KeyCode::Tab,
            KeyCode::Enter,
            KeyCode::Char('x'),
            KeyCode::Char('s'),
            KeyCode::Char('z'),
        ] {
            let outcome = manager.handle_key(&key(code));
            assert!(!matches!(
                outcome,
                ManagerOutcome::Command(ManagerCommand::ClosePane { .. })
            ));
        }
        assert!(manager.filtered_sessions().is_empty());
        assert_eq!(manager.filtered_count(ManagerSection::Sessions), 0);
    }

    #[test]
    fn search_filters_case_insensitively_and_recovers_selection() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Char('/')));
        assert_eq!(manager.mode(), InteractionMode::Search);
        manager.handle_key(&key(KeyCode::Char('P')));
        manager.handle_key(&key(KeyCode::Char('R')));
        let sessions = manager.filtered_sessions();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].name, "production");
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 0);
        manager.handle_key(&key(KeyCode::Backspace));
        manager.handle_key(&key(KeyCode::Backspace));
        assert_eq!(manager.filtered_sessions().len(), 2);
        manager.handle_key(&key(KeyCode::Esc));
        assert_eq!(manager.mode(), InteractionMode::Manager);
        assert_eq!(manager.query(), "");
    }

    #[test]
    fn search_handles_unicode_special_characters_and_empty_results() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Char('/')));
        manager.handle_key(&key(KeyCode::Char('界')));
        assert!(manager.filtered_sessions().is_empty());
        assert_eq!(manager.filtered_count(ManagerSection::Sessions), 0);
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 0);
        manager.handle_key(&key(KeyCode::Up));
        manager.handle_key(&key(KeyCode::Down));
        manager.handle_key(&key(KeyCode::Esc));
        assert!(manager.filtered_sessions().len() == 2);
        manager.handle_key(&key(KeyCode::Char('/')));
        for ch in "spécial!?".chars() {
            manager.handle_key(&key(KeyCode::Char(ch)));
        }
        assert_eq!(manager.query(), "spécial!?");
        assert!(manager.filtered_sessions().is_empty());
        manager.handle_key(&key(KeyCode::Esc));
        manager.handle_key(&key(KeyCode::Esc));
        assert_eq!(
            manager.handle_key(&key(KeyCode::Esc)),
            ManagerOutcome::Command(ManagerCommand::CloseManager)
        );
    }

    #[test]
    fn filtering_and_state_updates_preserve_or_recover_selection() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Down));
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 1);

        let mut updated = sample_state();
        updated.push(ManagerSession {
            id: "s3".to_owned(),
            name: "testing".to_owned(),
            active: false,
            group: None,
            attached_clients: 0,
            windows: Vec::new(),
        });
        manager.set_state(updated);
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 1);
        assert_eq!(
            manager.selected_session().map(|s| s.id.as_str()),
            Some("s2")
        );

        let mut removed = sample_state();
        removed.retain(|session| session.id != "s2");
        manager.set_state(removed);
        assert_eq!(manager.filtered_count(ManagerSection::Sessions), 1);
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 0);
        assert_eq!(
            manager.selected_session().map(|s| s.id.as_str()),
            Some("s1")
        );
    }

    #[test]
    fn prompt_editing_is_unicode_safe_and_validates_empty_names() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Char('n')));
        assert_eq!(manager.mode(), InteractionMode::Prompt);
        manager.handle_key(&key(KeyCode::Char('d')));
        manager.handle_key(&key(KeyCode::Char('e')));
        manager.handle_key(&key(KeyCode::Char('v')));
        manager.handle_key(&key(KeyCode::Left));
        manager.handle_key(&key(KeyCode::Char('界')));
        assert_eq!(
            manager.prompt().map(|p| p.input.value()),
            Some("de界v".to_owned())
        );
        manager.handle_key(&key(KeyCode::Backspace));
        manager.handle_key(&key(KeyCode::Delete));
        assert_eq!(
            manager.prompt().map(|p| p.input.value()),
            Some("de".to_owned())
        );
        manager.handle_key(&key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(
            manager.prompt().map(|p| p.input.value()),
            Some(String::new())
        );
        let outcome = manager.handle_key(&key(KeyCode::Enter));
        assert_eq!(outcome, ManagerOutcome::None);
        assert!(manager.prompt().is_some());
        assert_eq!(manager.notice().map(|n| n.kind), Some(NoticeKind::Error));
        manager.handle_key(&key(KeyCode::Esc));
        assert!(manager.prompt().is_none());

        manager.handle_key(&key(KeyCode::Char('n')));
        for ch in "new-session".chars() {
            manager.handle_key(&key(KeyCode::Char(ch)));
        }
        assert_eq!(
            manager.handle_key(&key(KeyCode::Enter)),
            ManagerOutcome::Command(ManagerCommand::NewSession {
                name: "new-session".to_owned()
            })
        );
    }

    #[test]
    fn rename_prompt_uses_existing_value_and_captures_target() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Char('r')));
        let prompt = manager.prompt().expect("prompt");
        assert_eq!(prompt.input.value(), "development");
        manager.handle_key(&key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        manager.handle_key(&key(KeyCode::Char('w')));
        manager.handle_key(&key(KeyCode::Char('o')));
        manager.handle_key(&key(KeyCode::Char('r')));
        manager.handle_key(&key(KeyCode::Char('k')));
        assert_eq!(
            manager.handle_key(&key(KeyCode::Enter)),
            ManagerOutcome::Command(ManagerCommand::RenameSession {
                target: "s1".to_owned(),
                name: "work".to_owned()
            })
        );
    }

    #[test]
    fn confirm_requires_explicit_yes_and_does_not_execute_on_repeat() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Char('x')));
        assert_eq!(manager.mode(), InteractionMode::Confirm);
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('n'))),
            ManagerOutcome::None
        );
        assert!(manager.confirm().is_none());

        manager.handle_key(&key(KeyCode::Char('x')));
        let repeated =
            KeyEvent::new_with_kind(KeyCode::Char('y'), KeyModifiers::NONE, KeyEventKind::Repeat);
        assert_eq!(manager.handle_key(&repeated), ManagerOutcome::None);
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('y'))),
            ManagerOutcome::Command(ManagerCommand::CloseSession {
                target: "s1".to_owned()
            })
        );
        assert!(manager.confirm().is_none());
    }

    #[test]
    fn repeated_action_key_events_are_ignored() {
        let mut manager = open_manager();
        let repeat =
            KeyEvent::new_with_kind(KeyCode::Char('n'), KeyModifiers::NONE, KeyEventKind::Repeat);
        manager.handle_key(&repeat);
        assert!(manager.prompt().is_none());
        let release = KeyEvent::new_with_kind(
            KeyCode::Char('n'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        );
        manager.handle_key(&release);
        assert!(manager.prompt().is_none());
    }

    #[test]
    fn windows_and_panes_actions_emit_shared_commands() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Tab));
        assert_eq!(manager.section(), ManagerSection::Windows);
        assert_eq!(
            manager.handle_key(&key(KeyCode::Enter)),
            ManagerOutcome::Command(ManagerCommand::SelectWindow {
                session: "s1".to_owned(),
                window: "w1".to_owned()
            })
        );
        manager.handle_key(&key(KeyCode::Char('n')));
        for ch in "deploy".chars() {
            manager.handle_key(&key(KeyCode::Char(ch)));
        }
        assert_eq!(
            manager.handle_key(&key(KeyCode::Enter)),
            ManagerOutcome::Command(ManagerCommand::NewWindow {
                session: "s1".to_owned(),
                name: Some("deploy".to_owned())
            })
        );
        manager.handle_key(&key(KeyCode::Tab));
        assert_eq!(manager.section(), ManagerSection::Panes);
        assert_eq!(
            manager.handle_key(&key(KeyCode::Enter)),
            ManagerOutcome::Command(ManagerCommand::FocusPane {
                session: "s1".to_owned(),
                window: "w1".to_owned(),
                target: "p1".to_owned()
            })
        );
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('s'))),
            ManagerOutcome::Command(ManagerCommand::SplitPane {
                target: "p1".to_owned(),
                direction: Direction::Right
            })
        );
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('d'))),
            ManagerOutcome::Command(ManagerCommand::SplitPane {
                target: "p1".to_owned(),
                direction: Direction::Down
            })
        );
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('z'))),
            ManagerOutcome::Command(ManagerCommand::ZoomPane {
                target: "p1".to_owned(),
                mode: None
            })
        );
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('+'))),
            ManagerOutcome::Command(ManagerCommand::ResizePane {
                target: "p1".to_owned(),
                grow: true
            })
        );
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('x'))),
            ManagerOutcome::None
        );
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('y'))),
            ManagerOutcome::Command(ManagerCommand::ClosePane {
                target: "p1".to_owned()
            })
        );
    }

    #[test]
    fn window_reordering_emits_neighbor_commands() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Tab));
        manager.handle_key(&key(KeyCode::Char(']')));
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char(']'))),
            ManagerOutcome::Command(ManagerCommand::ReorderWindowAfter {
                target: "w1".to_owned(),
                after: "w2".to_owned()
            })
        );
        manager.handle_key(&key(KeyCode::Down));
        assert_eq!(
            manager.handle_key(&key(KeyCode::Char('['))),
            ManagerOutcome::Command(ManagerCommand::ReorderWindowBefore {
                target: "w2".to_owned(),
                before: "w1".to_owned()
            })
        );
    }

    #[test]
    fn actions_section_executes_each_quick_action() {
        let mut manager = open_manager();
        for _ in 0..3 {
            manager.handle_key(&key(KeyCode::Tab));
        }
        assert_eq!(manager.section(), ManagerSection::Actions);
        assert_eq!(
            manager.filtered_count(ManagerSection::Actions),
            ACTIONS.len()
        );

        manager.handle_key(&key(KeyCode::Enter));
        assert!(manager.prompt().is_some());
        manager.handle_key(&key(KeyCode::Esc));

        manager.handle_key(&key(KeyCode::Char('/')));
        for ch in "zoom".chars() {
            manager.handle_key(&key(KeyCode::Char(ch)));
        }
        assert_eq!(
            manager.handle_key(&key(KeyCode::Enter)),
            ManagerOutcome::None
        );
        // Search applied; Enter on selection runs the filtered action.
        assert_eq!(
            manager.handle_key(&key(KeyCode::Enter)),
            ManagerOutcome::Command(ManagerCommand::ZoomPane {
                target: "p1".to_owned(),
                mode: None
            })
        );
    }

    #[test]
    fn actions_without_pane_show_feedback() {
        let mut manager = Manager::new();
        manager.set_context(None, None);
        manager.set_state(Vec::new());
        manager.open();
        manager.handle_key(&key(KeyCode::Tab));
        manager.handle_key(&key(KeyCode::Tab));
        assert_eq!(manager.section(), ManagerSection::Panes);
        manager.handle_key(&key(KeyCode::Char('s')));
        assert_eq!(manager.notice().map(|n| n.kind), Some(NoticeKind::Error));
    }

    #[test]
    fn external_context_changes_do_not_break_selection() {
        let mut manager = open_manager();
        manager.handle_key(&key(KeyCode::Down));
        manager.set_context(Some("s2".to_owned()), Some("p4".to_owned()));
        // Existing selection remains valid while it still exists.
        assert_eq!(
            manager.selected_session().map(|s| s.id.as_str()),
            Some("s2")
        );

        manager.set_state(Vec::new());
        assert_eq!(manager.selected_index(ManagerSection::Sessions), 0);
        assert!(manager.selected_session().is_none());
        assert_eq!(manager.mode(), InteractionMode::Manager);
    }

    #[test]
    fn paste_only_affects_active_search_or_prompt_input() {
        let mut manager = open_manager();
        manager.handle_paste("ignored in normal mode");
        assert!(manager.query().is_empty());
        assert_eq!(manager.mode(), InteractionMode::Manager);
        manager.handle_key(&key(KeyCode::Char('/')));
        manager.handle_paste("prod");
        assert_eq!(manager.query(), "prod");
        assert_eq!(
            manager.selected_session().map(|s| s.id.as_str()),
            Some("s2")
        );
        manager.handle_key(&key(KeyCode::Esc));
        manager.handle_key(&key(KeyCode::Char('n')));
        manager.handle_paste("pasted-name");
        assert_eq!(
            manager.prompt().map(|p| p.input.value()),
            Some("pasted-name".to_owned())
        );
        assert_eq!(manager.mode(), InteractionMode::Prompt);
    }

    #[test]
    fn seeded_model_stress_preserves_invariants() {
        use crate::tui::canvas::text_width;
        use crate::tui::render::{render_plain, test_snapshot};
        let mut manager = open_manager();
        let mut state: u64 = 0x0bad_f00d_1234_5678;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u32
        };
        let snapshot = test_snapshot(Vec::new());
        for step in 0..500 {
            let action = next() % 22;
            match action {
                0 => {
                    manager.close();
                }
                1 => manager.open(),
                2 => {
                    manager.handle_key(&key(KeyCode::Tab));
                }
                3 => {
                    manager.handle_key(&key(KeyCode::BackTab));
                }
                4 | 5 => {
                    manager.handle_key(&key(KeyCode::Up));
                }
                6 | 7 => {
                    manager.handle_key(&key(KeyCode::Down));
                }
                8 => {
                    manager.handle_key(&key(KeyCode::Home));
                }
                9 => {
                    manager.handle_key(&key(KeyCode::End));
                }
                10 => {
                    manager.handle_key(&key(KeyCode::Char('/')));
                    let chars = ['a', 'e', 'z', '界', ' ', '!'];
                    for _ in 0..(next() % 4) {
                        let ch = chars[next() as usize % chars.len()];
                        manager.handle_key(&key(KeyCode::Char(ch)));
                    }
                }
                11 => {
                    manager.handle_key(&key(KeyCode::Backspace));
                }
                12 => {
                    manager.handle_key(&key(KeyCode::Char('n')));
                    for ch in "temp".chars() {
                        manager.handle_key(&key(KeyCode::Char(ch)));
                    }
                }
                13 => {
                    manager.handle_key(&key(KeyCode::Char('r')));
                }
                14 => {
                    manager.handle_key(&key(KeyCode::Char('x')));
                }
                15 => {
                    manager.handle_key(&key(KeyCode::Char('y')));
                }
                16 => {
                    manager.handle_key(&key(KeyCode::Esc));
                    manager.handle_key(&key(KeyCode::Esc));
                }
                _ => {
                    let mut data = sample_state();
                    match next() % 4 {
                        0 => {
                            if !data.is_empty() {
                                let remove = next() as usize % data.len();
                                data.remove(remove);
                            }
                        }
                        1 => {
                            if let Some(session) = data.first_mut()
                                && !session.windows.is_empty()
                            {
                                let remove = next() as usize % session.windows.len();
                                session.windows.remove(remove);
                            }
                        }
                        2 => {
                            if let Some(session) = data.first_mut()
                                && let Some(window) = session.windows.first_mut()
                                && !window.panes.is_empty()
                            {
                                let remove = next() as usize % window.panes.len();
                                window.panes.remove(remove);
                            }
                        }
                        _ => {
                            let index = next() % 7;
                            let id = format!("sx{index}");
                            data.push(ManagerSession {
                                id: id.clone(),
                                name: format!("extra-{index}-界"),
                                active: false,
                                group: None,
                                attached_clients: 0,
                                windows: Vec::new(),
                            });
                        }
                    }
                    manager.set_state(data);
                    let current = if next() % 2 == 0 { Some("s1") } else { None };
                    manager.set_context(current.map(str::to_owned), None);
                }
            }
            assert!(
                manager.is_open() || manager.mode() == InteractionMode::Normal,
                "step {step}: closed manager mode"
            );
            for section in ManagerSection::ALL {
                let count = manager.filtered_count(section);
                let index = manager.selected_index(section);
                if count == 0 {
                    assert_eq!(index, 0, "step {step}: empty section index");
                } else {
                    assert!(index < count, "step {step}: selection {index} >= {count}");
                }
            }
            let mut session_ids: Vec<String> = manager
                .sessions()
                .iter()
                .map(|session| session.id.clone())
                .collect();
            session_ids.sort();
            let before = session_ids.len();
            session_ids.dedup();
            assert_eq!(
                before,
                session_ids.len(),
                "step {step}: duplicate session ids"
            );
            let cols = 1 + (next() % 110) as u16;
            let rows = 1 + (next() % 38) as u16;
            let plain = render_plain(&snapshot, &manager, cols, rows, next() % 2 == 0);
            for line in plain.lines() {
                assert!(
                    text_width(line) <= usize::from(cols),
                    "step {step}: line overflow at {cols}x{rows}: '{line}'"
                );
            }
            assert!(
                plain.lines().count() <= usize::from(rows),
                "step {step}: too many lines at {cols}x{rows}"
            );
        }
    }

    #[test]
    fn line_width_helpers_and_text_input() {
        let mut input = TextInput::new("ab");
        input.left();
        input.insert("界");
        assert_eq!(input.value(), "a界b");
        assert_eq!(input.cursor(), 2);
        assert_eq!(input.cursor_column(), 3);
        input.home();
        input.right();
        input.delete();
        assert_eq!(input.value(), "ab");
        input.end();
        input.backspace();
        assert_eq!(input.value(), "a");
    }
}
