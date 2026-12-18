//! Authoritative application engine: sessions, windows, panes, buffers, hooks.
//!
//! The engine owns all live state and pure terminal models. It never touches
//! PTYs, sockets, or timers directly; mutations return [`Effect`] values that
//! the server executes.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use lugterm_sdk::{PaneId, SessionId, WindowId};
use serde::{Deserialize, Serialize};

use lugterm_config::{BorderStyle, Config, LeaderKey, UiConfig};
use lugterm_layout::{
    Direction, FocusDirection, LayoutNode, PaneSize, Rect, RemoveResult, SplitDirection, find_focus,
};
use lugterm_protocol::{
    BufferInfo, GroupInfo, HistoryLine, HookInfo, HookTestResult, ManagerPane, ManagerSession,
    ManagerWindow, PaneHistory, PaneInfo, PaneView, ResponseData, SessionInfo, Snapshot,
    WindowInfo, WindowSummary,
};
use lugterm_terminal::Terminal;

use crate::activity;

/// Default content width for unattached sessions.
pub const DEFAULT_COLS: u16 = 80;
/// Default content height for unattached sessions.
pub const DEFAULT_ROWS: u16 = 24;

/// Application-level errors mapped to RPC errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// Invalid input or target syntax.
    Invalid(String),
    /// Requested entity was not found.
    NotFound(String),
    /// Conflicting name, index, or state.
    Conflict(String),
}

impl EngineError {
    /// Stable error code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Invalid(_) => "invalid_input",
            Self::NotFound(_) => "not_found",
            Self::Conflict(_) => "conflict",
        }
    }

    /// Converts into an IPC RPC error.
    pub fn into_rpc(self) -> lugterm_protocol::RpcError {
        lugterm_protocol::RpcError::new(self.code(), self.to_string())
    }
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) | Self::NotFound(message) | Self::Conflict(message) => {
                f.write_str(message)
            }
        }
    }
}

impl std::error::Error for EngineError {}

/// Side effect produced by an engine mutation.
#[derive(Debug, Clone)]
pub enum Effect {
    /// Spawn a PTY and process for a pane.
    SpawnPane {
        /// Pane id.
        pane_id: PaneId,
        /// Working directory.
        cwd: Option<PathBuf>,
        /// Command to execute instead of the shell.
        command: Option<String>,
        /// Initial columns.
        cols: u16,
        /// Initial rows.
        rows: u16,
    },
    /// Terminate and reap a pane process.
    KillPane {
        /// Pane id.
        pane_id: PaneId,
    },
    /// Write input bytes to a pane PTY.
    WritePane {
        /// Pane id.
        pane_id: PaneId,
        /// Bytes to write.
        data: Vec<u8>,
    },
    /// Resize a pane PTY and terminal.
    ResizePane {
        /// Pane id.
        pane_id: PaneId,
        /// New columns.
        cols: u16,
        /// New rows.
        rows: u16,
    },
    /// Execute a hook command.
    RunHook {
        /// Hook id.
        hook_id: String,
        /// Shell command.
        command: String,
        /// Environment variables.
        env: Vec<(String, String)>,
    },
}

/// Result of an engine operation.
pub type EngineResult = Result<(ResponseData, Vec<Effect>), EngineError>;

#[derive(Debug, Clone)]
struct Session {
    id: SessionId,
    name: String,
    windows: Vec<WindowId>,
    active_window: Option<WindowId>,
    last_window: Option<WindowId>,
    group: Option<String>,
    cols: u16,
    rows: u16,
    created_seq: u64,
    attached_clients: BTreeSet<u64>,
}

#[derive(Debug, Clone)]
struct Window {
    id: WindowId,
    session: SessionId,
    index: u32,
    name: String,
    layout: LayoutNode,
    active_pane: Option<PaneId>,
    last_pane: Option<PaneId>,
    zoomed: Option<PaneId>,
}

#[derive(Debug, Clone)]
struct Pane {
    id: PaneId,
    window: WindowId,
    title: String,
    cwd: Option<PathBuf>,
    command: Option<String>,
    hidden: bool,
    marked: bool,
    pid: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HookSource {
    Config,
    Runtime,
}

#[derive(Debug, Clone)]
struct StoredHook {
    id: String,
    event: String,
    run: String,
    source: HookSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuntimeHookFile {
    id: String,
    event: String,
    run: String,
}

#[derive(Debug, Clone, Copy)]
struct Resolved {
    session: SessionId,
    window: Option<WindowId>,
    pane: Option<PaneId>,
}

/// The application engine.
pub struct Engine {
    sessions: BTreeMap<SessionId, Session>,
    windows: BTreeMap<WindowId, Window>,
    panes: BTreeMap<PaneId, Pane>,
    terminals: HashMap<PaneId, Terminal>,
    buffers: BTreeMap<String, String>,
    groups: BTreeMap<String, BTreeSet<SessionId>>,
    hooks: Vec<StoredHook>,
    config: Config,
    runtime_hooks_path: Option<PathBuf>,
    next_session_id: u64,
    next_window_id: u64,
    next_pane_id: u64,
    next_seq: u64,
    next_config_hook_id: u64,
    next_runtime_hook_id: u64,
    active_session: Option<SessionId>,
}

impl Engine {
    /// Creates an engine with the given configuration.
    pub fn new(config: Config, state_dir: Option<&Path>) -> Self {
        let mut engine = Self {
            sessions: BTreeMap::new(),
            windows: BTreeMap::new(),
            panes: BTreeMap::new(),
            terminals: HashMap::new(),
            buffers: BTreeMap::new(),
            groups: BTreeMap::new(),
            hooks: Vec::new(),
            config: config.clone(),
            runtime_hooks_path: state_dir.map(|dir| dir.join("hooks.json")),
            next_session_id: 1,
            next_window_id: 1,
            next_pane_id: 1,
            next_seq: 1,
            next_config_hook_id: 1,
            next_runtime_hook_id: 1,
            active_session: None,
        };
        engine.install_config_hooks(&config);
        engine.load_runtime_hooks();
        engine
    }

    /// Returns the active configuration.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Returns the configuration path's leader key value.
    pub fn leader(&self) -> &str {
        &self.config.leader
    }

    /// Number of sessions.
    pub fn session_count(&self) -> usize {
        self.sessions.len()
    }

    /// Number of attached clients across sessions.
    pub fn attached_client_count(&self) -> usize {
        self.sessions
            .values()
            .map(|session| session.attached_clients.len())
            .sum()
    }

    fn install_config_hooks(&mut self, config: &Config) {
        self.hooks.retain(|hook| hook.source != HookSource::Config);
        let mut next = 1u64;
        for hook in &config.hooks {
            self.hooks.push(StoredHook {
                id: format!("config-{next}"),
                event: hook.event.clone(),
                run: hook.run.clone(),
                source: HookSource::Config,
            });
            next += 1;
        }
        self.next_config_hook_id = next;
    }

    fn load_runtime_hooks(&mut self) {
        let Some(path) = &self.runtime_hooks_path else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let Ok(hooks) = serde_json::from_str::<Vec<RuntimeHookFile>>(&text) else {
            tracing::warn!(path = %path.display(), "ignoring invalid runtime hooks file");
            return;
        };
        let mut max_id = 0u64;
        for hook in hooks {
            if let Some(raw) = hook
                .id
                .strip_prefix("hook-")
                .and_then(|v| v.parse::<u64>().ok())
            {
                max_id = max_id.max(raw);
            }
            self.hooks.push(StoredHook {
                id: hook.id,
                event: hook.event,
                run: hook.run,
                source: HookSource::Runtime,
            });
        }
        self.next_runtime_hook_id = self.next_runtime_hook_id.max(max_id + 1);
    }

    fn persist_runtime_hooks(&self) -> Result<(), EngineError> {
        let Some(path) = &self.runtime_hooks_path else {
            return Ok(());
        };
        let hooks: Vec<RuntimeHookFile> = self
            .hooks
            .iter()
            .filter(|hook| hook.source == HookSource::Runtime)
            .map(|hook| RuntimeHookFile {
                id: hook.id.clone(),
                event: hook.event.clone(),
                run: hook.run.clone(),
            })
            .collect();
        let json = serde_json::to_string_pretty(&hooks)
            .map_err(|err| EngineError::Invalid(format!("cannot encode hooks: {err}")))?;
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(path, json)
            .map_err(|err| EngineError::Invalid(format!("cannot write {}: {err}", path.display())))
    }

    /// Reloads configuration and returns the new effective config signal.
    pub fn reload_config(&mut self, config: Config, path: &Path) -> (ResponseData, Vec<Effect>) {
        self.install_config_hooks(&config);
        self.config = config;
        let hooks = self.hooks.len();
        let session_ids: Vec<SessionId> = self.sessions.keys().copied().collect();
        let mut effects = Vec::new();
        for session_id in session_ids {
            effects.extend(self.recompute_session_windows(session_id));
        }
        (
            ResponseData::Reloaded {
                path: path.display().to_string(),
                leader: self.config.leader.clone(),
                hooks,
            },
            effects,
        )
    }

    fn default_session(&self) -> Result<SessionId, EngineError> {
        if let Some(id) = self.active_session
            && self.sessions.contains_key(&id)
        {
            return Ok(id);
        }
        self.sessions
            .values()
            .max_by_key(|session| session.created_seq)
            .map(|session| session.id)
            .ok_or_else(|| {
                EngineError::NotFound(
                    "no sessions exist; start one with 'lugterm session new <name>'".to_owned(),
                )
            })
    }

    fn find_session_token(&self, token: &str) -> Option<SessionId> {
        if let Some(raw) = token.strip_prefix('$') {
            let id = raw.parse::<u64>().ok()?;
            let id = SessionId::from_raw(id);
            return self.sessions.contains_key(&id).then_some(id);
        }
        if let Some(raw) = token.strip_prefix('s')
            && !raw.is_empty()
            && raw.chars().all(|ch| ch.is_ascii_digit())
        {
            let id = raw.parse::<u64>().ok()?;
            let id = SessionId::from_raw(id);
            if self.sessions.contains_key(&id) {
                return Some(id);
            }
        }
        self.sessions
            .values()
            .find(|session| session.name == token)
            .map(|session| session.id)
    }

    fn resolve(&self, raw: Option<&str>) -> Result<Resolved, EngineError> {
        let Some(raw) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
            let session = self.default_session()?;
            return Ok(self.default_resolved(session));
        };

        if let Some(rest) = raw.strip_prefix('%') {
            let pane_id = PaneId::from_raw(parse_raw_id(rest, "pane")?);
            let pane = self
                .panes
                .get(&pane_id)
                .ok_or_else(|| EngineError::NotFound(format!("pane '{raw}' was not found")))?;
            let window = pane.window;
            let session = self
                .windows
                .get(&window)
                .map(|window| window.session)
                .ok_or_else(|| EngineError::NotFound(format!("pane '{raw}' has no window")))?;
            return Ok(Resolved {
                session,
                window: Some(window),
                pane: Some(pane_id),
            });
        }
        if let Some(rest) = raw.strip_prefix('@') {
            let window_id = WindowId::from_raw(parse_raw_id(rest, "window")?);
            let window = self
                .windows
                .get(&window_id)
                .ok_or_else(|| EngineError::NotFound(format!("window '{raw}' was not found")))?;
            return Ok(Resolved {
                session: window.session,
                window: Some(window_id),
                pane: window.active_pane,
            });
        }
        if raw.starts_with('$') {
            let Some(session) = self.find_session_token(raw) else {
                return Err(EngineError::NotFound(format!(
                    "session '{raw}' was not found"
                )));
            };
            return Ok(self.default_resolved(session));
        }

        let (session_part, window_pane) = match raw.split_once(':') {
            Some((session, rest)) => (Some(session), Some(rest)),
            None => (None, None),
        };

        if let Some(session_token) = session_part {
            let session = if session_token.is_empty() {
                self.default_session()?
            } else {
                self.find_session_token(session_token).ok_or_else(|| {
                    EngineError::NotFound(format!("session '{session_token}' was not found"))
                })?
            };
            let Some(window_pane) = window_pane.filter(|value| !value.is_empty()) else {
                return Ok(self.default_resolved(session));
            };
            return self.resolve_in_session(session, window_pane);
        }

        // No colon: prefer direct session match, else window/pane in default session.
        if let Some(session) = self.find_session_token(raw) {
            return Ok(self.default_resolved(session));
        }
        let session = self.default_session()?;
        self.resolve_in_session(session, raw)
    }

    fn default_resolved(&self, session_id: SessionId) -> Resolved {
        let Some(session) = self.sessions.get(&session_id) else {
            return Resolved {
                session: session_id,
                window: None,
                pane: None,
            };
        };
        let window = session.active_window;
        let pane = window.and_then(|window_id| {
            self.windows
                .get(&window_id)
                .and_then(|window| window.active_pane)
        });
        Resolved {
            session: session_id,
            window,
            pane,
        }
    }

    fn resolve_in_session(&self, session: SessionId, raw: &str) -> Result<Resolved, EngineError> {
        let (window_token, pane_token) = match raw.split_once('.') {
            Some((window, pane)) => (window, Some(pane)),
            None => (raw, None),
        };
        let window = self
            .find_window_in_session(session, window_token)
            .ok_or_else(|| EngineError::NotFound(format!("window '{raw}' was not found")))?;
        let pane = if let Some(pane_token) = pane_token {
            Some(
                self.find_pane_in_window(window, pane_token)
                    .ok_or_else(|| {
                        EngineError::NotFound(format!(
                            "pane '{pane_token}' was not found in window '{window_token}'"
                        ))
                    })?,
            )
        } else {
            self.windows
                .get(&window)
                .and_then(|window| window.active_pane)
        };
        Ok(Resolved {
            session,
            window: Some(window),
            pane,
        })
    }

    fn find_window_in_session(&self, session: SessionId, token: &str) -> Option<WindowId> {
        let session = self.sessions.get(&session)?;
        if let Some(rest) = token.strip_prefix('@') {
            let id = WindowId::from_raw(rest.parse::<u64>().ok()?);
            return session.windows.contains(&id).then_some(id);
        }
        if let Some(rest) = token.strip_prefix('w')
            && !rest.is_empty()
            && rest.chars().all(|ch| ch.is_ascii_digit())
        {
            let id = WindowId::from_raw(rest.parse::<u64>().ok()?);
            if session.windows.contains(&id) {
                return Some(id);
            }
        }
        if let Ok(index) = token.parse::<u32>() {
            if index == 0 {
                return None;
            }
            return session
                .windows
                .iter()
                .copied()
                .find(|id| self.windows.get(id).is_some_and(|w| w.index == index));
        }
        session.windows.iter().copied().find(|id| {
            self.windows
                .get(id)
                .is_some_and(|window| window.name == token)
        })
    }

    fn find_pane_in_window(&self, window: WindowId, token: &str) -> Option<PaneId> {
        let window = self.windows.get(&window)?;
        if let Some(rest) = token.strip_prefix('%') {
            let id = PaneId::from_raw(rest.parse::<u64>().ok()?);
            if self
                .panes
                .get(&id)
                .is_some_and(|pane| pane.window == window.id)
            {
                return Some(id);
            }
            return None;
        }
        if let Some(rest) = token.strip_prefix('p')
            && !rest.is_empty()
            && rest.chars().all(|ch| ch.is_ascii_digit())
        {
            let id = PaneId::from_raw(rest.parse::<u64>().ok()?);
            if self
                .panes
                .get(&id)
                .is_some_and(|pane| pane.window == window.id)
            {
                return Some(id);
            }
        }
        let index = token.parse::<usize>().ok()?;
        if index == 0 {
            return None;
        }
        window.layout.leaves().get(index - 1).copied()
    }

    fn resolve_session(&self, raw: Option<&str>) -> Result<SessionId, EngineError> {
        Ok(self.resolve(raw)?.session)
    }

    fn resolve_window(&self, raw: Option<&str>) -> Result<WindowId, EngineError> {
        self.resolve(raw)?
            .window
            .ok_or_else(|| EngineError::NotFound("target has no window".to_owned()))
    }

    fn resolve_pane(
        &self,
        raw: Option<&str>,
    ) -> Result<(PaneId, WindowId, SessionId), EngineError> {
        let resolved = self.resolve(raw)?;
        let pane = resolved
            .pane
            .ok_or_else(|| EngineError::NotFound("target has no active pane".to_owned()))?;
        let window = resolved
            .window
            .ok_or_else(|| EngineError::NotFound("target has no active window".to_owned()))?;
        Ok((pane, window, resolved.session))
    }

    fn window_area(&self, session: SessionId) -> Rect {
        let session = self.sessions.get(&session);
        Rect::new(
            0,
            0,
            session.map_or(DEFAULT_COLS, |s| s.cols.max(1)),
            session.map_or(DEFAULT_ROWS, |s| s.rows.max(1)),
        )
    }

    fn content_rect(&self, rect: Rect) -> Rect {
        content_rect(rect, &self.config.ui)
    }

    fn pane_outer_rect(&self, pane_id: PaneId) -> Option<Rect> {
        let pane = self.panes.get(&pane_id)?;
        if let Some((_, rect)) = self
            .visible_rects(pane.window)
            .into_iter()
            .find(|(id, _)| *id == pane_id)
        {
            return Some(rect);
        }
        let terminal = self.terminals.get(&pane_id)?;
        Some(Rect::new(
            0,
            0,
            u16::try_from(terminal.cols()).unwrap_or(u16::MAX),
            u16::try_from(terminal.rows()).unwrap_or(u16::MAX),
        ))
    }

    fn visible_rects(&self, window_id: WindowId) -> Vec<(PaneId, Rect)> {
        let Some(window) = self.windows.get(&window_id) else {
            return Vec::new();
        };
        let area = self.window_area(window.session);
        if let Some(zoomed) = window.zoomed
            && let Some(pane) = self.panes.get(&zoomed)
            && !pane.hidden
        {
            return vec![(zoomed, area)];
        }
        let hidden: HashSet<PaneId> = window
            .layout
            .leaves()
            .into_iter()
            .filter(|pane_id| self.panes.get(pane_id).is_none_or(|pane| pane.hidden))
            .collect();
        window.layout.rects(area, &hidden)
    }

    fn recompute_window_sizes(&mut self, window_id: WindowId) -> Vec<Effect> {
        let mut effects = Vec::new();
        let rects = self.visible_rects(window_id);
        let rect_map: HashMap<PaneId, Rect> = rects.iter().copied().collect();
        for (pane_id, rect) in &rects {
            let content = self.content_rect(*rect);
            let cols = content.width.max(1) as usize;
            let rows = content.height.max(1) as usize;
            if let Some(terminal) = self.terminals.get_mut(pane_id) {
                terminal.resize(cols, rows);
            }
            effects.push(Effect::ResizePane {
                pane_id: *pane_id,
                cols: cols.min(u16::MAX as usize) as u16,
                rows: rows.min(u16::MAX as usize) as u16,
            });
        }
        if let Some(window) = self.windows.get_mut(&window_id) {
            if let Some(active) = window.active_pane
                && !rect_map.contains_key(&active)
            {
                window.active_pane = rects.first().map(|(pane, _)| *pane);
            }
            if window.active_pane.is_none() {
                window.active_pane = rects.first().map(|(pane, _)| *pane);
            }
        }
        effects
    }

    fn recompute_session_windows(&mut self, session_id: SessionId) -> Vec<Effect> {
        let windows: Vec<WindowId> = self
            .sessions
            .get(&session_id)
            .map(|session| session.windows.clone())
            .unwrap_or_default();
        let mut effects = Vec::new();
        for window in windows {
            effects.extend(self.recompute_window_sizes(window));
        }
        effects
    }

    fn session_info(&self, id: SessionId) -> Option<SessionInfo> {
        let session = self.sessions.get(&id)?;
        Some(SessionInfo {
            id: session.id.to_string(),
            name: session.name.clone(),
            windows: session.windows.len(),
            attached_clients: session.attached_clients.len(),
            active: self.default_session().ok() == Some(id),
            group: session.group.clone(),
            created_seq: session.created_seq,
        })
    }

    fn window_info(&self, id: WindowId) -> Option<WindowInfo> {
        let window = self.windows.get(&id)?;
        let session = self.sessions.get(&window.session)?;
        Some(WindowInfo {
            id: window.id.to_string(),
            session: session.name.clone(),
            index: window.index,
            name: window.name.clone(),
            active: session.active_window == Some(id),
            pane_count: window.layout.leaves().len(),
            zoomed: window.zoomed.is_some(),
        })
    }

    fn pane_info(&self, id: PaneId) -> Option<PaneInfo> {
        let pane = self.panes.get(&id)?;
        let window = self.windows.get(&pane.window)?;
        let session = self.sessions.get(&window.session)?;
        let leaves = window.layout.leaves();
        let index = leaves
            .iter()
            .position(|pane| *pane == id)
            .map_or(0, |index| index as u32 + 1);
        let outer = self
            .pane_outer_rect(id)
            .unwrap_or_else(|| Rect::new(0, 0, 0, 0));
        let (width, height) = (outer.width, outer.height);
        let content = self.content_rect(outer);
        let activity = activity::inspect_pane(
            pane.pid,
            pane.command.as_deref(),
            false,
            None,
            &self.config.ui.activity,
        );
        Some(PaneInfo {
            id: pane.id.to_string(),
            window_id: window.id.to_string(),
            window_index: window.index,
            window_name: window.name.clone(),
            session: session.name.clone(),
            index,
            title: pane.title.clone(),
            active: window.active_pane == Some(id),
            zoomed: window.zoomed == Some(id),
            hidden: pane.hidden,
            marked: pane.marked,
            cwd: pane.cwd.as_ref().map(|path| path.display().to_string()),
            command: pane.command.clone(),
            width,
            height,
            x: outer.x,
            y: outer.y,
            content_x: content.x,
            content_y: content.y,
            content_width: content.width,
            content_height: content.height,
            pid: pane.pid,
            activity,
        })
    }

    fn hooks_for_event(&self, event: &str) -> Vec<StoredHook> {
        self.hooks
            .iter()
            .filter(|hook| hook.event == event)
            .cloned()
            .collect()
    }

    fn hook_effects(
        &self,
        event: &str,
        session: Option<SessionId>,
        window: Option<WindowId>,
        pane: Option<PaneId>,
    ) -> Vec<Effect> {
        let hooks = self.hooks_for_event(event);
        if hooks.is_empty() {
            return Vec::new();
        }
        let mut env = vec![("LUGTERM_EVENT".to_owned(), event.to_owned())];
        if let Some(session_id) = session
            && let Some(session) = self.sessions.get(&session_id)
        {
            env.push(("LUGTERM_SESSION".to_owned(), session.name.clone()));
            env.push(("LUGTERM_SESSION_ID".to_owned(), session.id.to_string()));
        }
        if let Some(window_id) = window
            && let Some(window) = self.windows.get(&window_id)
        {
            env.push(("LUGTERM_WINDOW".to_owned(), window.name.clone()));
            env.push(("LUGTERM_WINDOW_INDEX".to_owned(), window.index.to_string()));
            env.push(("LUGTERM_WINDOW_ID".to_owned(), window.id.to_string()));
        }
        if let Some(pane_id) = pane
            && let Some(pane) = self.panes.get(&pane_id)
        {
            env.push(("LUGTERM_PANE".to_owned(), format!("%{}", pane.id.raw())));
            env.push(("LUGTERM_PANE_ID".to_owned(), pane.id.to_string()));
        }
        hooks
            .into_iter()
            .map(|hook| Effect::RunHook {
                hook_id: hook.id,
                command: hook.run,
                env: env.clone(),
            })
            .collect()
    }

    // ------------------------------------------------------------------
    // Session operations
    // ------------------------------------------------------------------

    /// Creates a new session with one window and pane.
    pub fn session_new(
        &mut self,
        name: Option<String>,
        cwd: Option<PathBuf>,
        command: Option<String>,
    ) -> EngineResult {
        let name = match name {
            Some(name) => {
                validate_session_name(&name)?;
                if self.sessions.values().any(|session| session.name == name) {
                    return Err(EngineError::Conflict(format!(
                        "session '{name}' already exists"
                    )));
                }
                name
            }
            None => self.generate_session_name(),
        };
        let session_id = self.alloc_session_id();
        let window_id = self.alloc_window_id();
        let pane_id = self.alloc_pane_id();
        let seq = self.next_seq;
        self.next_seq += 1;
        let cols = DEFAULT_COLS;
        let rows = DEFAULT_ROWS;
        let window_name = "shell".to_owned();
        let pane_title = command
            .as_deref()
            .and_then(|cmd| cmd.split_whitespace().next())
            .unwrap_or("shell")
            .to_owned();
        let session = Session {
            id: session_id,
            name: name.clone(),
            windows: vec![window_id],
            active_window: Some(window_id),
            last_window: None,
            group: None,
            cols,
            rows,
            created_seq: seq,
            attached_clients: BTreeSet::new(),
        };
        let window = Window {
            id: window_id,
            session: session_id,
            index: 1,
            name: window_name,
            layout: LayoutNode::leaf(pane_id),
            active_pane: Some(pane_id),
            last_pane: None,
            zoomed: None,
        };
        let pane = Pane {
            id: pane_id,
            window: window_id,
            title: pane_title,
            cwd: cwd.clone(),
            command: command.clone(),
            hidden: false,
            marked: false,
            pid: None,
        };
        let content = content_rect(Rect::new(0, 0, cols, rows), &self.config.ui);
        self.terminals.insert(
            pane_id,
            Terminal::new(
                content.width as usize,
                content.height as usize,
                self.config.scrollback,
            ),
        );
        self.sessions.insert(session_id, session);
        self.windows.insert(window_id, window);
        self.panes.insert(pane_id, pane);
        self.active_session = Some(session_id);

        let mut effects = vec![Effect::SpawnPane {
            pane_id,
            cwd,
            command,
            cols: content.width,
            rows: content.height,
        }];
        effects.extend(self.hook_effects(
            "session-created",
            Some(session_id),
            Some(window_id),
            Some(pane_id),
        ));
        effects.extend(self.hook_effects(
            "window-created",
            Some(session_id),
            Some(window_id),
            Some(pane_id),
        ));
        effects.extend(self.hook_effects(
            "pane-created",
            Some(session_id),
            Some(window_id),
            Some(pane_id),
        ));
        let response = ResponseData::SessionCreated {
            session: self
                .session_info(session_id)
                .ok_or_else(|| EngineError::Conflict("session creation failed".to_owned()))?,
        };
        Ok((response, effects))
    }

    fn generate_session_name(&self) -> String {
        if !self.sessions.values().any(|session| session.name == "main") {
            return "main".to_owned();
        }
        let mut index = 1u32;
        loop {
            let candidate = format!("session-{index}");
            if !self
                .sessions
                .values()
                .any(|session| session.name == candidate)
            {
                return candidate;
            }
            index += 1;
        }
    }

    fn alloc_session_id(&mut self) -> SessionId {
        let id = SessionId::from_raw(self.next_session_id);
        self.next_session_id += 1;
        id
    }

    fn alloc_window_id(&mut self) -> WindowId {
        let id = WindowId::from_raw(self.next_window_id);
        self.next_window_id += 1;
        id
    }

    fn alloc_pane_id(&mut self) -> PaneId {
        let id = PaneId::from_raw(self.next_pane_id);
        self.next_pane_id += 1;
        id
    }

    /// Lists sessions.
    pub fn session_list(&self) -> EngineResult {
        let mut sessions: Vec<SessionInfo> = self
            .sessions
            .keys()
            .filter_map(|id| self.session_info(*id))
            .collect();
        sessions.sort_by(|a, b| {
            a.created_seq
                .cmp(&b.created_seq)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok((ResponseData::Sessions { sessions }, Vec::new()))
    }

    /// Resolves a session target for the server.
    pub fn resolve_session_id(&self, raw: Option<&str>) -> Result<SessionId, EngineError> {
        self.resolve_session(raw)
    }

    /// Attaches a client record to a session.
    pub fn attach_client_record(&mut self, client_id: u64, session_id: SessionId) -> Vec<Effect> {
        if let Some(session) = self.sessions.get_mut(&session_id) {
            session.attached_clients.insert(client_id);
        }
        self.hook_effects("session-attached", Some(session_id), None, None)
    }

    /// Removes a client record from whichever session has it.
    pub fn detach_client_record(&mut self, client_id: u64) -> (Option<SessionId>, Vec<Effect>) {
        let mut found = None;
        for session in self.sessions.values_mut() {
            if session.attached_clients.remove(&client_id) {
                found = Some(session.id);
                break;
            }
        }
        let effects = found
            .map(|session| self.hook_effects("session-detached", Some(session), None, None))
            .unwrap_or_default();
        (found, effects)
    }

    /// Moves a client record to another session.
    pub fn move_client_record(
        &mut self,
        client_id: u64,
        to: SessionId,
    ) -> (Option<SessionId>, Vec<Effect>) {
        let (old, mut effects) = self.detach_client_record(client_id);
        if self.sessions.contains_key(&to) {
            effects.extend(self.attach_client_record(client_id, to));
        }
        (old.or(Some(to)), effects)
    }

    /// Returns the sessions a client could belong to; used by server cleanup.
    pub fn session_names(&self) -> Vec<String> {
        self.sessions.values().map(|s| s.name.clone()).collect()
    }

    /// Detaches all attached clients from a session (server closes them).
    pub fn session_detach(&mut self, target: Option<&str>) -> Result<Vec<u64>, EngineError> {
        let session_id = self.resolve_session(target)?;
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return Err(EngineError::NotFound("session was not found".to_owned()));
        };
        let clients: Vec<u64> = session.attached_clients.iter().copied().collect();
        for client in &clients {
            session.attached_clients.remove(client);
        }
        Ok(clients)
    }

    /// Lists clients attached to a session.
    pub fn clients_on_session(&self, session_id: SessionId) -> Vec<u64> {
        self.sessions
            .get(&session_id)
            .map(|session| session.attached_clients.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Renames a session.
    pub fn session_rename(&mut self, target: Option<&str>, name: &str) -> EngineResult {
        validate_session_name(name)?;
        let session_id = self.resolve_session(target)?;
        if self
            .sessions
            .values()
            .any(|session| session.id != session_id && session.name == name)
        {
            return Err(EngineError::Conflict(format!(
                "session '{name}' already exists"
            )));
        }
        if let Some(session) = self.sessions.get_mut(&session_id) {
            session.name = name.to_owned();
        }
        Ok((ResponseData::Ok, Vec::new()))
    }

    /// Closes one or more sessions.
    pub fn session_close(&mut self, targets: Vec<String>) -> EngineResult {
        let mut ids = Vec::new();
        if targets.is_empty() {
            ids.push(self.resolve_session(None)?);
        } else {
            for target in targets {
                ids.push(self.resolve_session(Some(&target))?);
            }
        }
        let mut effects = Vec::new();
        let mut seen = HashSet::new();
        for id in ids {
            if seen.insert(id) && self.sessions.contains_key(&id) {
                self.close_session(id, &mut effects, true);
            }
        }
        Ok((ResponseData::Ok, effects))
    }

    fn close_session(&mut self, session_id: SessionId, effects: &mut Vec<Effect>, kill: bool) {
        let Some(session) = self.sessions.get(&session_id).cloned() else {
            return;
        };
        let windows = session.windows.clone();
        for window_id in windows {
            let Some(window) = self.windows.get(&window_id).cloned() else {
                continue;
            };
            for pane_id in window.layout.leaves() {
                if self.panes.contains_key(&pane_id) {
                    effects.extend(self.hook_effects(
                        "pane-closed",
                        Some(session_id),
                        Some(window_id),
                        Some(pane_id),
                    ));
                    if kill {
                        effects.push(Effect::KillPane { pane_id });
                    }
                    self.panes.remove(&pane_id);
                    self.terminals.remove(&pane_id);
                }
            }
            effects.extend(self.hook_effects(
                "window-closed",
                Some(session_id),
                Some(window_id),
                None,
            ));
            self.windows.remove(&window_id);
        }
        effects.extend(self.hook_effects("session-closed", Some(session_id), None, None));
        self.sessions.remove(&session_id);
        for sessions in self.groups.values_mut() {
            sessions.remove(&session_id);
        }
        if self.active_session == Some(session_id) {
            self.active_session = self
                .sessions
                .values()
                .max_by_key(|session| session.created_seq)
                .map(|session| session.id);
        }
    }

    /// Exports a session as JSON.
    pub fn session_export(&self, target: Option<&str>, scrollback: bool) -> EngineResult {
        let session_id = self.resolve_session(target)?;
        let session = self
            .sessions
            .get(&session_id)
            .ok_or_else(|| EngineError::NotFound("session was not found".to_owned()))?;
        let mut windows = Vec::new();
        for window_id in &session.windows {
            let Some(window) = self.windows.get(window_id) else {
                continue;
            };
            let mut panes = Vec::new();
            for pane_id in window.layout.leaves() {
                let Some(pane) = self.panes.get(&pane_id) else {
                    continue;
                };
                let content = if scrollback {
                    self.terminals
                        .get(&pane_id)
                        .map(|terminal| terminal.capture(true, None))
                } else {
                    None
                };
                panes.push(ExportPane {
                    id: pane.id.raw(),
                    title: pane.title.clone(),
                    cwd: pane.cwd.clone(),
                    command: pane.command.clone(),
                    hidden: pane.hidden,
                    marked: pane.marked,
                    content,
                });
            }
            windows.push(ExportWindow {
                name: window.name.clone(),
                index: window.index,
                layout: window.layout.clone(),
                active_pane: window.active_pane.map(|pane| pane.raw()),
                zoomed: window.zoomed.map(|pane| pane.raw()),
                panes,
            });
        }
        let document = ExportDocument {
            format: "lugterm-v1".to_owned(),
            session: ExportSession {
                name: session.name.clone(),
                active_window: session
                    .active_window
                    .and_then(|id| self.windows.get(&id))
                    .map(|window| window.index),
                group: session.group.clone(),
                windows,
            },
        };
        let data = serde_json::to_string_pretty(&document)
            .map_err(|err| EngineError::Invalid(format!("cannot encode export: {err}")))?;
        Ok((
            ResponseData::Exported {
                session: session.name.clone(),
                format: document.format.clone(),
                data,
            },
            Vec::new(),
        ))
    }

    /// Imports a session from exported JSON.
    pub fn session_import(&mut self, data: &str, name: Option<String>) -> EngineResult {
        let document: ExportDocument = serde_json::from_str(data)
            .map_err(|err| EngineError::Invalid(format!("invalid session export: {err}")))?;
        if document.format != "lugterm-v1" {
            return Err(EngineError::Invalid(format!(
                "unsupported export format '{}'",
                document.format
            )));
        }
        if document.session.windows.is_empty() {
            return Err(EngineError::Invalid(
                "exported session contains no windows".to_owned(),
            ));
        }
        let session_name = name.unwrap_or_else(|| document.session.name.clone());
        validate_session_name(&session_name)?;
        if self
            .sessions
            .values()
            .any(|session| session.name == session_name)
        {
            return Err(EngineError::Conflict(format!(
                "session '{session_name}' already exists"
            )));
        }

        let session_id = self.alloc_session_id();
        let seq = self.next_seq;
        self.next_seq += 1;
        let mut old_to_new: HashMap<u64, PaneId> = HashMap::new();
        let mut window_ids = Vec::new();
        let mut new_windows = Vec::new();
        let mut new_panes = Vec::new();
        let mut new_terminals = Vec::new();
        let mut spawn_effects = Vec::new();
        let cols = DEFAULT_COLS;
        let rows = DEFAULT_ROWS;

        for export_window in &document.session.windows {
            let window_id = self.alloc_window_id();
            let mut layout = export_window.layout.clone();
            let mut leaves = layout.leaves();
            leaves.sort_by_key(|pane| pane.raw());
            for old_pane in &export_window.panes {
                let pane_id = self.alloc_pane_id();
                old_to_new.insert(old_pane.id, pane_id);
                let export_active = export_window.active_pane == Some(old_pane.id);
                let export_zoomed = export_window.zoomed == Some(old_pane.id);
                let _ = export_active;
                let _ = export_zoomed;
                let pane = Pane {
                    id: pane_id,
                    window: window_id,
                    title: old_pane.title.clone(),
                    cwd: old_pane.cwd.clone(),
                    command: old_pane.command.clone(),
                    hidden: old_pane.hidden,
                    marked: old_pane.marked,
                    pid: None,
                };
                new_panes.push(pane);
                new_terminals.push((
                    pane_id,
                    Terminal::new(cols as usize, rows as usize, self.config.scrollback),
                ));
                spawn_effects.push(Effect::SpawnPane {
                    pane_id,
                    cwd: old_pane.cwd.clone(),
                    command: old_pane.command.clone(),
                    cols,
                    rows,
                });
            }
            for old_pane in &export_window.panes {
                if let Some(new_id) = old_to_new.get(&old_pane.id) {
                    remap_layout(&mut layout, PaneId::from_raw(old_pane.id), *new_id);
                }
            }
            let active_pane = export_window
                .active_pane
                .and_then(|old| old_to_new.get(&old).copied());
            let zoomed = export_window
                .zoomed
                .and_then(|old| old_to_new.get(&old).copied());
            let window_name = if validate_window_name(&export_window.name).is_ok() {
                export_window.name.clone()
            } else {
                "window".to_owned()
            };
            let window = Window {
                id: window_id,
                session: session_id,
                index: export_window.index.max(1),
                name: window_name,
                layout,
                active_pane,
                last_pane: None,
                zoomed,
            };
            window_ids.push(window_id);
            new_windows.push(window);
        }
        let active_window = document
            .session
            .active_window
            .and_then(|index| {
                new_windows
                    .iter()
                    .find(|window| window.index == index)
                    .map(|window| window.id)
            })
            .or_else(|| window_ids.first().copied());

        let session = Session {
            id: session_id,
            name: session_name.clone(),
            windows: window_ids,
            active_window,
            last_window: None,
            group: None,
            cols,
            rows,
            created_seq: seq,
            attached_clients: BTreeSet::new(),
        };
        self.sessions.insert(session_id, session);
        for window in new_windows {
            self.windows.insert(window.id, window);
        }
        for pane in new_panes {
            self.panes.insert(pane.id, pane);
        }
        for (pane_id, terminal) in new_terminals {
            self.terminals.insert(pane_id, terminal);
        }
        if let Some(group) = document.session.group
            && self.groups.contains_key(&group)
        {
            self.groups
                .entry(group.clone())
                .or_default()
                .insert(session_id);
            if let Some(session) = self.sessions.get_mut(&session_id) {
                session.group = Some(group);
            }
        }
        self.active_session = Some(session_id);
        let mut effects = spawn_effects;
        effects.extend(self.recompute_session_windows(session_id));
        effects.extend(self.hook_effects("session-created", Some(session_id), active_window, None));
        let response = ResponseData::Imported {
            session: self
                .session_info(session_id)
                .ok_or_else(|| EngineError::Conflict("import failed".to_owned()))?,
        };
        Ok((response, effects))
    }

    // ------------------------------------------------------------------
    // Session groups
    // ------------------------------------------------------------------

    /// Adds sessions to a named group.
    pub fn session_group_add(&mut self, group: &str, targets: Vec<String>) -> EngineResult {
        validate_group_name(group)?;
        if targets.is_empty() {
            return Err(EngineError::Invalid(
                "session group add requires at least one session".to_owned(),
            ));
        }
        let mut ids = Vec::new();
        for target in targets {
            ids.push(self.resolve_session(Some(&target))?);
        }
        for id in &ids {
            if let Some(session) = self.sessions.get(id)
                && let Some(existing) = &session.group
                && existing != group
                && let Some(members) = self.groups.get_mut(existing)
            {
                members.remove(id);
            }
        }
        let members = self.groups.entry(group.to_owned()).or_default();
        for id in &ids {
            members.insert(*id);
            if let Some(session) = self.sessions.get_mut(id) {
                session.group = Some(group.to_owned());
            }
        }
        Ok((ResponseData::Ok, Vec::new()))
    }

    /// Removes sessions from a group.
    pub fn session_group_remove(&mut self, group: &str, targets: Vec<String>) -> EngineResult {
        validate_group_name(group)?;
        let mut ids = Vec::new();
        for target in targets {
            ids.push(self.resolve_session(Some(&target))?);
        }
        for id in ids {
            if let Some(session) = self.sessions.get_mut(&id)
                && session.group.as_deref() == Some(group)
            {
                session.group = None;
            }
            if let Some(members) = self.groups.get_mut(group) {
                members.remove(&id);
            }
        }
        if self
            .groups
            .get(group)
            .is_some_and(|members| members.is_empty())
        {
            self.groups.remove(group);
        }
        Ok((ResponseData::Ok, Vec::new()))
    }

    /// Lists session groups.
    pub fn session_group_list(&self) -> EngineResult {
        let groups = self
            .groups
            .iter()
            .map(|(name, members)| {
                let mut sessions: Vec<String> = members
                    .iter()
                    .filter_map(|id| self.sessions.get(id))
                    .map(|session| session.name.clone())
                    .collect();
                sessions.sort();
                GroupInfo {
                    name: name.clone(),
                    sessions,
                }
            })
            .collect();
        Ok((ResponseData::Groups { groups }, Vec::new()))
    }

    /// Deletes a session group.
    pub fn session_group_delete(&mut self, group: &str) -> EngineResult {
        if let Some(members) = self.groups.remove(group) {
            for id in members {
                if let Some(session) = self.sessions.get_mut(&id)
                    && session.group.as_deref() == Some(group)
                {
                    session.group = None;
                }
            }
        }
        Ok((ResponseData::Ok, Vec::new()))
    }

    // ------------------------------------------------------------------
    // Window operations
    // ------------------------------------------------------------------

    /// Creates a new window in a session.
    pub fn window_new(
        &mut self,
        target: Option<&str>,
        name: Option<String>,
        cwd: Option<PathBuf>,
        command: Option<String>,
        index: Option<u32>,
        no_focus: bool,
    ) -> EngineResult {
        let session_id = self.resolve_session(target)?;
        let name = match name {
            Some(name) => {
                validate_window_name(&name)?;
                name
            }
            None => "shell".to_owned(),
        };
        let existing_indices: Vec<u32> = self
            .sessions
            .get(&session_id)
            .map(|session| {
                session
                    .windows
                    .iter()
                    .filter_map(|id| self.windows.get(id).map(|window| window.index))
                    .collect()
            })
            .unwrap_or_default();
        let window_index = match index {
            Some(0) => {
                return Err(EngineError::Invalid(
                    "window index must be 1 or greater".to_owned(),
                ));
            }
            Some(index) => {
                if existing_indices.contains(&index) {
                    return Err(EngineError::Conflict(format!(
                        "window index {index} already exists"
                    )));
                }
                index
            }
            None => existing_indices.iter().copied().max().unwrap_or(0) + 1,
        };
        let window_id = self.alloc_window_id();
        let pane_id = self.alloc_pane_id();
        let (cols, rows) = {
            let session = self
                .sessions
                .get(&session_id)
                .ok_or_else(|| EngineError::NotFound("session was not found".to_owned()))?;
            (session.cols, session.rows)
        };
        let title = command
            .as_deref()
            .and_then(|cmd| cmd.split_whitespace().next())
            .unwrap_or("shell")
            .to_owned();
        let window = Window {
            id: window_id,
            session: session_id,
            index: window_index,
            name,
            layout: LayoutNode::leaf(pane_id),
            active_pane: Some(pane_id),
            last_pane: None,
            zoomed: None,
        };
        let pane = Pane {
            id: pane_id,
            window: window_id,
            title,
            cwd: cwd.clone(),
            command: command.clone(),
            hidden: false,
            marked: false,
            pid: None,
        };
        let content = content_rect(Rect::new(0, 0, cols, rows), &self.config.ui);
        self.terminals.insert(
            pane_id,
            Terminal::new(
                content.width as usize,
                content.height as usize,
                self.config.scrollback,
            ),
        );
        self.windows.insert(window_id, window);
        self.panes.insert(pane_id, pane);
        {
            let session = self
                .sessions
                .get_mut(&session_id)
                .ok_or_else(|| EngineError::NotFound("session was not found".to_owned()))?;
            session.windows.push(window_id);
            if !no_focus {
                session.last_window = session.active_window;
                session.active_window = Some(window_id);
            }
            session
                .windows
                .sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
        }
        let mut effects = vec![Effect::SpawnPane {
            pane_id,
            cwd,
            command,
            cols: content.width,
            rows: content.height,
        }];
        effects.extend(self.recompute_window_sizes(window_id));
        effects.extend(self.hook_effects(
            "window-created",
            Some(session_id),
            Some(window_id),
            Some(pane_id),
        ));
        effects.extend(self.hook_effects(
            "pane-created",
            Some(session_id),
            Some(window_id),
            Some(pane_id),
        ));
        let response = ResponseData::Window {
            window: self
                .window_info(window_id)
                .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?,
        };
        Ok((response, effects))
    }

    /// Lists windows for a session.
    pub fn window_list(&self, target: Option<&str>) -> EngineResult {
        let session_id = self.resolve_session(target)?;
        let session = self
            .sessions
            .get(&session_id)
            .ok_or_else(|| EngineError::NotFound("session was not found".to_owned()))?;
        let mut windows: Vec<WindowInfo> = session
            .windows
            .iter()
            .filter_map(|id| self.window_info(*id))
            .collect();
        windows.sort_by_key(|window| window.index);
        Ok((ResponseData::Windows { windows }, Vec::new()))
    }

    /// Selects a window by target or next/prev/last.
    pub fn window_select(&mut self, session: Option<&str>, selection: &str) -> EngineResult {
        let (session_id, window_id) = match selection {
            "next" | "prev" | "last" => {
                let session_id = self.resolve_session(session)?;
                let session = self
                    .sessions
                    .get(&session_id)
                    .ok_or_else(|| EngineError::NotFound("session was not found".to_owned()))?;
                let ordered: Vec<WindowId> = {
                    let mut windows: Vec<WindowId> = session.windows.clone();
                    windows.sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
                    windows
                };
                let current_pos = session
                    .active_window
                    .and_then(|active| ordered.iter().position(|id| *id == active))
                    .unwrap_or(0);
                let target_id = match selection {
                    "next" => ordered
                        .get((current_pos + 1) % ordered.len().max(1))
                        .copied(),
                    "prev" => ordered
                        .get((current_pos + ordered.len().saturating_sub(1)) % ordered.len().max(1))
                        .copied(),
                    _ => session.last_window,
                };
                (session_id, target_id)
            }
            other => {
                if let Some(session_raw) = session {
                    let session_id = self.resolve_session(Some(session_raw))?;
                    if let Ok(resolved) = self.resolve_in_session(session_id, other) {
                        (session_id, resolved.window)
                    } else {
                        let resolved = self.resolve(Some(other))?;
                        (resolved.session, resolved.window)
                    }
                } else {
                    let resolved = self.resolve(Some(other))?;
                    (resolved.session, resolved.window)
                }
            }
        };
        let window_id = window_id.ok_or_else(|| {
            EngineError::NotFound(format!("window selection '{selection}' was not found"))
        })?;
        let old_session = self
            .windows
            .get(&window_id)
            .map(|window| window.session)
            .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?;
        let session = self
            .sessions
            .get_mut(&old_session)
            .ok_or_else(|| EngineError::NotFound("session was not found".to_owned()))?;
        if session.active_window != Some(window_id) {
            session.last_window = session.active_window;
            session.active_window = Some(window_id);
        }
        if self.active_session.is_none() {
            self.active_session = Some(old_session);
        }
        let _ = session_id;
        Ok((
            ResponseData::Window {
                window: self
                    .window_info(window_id)
                    .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?,
            },
            Vec::new(),
        ))
    }

    /// Renames a window.
    pub fn window_rename(&mut self, target: Option<&str>, name: &str) -> EngineResult {
        validate_window_name(name)?;
        let window_id = self.resolve_window(target)?;
        if let Some(window) = self.windows.get_mut(&window_id) {
            window.name = name.to_owned();
        }
        Ok((ResponseData::Ok, Vec::new()))
    }

    /// Closes windows or the current window.
    pub fn window_close(&mut self, target: Option<&str>, targets: Vec<String>) -> EngineResult {
        let mut ids = Vec::new();
        if targets.is_empty() {
            ids.push(self.resolve_window(target)?);
        } else {
            for target in targets {
                ids.push(self.resolve_window(Some(&target))?);
            }
        }
        let mut effects = Vec::new();
        let mut seen = HashSet::new();
        for id in ids {
            if seen.insert(id) && self.windows.contains_key(&id) {
                self.close_window(id, &mut effects, true);
            }
        }
        Ok((ResponseData::Ok, effects))
    }

    fn window_close_replacement(
        &self,
        session_id: SessionId,
        closed_id: WindowId,
        closed_index: u32,
    ) -> Option<WindowId> {
        let mut ordered: Vec<WindowId> = self
            .sessions
            .get(&session_id)
            .map(|session| {
                let mut ids = session.windows.clone();
                ids.sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
                ids
            })
            .unwrap_or_default();
        let pos = ordered.iter().position(|id| *id == closed_id)?;
        ordered.retain(|id| *id != closed_id);
        if pos < ordered.len() {
            ordered.get(pos).copied()
        } else if pos > 0 {
            ordered.get(pos - 1).copied()
        } else {
            let _ = closed_index;
            None
        }
    }

    fn renumber_session_windows(&mut self, session_id: SessionId) {
        let mut ordered: Vec<WindowId> = self
            .sessions
            .get(&session_id)
            .map(|session| session.windows.clone())
            .unwrap_or_default();
        ordered.sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
        for (index, id) in ordered.iter().enumerate() {
            if let Some(window) = self.windows.get_mut(id) {
                window.index = index as u32 + 1;
            }
        }
        if let Some(session) = self.sessions.get_mut(&session_id) {
            session.windows = ordered;
        }
    }

    fn close_window(&mut self, window_id: WindowId, effects: &mut Vec<Effect>, kill: bool) {
        let Some(window) = self.windows.get(&window_id).cloned() else {
            return;
        };
        let session_id = window.session;
        let replacement = self.window_close_replacement(session_id, window_id, window.index);
        for pane_id in window.layout.leaves() {
            if self.panes.contains_key(&pane_id) {
                effects.extend(self.hook_effects(
                    "pane-closed",
                    Some(session_id),
                    Some(window_id),
                    Some(pane_id),
                ));
                if kill {
                    effects.push(Effect::KillPane { pane_id });
                }
                self.panes.remove(&pane_id);
                self.terminals.remove(&pane_id);
            }
        }
        effects.extend(self.hook_effects("window-closed", Some(session_id), Some(window_id), None));
        self.windows.remove(&window_id);
        let empty = if let Some(session) = self.sessions.get_mut(&session_id) {
            session.windows.retain(|id| *id != window_id);
            if session.windows.is_empty() {
                true
            } else {
                if session.active_window == Some(window_id) {
                    session.active_window = replacement;
                }
                if session.last_window == Some(window_id) {
                    session.last_window = None;
                }
                false
            }
        } else {
            return;
        };
        if empty {
            self.close_session(session_id, effects, false);
            return;
        }
        self.renumber_session_windows(session_id);
    }

    /// Reorders a window.
    pub fn window_reorder(
        &mut self,
        target: Option<&str>,
        index: Option<u32>,
        before: Option<String>,
        after: Option<String>,
    ) -> EngineResult {
        let window_id = self.resolve_window(target)?;
        let window = self
            .windows
            .get(&window_id)
            .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?;
        let session_id = window.session;
        let anchors = usize::from(index.is_some())
            + usize::from(before.is_some())
            + usize::from(after.is_some());
        if anchors != 1 {
            return Err(EngineError::Invalid(
                "window reorder requires exactly one of --index, --before, or --after".to_owned(),
            ));
        }
        let mut ordered: Vec<WindowId> = self
            .sessions
            .get(&session_id)
            .map(|session| session.windows.clone())
            .unwrap_or_default();
        ordered.sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
        ordered.retain(|id| *id != window_id);
        let position = if let Some(index) = index {
            if index == 0 {
                return Err(EngineError::Invalid(
                    "window index must be 1 or greater".to_owned(),
                ));
            }
            (index as usize - 1).min(ordered.len())
        } else if let Some(before_target) = before {
            let other = self.resolve_window(Some(&before_target))?;
            if self.windows.get(&other).map(|w| w.session) != Some(session_id) {
                return Err(EngineError::Invalid(
                    "--before window must be in the same session".to_owned(),
                ));
            }
            ordered.iter().position(|id| *id == other).unwrap_or(0)
        } else if let Some(after_target) = after {
            let other = self.resolve_window(Some(&after_target))?;
            if self.windows.get(&other).map(|w| w.session) != Some(session_id) {
                return Err(EngineError::Invalid(
                    "--after window must be in the same session".to_owned(),
                ));
            }
            ordered
                .iter()
                .position(|id| *id == other)
                .map_or(ordered.len(), |pos| pos + 1)
        } else {
            0
        };
        ordered.insert(position.min(ordered.len()), window_id);
        for (idx, id) in ordered.iter().enumerate() {
            if let Some(window) = self.windows.get_mut(id) {
                window.index = idx as u32 + 1;
            }
        }
        if let Some(session) = self.sessions.get_mut(&session_id) {
            session.windows = ordered;
        }
        Ok((
            ResponseData::Window {
                window: self
                    .window_info(window_id)
                    .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?,
            },
            Vec::new(),
        ))
    }

    /// Shifts a window left or right in its session's window order.
    pub fn window_shift(&mut self, target: Option<&str>, offset: i32) -> EngineResult {
        let window_id = self.resolve_window(target)?;
        let window = self
            .windows
            .get(&window_id)
            .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?;
        let session_id = window.session;
        let mut ordered: Vec<WindowId> = self
            .sessions
            .get(&session_id)
            .map(|session| session.windows.clone())
            .unwrap_or_default();
        ordered.sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
        let Some(position) = ordered.iter().position(|id| *id == window_id) else {
            return Err(EngineError::NotFound("window was not found".to_owned()));
        };
        if offset < 0 && position == 0 {
            return Err(EngineError::Invalid("window is already first".to_owned()));
        }
        if offset > 0 && position + 1 >= ordered.len() {
            return Err(EngineError::Invalid("window is already last".to_owned()));
        }
        if offset == 0 {
            return Ok((
                ResponseData::Window {
                    window: self
                        .window_info(window_id)
                        .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?,
                },
                Vec::new(),
            ));
        }
        let target_position = (position as isize + offset as isize)
            .clamp(0, ordered.len().saturating_sub(1) as isize)
            as usize;
        let moved = ordered.remove(position);
        ordered.insert(target_position, moved);
        for (idx, id) in ordered.iter().enumerate() {
            if let Some(window) = self.windows.get_mut(id) {
                window.index = idx as u32 + 1;
            }
        }
        if let Some(session) = self.sessions.get_mut(&session_id) {
            session.windows = ordered;
        }
        Ok((
            ResponseData::Window {
                window: self
                    .window_info(window_id)
                    .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?,
            },
            Vec::new(),
        ))
    }

    /// Moves a window to another session.
    pub fn window_move(
        &mut self,
        target: Option<&str>,
        to_session: &str,
        index: Option<u32>,
    ) -> EngineResult {
        let window_id = self.resolve_window(target)?;
        let destination_id = self.resolve_session(Some(to_session))?;
        let source_id = self
            .windows
            .get(&window_id)
            .map(|window| window.session)
            .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?;
        if source_id == destination_id {
            return Err(EngineError::Conflict(
                "window is already in that session".to_owned(),
            ));
        }
        let dest_order_len = self
            .sessions
            .get(&destination_id)
            .map(|session| session.windows.len())
            .unwrap_or(0);
        let destination_position = match index {
            Some(0) => {
                return Err(EngineError::Invalid(
                    "window index must be 1 or greater".to_owned(),
                ));
            }
            Some(index) => (index as usize - 1).min(dest_order_len),
            None => dest_order_len,
        };
        let mut effects = Vec::new();
        let source_will_be_empty = self
            .sessions
            .get(&source_id)
            .is_some_and(|session| session.windows.len() == 1);
        if let Some(source) = self.sessions.get_mut(&source_id) {
            source.windows.retain(|id| *id != window_id);
            if source.active_window == Some(window_id) {
                let replacement = source
                    .windows
                    .iter()
                    .copied()
                    .min_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
                source.last_window = source.active_window;
                source.active_window = replacement;
            }
            let mut ordered = source.windows.clone();
            ordered.sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
            for (idx, id) in ordered.iter().enumerate() {
                if let Some(window) = self.windows.get_mut(id) {
                    window.index = idx as u32 + 1;
                }
            }
            source.windows = ordered;
        }
        if let Some(window) = self.windows.get_mut(&window_id) {
            window.session = destination_id;
        }
        if let Some(dest) = self.sessions.get_mut(&destination_id) {
            let mut ordered = dest.windows.clone();
            ordered.sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |w| w.index));
            ordered.insert(destination_position.min(ordered.len()), window_id);
            for (idx, id) in ordered.iter().enumerate() {
                if let Some(window) = self.windows.get_mut(id) {
                    window.index = idx as u32 + 1;
                }
            }
            dest.windows = ordered;
            if dest.active_window.is_none() {
                dest.active_window = Some(window_id);
            }
        }
        if source_will_be_empty {
            self.close_session(source_id, &mut effects, false);
        }
        effects.extend(self.recompute_session_windows(destination_id));
        Ok((
            ResponseData::Window {
                window: self
                    .window_info(window_id)
                    .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?,
            },
            effects,
        ))
    }

    // ------------------------------------------------------------------
    // Pane operations
    // ------------------------------------------------------------------

    /// Splits a pane.
    pub fn pane_split(
        &mut self,
        target: Option<&str>,
        direction: Direction,
        size: Option<PaneSize>,
        cwd: Option<PathBuf>,
        command: Option<String>,
        no_focus: bool,
    ) -> EngineResult {
        let (target_pane, window_id, session_id) = self.resolve_pane(target)?;
        let (cols, rows) = {
            let session = self
                .sessions
                .get(&session_id)
                .ok_or_else(|| EngineError::NotFound("session was not found".to_owned()))?;
            (session.cols, session.rows)
        };
        let area = Rect::new(0, 0, cols, rows);
        let new_pane_id = self.alloc_pane_id();
        let (layout_ok, final_rect) = {
            let window = self
                .windows
                .get_mut(&window_id)
                .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?;
            window.zoomed = None;
            let ok = window
                .layout
                .split(target_pane, new_pane_id, direction, size, area);
            let rect = self.windows.get(&window_id).and_then(|window| {
                let area = self.window_area(session_id);
                window
                    .layout
                    .rects(area, &HashSet::new())
                    .into_iter()
                    .find(|(pane, _)| *pane == new_pane_id)
                    .map(|(_, rect)| rect)
            });
            (ok, rect)
        };
        if !layout_ok {
            return Err(EngineError::NotFound(
                "target pane was not found in its window layout".to_owned(),
            ));
        }
        let rect = final_rect.unwrap_or(Rect::new(0, 0, cols.max(1), rows.max(1)));
        let content = content_rect(rect, &self.config.ui);
        let spawn_cols = content.width.max(1);
        let spawn_rows = content.height.max(1);
        let title = command
            .as_deref()
            .and_then(|cmd| cmd.split_whitespace().next())
            .unwrap_or("shell")
            .to_owned();
        let pane = Pane {
            id: new_pane_id,
            window: window_id,
            title,
            cwd: cwd.clone(),
            command: command.clone(),
            hidden: false,
            marked: false,
            pid: None,
        };
        self.terminals.insert(
            new_pane_id,
            Terminal::new(
                spawn_cols as usize,
                spawn_rows as usize,
                self.config.scrollback,
            ),
        );
        self.panes.insert(new_pane_id, pane);
        if let Some(window) = self.windows.get_mut(&window_id)
            && !no_focus
        {
            window.last_pane = window.active_pane;
            window.active_pane = Some(new_pane_id);
        }
        let mut effects = vec![Effect::SpawnPane {
            pane_id: new_pane_id,
            cwd,
            command,
            cols: spawn_cols,
            rows: spawn_rows,
        }];
        effects.extend(self.recompute_window_sizes(window_id));
        effects.extend(self.hook_effects(
            "pane-created",
            Some(session_id),
            Some(window_id),
            Some(new_pane_id),
        ));
        Ok((
            ResponseData::Pane {
                pane: Box::new(
                    self.pane_info(new_pane_id)
                        .ok_or_else(|| EngineError::NotFound("pane was not found".to_owned()))?,
                ),
            },
            effects,
        ))
    }

    /// Closes panes or the current pane.
    pub fn pane_close(&mut self, target: Option<&str>, targets: Vec<String>) -> EngineResult {
        let mut ids = Vec::new();
        if targets.is_empty() {
            ids.push(self.resolve_pane(target)?.0);
        } else {
            for target in targets {
                ids.push(self.resolve_pane(Some(&target))?.0);
            }
        }
        let mut effects = Vec::new();
        let mut seen = HashSet::new();
        for id in ids {
            if seen.insert(id) && self.panes.contains_key(&id) {
                self.close_pane(id, &mut effects, true);
            }
        }
        Ok((ResponseData::Ok, effects))
    }

    fn close_pane(&mut self, pane_id: PaneId, effects: &mut Vec<Effect>, kill: bool) {
        let Some(pane) = self.panes.get(&pane_id).cloned() else {
            return;
        };
        let Some(window) = self.windows.get(&pane.window).cloned() else {
            return;
        };
        let window_id = window.id;
        let session_id = window.session;
        let replacement = self.window_close_replacement(session_id, window_id, window.index);
        effects.extend(self.hook_effects(
            "pane-closed",
            Some(session_id),
            Some(window_id),
            Some(pane_id),
        ));
        if kill {
            effects.push(Effect::KillPane { pane_id });
        }
        if let Some(window) = self.windows.get_mut(&window_id) {
            match window.layout.remove_leaf(pane_id) {
                RemoveResult::RemovedSingle => {
                    self.windows.remove(&window_id);
                    self.panes.remove(&pane_id);
                    self.terminals.remove(&pane_id);
                    effects.extend(self.hook_effects(
                        "window-closed",
                        Some(session_id),
                        Some(window_id),
                        None,
                    ));
                    let empty = if let Some(session) = self.sessions.get_mut(&session_id) {
                        session.windows.retain(|id| *id != window_id);
                        if session.active_window == Some(window_id) {
                            session.active_window = replacement;
                        }
                        if session.last_window == Some(window_id) {
                            session.last_window = None;
                        }
                        session.windows.is_empty()
                    } else {
                        false
                    };
                    if empty {
                        self.close_session(session_id, effects, false);
                    } else {
                        self.renumber_session_windows(session_id);
                    }
                    return;
                }
                RemoveResult::Removed => {}
                RemoveResult::NotFound => return,
            }
            if window.zoomed == Some(pane_id) {
                window.zoomed = None;
            }
            if window.active_pane == Some(pane_id) {
                window.active_pane = window.layout.leaves().first().copied();
            }
            if window.last_pane == Some(pane_id) {
                window.last_pane = None;
            }
        }
        self.panes.remove(&pane_id);
        self.terminals.remove(&pane_id);
        effects.extend(self.recompute_window_sizes(window_id));
    }

    /// Handles PTY exit for a pane.
    pub fn pane_exited(&mut self, pane_id: PaneId) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.panes.contains_key(&pane_id) {
            self.close_pane(pane_id, &mut effects, false);
        }
        effects
    }

    /// Focuses a specific pane by target.
    pub fn pane_select(&mut self, target: Option<&str>) -> EngineResult {
        let (pane_id, window_id, _session_id) = self.resolve_pane(target)?;
        if let Some(window) = self.windows.get_mut(&window_id) {
            if window.active_pane != Some(pane_id) {
                window.last_pane = window.active_pane;
                window.active_pane = Some(pane_id);
            }
            if window.zoomed != Some(pane_id) {
                window.zoomed = None;
            }
        }
        let effects = self.recompute_window_sizes(window_id);
        Ok((
            ResponseData::Pane {
                pane: Box::new(
                    self.pane_info(pane_id)
                        .ok_or_else(|| EngineError::NotFound("pane was not found".to_owned()))?,
                ),
            },
            effects,
        ))
    }

    /// Moves focus between panes.
    pub fn pane_focus(&mut self, target: Option<&str>, direction: FocusDirection) -> EngineResult {
        let (pane_id, window_id, _session_id) = self.resolve_pane(target)?;
        let rects = self.visible_rects(window_id);
        let next = match direction {
            FocusDirection::Next | FocusDirection::Prev => {
                let leaves = self
                    .windows
                    .get(&window_id)
                    .map(|window| window.layout.leaves())
                    .unwrap_or_default();
                if leaves.is_empty() {
                    None
                } else {
                    let pos = leaves.iter().position(|id| *id == pane_id).unwrap_or(0);
                    let next_pos = if matches!(direction, FocusDirection::Next) {
                        (pos + 1) % leaves.len()
                    } else {
                        (pos + leaves.len() - 1) % leaves.len()
                    };
                    Some(leaves[next_pos])
                }
            }
            FocusDirection::Last => self
                .windows
                .get(&window_id)
                .and_then(|window| window.last_pane),
            other => find_focus(&rects, pane_id, other),
        };
        let next = next
            .ok_or_else(|| EngineError::NotFound("no pane exists in that direction".to_owned()))?;
        if let Some(window) = self.windows.get_mut(&window_id) {
            if window.active_pane != Some(next) {
                window.last_pane = window.active_pane;
                window.active_pane = Some(next);
            }
            if let Some(zoomed) = window.zoomed
                && zoomed != next
            {
                window.zoomed = None;
            }
        }
        let effects = self.recompute_window_sizes(window_id);
        Ok((
            ResponseData::Pane {
                pane: Box::new(
                    self.pane_info(next)
                        .ok_or_else(|| EngineError::NotFound("pane was not found".to_owned()))?,
                ),
            },
            effects,
        ))
    }

    /// Swaps two panes.
    pub fn pane_swap(&mut self, target: Option<&str>, with: &str) -> EngineResult {
        let (first, first_window, _first_session) = self.resolve_pane(target)?;
        let (second, second_window, _second_session) = self.resolve_pane(Some(with))?;
        if first == second {
            return Err(EngineError::Invalid(
                "cannot swap a pane with itself".to_owned(),
            ));
        }
        let mut effects = Vec::new();
        if first_window == second_window {
            if let Some(window) = self.windows.get_mut(&first_window) {
                window.layout.swap_leaves(first, second);
            }
            effects.extend(self.recompute_window_sizes(first_window));
        } else {
            if let Some(window) = self.windows.get_mut(&first_window) {
                window.layout.replace_leaf(first, second);
                if window.active_pane == Some(first) {
                    window.active_pane = Some(second);
                }
                if window.last_pane == Some(first) {
                    window.last_pane = Some(second);
                }
                if window.zoomed == Some(first) {
                    window.zoomed = Some(second);
                }
            }
            if let Some(window) = self.windows.get_mut(&second_window) {
                window.layout.replace_leaf(second, first);
                if window.active_pane == Some(second) {
                    window.active_pane = Some(first);
                }
                if window.last_pane == Some(second) {
                    window.last_pane = Some(first);
                }
                if window.zoomed == Some(second) {
                    window.zoomed = Some(first);
                }
            }
            if let Some(pane) = self.panes.get_mut(&first) {
                pane.window = second_window;
            }
            if let Some(pane) = self.panes.get_mut(&second) {
                pane.window = first_window;
            }
            effects.extend(self.recompute_window_sizes(first_window));
            effects.extend(self.recompute_window_sizes(second_window));
        }
        Ok((ResponseData::Ok, effects))
    }

    /// Moves a pane to another window or repositions it within the same window.
    pub fn pane_move(
        &mut self,
        target: Option<&str>,
        to_window: &str,
        _index: Option<u32>,
        before: Option<String>,
        after: Option<String>,
    ) -> EngineResult {
        let (pane_id, source_window, source_session) = self.resolve_pane(target)?;
        let destination_window = self.resolve_window(Some(to_window))?;
        let destination_session = self
            .windows
            .get(&destination_window)
            .map(|window| window.session)
            .ok_or_else(|| EngineError::NotFound("destination window was not found".to_owned()))?;
        if before.is_some() && after.is_some() {
            return Err(EngineError::Invalid(
                "pane move accepts only one of --before or --after".to_owned(),
            ));
        }
        if source_window == destination_window {
            let leaves = self
                .windows
                .get(&source_window)
                .map(|window| window.layout.leaves())
                .unwrap_or_default();
            if leaves.len() <= 1 {
                return Err(EngineError::Conflict(
                    "pane has no other position in a single-pane window".to_owned(),
                ));
            }
            let anchor_pane = if let Some(anchor) = before.as_ref().or(after.as_ref()) {
                let (anchor_id, anchor_window, _) = self.resolve_pane(Some(anchor))?;
                if anchor_window != source_window {
                    return Err(EngineError::Invalid(
                        "anchor pane must be in the destination window".to_owned(),
                    ));
                }
                if anchor_id == pane_id {
                    return Err(EngineError::Invalid(
                        "cannot move a pane relative to itself".to_owned(),
                    ));
                }
                anchor_id
            } else {
                let active = self
                    .windows
                    .get(&source_window)
                    .and_then(|window| window.active_pane);
                match active {
                    Some(active) if active != pane_id => active,
                    _ => leaves
                        .iter()
                        .copied()
                        .find(|id| *id != pane_id)
                        .ok_or_else(|| {
                            EngineError::NotFound(
                                "destination window has no anchor pane".to_owned(),
                            )
                        })?,
                }
            };
            let direction = if before.is_some() {
                Direction::Left
            } else {
                Direction::Right
            };
            let area = self.window_area(source_session);
            if let Some(window) = self.windows.get_mut(&source_window) {
                match window.layout.remove_leaf(pane_id) {
                    RemoveResult::Removed => {}
                    RemoveResult::RemovedSingle | RemoveResult::NotFound => {
                        return Err(EngineError::NotFound("pane was not found".to_owned()));
                    }
                }
                window.zoomed = None;
                if !window
                    .layout
                    .split(anchor_pane, pane_id, direction, None, area)
                {
                    return Err(EngineError::NotFound(
                        "anchor pane was not found".to_owned(),
                    ));
                }
            }
            if let Some(pane) = self.panes.get_mut(&pane_id) {
                pane.window = source_window;
                pane.hidden = false;
            }
            let effects = self.recompute_window_sizes(source_window);
            return Ok((ResponseData::Ok, effects));
        }
        let anchor_pane = if let Some(before) = &before {
            self.resolve_pane(Some(before))?.0
        } else if let Some(after) = &after {
            self.resolve_pane(Some(after))?.0
        } else {
            self.windows
                .get(&destination_window)
                .and_then(|window| window.active_pane)
                .ok_or_else(|| {
                    EngineError::NotFound("destination window has no panes".to_owned())
                })?
        };
        let anchor_window = self
            .panes
            .get(&anchor_pane)
            .map(|pane| pane.window)
            .ok_or_else(|| EngineError::NotFound("anchor pane was not found".to_owned()))?;
        if anchor_window != destination_window {
            return Err(EngineError::Invalid(
                "anchor pane must be in the destination window".to_owned(),
            ));
        }
        let mut effects = Vec::new();
        let source_will_be_empty = self
            .windows
            .get(&source_window)
            .is_some_and(|window| window.layout.leaves().len() == 1);
        if !source_will_be_empty {
            if let Some(window) = self.windows.get_mut(&source_window) {
                match window.layout.remove_leaf(pane_id) {
                    RemoveResult::Removed => {}
                    RemoveResult::RemovedSingle => {}
                    RemoveResult::NotFound => {
                        return Err(EngineError::NotFound("pane was not found".to_owned()));
                    }
                }
                if window.zoomed == Some(pane_id) {
                    window.zoomed = None;
                }
                if window.active_pane == Some(pane_id) {
                    window.active_pane = window.layout.leaves().first().copied();
                }
            }
            effects.extend(self.recompute_window_sizes(source_window));
        } else {
            let source_index = self
                .windows
                .get(&source_window)
                .map_or(0, |window| window.index);
            let replacement =
                self.window_close_replacement(source_session, source_window, source_index);
            if let Some(window) = self.windows.get_mut(&source_window) {
                window.layout.remove_leaf(pane_id);
            }
            self.windows.remove(&source_window);
            effects.extend(self.hook_effects(
                "window-closed",
                Some(source_session),
                Some(source_window),
                None,
            ));
            let empty = if let Some(session) = self.sessions.get_mut(&source_session) {
                session.windows.retain(|id| *id != source_window);
                if session.active_window == Some(source_window) {
                    session.active_window = replacement;
                }
                if session.last_window == Some(source_window) {
                    session.last_window = None;
                }
                session.windows.is_empty()
            } else {
                false
            };
            if empty {
                self.close_session(source_session, &mut effects, false);
            } else {
                self.renumber_session_windows(source_session);
            }
        }
        let direction = if before.is_some() {
            Direction::Left
        } else {
            Direction::Right
        };
        let area = self.window_area(destination_session);
        if let Some(window) = self.windows.get_mut(&destination_window) {
            window.zoomed = None;
            let _ = window
                .layout
                .split(anchor_pane, pane_id, direction, None, area);
        }
        if let Some(pane) = self.panes.get_mut(&pane_id) {
            pane.window = destination_window;
            pane.hidden = false;
        }
        effects.extend(self.recompute_window_sizes(destination_window));
        Ok((ResponseData::Ok, effects))
    }

    /// Zooms or restores a pane.
    pub fn pane_zoom(&mut self, target: Option<&str>, mode: Option<bool>) -> EngineResult {
        let (pane_id, window_id, _session) = self.resolve_pane(target)?;
        let new_zoom = {
            let window = self
                .windows
                .get_mut(&window_id)
                .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?;
            let zoomed = match mode {
                Some(true) => Some(pane_id),
                Some(false) => None,
                None => {
                    if window.zoomed == Some(pane_id) {
                        None
                    } else {
                        Some(pane_id)
                    }
                }
            };
            window.zoomed = zoomed;
            zoomed
        };
        if (mode == Some(true) || new_zoom.is_some())
            && let Some(window) = self.windows.get_mut(&window_id)
        {
            window.active_pane = Some(pane_id);
        }
        let effects = self.recompute_window_sizes(window_id);
        Ok((
            ResponseData::Pane {
                pane: Box::new(
                    self.pane_info(pane_id)
                        .ok_or_else(|| EngineError::NotFound("pane was not found".to_owned()))?,
                ),
            },
            effects,
        ))
    }

    /// Resizes a pane.
    pub fn pane_resize(
        &mut self,
        target: Option<&str>,
        grow: bool,
        direction: Direction,
        amount: PaneSize,
    ) -> EngineResult {
        let (pane_id, window_id, session_id) = self.resolve_pane(target)?;
        let area = self.window_area(session_id);
        let changed = {
            let window = self
                .windows
                .get_mut(&window_id)
                .ok_or_else(|| EngineError::NotFound("window was not found".to_owned()))?;
            window.layout.resize(pane_id, direction, grow, amount, area)
        };
        if !changed {
            return Err(EngineError::Invalid(format!(
                "pane cannot be resized further toward '{direction}'"
            )));
        }
        let effects = self.recompute_window_sizes(window_id);
        Ok((
            ResponseData::Pane {
                pane: Box::new(
                    self.pane_info(pane_id)
                        .ok_or_else(|| EngineError::NotFound("pane was not found".to_owned()))?,
                ),
            },
            effects,
        ))
    }

    /// Lists panes.
    pub fn pane_list(&self, target: Option<&str>, all: bool) -> EngineResult {
        let mut panes = Vec::new();
        if all {
            let mut ids: Vec<PaneId> = self.panes.keys().copied().collect();
            ids.sort_by_key(|id| {
                let pane = self.panes.get(id);
                let window = pane.and_then(|pane| self.windows.get(&pane.window));
                let session = window.and_then(|window| self.sessions.get(&window.session));
                (
                    session.map_or(0, |s| s.created_seq),
                    window.map_or(0, |w| w.index),
                    pane.map_or(0, |p| p.id.raw()),
                )
            });
            for id in ids {
                if let Some(info) = self.pane_info(id) {
                    panes.push(info);
                }
            }
        } else {
            let resolved = self.resolve(target)?;
            let window_ids: Vec<WindowId> = match (resolved.window, resolved.session) {
                (Some(window), _) => vec![window],
                (None, session) => self
                    .sessions
                    .get(&session)
                    .map(|session| session.windows.clone())
                    .unwrap_or_default(),
            };
            for window_id in window_ids {
                if let Some(window) = self.windows.get(&window_id) {
                    for pane_id in window.layout.leaves() {
                        if let Some(info) = self.pane_info(pane_id) {
                            panes.push(info);
                        }
                    }
                }
            }
        }
        Ok((ResponseData::Panes { panes }, Vec::new()))
    }

    /// Captures pane content.
    pub fn pane_capture(
        &self,
        target: Option<&str>,
        scrollback: bool,
        lines: Option<u32>,
    ) -> EngineResult {
        let (pane_id, _window, _session) = self.resolve_pane(target)?;
        let content = self
            .terminals
            .get(&pane_id)
            .map(|terminal| terminal.capture(scrollback, lines.map(|lines| lines as usize)))
            .unwrap_or_default();
        Ok((ResponseData::Capture { content }, Vec::new()))
    }

    /// Fetches structured terminal history for interactive text modes.
    pub fn pane_history(&self, target: Option<&str>) -> EngineResult {
        let (pane_id, _window, _session) = self.resolve_pane(target)?;
        let terminal = self
            .terminals
            .get(&pane_id)
            .ok_or_else(|| EngineError::NotFound("pane terminal was not found".to_owned()))?;
        let rows = terminal.history_rows();
        let scrollback_len = terminal.scrollback_len();
        let viewport_top_line = terminal.viewport_top_line();
        let base_line = viewport_top_line.saturating_sub(scrollback_len as u64);
        let lines = rows
            .into_iter()
            .map(|row| HistoryLine {
                text: row.text,
                ansi: row.ansi,
                wrapped: row.wrapped,
            })
            .collect();
        let history = PaneHistory {
            pane_id: pane_id.to_string(),
            cols: terminal.cols().min(u16::MAX as usize) as u16,
            rows: terminal.rows().min(u16::MAX as usize) as u16,
            scrollback_len,
            viewport_top_line,
            base_line,
            revision: terminal.revision(),
            cursor_x: terminal.cursor_x().min(u16::MAX as usize) as u16,
            cursor_y: terminal.cursor_y().min(u16::MAX as usize) as u16,
            lines,
        };
        Ok((ResponseData::PaneHistory { history }, Vec::new()))
    }

    /// Sends bytes to a pane.
    pub fn pane_send(&mut self, target: Option<&str>, data: Vec<u8>) -> EngineResult {
        let (pane_id, _window, _session) = self.resolve_pane(target)?;
        if data.is_empty() {
            return Err(EngineError::Invalid("nothing to send".to_owned()));
        }
        Ok((ResponseData::Ok, vec![Effect::WritePane { pane_id, data }]))
    }

    /// Hides or restores a pane.
    pub fn pane_set_hidden(&mut self, target: Option<&str>, hidden: bool) -> EngineResult {
        let (pane_id, window_id, _session) = self.resolve_pane(target)?;
        if hidden {
            let leaves = self
                .windows
                .get(&window_id)
                .map(|window| window.layout.leaves())
                .unwrap_or_default();
            let visible_count = leaves
                .iter()
                .filter(|id| self.panes.get(id).is_some_and(|pane| !pane.hidden))
                .count();
            if visible_count <= 1 && !self.panes.get(&pane_id).is_some_and(|pane| pane.hidden) {
                return Err(EngineError::Conflict(
                    "cannot hide the last visible pane in a window; close the window instead"
                        .to_owned(),
                ));
            }
        }
        if let Some(pane) = self.panes.get_mut(&pane_id) {
            pane.hidden = hidden;
        }
        if hidden && let Some(window) = self.windows.get_mut(&window_id) {
            if window.zoomed == Some(pane_id) {
                window.zoomed = None;
            }
            if window.active_pane == Some(pane_id) {
                window.active_pane = None;
            }
        }
        let effects = self.recompute_window_sizes(window_id);
        Ok((
            ResponseData::Pane {
                pane: Box::new(
                    self.pane_info(pane_id)
                        .ok_or_else(|| EngineError::NotFound("pane was not found".to_owned()))?,
                ),
            },
            effects,
        ))
    }

    /// Toggles the marked state of a pane.
    pub fn pane_mark(&mut self, target: Option<&str>) -> EngineResult {
        let (pane_id, _window, _session) = self.resolve_pane(target)?;
        let marked = if let Some(pane) = self.panes.get_mut(&pane_id) {
            pane.marked = !pane.marked;
            pane.marked
        } else {
            false
        };
        let _ = marked;
        Ok((
            ResponseData::Pane {
                pane: Box::new(
                    self.pane_info(pane_id)
                        .ok_or_else(|| EngineError::NotFound("pane was not found".to_owned()))?,
                ),
            },
            Vec::new(),
        ))
    }

    // ------------------------------------------------------------------
    // Buffers
    // ------------------------------------------------------------------

    /// Lists buffers.
    pub fn buffer_list(&self) -> EngineResult {
        let buffers = self
            .buffers
            .iter()
            .map(|(name, content)| BufferInfo {
                name: name.clone(),
                size: content.len(),
            })
            .collect();
        Ok((ResponseData::Buffers { buffers }, Vec::new()))
    }

    /// Shows a buffer's content.
    pub fn buffer_show(&self, name: &str) -> EngineResult {
        let content = self
            .buffers
            .get(name)
            .ok_or_else(|| EngineError::NotFound(format!("buffer '{name}' was not found")))?
            .clone();
        Ok((
            ResponseData::BufferContent {
                name: name.to_owned(),
                content,
            },
            Vec::new(),
        ))
    }

    /// Creates or replaces a buffer.
    pub fn buffer_set(&mut self, name: &str, data: String) -> EngineResult {
        if name.trim().is_empty() {
            return Err(EngineError::Invalid(
                "buffer name cannot be empty".to_owned(),
            ));
        }
        self.buffers.insert(name.to_owned(), data);
        Ok((ResponseData::Ok, Vec::new()))
    }

    /// Pastes a buffer into a pane.
    pub fn buffer_paste(&mut self, name: &str, target: Option<&str>, enter: bool) -> EngineResult {
        let (pane_id, _window, _session) = self.resolve_pane(target)?;
        let content = self
            .buffers
            .get(name)
            .ok_or_else(|| EngineError::NotFound(format!("buffer '{name}' was not found")))?;
        let mut bytes = content.as_bytes().to_vec();
        if enter {
            bytes.push(b'\r');
        }
        Ok((
            ResponseData::Ok,
            vec![Effect::WritePane {
                pane_id,
                data: bytes,
            }],
        ))
    }

    /// Deletes buffers.
    pub fn buffer_delete(&mut self, names: Vec<String>) -> EngineResult {
        if names.is_empty() {
            return Err(EngineError::Invalid(
                "buffer delete requires at least one buffer name".to_owned(),
            ));
        }
        for name in names {
            if self.buffers.remove(&name).is_none() {
                return Err(EngineError::NotFound(format!(
                    "buffer '{name}' was not found"
                )));
            }
        }
        Ok((ResponseData::Ok, Vec::new()))
    }

    // ------------------------------------------------------------------
    // Hooks
    // ------------------------------------------------------------------

    /// Lists hooks.
    pub fn hook_list(&self) -> EngineResult {
        let hooks = self
            .hooks
            .iter()
            .map(|hook| HookInfo {
                id: hook.id.clone(),
                event: hook.event.clone(),
                run: hook.run.clone(),
                source: match hook.source {
                    HookSource::Config => "config".to_owned(),
                    HookSource::Runtime => "runtime".to_owned(),
                },
            })
            .collect();
        Ok((ResponseData::Hooks { hooks }, Vec::new()))
    }

    /// Adds a runtime hook.
    pub fn hook_add(&mut self, event: &str, run: &str) -> EngineResult {
        if event.trim().is_empty() {
            return Err(EngineError::Invalid(
                "hook event name cannot be empty".to_owned(),
            ));
        }
        if run.trim().is_empty() {
            return Err(EngineError::Invalid(
                "hook command cannot be empty".to_owned(),
            ));
        }
        let id = format!("hook-{}", self.next_runtime_hook_id);
        self.next_runtime_hook_id += 1;
        let hook = StoredHook {
            id: id.clone(),
            event: event.to_owned(),
            run: run.to_owned(),
            source: HookSource::Runtime,
        };
        self.hooks.push(hook.clone());
        self.persist_runtime_hooks()?;
        Ok((
            ResponseData::Hook {
                hook: HookInfo {
                    id,
                    event: hook.event,
                    run: hook.run,
                    source: "runtime".to_owned(),
                },
            },
            Vec::new(),
        ))
    }

    /// Removes a hook by id.
    pub fn hook_remove(&mut self, id: &str) -> EngineResult {
        let Some(position) = self.hooks.iter().position(|hook| hook.id == id) else {
            return Err(EngineError::NotFound(format!("hook '{id}' was not found")));
        };
        if self.hooks[position].source == HookSource::Config {
            return Err(EngineError::Conflict(
                "hooks loaded from config.kdl must be removed from the configuration file"
                    .to_owned(),
            ));
        }
        self.hooks.remove(position);
        self.persist_runtime_hooks()?;
        Ok((ResponseData::Ok, Vec::new()))
    }

    /// Returns matching hook commands for `hook test`.
    pub fn hook_commands_for_test(&self, event: &str) -> Vec<HookInfo> {
        self.hooks
            .iter()
            .filter(|hook| hook.event == event)
            .map(|hook| HookInfo {
                id: hook.id.clone(),
                event: hook.event.clone(),
                run: hook.run.clone(),
                source: match hook.source {
                    HookSource::Config => "config".to_owned(),
                    HookSource::Runtime => "runtime".to_owned(),
                },
            })
            .collect()
    }

    /// Builds hook test result records from executed commands.
    pub fn hook_test_response(results: Vec<HookTestResult>) -> EngineResult {
        Ok((ResponseData::HookTest { results }, Vec::new()))
    }

    // ------------------------------------------------------------------
    // Server/runtime integration helpers
    // ------------------------------------------------------------------

    /// Finds the session that owns a pane.
    pub fn pane_session(&self, pane_id: PaneId) -> Option<SessionId> {
        let pane = self.panes.get(&pane_id)?;
        self.windows.get(&pane.window).map(|window| window.session)
    }

    /// Sets the stored process id for a pane.
    pub fn set_pane_pid(&mut self, pane_id: PaneId, pid: Option<u32>) {
        if let Some(pane) = self.panes.get_mut(&pane_id) {
            pane.pid = pid;
        }
    }

    /// Builds the LUGTERM_* environment variables for a pane.
    pub fn pane_env(&self, pane_id: PaneId) -> Vec<(String, String)> {
        let mut env = Vec::new();
        let Some(pane) = self.panes.get(&pane_id) else {
            return env;
        };
        let Some(window) = self.windows.get(&pane.window) else {
            return env;
        };
        let Some(session) = self.sessions.get(&window.session) else {
            return env;
        };
        env.push(("LUGTERM_SESSION".to_owned(), session.name.clone()));
        env.push(("LUGTERM_SESSION_ID".to_owned(), session.id.to_string()));
        env.push(("LUGTERM_WINDOW".to_owned(), window.name.clone()));
        env.push(("LUGTERM_WINDOW_ID".to_owned(), window.id.to_string()));
        env.push(("LUGTERM_WINDOW_INDEX".to_owned(), window.index.to_string()));
        env.push(("LUGTERM_PANE".to_owned(), format!("%{}", pane.id.raw())));
        env.push(("LUGTERM_PANE_ID".to_owned(), pane.id.to_string()));
        env
    }

    /// Returns the active pane of a session's active window.
    pub fn active_pane_for_session(&self, session_id: SessionId) -> Option<PaneId> {
        let session = self.sessions.get(&session_id)?;
        let window = session.active_window?;
        let window = self.windows.get(&window)?;
        window
            .active_pane
            .or_else(|| window.layout.leaves().first().copied())
    }

    /// Gets a clone of a session's name.
    pub fn session_name(&self, session_id: SessionId) -> Option<String> {
        self.sessions.get(&session_id).map(|s| s.name.clone())
    }

    /// Sets session content size and resizes all windows.
    pub fn set_session_size(&mut self, session_id: SessionId, cols: u16, rows: u16) -> Vec<Effect> {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if let Some(session) = self.sessions.get_mut(&session_id) {
            if session.cols == cols && session.rows == rows {
                return Vec::new();
            }
            session.cols = cols;
            session.rows = rows;
        } else {
            return Vec::new();
        }
        self.recompute_session_windows(session_id)
    }

    /// Feeds PTY output into a pane terminal and returns response effects.
    pub fn feed_pane_output(&mut self, pane_id: PaneId, data: &[u8]) -> Vec<Effect> {
        let responses = match self.terminals.get_mut(&pane_id) {
            Some(terminal) => terminal.feed(data),
            None => return Vec::new(),
        };
        if responses.is_empty() {
            Vec::new()
        } else {
            vec![Effect::WritePane {
                pane_id,
                data: responses,
            }]
        }
    }

    /// Returns the leader key specification from configuration.
    pub fn leader_key(&self) -> LeaderKey {
        LeaderKey::parse(&self.config.leader).unwrap_or(LeaderKey {
            ctrl: false,
            alt: true,
            ch: ' ',
        })
    }

    /// Builds an attach snapshot for a session.
    pub fn snapshot(&self, session_id: SessionId) -> Option<Snapshot> {
        let session = self.sessions.get(&session_id)?;
        let mut windows: Vec<WindowSummary> = session
            .windows
            .iter()
            .filter_map(|id| {
                let window = self.windows.get(id)?;
                let leaves = window.layout.leaves();
                let running = leaves
                    .iter()
                    .filter(|pane_id| {
                        self.panes.get(pane_id).is_some_and(|pane| {
                            activity::inspect_pane(
                                pane.pid,
                                pane.command.as_deref(),
                                false,
                                None,
                                &self.config.ui.activity,
                            )
                            .state
                                == activity::ActivityState::Running
                        })
                    })
                    .count();
                Some(WindowSummary {
                    id: window.id.to_string(),
                    index: window.index,
                    name: window.name.clone(),
                    active: session.active_window == Some(*id),
                    panes: leaves.len(),
                    running,
                })
            })
            .collect();
        windows.sort_by_key(|window| window.index);
        let active_window_id = session.active_window;
        let active_window = active_window_id.and_then(|id| self.windows.get(&id));
        let width = session.cols;
        let height = session.rows;
        let mut panes = Vec::new();
        if let Some(window) = active_window {
            let rects = self.visible_rects(window.id);
            let active_pane = window.active_pane;
            for (pane_id, rect) in rects {
                let Some(terminal) = self.terminals.get(&pane_id) else {
                    continue;
                };
                let cols = terminal.cols().max(1) as u16;
                let rows = terminal.rows().max(1) as u16;
                let cursor_x = terminal.cursor_x().min(cols as usize - 1) as u16;
                let cursor_y = terminal.cursor_y().min(rows as usize - 1) as u16;
                let content = self.content_rect(rect);
                let leaves = window.layout.leaves();
                let index = leaves
                    .iter()
                    .position(|id| *id == pane_id)
                    .map_or(0, |value| value as u32 + 1);
                let pane = self.panes.get(&pane_id);
                let activity = pane
                    .map(|pane| {
                        activity::inspect_pane(
                            pane.pid,
                            pane.command.as_deref(),
                            false,
                            None,
                            &self.config.ui.activity,
                        )
                    })
                    .unwrap_or_default();
                panes.push(PaneView {
                    id: pane_id.to_string(),
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                    active: active_pane == Some(pane_id),
                    zoomed: window.zoomed == Some(pane_id),
                    lines: terminal.render_ansi_lines(),
                    cursor_x,
                    cursor_y,
                    cursor_visible: terminal.cursor_visible() && active_pane == Some(pane_id),
                    app_cursor: terminal.application_cursor(),
                    index,
                    title: pane.map(|pane| pane.title.clone()).unwrap_or_default(),
                    cwd: pane
                        .and_then(|pane| pane.cwd.as_ref())
                        .map(|path| path.display().to_string()),
                    marked: pane.is_some_and(|pane| pane.marked),
                    activity,
                    content_x: content.x,
                    content_y: content.y,
                    content_width: content.width,
                    content_height: content.height,
                    viewport_top_line: terminal.viewport_top_line(),
                    revision: terminal.revision(),
                    scrollback_len: terminal.scrollback_len().min(u64::MAX as usize) as u64,
                    total_lines: terminal
                        .scrollback_len()
                        .saturating_add(terminal.rows())
                        .min(u64::MAX as usize) as u64,
                });
            }
        }
        let marked: Vec<String> = self
            .panes
            .values()
            .filter(|pane| pane.marked)
            .map(|pane| pane.id.to_string())
            .collect();
        let mut sessions: Vec<SessionInfo> = self
            .sessions
            .keys()
            .filter_map(|id| self.session_info(*id))
            .collect();
        sessions.sort_by(|a, b| {
            a.created_seq
                .cmp(&b.created_seq)
                .then_with(|| a.name.cmp(&b.name))
        });
        Some(Snapshot {
            session_id: session_id.to_string(),
            session: session.name.clone(),
            width,
            height,
            sessions,
            windows,
            active_window: active_window.map(|window| window.name.clone()),
            active_window_index: active_window.map(|window| window.index),
            panes,
            active_pane: active_window
                .and_then(|window| window.active_pane)
                .map(|pane| pane.to_string()),
            leader: self.config.leader.clone(),
            marked,
            ui: Box::new(self.config.ui.clone()),
        })
    }

    /// Builds the full manager overview from authoritative engine state.
    pub fn manager_state(&self) -> ResponseData {
        let mut sessions: Vec<ManagerSession> = self
            .sessions
            .values()
            .map(|session| {
                let mut window_ids = session.windows.clone();
                window_ids
                    .sort_by_key(|id| self.windows.get(id).map_or(u32::MAX, |window| window.index));
                let active_window = session.active_window;
                let windows = window_ids
                    .into_iter()
                    .filter_map(|window_id| {
                        let window = self.windows.get(&window_id)?;
                        let leaves = window.layout.leaves();
                        let rects = self.visible_rects(window_id);
                        let panes = leaves
                            .iter()
                            .enumerate()
                            .filter_map(|(position, pane_id)| {
                                let pane = self.panes.get(pane_id)?;
                                let outer = rects
                                    .iter()
                                    .find(|(id, _)| id == pane_id)
                                    .map(|(_, rect)| *rect)
                                    .or_else(|| self.pane_outer_rect(*pane_id));
                                Some(ManagerPane {
                                    id: pane_id.to_string(),
                                    index: position as u32 + 1,
                                    title: pane.title.clone(),
                                    active: window.active_pane == Some(*pane_id),
                                    zoomed: window.zoomed == Some(*pane_id),
                                    hidden: pane.hidden,
                                    marked: pane.marked,
                                    command: pane.command.clone(),
                                    cwd: pane.cwd.as_ref().map(|p| p.display().to_string()),
                                    pid: pane.pid,
                                    width: outer.map_or(0, |rect| rect.width),
                                    height: outer.map_or(0, |rect| rect.height),
                                    activity: activity::inspect_pane(
                                        pane.pid,
                                        pane.command.as_deref(),
                                        false,
                                        None,
                                        &self.config.ui.activity,
                                    ),
                                })
                            })
                            .collect();
                        Some(ManagerWindow {
                            id: window.id.to_string(),
                            index: window.index,
                            name: window.name.clone(),
                            active: active_window == Some(window_id),
                            zoomed: window.zoomed.is_some(),
                            panes,
                        })
                    })
                    .collect();
                ManagerSession {
                    id: session.id.to_string(),
                    name: session.name.clone(),
                    active: self.active_session == Some(session.id),
                    group: session.group.clone(),
                    attached_clients: session.attached_clients.len(),
                    windows,
                }
            })
            .collect();
        sessions.sort_by_key(|session| {
            self.sessions
                .values()
                .find(|s| s.id.to_string() == session.id)
                .map_or(0, |s| s.created_seq)
        });
        ResponseData::ManagerState { sessions }
    }
}

fn content_rect(rect: Rect, ui: &UiConfig) -> Rect {
    let (top, bottom, left, right) = match ui.pane.border {
        BorderStyle::Hidden => return rect,
        BorderStyle::Minimal => {
            if rect.height < 3 || rect.width < 4 {
                return rect;
            }
            (1u16, 0u16, 1u16, 1u16)
        }
        BorderStyle::Rounded | BorderStyle::Square => {
            if rect.width < 8 || rect.height < 4 {
                return rect;
            }
            (1u16, 1u16, 2u16, 1u16)
        }
    };
    let width = rect.width.saturating_sub(left.saturating_add(right)).max(1);
    let height = rect
        .height
        .saturating_sub(top.saturating_add(bottom))
        .max(1);
    Rect::new(
        rect.x.saturating_add(left),
        rect.y.saturating_add(top),
        width,
        height,
    )
}

fn parse_raw_id(raw: &str, kind: &str) -> Result<u64, EngineError> {
    raw.parse::<u64>()
        .map_err(|_| EngineError::Invalid(format!("invalid {kind} id '{raw}'")))
}

fn validate_session_name(name: &str) -> Result<(), EngineError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(EngineError::Invalid(
            "session name cannot be empty".to_owned(),
        ));
    }
    if trimmed.len() > 64 {
        return Err(EngineError::Invalid(
            "session name is too long (max 64 characters)".to_owned(),
        ));
    }
    if trimmed != name {
        return Err(EngineError::Invalid(
            "session name cannot start or end with whitespace".to_owned(),
        ));
    }
    if trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(EngineError::Invalid(
            "session name cannot be numeric-only".to_owned(),
        ));
    }
    if trimmed.chars().any(|ch| {
        ch.is_control() || ch.is_whitespace() || matches!(ch, ':' | '.' | '%' | '@' | '$')
    }) {
        return Err(EngineError::Invalid(
            "session name cannot contain whitespace, control characters, or : . % @ $".to_owned(),
        ));
    }
    Ok(())
}

fn validate_window_name(name: &str) -> Result<(), EngineError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(EngineError::Invalid(
            "window name cannot be empty".to_owned(),
        ));
    }
    if trimmed.len() > 128 {
        return Err(EngineError::Invalid(
            "window name is too long (max 128 characters)".to_owned(),
        ));
    }
    if trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(EngineError::Invalid(
            "window name cannot be numeric-only".to_owned(),
        ));
    }
    if trimmed.starts_with('@') || trimmed.starts_with('%') {
        return Err(EngineError::Invalid(
            "window name cannot start with @ or %".to_owned(),
        ));
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, ':' | '.'))
    {
        return Err(EngineError::Invalid(
            "window name cannot contain control characters, ':' or '.'".to_owned(),
        ));
    }
    Ok(())
}

fn validate_group_name(group: &str) -> Result<(), EngineError> {
    if group.trim().is_empty() {
        return Err(EngineError::Invalid(
            "group name cannot be empty".to_owned(),
        ));
    }
    if group
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(EngineError::Invalid(
            "group name cannot contain whitespace or control characters".to_owned(),
        ));
    }
    Ok(())
}

fn remap_layout(node: &mut LayoutNode, old: PaneId, new: PaneId) {
    node.replace_leaf(old, new);
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportDocument {
    format: String,
    session: ExportSession,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportSession {
    name: String,
    active_window: Option<u32>,
    group: Option<String>,
    windows: Vec<ExportWindow>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportWindow {
    name: String,
    index: u32,
    layout: LayoutNode,
    active_pane: Option<u64>,
    zoomed: Option<u64>,
    panes: Vec<ExportPane>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExportPane {
    id: u64,
    title: String,
    cwd: Option<PathBuf>,
    command: Option<String>,
    hidden: bool,
    marked: bool,
    #[serde(default)]
    content: Option<String>,
}

// Silence unused-import lints for types retained for API completeness.
#[allow(dead_code)]
fn _type_anchor(_: SplitDirection) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new(Config::default(), None)
    }

    #[test]
    fn creates_and_lists_sessions() {
        let mut engine = engine();
        let (_response, effects) = engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        assert_eq!(effects.len(), 1);
        let (response, _) = engine.session_list().unwrap();
        match response {
            ResponseData::Sessions { sessions } => {
                assert_eq!(sessions.len(), 1);
                assert_eq!(sessions[0].name, "dev");
                assert_eq!(sessions[0].windows, 1);
            }
            _ => panic!("unexpected response"),
        }
    }

    #[test]
    fn rejects_duplicate_session_names() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        assert!(
            engine
                .session_new(Some("dev".to_owned()), None, None)
                .is_err()
        );
    }

    #[test]
    fn splits_and_captures_pane() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        let (response, effects) = engine
            .pane_split(
                Some("dev"),
                Direction::Right,
                Some(PaneSize::Percent(30)),
                None,
                None,
                false,
            )
            .unwrap();
        assert!(matches!(response, ResponseData::Pane { .. }));
        let spawn = effects
            .iter()
            .find(|effect| matches!(effect, Effect::SpawnPane { .. }));
        assert!(spawn.is_some());
        let (response, _) = engine.pane_capture(Some("dev:1.1"), false, None).unwrap();
        match response {
            ResponseData::Capture { content } => assert!(content.is_empty()),
            _ => panic!("unexpected"),
        }
    }

    #[test]
    fn resolves_targets_by_name_index_and_id() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .window_new(
                Some("dev"),
                Some("editor".to_owned()),
                None,
                None,
                None,
                false,
            )
            .unwrap();
        assert!(engine.resolve_pane(Some("dev:2")).is_ok());
        assert!(engine.resolve_pane(Some("dev:editor")).is_ok());
        let window_id = engine.windows.keys().next().copied().unwrap();
        assert!(
            engine
                .resolve_pane(Some(&format!("@{}", window_id.raw())))
                .is_ok()
        );
    }

    #[test]
    fn buffer_lifecycle() {
        let mut engine = engine();
        engine.buffer_set("log", "hello".to_owned()).unwrap();
        let (response, _) = engine.buffer_show("log").unwrap();
        match response {
            ResponseData::BufferContent { content, .. } => assert_eq!(content, "hello"),
            _ => panic!("unexpected"),
        }
        engine.buffer_delete(vec!["log".to_owned()]).unwrap();
        assert!(engine.buffer_show("log").is_err());
    }

    #[test]
    fn zoom_toggles() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .pane_split(Some("dev"), Direction::Down, None, None, None, false)
            .unwrap();
        let (_, _) = engine.pane_zoom(Some("dev:1.1"), None).unwrap();
        let window = engine.windows.values().next().unwrap();
        assert!(window.zoomed.is_some());
        let (_, _) = engine.pane_zoom(Some("dev:1.1"), None).unwrap();
        let window = engine.windows.values().next().unwrap();
        assert!(window.zoomed.is_none());
    }

    #[test]
    fn hides_and_shows_panes() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .pane_split(Some("dev"), Direction::Right, None, None, None, false)
            .unwrap();
        let (response, _) = engine.pane_set_hidden(Some("dev:1.2"), true).unwrap();
        match response {
            ResponseData::Pane { pane } => assert!(pane.hidden),
            _ => panic!("unexpected"),
        }
        let (response, _) = engine.pane_set_hidden(Some("dev:1.2"), false).unwrap();
        match response {
            ResponseData::Pane { pane } => assert!(!pane.hidden),
            _ => panic!("unexpected"),
        }
    }

    #[test]
    fn export_import_round_trip() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .pane_split(Some("dev"), Direction::Down, None, None, None, false)
            .unwrap();
        let (response, _) = engine.session_export(Some("dev"), false).unwrap();
        let data = match response {
            ResponseData::Exported { data, .. } => data,
            _ => panic!("unexpected"),
        };
        let (response, effects) = engine
            .session_import(&data, Some("copy".to_owned()))
            .unwrap();
        match response {
            ResponseData::Imported { session } => assert_eq!(session.name, "copy"),
            _ => panic!("unexpected"),
        }
        assert!(
            effects
                .iter()
                .filter(|e| matches!(e, Effect::SpawnPane { .. }))
                .count()
                >= 2
        );
    }

    #[test]
    fn window_move_between_sessions() {
        let mut engine = engine();
        engine
            .session_new(Some("a".to_owned()), None, None)
            .unwrap();
        engine
            .session_new(Some("b".to_owned()), None, None)
            .unwrap();
        engine
            .window_new(Some("a"), Some("extra".to_owned()), None, None, None, false)
            .unwrap();
        engine.window_move(Some("a:2"), "b", None).unwrap();
        assert_eq!(
            engine
                .windows
                .values()
                .filter(|w| w.session == engine.sessions.values().next().unwrap().id)
                .count(),
            1
        );
        let (response, _) = engine.window_list(Some("b")).unwrap();
        match response {
            ResponseData::Windows { windows } => assert_eq!(windows.len(), 2),
            _ => panic!("unexpected"),
        }
    }

    #[test]
    fn hook_add_list_remove() {
        let mut engine = engine();
        let (response, _) = engine.hook_add("session-created", "echo hi").unwrap();
        match response {
            ResponseData::Hook { hook } => assert_eq!(hook.event, "session-created"),
            _ => panic!("unexpected"),
        }
        let (response, _) = engine.hook_list().unwrap();
        match response {
            ResponseData::Hooks { hooks } => assert_eq!(hooks.len(), 1),
            _ => panic!("unexpected"),
        }
        let id = engine.hooks[0].id.clone();
        engine.hook_remove(&id).unwrap();
    }

    fn window_entries(engine: &Engine, session: &str) -> Vec<(u32, String, bool)> {
        let (response, _) = engine.window_list(Some(session)).unwrap();
        match response {
            ResponseData::Windows { windows } => windows
                .into_iter()
                .map(|window| (window.index, window.name, window.active))
                .collect(),
            _ => panic!("unexpected response"),
        }
    }

    #[test]
    fn window_reorder_last_and_close_keep_active_state_consistent() {
        let mut engine = engine();
        engine
            .session_new(Some("a".to_owned()), None, None)
            .unwrap();
        for name in ["two", "three"] {
            engine
                .window_new(Some("a"), Some(name.to_owned()), None, None, None, false)
                .unwrap();
        }
        assert_eq!(
            window_entries(&engine, "a"),
            vec![
                (1, "shell".to_owned(), false),
                (2, "two".to_owned(), false),
                (3, "three".to_owned(), true),
            ]
        );
        engine.window_select(Some("a"), "1").unwrap();
        assert!(window_entries(&engine, "a")[0].2);
        engine.window_select(Some("a"), "last").unwrap();
        assert!(window_entries(&engine, "a")[2].2);
        engine.window_select(Some("a"), "next").unwrap();
        assert!(window_entries(&engine, "a")[0].2);
        engine.window_select(Some("a"), "prev").unwrap();
        assert!(window_entries(&engine, "a")[2].2);

        // Reorder window 3 before window 1 and reindex deterministically.
        engine
            .window_reorder(Some("a:3"), None, Some("a:1".to_owned()), None)
            .unwrap();
        assert_eq!(
            window_entries(&engine, "a"),
            vec![
                (1, "three".to_owned(), true),
                (2, "shell".to_owned(), false),
                (3, "two".to_owned(), false),
            ]
        );
        // Reorder the middle window after the last; active window stays active
        // while every index is renumbered 1..=N.
        engine
            .window_reorder(Some("a:2"), None, None, Some("a:3".to_owned()))
            .unwrap();
        assert_eq!(
            window_entries(&engine, "a"),
            vec![
                (1, "three".to_owned(), true),
                (2, "two".to_owned(), false),
                (3, "shell".to_owned(), false),
            ]
        );
        assert_eq!(
            window_entries(&engine, "a")
                .iter()
                .filter(|(_, _, active)| *active)
                .count(),
            1
        );
        engine.window_rename(Some("a:1"), "renamed").unwrap();
        engine.window_close(Some("a:1"), Vec::new()).unwrap();
        assert_eq!(
            window_entries(&engine, "a"),
            vec![(1, "two".to_owned(), true), (2, "shell".to_owned(), false),]
        );
    }

    fn pane_rect(engine: &Engine, pane_id: PaneId) -> Rect {
        let pane = engine.panes.get(&pane_id).expect("pane");
        engine
            .visible_rects(pane.window)
            .into_iter()
            .find(|(id, _)| *id == pane_id)
            .map(|(_, rect)| rect)
            .expect("pane rect")
    }

    fn assert_rects_tile(engine: &Engine, window_id: WindowId) {
        let window = engine.windows.get(&window_id).expect("window");
        let area = engine.window_area(window.session);
        let rects = engine.visible_rects(window_id);
        let mut cells = HashSet::new();
        for (id, rect) in &rects {
            assert!(rect.width > 0 && rect.height > 0, "empty rect for {id}");
            assert!(
                rect.x >= area.x
                    && rect.y >= area.y
                    && rect.x + rect.width <= area.x + area.width
                    && rect.y + rect.height <= area.y + area.height,
                "out of bounds rect for {id}: {rect:?}"
            );
            for y in rect.y..rect.y + rect.height {
                for x in rect.x..rect.x + rect.width {
                    assert!(cells.insert((x, y)), "overlap at {x},{y}");
                }
            }
        }
        assert_eq!(
            cells.len(),
            usize::from(area.width) * usize::from(area.height),
            "panes must tile the window"
        );
    }

    #[test]
    fn directional_resize_and_swap_preserve_layout_and_pane_identity() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .pane_split(Some("dev"), Direction::Right, None, None, None, false)
            .unwrap();
        engine
            .pane_split(Some("dev:1.2"), Direction::Down, None, None, None, false)
            .unwrap();
        let window_id = *engine.windows.keys().next().expect("window");
        let session_id = *engine.sessions.keys().next().expect("session");
        assert_rects_tile(&engine, window_id);
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let p3 = PaneId::from_raw(3);
        let p2_before = pane_rect(&engine, p2);
        let p3_before = pane_rect(&engine, p3);
        engine
            .pane_resize(Some("dev:1.3"), true, Direction::Up, PaneSize::Percent(10))
            .unwrap();
        assert!(pane_rect(&engine, p3).height > p3_before.height);
        assert_eq!(pane_rect(&engine, p2).width, p2_before.width);
        assert_rects_tile(&engine, window_id);

        let p2_width = pane_rect(&engine, p2).width;
        engine
            .pane_resize(Some("dev:1.2"), true, Direction::Left, PaneSize::Cells(4))
            .unwrap();
        assert!(pane_rect(&engine, p2).width > p2_width);
        assert_eq!(pane_rect(&engine, p2).width, pane_rect(&engine, p3).width);
        assert_rects_tile(&engine, window_id);

        // Boundaries that do not exist in the requested direction fail clearly
        // and leave geometry untouched; the opposite side still works.
        let before_fail = pane_rect(&engine, p2);
        assert!(
            engine
                .pane_resize(Some("dev:1.2"), true, Direction::Right, PaneSize::Cells(2))
                .is_err()
        );
        assert_eq!(pane_rect(&engine, p2), before_fail);
        let p1_width = pane_rect(&engine, p1).width;
        engine
            .pane_resize(Some("dev:1.1"), true, Direction::Right, PaneSize::Cells(3))
            .unwrap();
        assert!(pane_rect(&engine, p1).width > p1_width);
        assert_rects_tile(&engine, window_id);
        let _ = session_id;

        for _ in 0..40 {
            let _ = engine.pane_resize(
                Some("dev:1.1"),
                true,
                Direction::Right,
                PaneSize::Percent(25),
            );
            let _ = engine.pane_resize(
                Some("dev:1.1"),
                false,
                Direction::Right,
                PaneSize::Percent(25),
            );
            assert_rects_tile(&engine, window_id);
        }

        // Visual-mode swap: pane ids, terminal buffers, and processes are kept;
        // only layout positions change.
        let p3_before_swap = pane_rect(&engine, p3);
        let p1_before_swap = pane_rect(&engine, p1);
        engine.pane_swap(Some("dev:1.1"), "dev:1.3").unwrap();
        assert_eq!(engine.windows[&window_id].layout.leaves(), vec![p3, p2, p1]);
        assert_eq!(pane_rect(&engine, p3), p1_before_swap);
        assert_eq!(pane_rect(&engine, p1), p3_before_swap);
        assert!(engine.terminals.contains_key(&p1));
        assert!(engine.terminals.contains_key(&p2));
        assert!(engine.terminals.contains_key(&p3));
        assert_rects_tile(&engine, window_id);
        // Swapping a pane with itself is rejected without mutation.
        assert!(engine.pane_swap(Some("dev:1.1"), "dev:1.1").is_err());
        assert_eq!(engine.windows[&window_id].layout.leaves(), vec![p3, p2, p1]);
    }

    #[test]
    fn resize_shrink_roundtrip_and_snapshot_geometry_are_consistent() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .pane_split(Some("dev"), Direction::Right, None, None, None, false)
            .unwrap();
        engine
            .pane_split(Some("dev:1.2"), Direction::Down, None, None, None, false)
            .unwrap();
        let session_id = *engine.sessions.keys().next().expect("session");
        let p2 = PaneId::from_raw(2);
        let p3 = PaneId::from_raw(3);
        let before = pane_rect(&engine, p2);
        let before_p3 = pane_rect(&engine, p3);
        engine
            .pane_resize(Some("dev:1.2"), true, Direction::Left, PaneSize::Cells(5))
            .unwrap();
        let grown = pane_rect(&engine, p2);
        assert!(grown.width > before.width);
        assert_eq!(pane_rect(&engine, p3).width, grown.width);
        let snap = engine.snapshot(session_id).expect("snapshot");
        let pane2 = snap.panes.iter().find(|pane| pane.id == "p2").unwrap();
        assert_eq!(pane2.x, grown.x);
        assert_eq!(pane2.y, grown.y);
        assert_eq!(pane2.width, grown.width);
        assert_eq!(pane2.height, grown.height);
        assert!(pane2.content_x >= pane2.x);
        assert!(pane2.content_y >= pane2.y);
        assert!(pane2.content_x + pane2.content_width <= pane2.x + pane2.width);
        assert!(pane2.content_y + pane2.content_height <= pane2.y + pane2.height);
        assert_eq!(pane2.viewport_top_line, 0);

        engine
            .pane_resize(Some("dev:1.2"), false, Direction::Left, PaneSize::Cells(5))
            .unwrap();
        assert_eq!(pane_rect(&engine, p2), before);
        assert_eq!(pane_rect(&engine, p3), before_p3);
        let shrunk = engine
            .pane_resize(Some("dev:1.2"), false, Direction::Left, PaneSize::Cells(5))
            .unwrap();
        assert_eq!(
            shrunk.1.len(),
            3,
            "every visible pane must be resized via PTY effects"
        );
        assert!(pane_rect(&engine, p2).width < before.width);
        assert!(pane_rect(&engine, p2).width >= 1);
    }

    #[test]
    fn snapshot_tracks_terminal_viewport_top_line() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        let session_id = *engine.sessions.keys().next().expect("session");
        let pane_id = *engine.panes.keys().next().expect("pane");
        let initial = engine.snapshot(session_id).expect("snapshot");
        let rows = initial.panes[0].content_height.max(2) as usize;
        let mut output = Vec::new();
        for index in 0..(rows * 2) {
            output.extend_from_slice(format!("line {index}\r\n").as_bytes());
        }
        engine.feed_pane_output(pane_id, &output);
        let scrolled = engine.snapshot(session_id).expect("snapshot");
        assert_eq!(scrolled.panes[0].id, "p1");
        assert!(
            scrolled.panes[0].viewport_top_line > 0,
            "viewport top line did not advance on scroll: {}",
            scrolled.panes[0].viewport_top_line
        );
        assert_eq!(scrolled.panes[0].lines.len(), rows);
    }

    #[test]
    fn pane_move_repositions_within_window_and_moves_across_windows() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .pane_split(Some("dev"), Direction::Right, None, None, None, false)
            .unwrap();
        let first = *engine.windows.keys().next().expect("window");
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        // Move pane 1 after pane 2 inside the same window -> order [p2, p1].
        engine
            .pane_move(Some("dev:1.1"), "dev:1", None, None, None)
            .unwrap();
        assert_eq!(engine.windows[&first].layout.leaves(), vec![p2, p1]);
        assert_rects_tile(&engine, first);
        // Invalid same-window anchors leave layout intact.
        assert!(
            engine
                .pane_move(
                    Some("dev:1.1"),
                    "dev:1",
                    None,
                    None,
                    Some("dev:1.1".to_owned())
                )
                .is_err()
        );
        assert_eq!(engine.windows[&first].layout.leaves(), vec![p2, p1]);
        // Move pane 1 across windows; process identity (pane id/terminal) stays.
        engine
            .window_new(
                Some("dev"),
                Some("other".to_owned()),
                None,
                None,
                None,
                false,
            )
            .unwrap();
        let destination = *engine
            .windows
            .keys()
            .find(|id| **id != first)
            .expect("second window");
        engine
            .pane_move(Some("dev:1.2"), "dev:2", None, None, None)
            .unwrap();
        assert_eq!(engine.windows[&first].layout.leaves(), vec![p2]);
        assert_eq!(engine.windows[&destination].layout.leaves().len(), 2);
        assert_eq!(engine.panes[&p1].window, destination);
        assert!(engine.terminals.contains_key(&p1));
        assert_rects_tile(&engine, first);
        assert_rects_tile(&engine, destination);
        // A single-pane window cannot reposition within itself.
        assert!(
            engine
                .pane_move(Some("dev:1.1"), "dev:1", None, None, None)
                .is_err()
        );
    }

    fn assert_engine_invariants(engine: &Engine) {
        for session in engine.sessions.values() {
            assert!(!session.windows.is_empty());
            let mut indices: Vec<u32> = session
                .windows
                .iter()
                .filter_map(|id| engine.windows.get(id).map(|window| window.index))
                .collect();
            indices.sort_unstable();
            assert_eq!(
                indices,
                (1..=indices.len() as u32).collect::<Vec<_>>(),
                "window indices must be contiguous"
            );
            let mut sorted = session.windows.clone();
            sorted.sort_by_key(|id| engine.windows.get(id).map_or(u32::MAX, |w| w.index));
            assert_eq!(session.windows, sorted);
            for window_id in &session.windows {
                let window = engine.windows.get(window_id).expect("window");
                assert_eq!(window.session, session.id);
                let leaves = window.layout.leaves();
                assert!(!leaves.is_empty());
                let unique: HashSet<PaneId> = leaves.iter().copied().collect();
                assert_eq!(unique.len(), leaves.len(), "duplicate panes in layout");
                for pane_id in &leaves {
                    let pane = engine.panes.get(pane_id).expect("pane exists");
                    assert_eq!(pane.window, *window_id);
                    assert!(engine.terminals.contains_key(pane_id));
                }
                let active = window.active_pane.expect("active pane");
                assert!(unique.contains(&active));
                if let Some(zoomed) = window.zoomed {
                    assert!(unique.contains(&zoomed));
                }
                assert_rects_tile(engine, *window_id);
            }
        }
        for (pane_id, pane) in &engine.panes {
            let window = engine.windows.get(&pane.window).expect("pane window");
            assert!(window.layout.leaves().contains(pane_id));
        }
    }

    #[test]
    fn seeded_workspace_operations_preserve_engine_invariants() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .window_new(
                Some("dev"),
                Some("extra".to_owned()),
                None,
                None,
                None,
                false,
            )
            .unwrap();
        engine.window_select(Some("dev"), "1").unwrap();
        let mut seed = 0x51ee_d00d_1234_5678u64;
        let mut next = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed
        };
        let directions = [
            Direction::Left,
            Direction::Right,
            Direction::Up,
            Direction::Down,
        ];
        for _ in 0..250 {
            let pane_ids: Vec<PaneId> = {
                let mut ids: Vec<PaneId> = engine.panes.keys().copied().collect();
                ids.sort_by_key(|id| id.raw());
                ids
            };
            let window_ids: Vec<WindowId> = {
                let mut ids: Vec<WindowId> = engine
                    .sessions
                    .values()
                    .find(|session| session.name == "dev")
                    .map(|session| session.windows.clone())
                    .unwrap_or_default();
                ids.sort_by_key(|id| engine.windows.get(id).map_or(u32::MAX, |w| w.index));
                ids
            };
            match next() % 11 {
                0 if pane_ids.len() < 7 => {
                    let direction = directions[(next() % 4) as usize];
                    let _ = engine.pane_split(Some("dev"), direction, None, None, None, false);
                }
                1 if pane_ids.len() > 2 => {
                    let id = pane_ids[(next() as usize) % pane_ids.len()];
                    let _ = engine.pane_close(Some(&format!("%{}", id.raw())), Vec::new());
                }
                2 => {
                    let direction = directions[(next() % 4) as usize];
                    let grow = next() % 2 == 0;
                    let _ = engine.pane_resize(Some("dev"), grow, direction, PaneSize::Percent(5));
                }
                3 if pane_ids.len() >= 2 => {
                    let first = pane_ids[(next() as usize) % pane_ids.len()];
                    let second = pane_ids[(next() as usize) % pane_ids.len()];
                    if first != second {
                        let _ = engine.pane_swap(
                            Some(&format!("%{}", first.raw())),
                            &format!("%{}", second.raw()),
                        );
                    }
                }
                4 if pane_ids.len() >= 2 && window_ids.len() >= 2 => {
                    let pane = pane_ids[(next() as usize) % pane_ids.len()];
                    let destination = window_ids[(next() as usize) % window_ids.len()];
                    let destination_index = engine.windows[&destination].index;
                    let _ = engine.pane_move(
                        Some(&format!("%{}", pane.raw())),
                        &format!("dev:{destination_index}"),
                        None,
                        None,
                        None,
                    );
                }
                5 if window_ids.len() < 5 => {
                    let name = format!("w{}", next() % 10_000);
                    let _ = engine.window_new(Some("dev"), Some(name), None, None, None, false);
                }
                6 if window_ids.len() > 2 => {
                    let index =
                        engine.windows[&window_ids[(next() as usize) % window_ids.len()]].index;
                    let _ = engine.window_close(Some(&format!("dev:{index}")), Vec::new());
                }
                7 => {
                    let offset = if next() % 2 == 0 { 1 } else { -1 };
                    let _ = engine.window_shift(Some("dev"), offset);
                }
                8 => {
                    let focus = match next() % 6 {
                        0 => FocusDirection::Left,
                        1 => FocusDirection::Right,
                        2 => FocusDirection::Up,
                        3 => FocusDirection::Down,
                        4 => FocusDirection::Next,
                        _ => FocusDirection::Last,
                    };
                    let _ = engine.pane_focus(Some("dev"), focus);
                }
                9 => {
                    let _ = engine.pane_zoom(Some("dev"), None);
                }
                _ => {
                    let selection = match next() % 4 {
                        0 => "next".to_owned(),
                        1 => "prev".to_owned(),
                        2 => "last".to_owned(),
                        _ => (1 + next() % 4).to_string(),
                    };
                    let _ = engine.window_select(Some("dev"), &selection);
                }
            }
            assert_engine_invariants(&engine);
        }
    }

    #[test]
    fn closing_active_pane_updates_focus_and_geometry() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        engine
            .pane_split(Some("dev"), Direction::Right, None, None, None, false)
            .unwrap();
        let window = *engine.windows.keys().next().expect("window");
        let leaves = engine.windows[&window].layout.leaves();
        let active = engine.windows[&window].active_pane.expect("active");
        assert_eq!(leaves.len(), 2);
        engine.pane_close(Some("dev:1.2"), Vec::new()).unwrap();
        assert!(!engine.panes.contains_key(&active));
        let remaining = engine.windows[&window].layout.leaves();
        assert_eq!(remaining.len(), 1);
        assert_eq!(
            engine.windows[&window].active_pane,
            remaining.first().copied()
        );
        assert_rects_tile(&engine, window);
    }

    #[test]
    fn pane_history_and_snapshot_expose_scrollback_revision_and_wrapped_rows() {
        let mut engine = engine();
        engine
            .session_new(Some("dev".to_owned()), None, None)
            .unwrap();
        let session_id = *engine.sessions.keys().next().expect("session");
        let pane_id = PaneId::from_raw(1);
        let mut bytes = Vec::new();
        let long = "abcdefghij".repeat(12);
        for index in 1..=30 {
            bytes.extend_from_slice(format!("line-{index:02} {long}\r\n").as_bytes());
        }
        engine.feed_pane_output(pane_id, &bytes);
        let (response, effects) = engine.pane_history(Some("%1")).unwrap();
        assert!(effects.is_empty());
        let ResponseData::PaneHistory { history } = response else {
            panic!("unexpected response");
        };
        assert_eq!(history.pane_id, "p1");
        assert!(history.revision > 0);
        assert!(history.scrollback_len > 0);
        assert_eq!(history.base_line, 0);
        assert!(history.lines.len() >= history.scrollback_len);
        assert!(history.lines.iter().any(|line| line.wrapped));
        assert!(!history.lines.iter().collect::<Vec<_>>().is_empty());
        let snapshot = engine.snapshot(session_id).expect("snapshot");
        let pane = snapshot.panes.iter().find(|pane| pane.id == "p1").unwrap();
        assert_eq!(pane.revision, history.revision);
        assert_eq!(pane.scrollback_len as usize, history.scrollback_len);
        assert_eq!(pane.total_lines as usize, history.lines.len());
        assert_eq!(pane.viewport_top_line, history.viewport_top_line);
    }
}
