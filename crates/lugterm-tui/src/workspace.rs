//! Non-manager workspace interaction modes: the five public modes NORMAL,
//! LEADER, SCROLL, VISUAL, and SEARCH, plus transient prompts, confirmations,
//! selectors, command input, and the Help/Manager overlays.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use lugterm_layout::{Direction, FocusDirection, PaneSize};
use lugterm_protocol::{PaneHistory, PaneView, Snapshot};

use crate::keymap::{Keymap, PrefixAction, describe_key};
use crate::manager::{NoticeKind, TextInput};
use crate::text::{
    PaneDocument, SearchMatch, SearchOptions, SelectionType, TextCursor, TextPos, TextSelection,
    Viewport,
};

const FLASH_DURATION: Duration = Duration::from_millis(2400);

/// Public workspace keyboard interaction modes.
///
/// Prompts, confirmations, selectors, command input, and the Help/Manager
/// overlays are transient UI contexts layered over these five modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceMode {
    /// Ordinary input forwarded to the active PTY.
    Normal,
    /// Leader prefix pending; waiting for a workspace action.
    Leader,
    /// Scrollback browsing over the focused pane's terminal history.
    Scroll,
    /// Terminal text selection with a visible vi-style cursor.
    Visual,
    /// Terminal scrollback search (query editing or result navigation).
    Search,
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
    /// Enter a one-shot resize direction and amount.
    ResizePane {
        /// Pane/session target.
        target: String,
    },
    /// Swap the active pane with another pane target.
    SwapPane {
        /// Active pane/session target.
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

/// Pending `f`/`F` character-find operator in VISUAL mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingFind {
    /// Search forward when true, backward when false.
    pub forward: bool,
}

/// Last character find repeated by `;` and `,`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatFind {
    /// Target character.
    pub ch: char,
    /// Original search direction.
    pub forward: bool,
}

/// Scrollback browsing state for one pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScrollState {
    /// Pane id (`pN`).
    pub target: String,
    /// Pane title for hints.
    pub title: String,
    /// Whether the history snapshot is still loading.
    pub loading: bool,
    /// Absolute line at the visible viewport top.
    pub top_line: u64,
    /// Lines between the viewport top and the live bottom.
    pub offset_from_bottom: u64,
    /// Visible viewport dimensions.
    pub viewport: Viewport,
    /// Retained document rows.
    pub total_lines: usize,
    /// Retained scrollback rows before the live grid.
    pub scrollback_lines: usize,
    /// Document content revision synchronized into this state.
    pub revision: u64,
    /// Whether the viewport follows the live bottom.
    pub at_bottom: bool,
    /// Mode active before entering SCROLL.
    pub previous_mode: WorkspaceMode,
}

/// tmux-style terminal text selection state with a visible cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualState {
    /// Pane id (`pN`).
    pub target: String,
    /// Absolute/viewport cursor.
    pub cursor: TextCursor,
    /// Active selection (anchor, moving endpoint, and selection type).
    pub selection: Option<TextSelection>,
    /// Current selection granularity for the next selection start.
    pub selection_type: SelectionType,
    /// Absolute line shown at the top of the pane viewport.
    pub viewport_top_line: u64,
    /// Visible viewport dimensions.
    pub viewport: Viewport,
    /// Whether the history snapshot is still loading.
    pub loading: bool,
    /// Document revision synchronized into this state.
    pub revision: u64,
    /// Numeric motion repeat count being typed.
    pub count: u32,
    /// Pending `f`/`F` character target.
    pub pending_find: Option<PendingFind>,
    /// Last find repeated with `;`/`,`.
    pub last_find: Option<RepeatFind>,
}

/// Internal SEARCH phase (not an additional public mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchPhase {
    /// Editing the search query.
    Query,
    /// Navigating confirmed results while retaining scroll keys.
    Results,
}

/// Search traversal direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDirection {
    /// Search/navigate forward (older-to-newer in line order).
    Forward,
    /// Search/navigate backward.
    Backward,
}

/// Mode/context to restore when SEARCH exits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchOrigin {
    /// Entered from NORMAL.
    #[default]
    Normal,
    /// Entered from SCROLL; viewport changes from search navigation persist.
    Scroll,
    /// Entered from VISUAL; restore the visual viewport and selection untouched.
    Visual,
}

/// Confirmed last-search query for repeat searches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastSearch {
    /// Search needle.
    pub query: String,
    /// Options used when the search was confirmed.
    pub options: SearchOptions,
    /// Search direction.
    pub direction: SearchDirection,
}

/// Terminal scrollback search state (query editing or result navigation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchState {
    /// Pane id (`pN`).
    pub target: String,
    /// Pane title for hints.
    pub title: String,
    /// Whether the history snapshot is still loading.
    pub loading: bool,
    /// Internal query/results phase.
    pub phase: SearchPhase,
    /// Editable query input.
    pub input: TextInput,
    /// Matching options.
    pub options: SearchOptions,
    /// Direction for `n` and initial match selection.
    pub direction: SearchDirection,
    /// All matches in the current document/query.
    pub matches: Vec<SearchMatch>,
    /// Index into `matches` for the current active match.
    pub active_match: Option<usize>,
    /// Absolute line shown at the viewport top.
    pub viewport_top_line: u64,
    /// Visible viewport dimensions.
    pub viewport: Viewport,
    /// Document revision synchronized into this state.
    pub revision: u64,
    /// Context to restore on Esc.
    pub origin: SearchOrigin,
    /// Viewport to restore when returning to VISUAL.
    pub restore_viewport: Option<u64>,
    /// Status/error feedback shown in the search bar.
    pub message: Option<String>,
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
    /// Enter visual text selection.
    EnterVisual,
    /// Enter scrollback mode.
    EnterScroll,
    /// Enter terminal scrollback search.
    EnterSearch {
        /// Search traversal direction.
        direction: SearchDirection,
    },
    /// Open transient command input.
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
    /// Reload configuration from disk.
    ReloadConfig,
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
    /// Request authoritative structured history for a pane.
    LoadHistory {
        /// Pane target for the IPC request.
        target: String,
        /// Pane id used to match the response.
        pane_id: String,
    },
}

/// Per-pane persisted viewport/cursor memory used across mode transitions.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PaneViewMemory {
    /// Absolute viewport top; `None` follows the live bottom.
    pub top_line: Option<u64>,
    /// Last valid VISUAL cursor in this pane.
    pub cursor: Option<TextPos>,
}

#[derive(Debug, Clone, Default)]
struct SearchCache {
    revision: u64,
    query: String,
    options: SearchOptions,
    matches: Vec<SearchMatch>,
}

/// Workspace interaction state.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceUi {
    leader_pending: bool,
    selector: Option<Selector>,
    prompt: Option<WorkspacePrompt>,
    confirm: Option<WorkspaceConfirm>,
    command: Option<CommandState>,
    scroll: Option<ScrollState>,
    visual: Option<VisualState>,
    search: Option<SearchState>,
    last_search: Option<LastSearch>,
    documents: BTreeMap<String, PaneDocument>,
    pane_views: BTreeMap<String, PaneViewMemory>,
    requested_history: BTreeMap<String, u64>,
    search_cache: Option<SearchCache>,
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

    /// Current public workspace mode. Transient prompts, confirmations,
    /// selectors, command input, and overlays do not add new public modes.
    pub fn mode(&self) -> WorkspaceMode {
        if self.search.is_some() {
            WorkspaceMode::Search
        } else if self.visual.is_some() {
            WorkspaceMode::Visual
        } else if self.scroll.is_some() {
            WorkspaceMode::Scroll
        } else if self.leader_pending {
            WorkspaceMode::Leader
        } else {
            WorkspaceMode::Normal
        }
    }

    /// Whether a transient overlay/input context owns keyboard input.
    pub const fn has_transient_overlay(&self) -> bool {
        self.prompt.is_some()
            || self.confirm.is_some()
            || self.command.is_some()
            || self.selector.is_some()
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

    /// Active scroll state, if any.
    pub fn scroll(&self) -> Option<&ScrollState> {
        self.scroll.as_ref()
    }

    /// Active terminal search state, if any.
    pub fn search(&self) -> Option<&SearchState> {
        self.search.as_ref()
    }

    /// Shared authoritative document cache for a pane.
    pub fn document(&self, pane_id: &str) -> Option<&PaneDocument> {
        self.documents.get(pane_id)
    }

    /// Persisted viewport top for a pane when it is not following the live bottom.
    pub fn scrolled_top(&self, pane_id: &str) -> Option<u64> {
        if let Some(search) = &self.search
            && search.target == pane_id
        {
            return Some(search.viewport_top_line);
        }
        if let Some(visual) = &self.visual
            && visual.target == pane_id
        {
            return Some(visual.viewport_top_line);
        }
        if let Some(scroll) = &self.scroll
            && scroll.target == pane_id
        {
            return Some(scroll.top_line);
        }
        self.pane_views.get(pane_id).and_then(|view| view.top_line)
    }

    /// Whether the leader is waiting for a key.
    pub const fn leader_pending(&self) -> bool {
        self.leader_pending
    }

    /// Current transient message, if any.
    pub fn flash(&self) -> Option<&FlashMessage> {
        self.flash.as_ref()
    }

    /// Whether any modal workspace mode or transient overlay owns input.
    pub fn has_modal(&self) -> bool {
        self.has_transient_overlay()
            || self.scroll.is_some()
            || self.visual.is_some()
            || self.search.is_some()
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

    /// Handles one key while a workspace modal mode or transient overlay owns input.
    pub fn handle_modal_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
        _visible_rows: usize,
    ) -> WorkspaceOutcome {
        if key.kind == KeyEventKind::Release {
            return WorkspaceOutcome::None;
        }
        if self.prompt.is_some() {
            return self.handle_prompt_key(key, snapshot, now);
        }
        if self.confirm.is_some() {
            return self.handle_confirm_key(key, snapshot, now);
        }
        if self.command.is_some() {
            return self.handle_command_key(key, snapshot, now, _visible_rows);
        }
        if self.selector.is_some() {
            if key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
            {
                return WorkspaceOutcome::None;
            }
            return self.handle_selector_key(key, snapshot, now);
        }
        if self.search.is_some() {
            return self.handle_search_key(key, snapshot, now);
        }
        if self.visual.is_some() {
            return self.handle_visual_key(key, snapshot, now);
        }
        if self.scroll.is_some() {
            return self.handle_scroll_key(key, snapshot, now);
        }
        WorkspaceOutcome::None
    }

    /// Handles pasted text for workspace prompt/command/search query inputs.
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
        } else if let Some(search) = &mut self.search
            && search.phase == SearchPhase::Query
            && !search.loading
        {
            search.input.insert(&cleaned);
            self.refresh_search_matches(true);
        }
    }

    /// Updates state after an authoritative snapshot arrives.
    pub fn on_snapshot(&mut self, snapshot: &Snapshot, now: Instant) {
        let ids: Vec<String> = snapshot.panes.iter().map(|pane| pane.id.clone()).collect();
        self.documents.retain(|id, _| ids.contains(id));
        self.pane_views.retain(|id, _| ids.contains(id));
        self.requested_history.retain(|id, _| ids.contains(id));

        if self
            .scroll
            .as_ref()
            .is_some_and(|scroll| !ids.contains(&scroll.target))
        {
            self.scroll = None;
            self.show_flash(NoticeKind::Error, "Pane closed while in scroll mode", now);
        }
        if self
            .visual
            .as_ref()
            .is_some_and(|visual| !ids.contains(&visual.target))
        {
            self.visual = None;
            self.show_flash(
                NoticeKind::Error,
                "Pane closed during visual selection",
                now,
            );
        }
        if self
            .search
            .as_ref()
            .is_some_and(|search| !ids.contains(&search.target))
        {
            let origin = self.search.as_ref().map(|search| search.origin);
            self.search = None;
            if origin == Some(SearchOrigin::Visual) {
                self.visual = None;
            }
            if origin == Some(SearchOrigin::Scroll) {
                self.scroll = None;
            }
            self.show_flash(NoticeKind::Error, "Pane closed while searching", now);
        }

        if let Some(pane) = snapshot_pane_for(&self.scroll, snapshot) {
            let viewport = viewport_for_pane(pane);
            if let Some(scroll) = &mut self.scroll {
                scroll.viewport = viewport;
                if scroll.at_bottom {
                    scroll.top_line = pane.viewport_top_line;
                    scroll.offset_from_bottom = 0;
                } else if let Some(doc) = self.documents.get(&scroll.target) {
                    let top = doc.clamp_top(scroll.top_line, viewport.rows);
                    scroll.top_line = top;
                    scroll.offset_from_bottom = doc.max_top_line(viewport.rows).saturating_sub(top);
                    scroll.at_bottom = scroll.offset_from_bottom == 0;
                }
            }
        }
        if let Some(pane) = snapshot_pane_for(&self.visual, snapshot) {
            let viewport = viewport_for_pane(pane);
            if let Some(visual) = &mut self.visual {
                visual.viewport = viewport;
                if let Some(doc) = self.documents.get(&visual.target).cloned() {
                    if let Some(pos) = doc.normalize_pos(visual.cursor.pos()) {
                        visual.cursor.set(pos, true);
                    }
                    visual.selection = visual.selection.and_then(|mut selection| {
                        selection.anchor = doc.normalize_pos(selection.anchor)?;
                        selection.endpoint = doc.normalize_pos(selection.endpoint)?;
                        Some(selection)
                    });
                    visual.viewport_top_line =
                        doc.clamp_top(visual.viewport_top_line, viewport.rows);
                    self.ensure_visual_visible_with(&doc);
                } else if visual.loading {
                    visual.viewport_top_line = visual.viewport_top_line.max(pane.viewport_top_line);
                }
            }
        }
        if let Some(pane) = snapshot_pane_for(&self.search, snapshot) {
            let viewport = viewport_for_pane(pane);
            if let Some(search) = &mut self.search {
                search.viewport = viewport;
            }
        }
        if let Some(search) = &self.search
            && let Some(pane) = snapshot_pane_for(&self.search, snapshot)
            && search.target == pane.id
            && let Some(doc) = self.documents.get(&pane.id).cloned()
            && (search.phase == SearchPhase::Query || !search.loading)
        {
            let top = doc.clamp_top(search.viewport_top_line, search.viewport.rows);
            if let Some(state) = &mut self.search {
                state.viewport_top_line = top;
            }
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

    /// Returns history loads needed for active text modes or persisted scrolled panes.
    pub fn take_history_requests(&mut self, snapshot: &Snapshot) -> Vec<WorkspaceOutcome> {
        let mut requests = Vec::new();
        for pane in &snapshot.panes {
            let active_target = self.search.as_ref().is_some_and(|state| {
                state.target == pane.id && (state.loading || state.revision != pane.revision)
            }) || self.visual.as_ref().is_some_and(|state| {
                state.target == pane.id && (state.loading || state.revision != pane.revision)
            }) || self.scroll.as_ref().is_some_and(|state| {
                state.target == pane.id && (state.loading || state.revision != pane.revision)
            });
            let scrolled = self
                .pane_views
                .get(&pane.id)
                .is_some_and(|view| view.top_line.is_some())
                && self
                    .documents
                    .get(&pane.id)
                    .is_none_or(|doc| doc.revision != pane.revision);
            if !(active_target || scrolled) {
                continue;
            }
            if self
                .requested_history
                .get(&pane.id)
                .is_some_and(|revision| *revision == pane.revision)
            {
                continue;
            }
            self.requested_history
                .insert(pane.id.clone(), pane.revision);
            requests.push(WorkspaceOutcome::LoadHistory {
                target: pane_ref(&pane.id),
                pane_id: pane.id.clone(),
            });
        }
        requests
    }

    /// Applies an authoritative structured history response.
    pub fn apply_history(&mut self, history: PaneHistory) -> bool {
        let doc = PaneDocument::from_history(history);
        let pane_id = doc.pane_id.clone();
        let viewport = Viewport::new(doc.cols, doc.rows);
        self.requested_history.remove(&pane_id);
        self.documents.insert(pane_id.clone(), doc.clone());

        let mut changed = false;
        if let Some(scroll) = &mut self.scroll
            && scroll.target == pane_id
        {
            let max_top = doc.max_top_line(scroll.viewport.rows.max(viewport.rows));
            let top = if scroll.at_bottom {
                max_top
            } else {
                doc.clamp_top(scroll.top_line, scroll.viewport.rows.max(viewport.rows))
            };
            scroll.viewport = viewport;
            scroll.top_line = top;
            scroll.offset_from_bottom = max_top.saturating_sub(top);
            scroll.total_lines = doc.line_count();
            scroll.scrollback_lines = doc.scrollback_len;
            scroll.revision = doc.revision;
            scroll.loading = false;
            scroll.at_bottom = scroll.offset_from_bottom == 0;
            changed = true;
        }
        let saved_cursor = self.pane_views.get(&pane_id).and_then(|view| view.cursor);
        if let Some(visual) = &mut self.visual
            && visual.target == pane_id
        {
            visual.viewport = viewport;
            visual.revision = doc.revision;
            let was_loading = visual.loading;
            visual.loading = false;
            if was_loading {
                let initial = saved_cursor
                    .filter(|pos| doc.line(pos.line).is_some())
                    .and_then(|pos| doc.normalize_pos(pos))
                    .unwrap_or_else(|| doc.live_cursor_pos());
                visual.cursor.set(initial, true);
            } else if let Some(pos) = doc.normalize_pos(visual.cursor.pos()) {
                visual.cursor.set(pos, true);
            }
            visual.selection = visual.selection.and_then(|mut selection| {
                selection.anchor = doc.normalize_pos(selection.anchor)?;
                selection.endpoint = doc.normalize_pos(selection.endpoint)?;
                Some(selection)
            });
            if was_loading {
                visual.viewport_top_line =
                    doc.clamp_top(visual.viewport_top_line, visual.viewport.rows);
            }
            self.ensure_visual_visible_with(&doc);
            if let Some(visual) = &self.visual {
                self.pane_views.entry(pane_id.clone()).or_default().cursor =
                    Some(visual.cursor.pos());
            }
            changed = true;
        }
        if let Some(search) = &mut self.search
            && search.target == pane_id
        {
            search.viewport = viewport;
            search.revision = doc.revision;
            search.loading = false;
            search.viewport_top_line =
                doc.clamp_top(search.viewport_top_line, search.viewport.rows);
            changed = true;
            self.refresh_search_matches(true);
        } else if let Some(view) = self.pane_views.get_mut(&pane_id)
            && let Some(top) = view.top_line
        {
            let height = viewport.rows.max(1);
            view.top_line = Some(doc.clamp_top(top, height));
            changed = true;
        }
        if changed {
            self.clear_flash();
        }
        changed
    }

    /// Reports a failed history load for a pane.
    pub fn history_failed(
        &mut self,
        pane_id: &str,
        message: impl Into<String>,
        now: Instant,
    ) -> bool {
        self.requested_history.remove(pane_id);
        let mut matched = false;
        if self
            .scroll
            .as_ref()
            .is_some_and(|state| state.target == pane_id && state.loading)
        {
            self.scroll = None;
            matched = true;
        }
        if self
            .visual
            .as_ref()
            .is_some_and(|state| state.target == pane_id && state.loading)
        {
            self.visual = None;
            matched = true;
        }
        if self
            .search
            .as_ref()
            .is_some_and(|state| state.target == pane_id && state.loading)
        {
            let origin = self.search.as_ref().map(|search| search.origin);
            self.search = None;
            if origin == Some(SearchOrigin::Visual) {
                self.visual = None;
            }
            if origin == Some(SearchOrigin::Scroll) {
                self.scroll = None;
            }
            matched = true;
        }
        if matched {
            self.show_flash(NoticeKind::Error, message, now);
        }
        matched
    }

    /// Clears leader/modal state for a local overlay (Manager/Help).
    pub fn reset_for_overlay(&mut self) {
        self.leader_pending = false;
        self.selector = None;
        self.prompt = None;
        self.confirm = None;
        self.command = None;
        self.scroll = None;
        self.visual = None;
        self.search = None;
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
            PromptKind::ResizePane { target } => match parse_resize_prompt(trimmed, &target) {
                Ok(action) => action,
                Err(message) => {
                    self.prompt = Some(prompt);
                    self.show_flash(NoticeKind::Error, message, now);
                    return WorkspaceOutcome::None;
                }
            },
            PromptKind::SwapPane { target } => {
                if trimmed.is_empty() {
                    self.prompt = Some(prompt);
                    self.show_flash(NoticeKind::Error, "Swap target cannot be empty", now);
                    return WorkspaceOutcome::None;
                }
                WorkspaceAction::SwapPanes { target, with: raw }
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
        if self.visual.as_ref().is_some_and(|state| state.loading) {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                self.exit_visual();
            }
            return WorkspaceOutcome::None;
        }
        let Some(visual) = self.visual.clone() else {
            return WorkspaceOutcome::None;
        };
        let Some(doc) = self.documents.get(&visual.target).cloned() else {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                self.exit_visual();
            }
            return WorkspaceOutcome::None;
        };
        if let Some(pending) = visual.pending_find {
            if key.code == KeyCode::Esc {
                if let Some(state) = &mut self.visual {
                    state.pending_find = None;
                    state.count = 0;
                }
                return WorkspaceOutcome::None;
            }
            if let KeyCode::Char(ch) = key.code {
                let repeat = usize::try_from(visual.count.max(1)).unwrap_or(1);
                let found = doc.find_char(visual.cursor.pos(), ch, pending.forward, repeat);
                if let Some(state) = &mut self.visual {
                    state.pending_find = None;
                    state.count = 0;
                    if let Some(pos) = found {
                        state.cursor.set(pos, false);
                        if let Some(selection) = &mut state.selection {
                            selection.endpoint = pos;
                        }
                        state.last_find = Some(RepeatFind {
                            ch,
                            forward: pending.forward,
                        });
                    }
                }
                if found.is_some() {
                    self.ensure_visual_visible_with(&doc);
                    self.clear_flash();
                } else {
                    self.show_flash(
                        NoticeKind::Error,
                        format!("Character '{ch}' not found"),
                        now,
                    );
                }
            } else if let Some(state) = &mut self.visual {
                state.pending_find = None;
                state.count = 0;
            }
            return WorkspaceOutcome::None;
        }
        if let KeyCode::Char(ch @ '0'..='9') = key.code
            && !key
                .modifiers
                .contains(KeyModifiers::CONTROL | KeyModifiers::ALT)
            && (ch != '0' || visual.count > 0)
        {
            let digit = u32::from(ch) - u32::from('0');
            if let Some(state) = &mut self.visual {
                state.count = state
                    .count
                    .saturating_mul(10)
                    .saturating_add(digit)
                    .min(9999);
            }
            return WorkspaceOutcome::None;
        }
        let repeat = usize::try_from(visual.count.max(1)).unwrap_or(1);
        let preferred = visual
            .cursor
            .preferred_column
            .unwrap_or(visual.cursor.column);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl {
            let page = u64::from(visual.viewport.rows.max(1));
            let half = (page / 2).max(1);
            let delta = match key.code {
                KeyCode::Char('f') | KeyCode::PageDown => page.saturating_mul(repeat as u64),
                KeyCode::Char('b') | KeyCode::PageUp => page.saturating_mul(repeat as u64),
                KeyCode::Char('d') => half.saturating_mul(repeat as u64),
                KeyCode::Char('u') => half.saturating_mul(repeat as u64),
                _ => return WorkspaceOutcome::None,
            };
            let down = matches!(
                key.code,
                KeyCode::Char('f') | KeyCode::Char('d') | KeyCode::PageDown
            );
            let pos = if down {
                doc.move_down(visual.cursor.pos(), Some(preferred), delta as usize)
            } else {
                doc.move_up(visual.cursor.pos(), Some(preferred), delta as usize)
            };
            self.apply_visual_motion(&doc, pos, true, visual.count);
            self.ensure_visual_visible_with(&doc);
            self.clear_flash();
            return WorkspaceOutcome::None;
        }
        match key.code {
            KeyCode::Esc => {
                if self
                    .visual
                    .as_ref()
                    .is_some_and(|state| state.selection.is_some())
                {
                    if let Some(state) = &mut self.visual {
                        state.selection = None;
                        state.count = 0;
                        state.pending_find = None;
                    }
                    self.show_flash(NoticeKind::Info, "Selection cleared", now);
                } else {
                    self.exit_visual();
                    self.clear_flash();
                }
                return WorkspaceOutcome::None;
            }
            KeyCode::Char('q') => {
                self.exit_visual();
                self.clear_flash();
                return WorkspaceOutcome::None;
            }
            KeyCode::Char('/') => {
                return self.open_search(SearchDirection::Forward, snapshot, now);
            }
            KeyCode::Char('?') => {
                return self.open_search(SearchDirection::Backward, snapshot, now);
            }
            KeyCode::Char('c') => {
                if let Some(state) = &mut self.visual {
                    state.selection = None;
                    state.count = 0;
                }
                return WorkspaceOutcome::None;
            }
            KeyCode::Char(' ') => {
                if let Some(state) = &mut self.visual {
                    state.count = 0;
                    state.pending_find = None;
                    if state.selection.is_some() {
                        state.selection = None;
                    } else {
                        let cursor = state.cursor.pos();
                        state.selection = Some(TextSelection {
                            anchor: cursor,
                            endpoint: cursor,
                            kind: state.selection_type,
                        });
                    }
                }
                return WorkspaceOutcome::None;
            }
            KeyCode::Char('v') => {
                if let Some(state) = &mut self.visual {
                    state.selection_type = SelectionType::Character;
                    state.count = 0;
                    let cursor = state.cursor.pos();
                    match &mut state.selection {
                        Some(selection) => selection.kind = SelectionType::Character,
                        None => {
                            state.selection = Some(TextSelection {
                                anchor: cursor,
                                endpoint: cursor,
                                kind: SelectionType::Character,
                            });
                        }
                    }
                }
                return WorkspaceOutcome::None;
            }
            KeyCode::Char('V') => {
                if let Some(state) = &mut self.visual {
                    state.selection_type = SelectionType::Line;
                    state.count = 0;
                    let cursor = state.cursor.pos();
                    match &mut state.selection {
                        Some(selection) => selection.kind = SelectionType::Line,
                        None => {
                            state.selection = Some(TextSelection {
                                anchor: cursor,
                                endpoint: cursor,
                                kind: SelectionType::Line,
                            });
                        }
                    }
                }
                return WorkspaceOutcome::None;
            }
            KeyCode::Char('W') => {
                if let Some(state) = &mut self.visual {
                    state.selection_type = SelectionType::Word;
                    state.count = 0;
                    let cursor = state.cursor.pos();
                    match &mut state.selection {
                        Some(selection) => selection.kind = SelectionType::Word,
                        None => {
                            state.selection = Some(TextSelection {
                                anchor: cursor,
                                endpoint: cursor,
                                kind: SelectionType::Word,
                            });
                        }
                    }
                }
                return WorkspaceOutcome::None;
            }
            KeyCode::Tab => {
                if let Some(state) = &mut self.visual {
                    let next = match state.selection_type {
                        SelectionType::Character => SelectionType::Word,
                        SelectionType::Word => SelectionType::Line,
                        SelectionType::Line => SelectionType::Character,
                    };
                    state.selection_type = next;
                    if let Some(selection) = &mut state.selection {
                        selection.kind = next;
                    }
                    state.count = 0;
                }
                return WorkspaceOutcome::None;
            }
            KeyCode::Char('y') | KeyCode::Enter => {
                let Some(selection) = visual.selection else {
                    self.show_flash(
                        NoticeKind::Error,
                        "No selection to copy (Space/v starts selection)",
                        now,
                    );
                    return WorkspaceOutcome::None;
                };
                let Some(data) = doc.selection_text(&selection) else {
                    self.show_flash(NoticeKind::Error, "Nothing to copy", now);
                    return WorkspaceOutcome::None;
                };
                self.exit_visual();
                self.clear_flash();
                return WorkspaceOutcome::Action(WorkspaceAction::CopyToBuffer {
                    name: "copy".to_owned(),
                    data,
                });
            }
            _ => {}
        }
        if !matches!(key.code, KeyCode::Tab | KeyCode::Char('y') | KeyCode::Enter) {
            let find_target = match key.code {
                KeyCode::Char('f') => Some((true, true)),
                KeyCode::Char('F') => Some((false, true)),
                _ => None,
            };
            if let Some((forward, _)) = find_target {
                if let Some(state) = &mut self.visual {
                    state.pending_find = Some(PendingFind { forward });
                }
                return WorkspaceOutcome::None;
            }
        }
        let current = doc
            .normalize_pos(visual.cursor.pos())
            .unwrap_or(visual.cursor.pos());
        let mut next = current;
        let mut keep_preferred = false;
        let mut handled = true;
        match key.code {
            KeyCode::Char('h') | KeyCode::Left => next = doc.move_left(current),
            KeyCode::Char('l') | KeyCode::Right => next = doc.move_right(current),
            KeyCode::Char('j') | KeyCode::Down => {
                next = doc.move_down(current, Some(preferred), repeat);
                keep_preferred = true;
            }
            KeyCode::Char('k') | KeyCode::Up => {
                next = doc.move_up(current, Some(preferred), repeat);
                keep_preferred = true;
            }
            KeyCode::Char('0') => next = TextPos::new(current.line, 0),
            KeyCode::Char('$') => {
                next = TextPos::new(current.line, doc.max_cursor_column(current.line));
            }
            KeyCode::Char('w') => next = doc.next_word(current, repeat),
            KeyCode::Char('b') => next = doc.previous_word(current, repeat),
            KeyCode::Char('e') => next = doc.next_word_end(current, repeat),
            KeyCode::Char('g') | KeyCode::Home => {
                next = doc.clamp_preferred(doc.base_line, preferred);
                keep_preferred = true;
            }
            KeyCode::Char('G') | KeyCode::End => {
                next = doc.clamp_preferred(doc.last_line(), preferred);
                keep_preferred = true;
            }
            KeyCode::Char('H') => {
                let line = doc
                    .clamp_preferred(visual.viewport_top_line, preferred)
                    .line;
                next = doc.clamp_preferred(line, preferred);
                keep_preferred = true;
            }
            KeyCode::Char('M') => {
                let mid = visual
                    .viewport_top_line
                    .saturating_add(u64::from(visual.viewport.rows.max(1) / 2));
                let line = doc.clamp_preferred(mid, preferred).line;
                next = doc.clamp_preferred(line, preferred);
                keep_preferred = true;
            }
            KeyCode::Char('L') => {
                let bottom = visual
                    .viewport_top_line
                    .saturating_add(u64::from(visual.viewport.rows.max(1).saturating_sub(1)));
                let line = doc.clamp_preferred(bottom, preferred).line;
                next = doc.clamp_preferred(line, preferred);
                keep_preferred = true;
            }
            KeyCode::Char(';') => {
                if let Some(last) = visual.last_find {
                    if let Some(pos) = doc.find_char(current, last.ch, last.forward, repeat) {
                        next = pos;
                    } else {
                        self.show_flash(NoticeKind::Error, "Character not found", now);
                    }
                }
            }
            KeyCode::Char(',') => {
                if let Some(last) = visual.last_find {
                    if let Some(pos) = doc.find_char(current, last.ch, !last.forward, repeat) {
                        next = pos;
                    } else {
                        self.show_flash(NoticeKind::Error, "Character not found", now);
                    }
                }
            }
            _ => handled = false,
        }
        if handled {
            self.apply_visual_motion(&doc, next, keep_preferred, visual.count);
            self.ensure_visual_visible_with(&doc);
            self.clear_flash();
        }
        WorkspaceOutcome::None
    }

    fn apply_visual_motion(
        &mut self,
        _doc: &PaneDocument,
        next: TextPos,
        keep_preferred: bool,
        _previous_count: u32,
    ) {
        if let Some(state) = &mut self.visual {
            state.count = 0;
            state.pending_find = None;
            state.cursor.set(next, keep_preferred);
            if let Some(selection) = &mut state.selection {
                selection.endpoint = next;
            }
            let target = state.target.clone();
            self.pane_views.entry(target).or_default().cursor = Some(next);
        }
    }

    fn ensure_visual_visible_with(&mut self, doc: &PaneDocument) {
        if let Some(state) = &mut self.visual {
            let height = u64::from(state.viewport.rows.max(1));
            if state.cursor.line < state.viewport_top_line {
                state.viewport_top_line = state.cursor.line;
            } else if state.cursor.line >= state.viewport_top_line.saturating_add(height) {
                state.viewport_top_line =
                    state.cursor.line.saturating_add(1).saturating_sub(height);
            }
            state.viewport_top_line = doc.clamp_top(state.viewport_top_line, state.viewport.rows);
        }
    }

    fn exit_visual(&mut self) {
        if let Some(state) = self.visual.take() {
            let doc = self.documents.get(&state.target).cloned();
            let memory = self.pane_views.entry(state.target.clone()).or_default();
            memory.cursor = Some(state.cursor.pos());
            if let Some(doc) = doc {
                let max = doc.max_top_line(state.viewport.rows);
                memory.top_line = (state.viewport_top_line < max)
                    .then_some(doc.clamp_top(state.viewport_top_line, state.viewport.rows));
            }
        }
        self.clear_flash();
    }

    fn handle_scroll_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        if self.scroll.as_ref().is_some_and(|state| state.loading) {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                self.scroll = None;
                self.clear_flash();
            }
            return WorkspaceOutcome::None;
        }
        let Some(scroll) = self.scroll.clone() else {
            return WorkspaceOutcome::None;
        };
        let Some(doc) = self.documents.get(&scroll.target).cloned() else {
            return WorkspaceOutcome::None;
        };
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
            self.exit_scroll_to_normal(&doc, now);
            return WorkspaceOutcome::None;
        }
        if key.code == KeyCode::Char('v') {
            self.exit_scroll_to_normal(&doc, now);
            return self.enter_visual(snapshot, now);
        }
        if key.code == KeyCode::Char('/') {
            return self.open_search(SearchDirection::Forward, snapshot, now);
        }
        if key.code == KeyCode::Char('?') {
            return self.open_search(SearchDirection::Backward, snapshot, now);
        }
        if ctrl && key.code == KeyCode::Char('c') {
            let max = doc.max_top_line(scroll.viewport.rows);
            self.set_scroll_top(&doc, max);
            self.exit_scroll_to_normal(&doc, now);
            return WorkspaceOutcome::None;
        }
        let page = i64::from(scroll.viewport.rows.max(1));
        let half = (page / 2).max(1);
        let max_top = doc.max_top_line(scroll.viewport.rows);
        let current = i64::try_from(scroll.top_line).unwrap_or(i64::MAX);
        let base = i64::try_from(doc.base_line).unwrap_or(0);
        let max_i = i64::try_from(max_top).unwrap_or(i64::MAX);
        let mut target: Option<i64> = None;
        match key.code {
            KeyCode::Char('k') | KeyCode::Up => target = Some(current - 1),
            KeyCode::Char('j') | KeyCode::Down => target = Some(current + 1),
            KeyCode::Char('u') if ctrl => target = Some(current - half),
            KeyCode::Char('d') if ctrl => target = Some(current + half),
            KeyCode::Char('b') if ctrl => target = Some(current - page),
            KeyCode::Char('f') if ctrl => target = Some(current + page),
            KeyCode::PageUp => target = Some(current - page),
            KeyCode::PageDown => target = Some(current + page),
            KeyCode::Char('g') | KeyCode::Home => target = Some(base),
            KeyCode::Char('G') | KeyCode::End => target = Some(max_i),
            _ => {}
        }
        if let Some(target) = target {
            let top = target.clamp(base, max_i).max(0) as u64;
            self.set_scroll_top(&doc, top);
            self.clear_flash();
            return WorkspaceOutcome::None;
        }
        if matches!(key.code, KeyCode::Char('n') | KeyCode::Char('N')) {
            let direction = if key.code == KeyCode::Char('n') {
                SearchDirection::Forward
            } else {
                SearchDirection::Backward
            };
            if let Some(last) = self.last_search.clone() {
                let mut search = SearchState {
                    target: scroll.target.clone(),
                    title: scroll.title.clone(),
                    loading: false,
                    phase: SearchPhase::Results,
                    input: TextInput::new(&last.query),
                    options: last.options,
                    direction: last.direction,
                    matches: Vec::new(),
                    active_match: None,
                    viewport_top_line: scroll.top_line,
                    viewport: scroll.viewport,
                    revision: doc.revision,
                    origin: SearchOrigin::Scroll,
                    restore_viewport: Some(scroll.top_line),
                    message: None,
                };
                search.matches = doc.find_matches(&last.query, &last.options);
                self.search = Some(search);
                self.refresh_search_matches(true);
                self.navigate_search(direction, now);
                if let Some(state) = self.search.take() {
                    self.set_scroll_top(&doc, state.viewport_top_line);
                }
                self.clear_flash();
                return WorkspaceOutcome::None;
            }
        }
        WorkspaceOutcome::None
    }

    fn set_scroll_top(&mut self, doc: &PaneDocument, top: u64) {
        if let Some(scroll) = &mut self.scroll {
            let max = doc.max_top_line(scroll.viewport.rows);
            let top = doc.clamp_top(top, scroll.viewport.rows);
            scroll.top_line = top;
            scroll.offset_from_bottom = max.saturating_sub(top);
            scroll.at_bottom = top >= max;
            scroll.total_lines = doc.line_count();
            scroll.scrollback_lines = doc.scrollback_len;
            let target = scroll.target.clone();
            let live = top >= max;
            self.pane_views.entry(target).or_default().top_line = (!live).then_some(top);
        }
    }

    fn exit_scroll_to_normal(&mut self, doc: &PaneDocument, now: Instant) {
        if let Some(scroll) = self.scroll.take() {
            let max = doc.max_top_line(scroll.viewport.rows);
            let memory = self.pane_views.entry(scroll.target).or_default();
            memory.top_line = (scroll.top_line < max)
                .then_some(doc.clamp_top(scroll.top_line, scroll.viewport.rows));
            if memory.top_line.is_some() {
                self.show_flash(
                    NoticeKind::Info,
                    format!(
                        "Scroll position preserved ({} lines up)",
                        max.saturating_sub(scroll.top_line)
                    ),
                    now,
                );
            } else {
                self.clear_flash();
            }
        }
    }

    fn handle_search_key(
        &mut self,
        key: &KeyEvent,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        let Some(search) = self.search.clone() else {
            return WorkspaceOutcome::None;
        };
        if search.loading {
            if key.code == KeyCode::Esc {
                self.exit_search(true);
            }
            return WorkspaceOutcome::None;
        }
        let Some(doc) = self.documents.get(&search.target).cloned() else {
            if key.code == KeyCode::Esc {
                self.exit_search(true);
            }
            return WorkspaceOutcome::None;
        };
        if search.phase == SearchPhase::Query {
            let Some(state) = self.search.as_mut() else {
                return WorkspaceOutcome::None;
            };
            let result = edit_text_input(&mut state.input, key);
            match result {
                TextInputResult::Cancel => {
                    self.exit_search(true);
                }
                TextInputResult::Submit => {
                    let raw = state.input.value();
                    let trimmed = raw.trim().to_owned();
                    if trimmed.is_empty() {
                        if let Some(last) = self.last_search.clone() {
                            if let Some(state) = &mut self.search {
                                state.input = TextInput::new(&last.query);
                                state.options = last.options;
                                state.direction = search.direction;
                            }
                        } else {
                            if let Some(state) = &mut self.search {
                                state.message = Some("Enter a search term".to_owned());
                            }
                            return WorkspaceOutcome::None;
                        }
                    }
                    let Some(state) = &mut self.search else {
                        return WorkspaceOutcome::None;
                    };
                    state.input = TextInput::new(state.input.value().trim());
                    state.phase = SearchPhase::Results;
                    state.message = None;
                    self.last_search = Some(LastSearch {
                        query: state.input.value(),
                        options: state.options,
                        direction: state.direction,
                    });
                    self.refresh_search_matches(true);
                    if self.search.as_ref().is_some_and(|s| s.matches.is_empty())
                        && let Some(state) = &mut self.search
                    {
                        state.message = Some("Pattern not found".to_owned());
                    }
                }
                TextInputResult::Changed => {
                    self.refresh_search_matches(true);
                }
                TextInputResult::Ignored => {}
            }
            let _ = snapshot;
            return WorkspaceOutcome::None;
        }

        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if matches!(key.code, KeyCode::Esc) {
            self.exit_search(false);
            return WorkspaceOutcome::None;
        }
        if matches!(key.code, KeyCode::Char('n') | KeyCode::Char('N')) {
            let direction = if key.code == KeyCode::Char('n') {
                search.direction
            } else {
                match search.direction {
                    SearchDirection::Forward => SearchDirection::Backward,
                    SearchDirection::Backward => SearchDirection::Forward,
                }
            };
            self.navigate_search(direction, now);
            return WorkspaceOutcome::None;
        }
        if key.code == KeyCode::Char('/') || key.code == KeyCode::Char('?') {
            if let Some(state) = &mut self.search {
                state.phase = SearchPhase::Query;
                state.direction = if key.code == KeyCode::Char('/') {
                    SearchDirection::Forward
                } else {
                    SearchDirection::Backward
                };
                state.input = TextInput::new("");
                state.matches.clear();
                state.active_match = None;
                state.message = None;
            }
            return WorkspaceOutcome::None;
        }
        if !ctrl {
            match key.code {
                KeyCode::Char('c') => {
                    if let Some(state) = &mut self.search {
                        state.options.case_sensitive = !state.options.case_sensitive;
                        state.message = Some(format!(
                            "case: {}",
                            if state.options.case_sensitive {
                                "sensitive"
                            } else {
                                "insensitive"
                            }
                        ));
                    }
                    self.refresh_search_matches(true);
                    return WorkspaceOutcome::None;
                }
                KeyCode::Char('w') => {
                    if let Some(state) = &mut self.search {
                        state.options.whole_word = !state.options.whole_word;
                        state.message = Some(format!(
                            "whole-word: {}",
                            if state.options.whole_word {
                                "on"
                            } else {
                                "off"
                            }
                        ));
                    }
                    self.refresh_search_matches(true);
                    return WorkspaceOutcome::None;
                }
                KeyCode::Char('r') => {
                    if let Some(state) = &mut self.search {
                        state.options.wrap = !state.options.wrap;
                        state.message = Some(format!(
                            "wrap: {}",
                            if state.options.wrap { "on" } else { "off" }
                        ));
                    }
                    return WorkspaceOutcome::None;
                }
                _ => {}
            }
        }
        let page = i64::from(search.viewport.rows.max(1));
        let half = (page / 2).max(1);
        let max_top = doc.max_top_line(search.viewport.rows);
        let current = i64::try_from(search.viewport_top_line).unwrap_or(i64::MAX);
        let base = i64::try_from(doc.base_line).unwrap_or(0);
        let max_i = i64::try_from(max_top).unwrap_or(i64::MAX);
        let mut target: Option<i64> = None;
        match key.code {
            KeyCode::Char('k') | KeyCode::Up => target = Some(current - 1),
            KeyCode::Char('j') | KeyCode::Down => target = Some(current + 1),
            KeyCode::Char('u') if ctrl => target = Some(current - half),
            KeyCode::Char('d') if ctrl => target = Some(current + half),
            KeyCode::Char('b') if ctrl => target = Some(current - page),
            KeyCode::Char('f') if ctrl => target = Some(current + page),
            KeyCode::PageUp => target = Some(current - page),
            KeyCode::PageDown => target = Some(current + page),
            KeyCode::Char('g') | KeyCode::Home => target = Some(base),
            KeyCode::Char('G') | KeyCode::End => target = Some(max_i),
            _ => {}
        }
        if let Some(target) = target {
            let top = target.clamp(base, max_i).max(0) as u64;
            if let Some(state) = &mut self.search {
                state.viewport_top_line = doc.clamp_top(top, state.viewport.rows);
            }
        }
        WorkspaceOutcome::None
    }

    fn refresh_search_matches(&mut self, choose_active: bool) {
        let Some(search) = self.search.clone() else {
            return;
        };
        let Some(doc) = self.documents.get(&search.target).cloned() else {
            return;
        };
        let query = search.input.value();
        let options = search.options;
        let cached = self
            .search_cache
            .as_ref()
            .filter(|cache| cache.revision == doc.revision && cache.options == options)
            .and_then(|cache| {
                if cache.query == query {
                    Some(cache.matches.clone())
                } else {
                    doc.filter_prefix_matches(&cache.query, &cache.matches, &query, &options)
                }
            });
        let matches = cached.unwrap_or_else(|| doc.find_matches(&query, &options));
        self.search_cache = Some(SearchCache {
            revision: doc.revision,
            query: query.clone(),
            options,
            matches: matches.clone(),
        });
        let old_match = search
            .active_match
            .and_then(|idx| search.matches.get(idx).copied());
        let active = if matches.is_empty() {
            None
        } else if !choose_active {
            search.active_match.map(|idx| idx.min(matches.len() - 1))
        } else if let Some(old) = old_match
            && let Some(idx) = matches.iter().position(|m| m.start == old.start)
        {
            Some(idx)
        } else {
            initial_search_match(&doc, &search, &matches)
        };
        let mut top = doc.clamp_top(search.viewport_top_line, search.viewport.rows);
        if let Some(idx) = active
            && let Some(m) = matches.get(idx)
        {
            top = scroll_to_show_match(&doc, search.viewport.rows, top, m);
        }
        let message = if query.trim().is_empty() {
            None
        } else if matches.is_empty() {
            Some("Pattern not found".to_owned())
        } else if matches!(
            search.message.as_deref(),
            Some("Pattern not found" | "Enter a search term" | "No more matches")
        ) {
            None
        } else {
            search.message.clone()
        };
        if let Some(state) = &mut self.search {
            state.matches = matches;
            state.active_match = active;
            state.viewport_top_line = top;
            state.message = message;
        }
    }

    fn navigate_search(&mut self, direction: SearchDirection, now: Instant) {
        let Some(search) = self.search.clone() else {
            return;
        };
        let Some(doc) = self.documents.get(&search.target).cloned() else {
            return;
        };
        if search.matches.is_empty() {
            if let Some(state) = &mut self.search {
                state.message = Some("Pattern not found".to_owned());
            }
            return;
        }
        let current = search
            .active_match
            .unwrap_or_else(|| initial_search_match(&doc, &search, &search.matches).unwrap_or(0));
        let len = search.matches.len();
        let next = match direction {
            SearchDirection::Forward => {
                if current + 1 < len {
                    Some(current + 1)
                } else if search.options.wrap {
                    Some(0)
                } else {
                    None
                }
            }
            SearchDirection::Backward => {
                if current > 0 {
                    Some(current - 1)
                } else if search.options.wrap {
                    Some(len - 1)
                } else {
                    None
                }
            }
        };
        let Some(next) = next else {
            if let Some(state) = &mut self.search {
                state.message = Some("No more matches".to_owned());
            }
            self.show_flash(NoticeKind::Info, "No more matches", now);
            return;
        };
        let target_match = search.matches[next];
        let top = scroll_to_show_match(
            &doc,
            search.viewport.rows,
            search.viewport_top_line,
            &target_match,
        );
        if let Some(state) = &mut self.search {
            state.active_match = Some(next);
            state.viewport_top_line = top;
            state.message = None;
        }
        self.clear_flash();
    }

    fn exit_search(&mut self, restore_origin_viewport: bool) {
        let Some(search) = self.search.take() else {
            return;
        };
        let doc = self.documents.get(&search.target).cloned();
        match search.origin {
            SearchOrigin::Visual => {
                if let Some(visual) = &mut self.visual {
                    visual.viewport = search.viewport;
                    visual.viewport_top_line = search.restore_viewport.unwrap_or(
                        doc.as_ref().map_or(visual.viewport_top_line, |doc| {
                            doc.clamp_top(visual.viewport_top_line, visual.viewport.rows)
                        }),
                    );
                }
                if let Some(doc) = &doc {
                    self.ensure_visual_visible_with(doc);
                }
            }
            SearchOrigin::Scroll => {
                if let Some(scroll) = &mut self.scroll {
                    scroll.viewport = search.viewport;
                    if restore_origin_viewport && let Some(saved) = search.restore_viewport {
                        scroll.top_line = saved;
                    } else {
                        scroll.top_line = search.viewport_top_line;
                    }
                    if let Some(doc) = &doc {
                        let top = doc.clamp_top(scroll.top_line, scroll.viewport.rows);
                        let max = doc.max_top_line(scroll.viewport.rows);
                        scroll.top_line = top;
                        scroll.offset_from_bottom = max.saturating_sub(top);
                        scroll.at_bottom = top >= max;
                        let target = scroll.target.clone();
                        self.pane_views.entry(target).or_default().top_line =
                            (top < max).then_some(top);
                    }
                }
            }
            SearchOrigin::Normal => {
                if let Some(doc) = &doc {
                    let max = doc.max_top_line(search.viewport.rows);
                    let top = doc.clamp_top(search.viewport_top_line, search.viewport.rows);
                    self.pane_views
                        .entry(search.target.clone())
                        .or_default()
                        .top_line = (top < max).then_some(top);
                }
            }
        }
    }

    fn open_search(
        &mut self,
        direction: SearchDirection,
        snapshot: Option<&Snapshot>,
        now: Instant,
    ) -> WorkspaceOutcome {
        let Some(pane) = active_pane(snapshot) else {
            self.show_flash(NoticeKind::Error, "No active pane for search", now);
            return WorkspaceOutcome::None;
        };
        let origin = if self.visual.is_some() {
            SearchOrigin::Visual
        } else if self.scroll.is_some() {
            SearchOrigin::Scroll
        } else {
            SearchOrigin::Normal
        };
        let target = pane.id.clone();
        let title = pane.title.clone();
        let viewport = viewport_for_pane(pane);
        let top = match origin {
            SearchOrigin::Visual => self
                .visual
                .as_ref()
                .map_or(pane.viewport_top_line, |state| state.viewport_top_line),
            SearchOrigin::Scroll => self
                .scroll
                .as_ref()
                .map_or(pane.viewport_top_line, |state| state.top_line),
            SearchOrigin::Normal => self
                .pane_views
                .get(&target)
                .and_then(|view| view.top_line)
                .unwrap_or(pane.viewport_top_line),
        };
        let options = self
            .last_search
            .as_ref()
            .map_or_else(SearchOptions::default, |last| last.options);
        let fresh = self
            .documents
            .get(&target)
            .is_some_and(|doc| doc.revision == pane.revision);
        let revision = self.documents.get(&target).map_or(0, |doc| doc.revision);
        self.leader_pending = false;
        self.selector = None;
        self.prompt = None;
        self.confirm = None;
        self.command = None;
        self.search = Some(SearchState {
            target: target.clone(),
            title,
            loading: !fresh,
            phase: SearchPhase::Query,
            input: TextInput::new(""),
            options,
            direction,
            matches: Vec::new(),
            active_match: None,
            viewport_top_line: top,
            viewport,
            revision,
            origin,
            restore_viewport: match origin {
                SearchOrigin::Normal => None,
                _ => Some(top),
            },
            message: None,
        });
        if fresh {
            self.clear_flash();
            WorkspaceOutcome::None
        } else {
            self.show_flash(NoticeKind::Info, "SEARCH: loading scrollback…", now);
            WorkspaceOutcome::LoadHistory {
                target: pane_ref(&target),
                pane_id: target,
            }
        }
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
            WorkspaceAction::EnterVisual => self.enter_visual(snapshot, now),
            WorkspaceAction::EnterScroll => self.enter_scroll(snapshot, now),
            WorkspaceAction::EnterSearch { direction } => {
                self.open_search(direction, snapshot, now)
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

    fn enter_visual(&mut self, snapshot: Option<&Snapshot>, now: Instant) -> WorkspaceOutcome {
        let Some(pane) = active_pane(snapshot) else {
            self.clear_modes();
            self.show_flash(NoticeKind::Error, "No active pane for visual mode", now);
            return WorkspaceOutcome::None;
        };
        let target = pane.id.clone();
        let title = pane.title.clone();
        let viewport = viewport_for_pane(pane);
        let memory = self.pane_views.get(&target).cloned().unwrap_or_default();
        let preferred_top = memory.top_line.unwrap_or(pane.viewport_top_line);
        let fresh = self
            .documents
            .get(&target)
            .is_some_and(|doc| doc.revision == pane.revision);
        let revision = self.documents.get(&target).map_or(0, |doc| doc.revision);
        self.leader_pending = false;
        self.selector = None;
        self.prompt = None;
        self.confirm = None;
        self.command = None;
        self.scroll = None;
        self.search = None;
        if fresh {
            let doc = self
                .documents
                .get(&target)
                .cloned()
                .unwrap_or_else(|| empty_document(&target, viewport));
            let initial = memory
                .cursor
                .filter(|pos| doc.line(pos.line).is_some())
                .and_then(|pos| doc.normalize_pos(pos))
                .or_else(|| (memory.top_line.is_none()).then(|| doc.live_cursor_pos()))
                .unwrap_or_else(|| TextPos::new(doc.clamp_top(preferred_top, viewport.rows), 0));
            let initial = doc.normalize_pos(initial).unwrap_or(initial);
            let top = doc.clamp_top(preferred_top, viewport.rows);
            self.visual = Some(VisualState {
                target: target.clone(),
                cursor: TextCursor::at(&target, initial, Some(initial.column)),
                selection: None,
                selection_type: SelectionType::Character,
                viewport_top_line: top,
                viewport,
                loading: false,
                revision: doc.revision,
                count: 0,
                pending_find: None,
                last_find: None,
            });
            self.ensure_visual_visible_with(&doc);
            self.show_flash(
                NoticeKind::Info,
                format!(
                    "VISUAL: {title} · Space/v select · V line · W word · y copy · / search · Esc"
                ),
                now,
            );
            WorkspaceOutcome::None
        } else {
            let line = pane
                .viewport_top_line
                .saturating_add(u64::from(pane.cursor_y));
            let column = pane.cursor_x;
            self.visual = Some(VisualState {
                target: target.clone(),
                cursor: TextCursor::at(&target, TextPos::new(line, column), Some(column)),
                selection: None,
                selection_type: SelectionType::Character,
                viewport_top_line: preferred_top,
                viewport,
                loading: true,
                revision,
                count: 0,
                pending_find: None,
                last_find: None,
            });
            self.show_flash(
                NoticeKind::Info,
                format!("VISUAL: {title} · loading scrollback…"),
                now,
            );
            WorkspaceOutcome::LoadHistory {
                target: pane_ref(&target),
                pane_id: target,
            }
        }
    }

    fn enter_scroll(&mut self, snapshot: Option<&Snapshot>, now: Instant) -> WorkspaceOutcome {
        let Some(pane) = active_pane(snapshot) else {
            self.show_flash(NoticeKind::Error, "No active pane for scroll mode", now);
            return WorkspaceOutcome::None;
        };
        let target = pane.id.clone();
        let title = pane.title.clone();
        let viewport = viewport_for_pane(pane);
        let memory = self.pane_views.get(&target).cloned().unwrap_or_default();
        let at_bottom = memory.top_line.is_none();
        let saved_top = memory.top_line.unwrap_or(pane.viewport_top_line);
        let previous_mode = if self.visual.is_some() {
            WorkspaceMode::Visual
        } else if self.search.is_some() {
            WorkspaceMode::Search
        } else {
            WorkspaceMode::Normal
        };
        let fresh = self
            .documents
            .get(&target)
            .is_some_and(|doc| doc.revision == pane.revision);
        self.leader_pending = false;
        self.selector = None;
        self.prompt = None;
        self.confirm = None;
        self.command = None;
        self.visual = None;
        self.search = None;
        if fresh {
            let doc = self
                .documents
                .get(&target)
                .cloned()
                .unwrap_or_else(|| empty_document(&target, viewport));
            let max = doc.max_top_line(viewport.rows);
            let top = if at_bottom {
                max
            } else {
                doc.clamp_top(saved_top, viewport.rows)
            };
            self.scroll = Some(ScrollState {
                target: target.clone(),
                title,
                loading: false,
                top_line: top,
                offset_from_bottom: max.saturating_sub(top),
                viewport,
                total_lines: doc.line_count(),
                scrollback_lines: doc.scrollback_len,
                revision: doc.revision,
                at_bottom: top >= max,
                previous_mode,
            });
            self.pane_views.entry(target).or_default().top_line = (top < max).then_some(top);
            self.clear_flash();
            WorkspaceOutcome::None
        } else {
            let revision = self.documents.get(&target).map_or(0, |doc| doc.revision);
            self.scroll = Some(ScrollState {
                target: target.clone(),
                title: title.clone(),
                loading: true,
                top_line: saved_top,
                offset_from_bottom: 0,
                viewport,
                total_lines: 0,
                scrollback_lines: 0,
                revision,
                at_bottom,
                previous_mode,
            });
            self.show_flash(
                NoticeKind::Info,
                format!("SCROLL: {title} · loading scrollback…"),
                now,
            );
            WorkspaceOutcome::LoadHistory {
                target: pane_ref(&target),
                pane_id: target,
            }
        }
    }

    fn enter_command(&mut self) {
        self.clear_modes();
        self.command = Some(CommandState {
            input: TextInput::new(""),
            error: None,
        });
    }

    fn open_resize_prompt(&mut self, snapshot: Option<&Snapshot>, now: Instant) {
        let Some(snapshot) = snapshot else {
            self.show_flash(NoticeKind::Error, "No active session to resize", now);
            return;
        };
        self.clear_modes();
        self.open_prompt(
            PromptKind::ResizePane {
                target: session_ref(&snapshot.session_id),
            },
            "Resize: [shrink] left|right|up|down [percent|cells]".to_owned(),
            "",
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
        self.scroll = None;
        self.visual = None;
        self.search = None;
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

trait PaneTargeted {
    fn target_id(&self) -> &str;
}

impl PaneTargeted for ScrollState {
    fn target_id(&self) -> &str {
        &self.target
    }
}

impl PaneTargeted for VisualState {
    fn target_id(&self) -> &str {
        &self.target
    }
}

impl PaneTargeted for SearchState {
    fn target_id(&self) -> &str {
        &self.target
    }
}

fn snapshot_pane_for<'a, T: PaneTargeted>(
    state: &Option<T>,
    snapshot: &'a Snapshot,
) -> Option<&'a PaneView> {
    let target = state.as_ref()?.target_id();
    snapshot.panes.iter().find(|pane| pane.id == target)
}

fn viewport_for_pane(pane: &PaneView) -> Viewport {
    Viewport::new(pane.content_width.max(1), pane.content_height.max(1))
}

fn empty_document(pane_id: &str, viewport: Viewport) -> PaneDocument {
    PaneDocument::from_history(PaneHistory {
        pane_id: pane_id.to_owned(),
        cols: viewport.cols,
        rows: viewport.rows,
        scrollback_len: 0,
        viewport_top_line: 0,
        base_line: 0,
        revision: 0,
        cursor_x: 0,
        cursor_y: 0,
        lines: vec![lugterm_protocol::HistoryLine {
            text: String::new(),
            ansi: String::new(),
            wrapped: false,
        }],
    })
}

fn initial_search_match(
    doc: &PaneDocument,
    search: &SearchState,
    matches: &[SearchMatch],
) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    let top = doc.clamp_top(search.viewport_top_line, search.viewport.rows);
    let bottom = top.saturating_add(u64::from(search.viewport.rows.max(1)).saturating_sub(1));
    match search.direction {
        SearchDirection::Forward => matches
            .iter()
            .position(|m| m.start >= TextPos::new(top, 0))
            .or_else(|| search.options.wrap.then_some(0)),
        SearchDirection::Backward => matches
            .iter()
            .rposition(|m| m.start <= TextPos::new(bottom, u16::MAX))
            .or_else(|| search.options.wrap.then_some(matches.len() - 1)),
    }
}

fn scroll_to_show_match(
    doc: &PaneDocument,
    rows: u16,
    top: u64,
    search_match: &SearchMatch,
) -> u64 {
    let rows = u64::from(rows.max(1));
    let mut top = doc.clamp_top(top, u16::try_from(rows).unwrap_or(u16::MAX));
    if search_match.start.line < top {
        top = search_match.start.line;
    } else if search_match.end.line > top.saturating_add(rows.saturating_sub(1)) {
        top = search_match.end.line.saturating_add(1).saturating_sub(rows);
    }
    doc.clamp_top(top, u16::try_from(rows).unwrap_or(u16::MAX))
}

fn parse_resize_prompt(raw: &str, target: &str) -> Result<WorkspaceAction, String> {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.is_empty() {
        return Err("resize expects a direction".to_owned());
    }
    let mut grow = true;
    let mut index = 0usize;
    match tokens[index] {
        "grow" => index += 1,
        "shrink" => {
            grow = false;
            index += 1;
        }
        "shrink-left" | "shrink-right" | "shrink-up" | "shrink-down" => {
            let direction = match tokens[0].trim_start_matches("shrink-") {
                "left" => Direction::Left,
                "right" => Direction::Right,
                "up" => Direction::Up,
                _ => Direction::Down,
            };
            let amount = tokens
                .get(1)
                .map_or(Ok(PaneSize::Percent(5)), |raw| raw.parse::<PaneSize>())
                .map_err(|err| err.to_string())?;
            return Ok(WorkspaceAction::ResizePane {
                target: target.to_owned(),
                grow: false,
                direction,
                amount,
            });
        }
        _ => {}
    }
    let Some(direction_tok) = tokens.get(index) else {
        return Err("resize expects a direction (left|right|up|down)".to_owned());
    };
    let direction = match *direction_tok {
        "left" | "h" => Direction::Left,
        "right" | "l" => Direction::Right,
        "up" | "u" | "k" => Direction::Up,
        "down" | "d" | "j" => Direction::Down,
        other => return Err(format!("invalid resize direction '{other}'")),
    };
    index += 1;
    let amount = tokens
        .get(index)
        .map_or(Ok(PaneSize::Percent(5)), |raw| raw.parse::<PaneSize>())
        .map_err(|err| err.to_string())?;
    Ok(WorkspaceAction::ResizePane {
        target: target.to_owned(),
        grow,
        direction,
        amount,
    })
}

fn parse_search(raw: &str, default_direction: SearchDirection) -> Result<WorkspaceAction, String> {
    let mut direction = default_direction;
    let mut query = None;
    for token in raw.split_whitespace() {
        match token {
            "-b" | "--backward" | "backward" => direction = SearchDirection::Backward,
            "-f" | "--forward" | "forward" => direction = SearchDirection::Forward,
            other => query = Some(other.to_owned()),
        }
    }
    let _ = query;
    Ok(WorkspaceAction::EnterSearch { direction })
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
            PrefixAction::LastWindow => direct_action(
                WorkspaceAction::SelectWindow {
                    session,
                    selection: "last".to_owned(),
                },
                self,
            ),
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
                self.open_resize_prompt(snapshot, now);
                WorkspaceOutcome::None
            }
            PrefixAction::Visual => {
                self.dispatch_action(WorkspaceAction::EnterVisual, snapshot, now, 0)
            }
            PrefixAction::Scroll => {
                self.dispatch_action(WorkspaceAction::EnterScroll, snapshot, now, 0)
            }
            PrefixAction::Command => {
                self.dispatch_action(WorkspaceAction::EnterCommand, snapshot, now, 0)
            }
            PrefixAction::Search => self.open_search(SearchDirection::Forward, snapshot, now),
            PrefixAction::ShrinkLeft => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: false,
                    direction: Direction::Left,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::ShrinkDown => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: false,
                    direction: Direction::Down,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::ShrinkUp => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: false,
                    direction: Direction::Up,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::ShrinkRight => direct_action(
                WorkspaceAction::ResizePane {
                    target: session.clone(),
                    grow: false,
                    direction: Direction::Right,
                    amount: PaneSize::Percent(5),
                },
                self,
            ),
            PrefixAction::SwapPane => {
                let Some(pane) = active_pane_view else {
                    self.show_flash(NoticeKind::Error, "No active pane to swap", now);
                    return WorkspaceOutcome::None;
                };
                self.clear_modes();
                self.open_prompt(
                    PromptKind::SwapPane {
                        target: session.clone(),
                    },
                    format!("Swap pane '{}' with (target)", pane.title),
                    "",
                );
                WorkspaceOutcome::None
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
        "manager-search" | "workspace-search" => Ok(WorkspaceAction::OpenManagerSearch),
        "reload" | "reload-config" => Ok(WorkspaceAction::ReloadConfig),
        "search" => parse_search("", SearchDirection::Forward),
        "search-backward" => parse_search("", SearchDirection::Backward),
        "help" | "keys" => Ok(WorkspaceAction::OpenHelp),
        "visual" => Ok(WorkspaceAction::EnterVisual),
        "scroll" => Ok(WorkspaceAction::EnterScroll),
        "resize-mode" => {
            Err("resize mode was removed; use 'resize' or Leader grow/shrink actions".to_owned())
        }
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

    fn ctrl(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    fn history_doc(
        pane_id: &str,
        lines: &[&str],
        cols: u16,
        visible_rows: u16,
        scrollback_len: usize,
    ) -> PaneHistory {
        let base_line = 0u64;
        let viewport_top_line = scrollback_len as u64;
        let rows = lines
            .iter()
            .map(|line| lugterm_protocol::HistoryLine {
                text: (*line).to_owned(),
                ansi: (*line).to_owned(),
                wrapped: false,
            })
            .collect();
        PaneHistory {
            pane_id: pane_id.to_owned(),
            cols,
            rows: visible_rows,
            scrollback_len,
            viewport_top_line,
            base_line,
            revision: 1,
            cursor_x: 0,
            cursor_y: 0,
            lines: rows,
        }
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
                viewport_top_line: 0,
                revision: 0,
                scrollback_len: 0,
                total_lines: 20,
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
                viewport_top_line: 0,
                revision: 0,
                scrollback_len: 0,
                total_lines: 20,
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
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert_eq!(ui.selector().map(|s| s.kind), Some(SelectorKind::Sessions));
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
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert_eq!(ui.selector().map(|s| s.kind), Some(SelectorKind::Windows));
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
        assert!(ui.prompt().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
        assert!(ui.selector().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert!(ui.selector().is_none());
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
        assert!(ui.selector().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
        assert!(ui.confirm().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
    fn public_mode_enum_exposes_only_the_five_modes() {
        let describe = |mode: WorkspaceMode| -> &'static str {
            match mode {
                WorkspaceMode::Normal => "normal",
                WorkspaceMode::Leader => "leader",
                WorkspaceMode::Scroll => "scroll",
                WorkspaceMode::Visual => "visual",
                WorkspaceMode::Search => "search",
            }
        };
        let modes = [
            WorkspaceMode::Normal,
            WorkspaceMode::Leader,
            WorkspaceMode::Scroll,
            WorkspaceMode::Visual,
            WorkspaceMode::Search,
        ];
        assert_eq!(modes.len(), 5);
        for mode in modes {
            assert!(!describe(mode).is_empty());
        }
    }

    #[test]
    fn visual_find_repeat_visible_lines_and_page_motions() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].content_width = 20;
        snapshot.panes[0].content_height = 3;
        snapshot.panes[0].revision = 1;
        let mut ui = WorkspaceUi::new();
        let _ = ui.enter_visual(Some(&snapshot), now);
        let lines = [
            "abc xyz abc xyz",
            "second line",
            "third line",
            "fourth line",
            "fifth line",
            "sixth line",
        ];
        ui.apply_history(history_doc("p1", &lines, 20, 3, 3));
        ui.handle_modal_key(&key(KeyCode::Char('g')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('0')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('f')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('c')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(2));
        ui.handle_modal_key(&key(KeyCode::Char(';')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(10));
        ui.handle_modal_key(&key(KeyCode::Char(',')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(2));
        // H/M/L target visible viewport lines; g/G history ends.
        ui.handle_modal_key(&key(KeyCode::Char('g')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('H')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(0));
        ui.handle_modal_key(&key(KeyCode::Char('M')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(1));
        ui.handle_modal_key(&key(KeyCode::Char('L')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(2));
        // Ctrl+d/u half page and Ctrl+f/b full page keep cursor visible.
        ui.handle_modal_key(&ctrl(KeyCode::Char('d')), Some(&snapshot), now, 10);
        let state = ui.visual().expect("visual");
        assert!(state.cursor.line >= state.viewport_top_line);
        assert!(state.cursor.line < state.viewport_top_line + 3);
        ui.handle_modal_key(&ctrl(KeyCode::Char('f')), Some(&snapshot), now, 10);
        let state = ui.visual().expect("visual");
        assert!(state.cursor.line < state.viewport_top_line + 3);
        ui.handle_modal_key(&ctrl(KeyCode::Char('b')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&ctrl(KeyCode::Char('u')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('G')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(5));
        // $ and 0 move within the line bounds.
        ui.handle_modal_key(&key(KeyCode::Char('0')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(0));
        ui.handle_modal_key(&key(KeyCode::Char('$')), Some(&snapshot), now, 10);
        assert_eq!(
            ui.visual().map(|v| v.cursor.column),
            Some(ui.document("p1").unwrap().max_cursor_column(5))
        );
        // Shift Tab cycles selection types and c clears without exiting.
        ui.handle_modal_key(&key(KeyCode::Char('V')), Some(&snapshot), now, 10);
        assert_eq!(
            ui.visual().map(|v| v.selection.map(|s| s.kind)),
            Some(Some(SelectionType::Line))
        );
        ui.handle_modal_key(&key(KeyCode::Char('c')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        assert!(ui.visual().is_some_and(|v| v.selection.is_none()));
    }

    #[test]
    fn five_public_modes_and_transient_contexts() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        let keymap = Keymap::default();
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        ui.begin_leader(now);
        assert_eq!(ui.mode(), WorkspaceMode::Leader);
        assert_eq!(
            ui.handle_leader_key(&key(KeyCode::Esc), Some(&snapshot), &keymap, now),
            WorkspaceOutcome::None
        );
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        // Enter SCROLL from Leader.
        ui.begin_leader(now);
        let outcome = ui.handle_leader_key(&key(KeyCode::Char('[')), Some(&snapshot), &keymap, now);
        assert!(matches!(outcome, WorkspaceOutcome::LoadHistory { .. }));
        assert_eq!(ui.mode(), WorkspaceMode::Scroll);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        // Enter VISUAL from Leader and load history.
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('v')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        // Enter SEARCH from Leader.
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('/')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Search);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        // Prompts and selectors are transient contexts, not public modes.
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('s')), Some(&snapshot), &keymap, now);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(ui.selector().is_some());
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char(':')), Some(&snapshot), &keymap, now);
        assert!(ui.command().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('x')), Some(&snapshot), &keymap, now);
        assert!(ui.confirm().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
    }

    #[test]
    fn scroll_mode_navigates_preserves_position_and_handles_new_output() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].content_width = 10;
        snapshot.panes[0].content_height = 3;
        snapshot.panes[0].revision = 1;
        let mut ui = WorkspaceUi::new();
        let outcome = ui.enter_scroll(Some(&snapshot), now);
        assert!(matches!(outcome, WorkspaceOutcome::LoadHistory { .. }));
        assert_eq!(ui.mode(), WorkspaceMode::Scroll);
        let history = history_doc(
            "p1",
            &["one", "two", "three", "four", "five", "six"],
            10,
            3,
            3,
        );
        assert!(ui.apply_history(history));
        let scroll = ui.scroll().expect("scroll");
        assert_eq!(scroll.top_line, 3);
        assert!(scroll.at_bottom);
        // k scrolls up one line, Ctrl+u half page, Ctrl+b/page up, g top.
        ui.handle_modal_key(&key(KeyCode::Char('k')), Some(&snapshot), now, 3);
        assert_eq!(ui.scroll().map(|s| s.top_line), Some(2));
        assert_eq!(ui.scroll().map(|s| s.offset_from_bottom), Some(1));
        ui.handle_modal_key(&ctrl(KeyCode::Char('u')), Some(&snapshot), now, 3);
        assert_eq!(ui.scroll().map(|s| s.top_line), Some(1));
        ui.handle_modal_key(&ctrl(KeyCode::Char('b')), Some(&snapshot), now, 3);
        assert_eq!(ui.scroll().map(|s| s.top_line), Some(0));
        assert!(!ui.scroll().expect("scroll").at_bottom);
        // New output while browsing must not jump back to the bottom.
        snapshot.panes[0].revision = 2;
        let history = history_doc(
            "p1",
            &[
                "one", "two", "three", "four", "five", "six", "seven", "eight",
            ],
            10,
            3,
            5,
        );
        ui.apply_history(history);
        assert_eq!(ui.scroll().map(|s| s.top_line), Some(0));
        assert!(!ui.scroll().expect("scroll").at_bottom);
        // G explicitly returns to live bottom.
        ui.handle_modal_key(&key(KeyCode::Char('G')), Some(&snapshot), now, 3);
        assert!(ui.scroll().expect("scroll").at_bottom);
        assert_eq!(ui.scroll().map(|s| s.top_line), Some(5));
        // Scroll up then exit SCROLL: position is preserved in Normal mode.
        ui.handle_modal_key(&key(KeyCode::Char('k')), Some(&snapshot), now, 3);
        ui.handle_modal_key(&key(KeyCode::Char('k')), Some(&snapshot), now, 3);
        let preserved = ui.scroll().map(|s| s.top_line);
        assert_eq!(preserved, Some(3));
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 3);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert_eq!(ui.scrolled_top("p1"), Some(3));
        // Re-entering SCROLL restores that pane's stored scroll position.
        let _ = ui.enter_scroll(Some(&snapshot), now);
        assert_eq!(ui.scroll().map(|s| s.top_line), Some(3));
        // Switching focus to another pane does not reuse p1's scroll state.
        let mut other = snapshot.clone();
        other.active_pane = Some("p2".to_owned());
        other.panes[1].revision = 1;
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 3);
        ui.enter_scroll(Some(&other), now);
        assert_eq!(ui.scroll().map(|s| s.target.as_str()), Some("p2"));
        assert!(ui.scroll().expect("scroll").at_bottom);
    }

    #[test]
    fn leader_resize_actions_shrink_grow_and_prompt() {
        let now = Instant::now();
        let snapshot = snapshot();
        let mut ui = WorkspaceUi::new();
        let keymap = Keymap::default();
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
        for (ch, direction) in [
            ('{', Direction::Left),
            ('(', Direction::Down),
            (')', Direction::Up),
            ('}', Direction::Right),
        ] {
            ui.begin_leader(now);
            assert_eq!(
                ui.handle_leader_key(&key(KeyCode::Char(ch)), Some(&snapshot), &keymap, now),
                WorkspaceOutcome::Action(WorkspaceAction::ResizePane {
                    target: "$1".to_owned(),
                    grow: false,
                    direction,
                    amount: PaneSize::Percent(5)
                })
            );
        }
        // Legacy resize action opens a transient prompt, not a public mode.
        ui.begin_leader(now);
        let outcome = ui.handle_leader_key(&key(KeyCode::Char('r')), Some(&snapshot), &keymap, now);
        assert_eq!(outcome, WorkspaceOutcome::None);
        assert!(ui.prompt().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        for ch in "shrink right 10%".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::ResizePane {
                target: "$1".to_owned(),
                grow: false,
                direction: Direction::Right,
                amount: PaneSize::Percent(10)
            })
        );
        // Swap prompt keeps pane swapping reachable through Leader.
        ui.begin_leader(now);
        let outcome = ui.handle_leader_key(&key(KeyCode::Char('S')), Some(&snapshot), &keymap, now);
        assert_eq!(outcome, WorkspaceOutcome::None);
        assert!(ui.prompt().is_some());
        for ch in "2".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::SwapPanes {
                target: "$1".to_owned(),
                with: "2".to_owned()
            })
        );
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
        assert!(ui.command().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
        assert!(ui.command().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
        assert_eq!(
            parse_command("reload", Some(&snapshot)).expect("reload"),
            WorkspaceAction::ReloadConfig
        );
        assert!(parse_command("bogus", Some(&snapshot)).is_err());
    }

    #[test]
    fn snapshot_sync_prunes_closed_text_mode_panes() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].revision = 1;
        let mut ui = WorkspaceUi::new();
        let _ = ui.enter_visual(Some(&snapshot), now);
        ui.apply_history(history_doc("p1", &["one", "two"], 10, 2, 0));
        assert!(ui.document("p1").is_some());
        snapshot.panes.retain(|pane| pane.id == "p2");
        snapshot.windows[0].panes = 1;
        snapshot.active_pane = Some("p2".to_owned());
        ui.on_snapshot(&snapshot, now);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(ui.visual().is_none());
        assert!(ui.document("p1").is_none());
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("visual"))
        );

        let _ = ui.enter_scroll(Some(&snapshot), now);
        snapshot.panes.clear();
        snapshot.active_pane = None;
        ui.on_snapshot(&snapshot, now);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("scroll"))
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
        assert!(ui.prompt().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
        assert!(ui.confirm().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
        assert!(ui.confirm().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
        assert!(ui.prompt().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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
    fn visual_text_selection_motions_selection_and_copy() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].content_width = 10;
        snapshot.panes[0].content_height = 4;
        snapshot.panes[0].revision = 1;
        let mut ui = WorkspaceUi::new();
        let outcome = ui.enter_visual(Some(&snapshot), now);
        assert!(matches!(outcome, WorkspaceOutcome::LoadHistory { .. }));
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        let history = history_doc("p1", &["alpha beta", "gamma", "", "delta"], 10, 4, 0);
        assert!(ui.apply_history(history));
        assert_eq!(
            ui.visual().map(|v| v.cursor.pos()),
            Some(TextPos::new(0, 0))
        );
        // h/j/k/l + word/line motions + preferred column.
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(1));
        ui.handle_modal_key(&key(KeyCode::Char('w')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(6));
        ui.handle_modal_key(&key(KeyCode::Char('b')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(0));
        ui.handle_modal_key(&key(KeyCode::Char('e')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(4));
        ui.handle_modal_key(&key(KeyCode::Char('$')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(9));
        ui.handle_modal_key(&key(KeyCode::Char('0')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('j')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(1));
        ui.handle_modal_key(&key(KeyCode::Char('2')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('j')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(3));
        ui.handle_modal_key(&key(KeyCode::Char('g')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(0));
        ui.handle_modal_key(&ctrl(KeyCode::Char('f')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(3));
        assert!(ui.visual().is_some_and(|v| {
            v.viewport_top_line <= 3 && v.cursor.line < v.viewport_top_line + 4
        }));

        // Character selection: Space + motion + y copies exact text.
        ui.handle_modal_key(&key(KeyCode::Char('g')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('0')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char(' ')), Some(&snapshot), now, 10);
        for _ in 0..4 {
            ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        }
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::CopyToBuffer {
                name: "copy".to_owned(),
                data: "alpha".to_owned()
            })
        );
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        // Word selection W -> y copies words including separating space.
        let _ = ui.enter_visual(Some(&snapshot), now);
        ui.apply_history(history_doc(
            "p1",
            &["alpha beta", "gamma", "", "delta"],
            10,
            4,
            0,
        ));
        ui.handle_modal_key(&key(KeyCode::Char('W')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('w')), Some(&snapshot), now, 10);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::CopyToBuffer {
                name: "copy".to_owned(),
                data: "alpha beta".to_owned()
            })
        );

        // Line selection V on a wrapped logical line joins the wrap.
        let mut wrapped = history_doc("p1", &["abc", "def", "ghi"], 6, 3, 0);
        wrapped.lines[1].wrapped = true;
        let _ = ui.enter_visual(Some(&snapshot), now);
        ui.apply_history(wrapped);
        ui.handle_modal_key(&key(KeyCode::Char('V')), Some(&snapshot), now, 10);
        assert_eq!(
            ui.handle_modal_key(&key(KeyCode::Char('y')), Some(&snapshot), now, 10),
            WorkspaceOutcome::Action(WorkspaceAction::CopyToBuffer {
                name: "copy".to_owned(),
                data: "abcdef".to_owned()
            })
        );

        // Esc clears an active selection first, then exits VISUAL.
        let _ = ui.enter_visual(Some(&snapshot), now);
        ui.apply_history(history_doc(
            "p1",
            &["alpha beta", "gamma", "", "delta"],
            10,
            4,
            0,
        ));
        ui.handle_modal_key(&key(KeyCode::Char(' ')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        assert!(ui.visual().is_some_and(|v| v.selection.is_none()));
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
    }

    #[test]
    fn visual_cursor_unicode_find_and_resize_clamping() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].content_width = 6;
        snapshot.panes[0].content_height = 3;
        snapshot.panes[0].revision = 1;
        let mut ui = WorkspaceUi::new();
        let _ = ui.enter_visual(Some(&snapshot), now);
        let mut history = history_doc("p1", &["a界b c", "second", "third"], 6, 3, 0);
        history.cursor_x = 2;
        history.cursor_y = 0;
        ui.apply_history(history);
        // Cursor on trailing half of wide char normalizes to wide start.
        assert_eq!(
            ui.visual().map(|v| v.cursor.pos()),
            Some(TextPos::new(0, 1))
        );
        ui.handle_modal_key(&key(KeyCode::Right), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(3));
        ui.handle_modal_key(&key(KeyCode::Left), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(1));
        // f/F and repeat ; / ,
        ui.handle_modal_key(&key(KeyCode::Char('0')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('f')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('c')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(5));
        ui.handle_modal_key(&key(KeyCode::Char('F')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char(' ')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.column), Some(4));
        // Resize snapshot + reflowed history clamps cursor and viewport.
        snapshot.panes[0].content_width = 3;
        snapshot.panes[0].content_height = 2;
        snapshot.panes[0].revision = 2;
        ui.on_snapshot(&snapshot, now);
        ui.apply_history(history_doc("p1", &["a界", "b", "c"], 3, 2, 1));
        let visual = ui.visual().expect("visual");
        assert!(visual.cursor.column < 3);
        assert!(visual.viewport_top_line <= 1);
        // H/M/L stay within the visible viewport (top=0, height=2).
        ui.handle_modal_key(&key(KeyCode::Char('H')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(0));
        ui.handle_modal_key(&key(KeyCode::Char('L')), Some(&snapshot), now, 10);
        assert_eq!(ui.visual().map(|v| v.cursor.line), Some(1));
    }

    #[test]
    fn search_mode_queries_options_navigation_and_state_preservation() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].content_width = 12;
        snapshot.panes[0].content_height = 4;
        snapshot.panes[0].revision = 1;
        let lines = ["foo bar Foo", "food foo", "世界 foo", "last"];
        let mut ui = WorkspaceUi::new();
        let outcome = ui.open_search(SearchDirection::Forward, Some(&snapshot), now);
        assert!(matches!(outcome, WorkspaceOutcome::LoadHistory { .. }));
        assert_eq!(ui.mode(), WorkspaceMode::Search);
        ui.apply_history(history_doc("p1", &lines, 12, 4, 0));
        for ch in "foo".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        assert!(ui.search().expect("search").matches.len() >= 5);
        assert!(ui.search().expect("search").active_match.is_some());
        ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        assert_eq!(ui.search().map(|s| s.phase), Some(SearchPhase::Results));
        let first = ui.search().and_then(|s| s.active_match);
        ui.handle_modal_key(&key(KeyCode::Char('n')), Some(&snapshot), now, 10);
        assert_ne!(ui.search().and_then(|s| s.active_match), first);
        ui.handle_modal_key(&key(KeyCode::Char('N')), Some(&snapshot), now, 10);
        assert_eq!(ui.search().and_then(|s| s.active_match), first);
        let count_insensitive = ui.search().expect("search").matches.len();
        ui.handle_modal_key(&key(KeyCode::Char('c')), Some(&snapshot), now, 10);
        let count_sensitive = ui.search().expect("search").matches.len();
        assert!(count_sensitive < count_insensitive);
        ui.handle_modal_key(&key(KeyCode::Char('w')), Some(&snapshot), now, 10);
        assert!(ui.search().expect("search").matches.len() < count_sensitive);
        ui.handle_modal_key(&key(KeyCode::Char('r')), Some(&snapshot), now, 10);
        assert!(!ui.search().expect("search").options.wrap);
        ui.handle_modal_key(&key(KeyCode::Char('g')), Some(&snapshot), now, 10);
        assert_eq!(ui.search().map(|s| s.viewport_top_line), Some(0));
        // New history updates invalidate cached matches.
        snapshot.panes[0].revision = 2;
        let mut refreshed = history_doc(
            "p1",
            &["foo bar Foo", "food foo", "世界 foo", "last", "foo again"],
            12,
            4,
            1,
        );
        refreshed.revision = 2;
        ui.apply_history(refreshed);
        assert!(ui.search().is_some());
        // Esc returns to NORMAL preserving the search viewport.
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(ui.scrolled_top("p1").is_some());

        // VISUAL -> SEARCH -> VISUAL preserves selection and cursor.
        let _ = ui.enter_visual(Some(&snapshot), now);
        ui.apply_history(history_doc("p1", &lines, 12, 4, 0));
        ui.handle_modal_key(&key(KeyCode::Char('v')), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        let selection_before = ui.visual().and_then(|v| v.selection);
        let cursor_before = ui.visual().map(|v| v.cursor.pos());
        ui.handle_modal_key(&key(KeyCode::Char('/')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Search);
        for ch in "foo".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Visual);
        assert_eq!(ui.visual().and_then(|v| v.selection), selection_before);
        assert_eq!(ui.visual().map(|v| v.cursor.pos()), cursor_before);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Normal);

        // SCROLL -> SEARCH -> SCROLL keeps search result viewport.
        let _ = ui.enter_scroll(Some(&snapshot), now);
        ui.apply_history(history_doc("p1", &lines, 12, 4, 0));
        ui.handle_modal_key(&key(KeyCode::Char('/')), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Search);
        for ch in "last".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        let result_top = ui.search().map(|s| s.viewport_top_line);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.mode(), WorkspaceMode::Scroll);
        assert_eq!(ui.scroll().map(|s| s.top_line), result_top);
        // Cancel query editing restores the original scroll viewport.
        let original = ui.scroll().map(|s| s.top_line);
        ui.handle_modal_key(&key(KeyCode::Char('/')), Some(&snapshot), now, 10);
        for ch in "世界".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(ui.scroll().map(|s| s.top_line), original);
    }

    #[test]
    fn active_close_confirmation_refreshes_message_from_latest_snapshot() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        let keymap = Keymap::default();
        let mut ui = WorkspaceUi::new();
        ui.begin_leader(now);
        let _ = ui.handle_leader_key(&key(KeyCode::Char('x')), Some(&snapshot), &keymap, now);
        assert!(ui.confirm().is_some());
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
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

    #[test]
    fn history_requests_track_stale_revisions_and_failed_loads() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].revision = 4;
        let mut ui = WorkspaceUi::new();
        let outcome = ui.enter_scroll(Some(&snapshot), now);
        assert_eq!(
            outcome,
            WorkspaceOutcome::LoadHistory {
                target: "%1".to_owned(),
                pane_id: "p1".to_owned()
            }
        );
        let requests = ui.take_history_requests(&snapshot);
        assert_eq!(requests.len(), 1);
        // Repeated snapshots at the same revision do not spam requests.
        assert!(ui.take_history_requests(&snapshot).is_empty());
        assert!(ui.history_failed("p1", "load failed", now));
        assert_eq!(ui.mode(), WorkspaceMode::Normal);
        assert!(
            ui.flash()
                .is_some_and(|flash| flash.text.contains("load failed"))
        );
        // Scroll positions are persisted and trigger refresh on new output.
        snapshot.panes[0].revision = 1;
        let _ = ui.enter_scroll(Some(&snapshot), now);
        ui.apply_history(history_doc(
            "p1",
            &["one", "two", "three", "four"],
            10,
            2,
            2,
        ));
        ui.handle_modal_key(&key(KeyCode::Char('k')), Some(&snapshot), now, 2);
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 2);
        snapshot.panes[0].revision = 2;
        let requests = ui.take_history_requests(&snapshot);
        assert_eq!(requests.len(), 1);
    }

    #[test]
    fn search_repeat_last_and_empty_query_behavior() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].content_width = 20;
        snapshot.panes[0].content_height = 4;
        snapshot.panes[0].revision = 1;
        let lines = ["alpha beta", "gamma", "alpha", "omega"];
        let mut ui = WorkspaceUi::new();
        let _ = ui.open_search(SearchDirection::Forward, Some(&snapshot), now);
        ui.apply_history(history_doc("p1", &lines, 20, 4, 0));
        // Empty query without a previous search stays in query editing.
        ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        assert_eq!(ui.search().map(|s| s.phase), Some(SearchPhase::Query));
        assert!(
            ui.search()
                .and_then(|s| s.message.as_deref())
                .is_some_and(|message| message.contains("Enter a search term"))
        );
        for ch in "missing".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        assert_eq!(ui.search().map(|s| s.phase), Some(SearchPhase::Results));
        assert!(ui.search().is_some_and(|s| s.matches.is_empty()));
        ui.handle_modal_key(&key(KeyCode::Char('n')), Some(&snapshot), now, 10);
        assert!(
            ui.search()
                .and_then(|s| s.message.as_deref())
                .is_some_and(|message| message.contains("Pattern not found"))
        );
        ui.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        // Re-enter and type alpha, confirm, then / new query and empty Enter repeats last.
        let _ = ui.open_search(SearchDirection::Backward, Some(&snapshot), now);
        for ch in "alpha".chars() {
            ui.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        let last = ui.last_search.clone().expect("last search");
        assert_eq!(last.query, "alpha");
        assert_eq!(last.direction, SearchDirection::Backward);
        ui.handle_modal_key(&key(KeyCode::Char('/')), Some(&snapshot), now, 10);
        assert_eq!(ui.search().map(|s| s.phase), Some(SearchPhase::Query));
        ui.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        assert_eq!(ui.search().map(|s| s.phase), Some(SearchPhase::Results));
        assert_eq!(
            ui.search().map(|s| s.input.value()),
            Some("alpha".to_owned())
        );
    }

    #[test]
    fn visual_viewport_scrolls_for_cursor_and_selection_spans_are_accurate() {
        let now = Instant::now();
        let mut snapshot = snapshot();
        snapshot.panes[0].content_width = 12;
        snapshot.panes[0].content_height = 3;
        snapshot.panes[0].revision = 1;
        let lines: Vec<String> = (1..=10).map(|i| format!("line {i:02} text")).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        snapshot.panes[0].viewport_top_line = 7;
        let mut ui = WorkspaceUi::new();
        let _ = ui.enter_visual(Some(&snapshot), now);
        ui.apply_history(history_doc("p1", &refs, 12, 3, 7));
        assert_eq!(ui.visual().map(|v| v.viewport_top_line), Some(7));
        // k at the top of the viewport scrolls viewport with cursor.
        for _ in 0..5 {
            ui.handle_modal_key(&key(KeyCode::Char('k')), Some(&snapshot), now, 3);
        }
        let state = ui.visual().expect("visual");
        assert!(state.viewport_top_line <= state.cursor.line);
        assert!(state.cursor.line < state.viewport_top_line + 3);
        // Selection spans across rows for rendering and copy.
        let span_selection = TextSelection {
            anchor: TextPos::new(state.cursor.line, 0),
            endpoint: TextPos::new(state.cursor.line + 1, 3),
            kind: SelectionType::Character,
        };
        let doc = ui.document("p1").expect("doc");
        let spans = doc.selection_spans(&span_selection);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].start, 0);
        assert_eq!(spans[0].end, 12);
        assert_eq!(spans[1].end, 4);
    }
}
