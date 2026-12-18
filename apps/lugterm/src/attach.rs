//! Interactive attach client: modern TUI rendering, input forwarding, and manager.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use crossterm::cursor::{Hide, Show};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::queue;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use tokio::sync::mpsc;

use crate::client::{self, ConnectionOptions};
use crate::config::{LeaderKey, UiConfig};
use crate::error::LugtermError;
use crate::ipc;
use crate::layout::{Direction, PaneSize};
use crate::protocol::{
    ClientMessage, Request, ResponseData, RpcError, RpcResult, ServerMessage, Snapshot,
};
use crate::tui::help::{HelpOutcome, HelpOverlay, help_entries};
use crate::tui::keymap::Keymap;
use crate::tui::manager::{Manager, ManagerCommand, ManagerOutcome, NoticeKind};
use crate::tui::render::{
    build_frame_with_state, copy_visible_rows, effective_mode, help_visible_rows, status_visible,
};
use crate::tui::theme::ColorMode;
use crate::tui::workspace::{WorkspaceAction, WorkspaceOutcome, WorkspaceUi};

const ATTACH_TIMEOUT: Duration = Duration::from_secs(10);
const MANAGER_POLL_INTERVAL: Duration = Duration::from_millis(150);
const MANAGER_REQUEST_THROTTLE: Duration = Duration::from_millis(120);

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self, LugtermError> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        queue!(stdout, EnterAlternateScreen, Hide)?;
        stdout.flush()?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let mut stdout = io::stdout();
        let _ = queue!(stdout, Show, LeaveAlternateScreen);
        let _ = stdout.flush();
        let _ = disable_raw_mode();
    }
}

#[derive(Debug, Clone)]
enum PendingKind {
    ManagerState,
    Action { label: String },
    History { pane_id: String },
    Silent,
}

/// Attaches to a Lugterm session interactively.
pub async fn attach(
    socket_override: Option<&Path>,
    config_override: Option<&Path>,
    target: Option<String>,
) -> Result<u8, LugtermError> {
    let options = ConnectionOptions::new(socket_override, config_override, true)?;
    let mut stream = client::connect(&options).await?;
    let (cols, rows) = crossterm::terminal::size()?;
    let default_visible = status_visible(&UiConfig::default(), cols, rows);
    let initial_rows = if default_visible {
        rows.max(1)
    } else {
        rows.saturating_add(1)
    };
    let attach_request = Request::SessionAttach {
        target,
        cols: cols.max(1),
        rows: initial_rows,
        label: None,
    };
    ipc::write_frame(
        &mut stream,
        &ClientMessage::Request {
            id: 1,
            request: attach_request,
        },
    )
    .await?;

    let mut initial_snapshot = None;
    loop {
        let message = tokio::time::timeout(
            ATTACH_TIMEOUT,
            ipc::read_frame::<_, ServerMessage>(&mut stream),
        )
        .await
        .map_err(|_| LugtermError::Unavailable("attach request timed out".to_owned()))??;
        match message {
            Some(ServerMessage::Response {
                id: 1,
                result: RpcResult::Ok(ResponseData::Attached { .. }),
            }) => break,
            Some(ServerMessage::Response {
                id: 1,
                result: RpcResult::Error(err),
            }) => return Err(client::map_rpc_error(err).into()),
            Some(ServerMessage::Update { snapshot }) => {
                initial_snapshot = Some(snapshot);
            }
            Some(ServerMessage::Closed { reason }) => {
                return Err(LugtermError::Unavailable(reason));
            }
            Some(ServerMessage::Reject { reason }) => {
                return Err(LugtermError::Unavailable(reason));
            }
            Some(_) => continue,
            None => {
                return Err(LugtermError::Unavailable(
                    "server closed connection while attaching".to_owned(),
                ));
            }
        }
    }

    let (mut reader, mut writer) = stream.into_split();
    // Read frames in a dedicated task so UI events or the manager poll timer can
    // never cancel a partially-read frame on the stream.
    let (frame_tx, mut frame_rx) =
        mpsc::unbounded_channel::<Result<Option<ServerMessage>, String>>();
    let reader_task = tokio::spawn(async move {
        loop {
            match ipc::read_frame::<_, ServerMessage>(&mut reader).await {
                Ok(Some(message)) => {
                    if frame_tx.send(Ok(Some(message))).is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = frame_tx.send(Ok(None));
                    break;
                }
                Err(err) => {
                    let _ = frame_tx.send(Err(err.to_string()));
                    break;
                }
            }
        }
    });
    let guard = TerminalGuard::enter()?;
    let (event_tx, mut event_rx) = mpsc::unbounded_channel::<Event>();
    let _event_thread = thread::Builder::new()
        .name("lugterm-attach-input".to_owned())
        .spawn(move || {
            loop {
                match crossterm::event::poll(Duration::from_millis(100)) {
                    Ok(true) => match crossterm::event::read() {
                        Ok(event) => {
                            if event_tx.send(event).is_err() {
                                break;
                            }
                        }
                        Err(err) => {
                            // A transient read interruption must not silently
                            // kill keyboard input for the rest of the attach.
                            tracing::debug!(%err, "input read failed");
                            thread::sleep(Duration::from_millis(20));
                        }
                    },
                    Ok(false) => continue,
                    Err(err) => {
                        tracing::debug!(%err, "input poll failed");
                        thread::sleep(Duration::from_millis(20));
                    }
                }
            }
        });

    let color_mode = ColorMode::detect();
    let mut next_id = 2u64;
    let mut snapshot = initial_snapshot;
    let mut terminal_cols = cols.max(1);
    let mut terminal_rows = rows.max(1);
    let mut advertised = (terminal_cols, initial_rows);
    let mut manager = Manager::new();
    let mut help = HelpOverlay::new();
    let mut workspace = WorkspaceUi::new();
    if let Some(current) = &snapshot {
        manager.set_context(
            Some(current.session_id.clone()),
            current.active_pane.clone(),
        );
    }
    let mut pending: BTreeMap<u64, PendingKind> = BTreeMap::new();
    let mut manager_state_in_flight: Option<u64> = None;
    let mut last_manager_request = Instant::now() - MANAGER_POLL_INTERVAL;
    let mut help_prefix_pending = false;
    let mut manager_tick = tokio::time::interval(MANAGER_POLL_INTERVAL);
    manager_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let initial_sync = sync_client_size(
        &mut writer,
        &mut next_id,
        &mut pending,
        snapshot.as_ref(),
        terminal_cols,
        terminal_rows,
        &mut advertised,
    )
    .await;
    if let Err(err) = initial_sync {
        tracing::debug!(%err, "failed to sync initial client size");
    }
    render_frame(
        snapshot.as_ref(),
        &manager,
        &help,
        &workspace,
        terminal_cols,
        terminal_rows,
        color_mode,
        true,
        true,
    )?;

    loop {
        tokio::select! {
            frame = frame_rx.recv() => {
                match frame {
                    Some(Ok(Some(ServerMessage::Update { snapshot: next }))) => {
                        manager.set_context(
                            Some(next.session_id.clone()),
                            next.active_pane.clone(),
                        );
                        let now = Instant::now();
                        workspace.on_snapshot(&next, now);
                        let history_requests = workspace.take_history_requests(&next);
                        let mut history_failed = false;
                        for outcome in history_requests {
                            if let WorkspaceOutcome::LoadHistory { target, pane_id } = outcome {
                                let already_pending = pending.values().any(|kind| {
                                    matches!(kind, PendingKind::History { pane_id: existing } if existing == &pane_id)
                                });
                                if !already_pending
                                    && send_request(
                                        &mut writer,
                                        &mut next_id,
                                        &mut pending,
                                        PendingKind::History {
                                            pane_id: pane_id.clone(),
                                        },
                                        Request::PaneHistory {
                                            target: Some(target),
                                        },
                                    )
                                    .await
                                    .is_err()
                                {
                                    history_failed = true;
                                    break;
                                }
                            }
                        }
                        if history_failed {
                            break;
                        }
                        snapshot = Some(next);
                        if let Err(err) = sync_client_size(
                            &mut writer,
                            &mut next_id,
                            &mut pending,
                            snapshot.as_ref(),
                            terminal_cols,
                            terminal_rows,
                            &mut advertised,
                        ).await {
                            tracing::debug!(%err, "failed to send client resize");
                            break;
                        }
                        if manager.is_open()
                            && manager_state_in_flight.is_none()
                            && last_manager_request.elapsed() >= MANAGER_REQUEST_THROTTLE
                        {
                            match request_manager_state(
                                &mut writer,
                                &mut next_id,
                                &mut pending,
                                &mut manager_state_in_flight,
                            ).await {
                                Ok(()) => last_manager_request = Instant::now(),
                                Err(err) => {
                                    tracing::debug!(%err, "manager refresh failed");
                                    break;
                                }
                            }
                        }
                        if let Err(err) = render_frame(
                            snapshot.as_ref(),
                            &manager,
                            &help,
                            &workspace,
                            terminal_cols,
                            terminal_rows,
                            color_mode,
                            false,
                            true,
                        ) {
                            tracing::debug!(%err, "render failed");
                            break;
                        }
                    }
                    Some(Ok(Some(ServerMessage::Response { id, result }))) => {
                        let should_render = handle_response(
                            id,
                            result,
                            &mut manager,
                            &mut workspace,
                            &mut pending,
                            &mut manager_state_in_flight,
                            &mut writer,
                            &mut next_id,
                            &mut last_manager_request,
                        ).await;
                        if should_render
                            && let Err(err) = render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            )
                        {
                            tracing::debug!(%err, "render failed");
                            break;
                        }
                    }
                    Some(Ok(Some(ServerMessage::Closed { reason }))) => {
                        tracing::debug!(%reason, "detached by server");
                        break;
                    }
                    Some(Ok(Some(_))) => {}
                    Some(Ok(None)) => break,
                    Some(Err(err)) => {
                        tracing::debug!(%err, "connection read failed");
                        break;
                    }
                    None => break,
                }
            }
            Some(event) = event_rx.recv() => {
                match event {
                    Event::Resize(cols, rows) => {
                        terminal_cols = cols.max(1);
                        terminal_rows = rows.max(1);
                        if sync_client_size(
                            &mut writer,
                            &mut next_id,
                            &mut pending,
                            snapshot.as_ref(),
                            terminal_cols,
                            terminal_rows,
                            &mut advertised,
                        ).await.is_err() {
                            break;
                        }
                        if render_frame(
                            snapshot.as_ref(),
                            &manager,
                            &help,
                            &workspace,
                            terminal_cols,
                            terminal_rows,
                            color_mode,
                            true,
                            true,
                        ).is_err() {
                            break;
                        }
                    }
                    Event::Paste(text) => {
                        if help.is_open() {
                            continue;
                        }
                        if manager.is_open() {
                            manager.handle_paste(&text);
                            if render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err() {
                                break;
                            }
                            continue;
                        }
                        if workspace.has_modal() {
                            workspace.handle_paste(&text);
                            if render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err() {
                                break;
                            }
                            continue;
                        }
                        if send_request(
                            &mut writer,
                            &mut next_id,
                            &mut pending,
                            PendingKind::Silent,
                            Request::ClientInput { data: text.into_bytes() },
                        ).await.is_err() {
                            break;
                        }
                    }
                    Event::Key(key) => {
                        if key.kind == KeyEventKind::Release {
                            continue;
                        }
                        let now = Instant::now();
                        let keymap = snapshot
                            .as_ref()
                            .map(|snap| Keymap::from_ui(&snap.ui))
                            .unwrap_or_default();
                        if workspace.expire(now)
                            && render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err()
                        {
                            break;
                        }
                        if help.is_open() {
                            let leader = snapshot
                                .as_ref()
                                .and_then(|snap| LeaderKey::parse(&snap.leader))
                                .unwrap_or(LeaderKey { ctrl: false, alt: true, ch: ' ' });
                            let leader_raw = snapshot
                                .as_ref()
                                .map(|snap| snap.leader.clone())
                                .unwrap_or_else(|| "M-space".to_owned());
                            if !help_prefix_pending && leader_matches(leader, &key) {
                                help_prefix_pending = true;
                                continue;
                            }
                            if help_prefix_pending {
                                help_prefix_pending = false;
                                if matches!(key.code, KeyCode::Char('?')) {
                                    help.close();
                                }
                                if key.code == KeyCode::Esc {
                                    // Escape cancels the pending leader chord
                                    // without closing the help overlay itself.
                                }
                                if render_frame(
                                    snapshot.as_ref(),
                                    &manager,
                                    &help,
                                    &workspace,
                                    terminal_cols,
                                    terminal_rows,
                                    color_mode,
                                    false,
                                    true,
                                ).is_err() {
                                    break;
                                }
                                continue;
                            }
                            let default_ui = UiConfig::default();
                            let ui = snapshot
                                .as_ref()
                                .map(|snap| snap.ui.as_ref())
                                .unwrap_or(&default_ui);
                            let visible = help_visible_rows(
                                terminal_cols,
                                terminal_rows,
                                ui,
                            );
                            let total = help_entries(&leader_raw, &keymap).len();
                            if help.handle_key(&key, visible, total) == HelpOutcome::Close {
                                help.close();
                                help_prefix_pending = false;
                            }
                            if render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err() {
                                break;
                            }
                            continue;
                        }
                        if manager.is_open() {
                            match manager.handle_key(&key) {
                                ManagerOutcome::None => {}
                                ManagerOutcome::Command(command) => {
                                    if let Err(err) = execute_manager_command(
                                        command,
                                        &mut manager,
                                        &mut writer,
                                        &mut next_id,
                                        &mut pending,
                                        &mut manager_state_in_flight,
                                        snapshot.as_ref(),
                                        advertised,
                                        &mut last_manager_request,
                                    ).await {
                                        tracing::debug!(%err, "manager command failed");
                                        break;
                                    }
                                }
                            }
                            if render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err() {
                                break;
                            }
                            continue;
                        }
                        let leader = snapshot
                            .as_ref()
                            .and_then(|snap| LeaderKey::parse(&snap.leader))
                            .unwrap_or(LeaderKey { ctrl: false, alt: true, ch: ' ' });
                        if workspace.leader_pending() {
                            if leader_matches(leader, &key) {
                                workspace.cancel_leader(now);
                                if render_frame(
                                    snapshot.as_ref(),
                                    &manager,
                                    &help,
                                    &workspace,
                                    terminal_cols,
                                    terminal_rows,
                                    color_mode,
                                    false,
                                    true,
                                ).is_err() {
                                    break;
                                }
                                continue;
                            }
                            let outcome = workspace.handle_leader_key(
                                &key,
                                snapshot.as_ref(),
                                &keymap,
                                now,
                            );
                            match handle_workspace_outcome(
                                outcome,
                                &mut workspace,
                                &mut manager,
                                &mut help,
                                &mut writer,
                                &mut next_id,
                                &mut pending,
                                &mut manager_state_in_flight,
                                snapshot.as_ref(),
                                advertised,
                                &mut last_manager_request,
                                now,
                            ).await {
                                Ok(true) => break,
                                Ok(false) => {}
                                Err(err) => {
                                    tracing::debug!(%err, "workspace action failed");
                                    break;
                                }
                            }
                            if render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err() {
                                break;
                            }
                            continue;
                        }
                        if workspace.has_modal() {
                            let default_ui = UiConfig::default();
                            let ui = snapshot
                                .as_ref()
                                .map(|snap| snap.ui.as_ref())
                                .unwrap_or(&default_ui);
                            let visible = copy_visible_rows(
                                terminal_cols,
                                terminal_rows,
                                ui,
                            );
                            let outcome = workspace.handle_modal_key(
                                &key,
                                snapshot.as_ref(),
                                now,
                                visible,
                            );
                            match handle_workspace_outcome(
                                outcome,
                                &mut workspace,
                                &mut manager,
                                &mut help,
                                &mut writer,
                                &mut next_id,
                                &mut pending,
                                &mut manager_state_in_flight,
                                snapshot.as_ref(),
                                advertised,
                                &mut last_manager_request,
                                now,
                            ).await {
                                Ok(true) => break,
                                Ok(false) => {}
                                Err(err) => {
                                    tracing::debug!(%err, "workspace action failed");
                                    break;
                                }
                            }
                            if render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err() {
                                break;
                            }
                            continue;
                        }
                        if leader_matches(leader, &key) {
                            workspace.begin_leader(now);
                            if render_frame(
                                snapshot.as_ref(),
                                &manager,
                                &help,
                                &workspace,
                                terminal_cols,
                                terminal_rows,
                                color_mode,
                                false,
                                true,
                            ).is_err() {
                                break;
                            }
                            continue;
                        }
                        let app_cursor = snapshot
                            .as_ref()
                            .and_then(|snap| {
                                snap.panes
                                    .iter()
                                    .find(|pane| pane.active)
                                    .map(|pane| pane.app_cursor)
                            })
                            .unwrap_or(false);
                        let bytes = encode_key(&key, app_cursor);
                        if !bytes.is_empty()
                            && send_request(
                                &mut writer,
                                &mut next_id,
                                &mut pending,
                                PendingKind::Silent,
                                Request::ClientInput { data: bytes },
                            ).await.is_err()
                        {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            _ = manager_tick.tick() => {
                let now = Instant::now();
                if workspace.expire(now)
                    && render_frame(
                        snapshot.as_ref(),
                        &manager,
                        &help,
                        &workspace,
                        terminal_cols,
                        terminal_rows,
                        color_mode,
                        false,
                        true,
                    ).is_err()
                {
                    break;
                }
                if manager.is_open()
                    && manager_state_in_flight.is_none()
                    && last_manager_request.elapsed() >= MANAGER_REQUEST_THROTTLE
                {
                    match request_manager_state(
                        &mut writer,
                        &mut next_id,
                        &mut pending,
                        &mut manager_state_in_flight,
                    ).await {
                        Ok(()) => last_manager_request = Instant::now(),
                        Err(err) => {
                            tracing::debug!(%err, "manager refresh failed");
                            break;
                        }
                    }
                }
            }
        }
    }
    reader_task.abort();
    drop(guard);
    Ok(0)
}

async fn request_manager_state(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    pending: &mut BTreeMap<u64, PendingKind>,
    in_flight: &mut Option<u64>,
) -> Result<(), LugtermError> {
    if in_flight.is_some() {
        return Ok(());
    }
    let id = send_request(
        writer,
        next_id,
        pending,
        PendingKind::ManagerState,
        Request::ManagerState,
    )
    .await?;
    *in_flight = Some(id);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn handle_response(
    id: u64,
    result: RpcResult,
    manager: &mut Manager,
    workspace: &mut WorkspaceUi,
    pending: &mut BTreeMap<u64, PendingKind>,
    manager_state_in_flight: &mut Option<u64>,
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    last_manager_request: &mut Instant,
) -> bool {
    let Some(kind) = pending.remove(&id) else {
        return false;
    };
    let now = Instant::now();
    let mut should_refresh = false;
    let mut render = false;
    match kind {
        PendingKind::ManagerState => {
            if *manager_state_in_flight == Some(id) {
                *manager_state_in_flight = None;
            }
            match result {
                RpcResult::Ok(ResponseData::ManagerState { sessions }) => {
                    let changed = manager.set_state(sessions);
                    if manager.is_open() && changed {
                        render = true;
                    }
                }
                RpcResult::Ok(_) => {}
                RpcResult::Error(err) => {
                    if manager.is_open() {
                        manager.set_notice(NoticeKind::Error, err.message);
                        render = true;
                    }
                }
            }
        }
        PendingKind::Action { label } => {
            should_refresh = true;
            render = true;
            match result {
                RpcResult::Ok(_) => {
                    if manager.is_open() {
                        manager.set_notice(NoticeKind::Info, label);
                    } else {
                        workspace.show_flash(NoticeKind::Info, label, now);
                    }
                }
                RpcResult::Error(err) => {
                    let message = error_text(&err);
                    if manager.is_open() {
                        manager.set_notice(NoticeKind::Error, message);
                    } else {
                        workspace.show_flash(NoticeKind::Error, message, now);
                    }
                }
            }
        }
        PendingKind::History { pane_id } => match result {
            RpcResult::Ok(ResponseData::PaneHistory { history }) => {
                render = history.pane_id == pane_id && workspace.apply_history(history);
            }
            RpcResult::Ok(_) => {}
            RpcResult::Error(err) => {
                render = workspace.history_failed(&pane_id, error_text(&err), now);
            }
        },
        PendingKind::Silent => {
            if let RpcResult::Error(err) = result {
                tracing::debug!(message = %err.message, "request failed");
            }
        }
    }
    if should_refresh
        && manager.is_open()
        && manager_state_in_flight.is_none()
        && request_manager_state(writer, next_id, pending, manager_state_in_flight)
            .await
            .is_ok()
    {
        *last_manager_request = Instant::now();
    }
    render
}

#[allow(clippy::too_many_arguments)]
async fn handle_workspace_outcome(
    outcome: WorkspaceOutcome,
    workspace: &mut WorkspaceUi,
    manager: &mut Manager,
    help: &mut HelpOverlay,
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    pending: &mut BTreeMap<u64, PendingKind>,
    manager_state_in_flight: &mut Option<u64>,
    snapshot: Option<&Snapshot>,
    advertised: (u16, u16),
    last_manager_request: &mut Instant,
    now: Instant,
) -> Result<bool, LugtermError> {
    match outcome {
        WorkspaceOutcome::None => Ok(false),
        WorkspaceOutcome::LoadHistory { target, pane_id } => {
            send_request(
                writer,
                next_id,
                pending,
                PendingKind::History {
                    pane_id: pane_id.clone(),
                },
                Request::PaneHistory {
                    target: Some(target),
                },
            )
            .await?;
            Ok(false)
        }
        WorkspaceOutcome::Action(action) => {
            execute_workspace_action(
                action,
                workspace,
                manager,
                help,
                writer,
                next_id,
                pending,
                manager_state_in_flight,
                snapshot,
                advertised,
                last_manager_request,
                now,
            )
            .await
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn execute_workspace_action(
    action: WorkspaceAction,
    workspace: &mut WorkspaceUi,
    manager: &mut Manager,
    help: &mut HelpOverlay,
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    pending: &mut BTreeMap<u64, PendingKind>,
    manager_state_in_flight: &mut Option<u64>,
    snapshot: Option<&Snapshot>,
    advertised: (u16, u16),
    last_manager_request: &mut Instant,
    now: Instant,
) -> Result<bool, LugtermError> {
    match action {
        WorkspaceAction::Detach => {
            send_request(
                writer,
                next_id,
                pending,
                PendingKind::Silent,
                Request::ClientDetach,
            )
            .await?;
            Ok(true)
        }
        WorkspaceAction::OpenManager => {
            workspace.reset_for_overlay();
            workspace.clear_flash();
            manager.open();
            *manager_state_in_flight = None;
            request_manager_state(writer, next_id, pending, manager_state_in_flight).await?;
            *last_manager_request = Instant::now();
            Ok(false)
        }
        WorkspaceAction::OpenManagerSearch => {
            workspace.reset_for_overlay();
            workspace.clear_flash();
            manager.open_search();
            *manager_state_in_flight = None;
            request_manager_state(writer, next_id, pending, manager_state_in_flight).await?;
            *last_manager_request = Instant::now();
            Ok(false)
        }
        WorkspaceAction::OpenHelp => {
            workspace.reset_for_overlay();
            workspace.clear_flash();
            help.open();
            Ok(false)
        }
        other => {
            let Some((request, done_label, pending_label)) =
                workspace_action_request(&other, advertised, snapshot)
            else {
                return Ok(false);
            };
            workspace.show_flash(NoticeKind::Info, pending_label, now);
            send_request(
                writer,
                next_id,
                pending,
                PendingKind::Action {
                    label: done_label.to_owned(),
                },
                request,
            )
            .await?;
            Ok(false)
        }
    }
}

fn workspace_action_request(
    action: &WorkspaceAction,
    advertised: (u16, u16),
    _snapshot: Option<&Snapshot>,
) -> Option<(Request, &'static str, &'static str)> {
    let result = match action {
        WorkspaceAction::NewSession { name } => (
            Request::SessionNew {
                name: name.clone(),
                cwd: None,
                command: None,
            },
            "Session created",
            "Creating session…",
        ),
        WorkspaceAction::SwitchSession { target } => (
            Request::SessionAttach {
                target: Some(target.clone()),
                cols: advertised.0,
                rows: advertised.1,
                label: None,
            },
            "Switched session",
            "Switching session…",
        ),
        WorkspaceAction::RenameSession { target, name } => (
            Request::SessionRename {
                target: Some(target.clone()),
                name: name.clone(),
            },
            "Session renamed",
            "Renaming session…",
        ),
        WorkspaceAction::CloseSession { target } => (
            Request::SessionClose {
                targets: vec![target.clone()],
            },
            "Session closed",
            "Closing session…",
        ),
        WorkspaceAction::NewWindow { session, name } => (
            Request::WindowNew {
                target: Some(session.clone()),
                name: name.clone(),
                cwd: None,
                command: None,
                index: None,
                no_focus: false,
            },
            "Window created",
            "Creating window…",
        ),
        WorkspaceAction::SelectWindow { session, selection } => (
            Request::WindowSelect {
                session: Some(session.clone()),
                selection: selection.clone(),
            },
            "Window selected",
            "Selecting window…",
        ),
        WorkspaceAction::RenameWindow { target, name } => (
            Request::WindowRename {
                target: Some(target.clone()),
                name: name.clone(),
            },
            "Window renamed",
            "Renaming window…",
        ),
        WorkspaceAction::CloseWindow { target } => (
            Request::WindowClose {
                target: None,
                targets: vec![target.clone()],
            },
            "Window closed",
            "Closing window…",
        ),
        WorkspaceAction::ReorderWindow {
            target,
            index,
            before,
            after,
        } => (
            Request::WindowReorder {
                target: Some(target.clone()),
                index: *index,
                before: before.clone(),
                after: after.clone(),
            },
            "Window reordered",
            "Reordering window…",
        ),
        WorkspaceAction::ShiftWindow { target, offset } => (
            Request::WindowShift {
                target: Some(target.clone()),
                offset: *offset,
            },
            "Window reordered",
            "Reordering window…",
        ),
        WorkspaceAction::MoveWindow {
            target,
            to_session,
            index,
        } => (
            Request::WindowMove {
                target: Some(target.clone()),
                to_session: to_session.clone(),
                index: *index,
            },
            "Window moved",
            "Moving window…",
        ),
        WorkspaceAction::SplitPane {
            target,
            direction,
            size,
        } => (
            Request::PaneSplit {
                target: Some(target.clone()),
                direction: *direction,
                size: *size,
                cwd: None,
                command: None,
                no_focus: false,
            },
            "Pane split",
            "Splitting pane…",
        ),
        WorkspaceAction::ClosePane { target } => (
            Request::PaneClose {
                target: None,
                targets: vec![target.clone()],
            },
            "Pane closed",
            "Closing pane…",
        ),
        WorkspaceAction::MovePane { target, to_window } => (
            Request::PaneMove {
                target: Some(target.clone()),
                to_window: to_window.clone(),
                index: None,
                before: None,
                after: None,
            },
            "Pane moved",
            "Moving pane…",
        ),
        WorkspaceAction::ZoomPane { target, mode } => (
            Request::PaneZoom {
                target: Some(target.clone()),
                mode: *mode,
            },
            "Pane zoom toggled",
            "Toggling zoom…",
        ),
        WorkspaceAction::ResizePane {
            target,
            grow,
            direction,
            amount,
        } => (
            Request::PaneResize {
                target: Some(target.clone()),
                grow: *grow,
                direction: *direction,
                amount: *amount,
            },
            "Pane resized",
            "Resizing pane…",
        ),
        WorkspaceAction::FocusPane { target, direction } => (
            Request::PaneFocus {
                target: Some(target.clone()),
                direction: *direction,
            },
            "Pane focus moved",
            "Focusing pane…",
        ),
        WorkspaceAction::SwapPanes { target, with } => (
            Request::PaneSwap {
                target: Some(target.clone()),
                with: with.clone(),
            },
            "Panes swapped",
            "Swapping panes…",
        ),
        WorkspaceAction::SelectPane { target } => (
            Request::PaneSelect {
                target: Some(target.clone()),
            },
            "Pane focused",
            "Focusing pane…",
        ),
        WorkspaceAction::ReloadConfig => (
            Request::ReloadConfig,
            "Configuration reloaded",
            "Reloading configuration…",
        ),
        WorkspaceAction::CopyToBuffer { name, data } => (
            Request::BufferSet {
                name: name.clone(),
                data: data.clone(),
            },
            "Copied to buffer 'copy'",
            "Copying lines…",
        ),
        WorkspaceAction::Detach
        | WorkspaceAction::OpenManager
        | WorkspaceAction::OpenManagerSearch
        | WorkspaceAction::OpenHelp
        | WorkspaceAction::EnterVisual
        | WorkspaceAction::EnterScroll
        | WorkspaceAction::EnterSearch { .. }
        | WorkspaceAction::EnterCommand
        | WorkspaceAction::OpenSessionSelect
        | WorkspaceAction::OpenWindowSelect => return None,
    };
    Some(result)
}

fn error_text(err: &RpcError) -> String {
    match &err.hint {
        Some(hint) => format!("{} ({hint})", err.message),
        None => err.message.clone(),
    }
}

async fn send_request(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    pending: &mut BTreeMap<u64, PendingKind>,
    kind: PendingKind,
    request: Request,
) -> Result<u64, LugtermError> {
    let id = *next_id;
    *next_id += 1;
    pending.insert(id, kind);
    ipc::write_frame(writer, &ClientMessage::Request { id, request }).await?;
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
async fn execute_manager_command(
    command: ManagerCommand,
    manager: &mut Manager,
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    pending: &mut BTreeMap<u64, PendingKind>,
    manager_state_in_flight: &mut Option<u64>,
    snapshot: Option<&Snapshot>,
    advertised: (u16, u16),
    last_manager_request: &mut Instant,
) -> Result<(), LugtermError> {
    let label = command_label(&command);
    let current_session = snapshot.map(|snap| snap.session_id.clone());
    match command {
        ManagerCommand::CloseManager => {
            manager.close();
            return Ok(());
        }
        ManagerCommand::Refresh => {
            manager.set_notice(NoticeKind::Info, label);
            *manager_state_in_flight = None;
            request_manager_state(writer, next_id, pending, manager_state_in_flight).await?;
            *last_manager_request = Instant::now();
            return Ok(());
        }
        ManagerCommand::NewSession { name } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::SessionNew {
                    name: Some(name),
                    cwd: None,
                    command: None,
                },
            )
            .await?;
        }
        ManagerCommand::NewWindow { session, name } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::WindowNew {
                    target: Some(session_target(&session)),
                    name,
                    cwd: None,
                    command: None,
                    index: None,
                    no_focus: false,
                },
            )
            .await?;
        }
        ManagerCommand::SwitchSession { target } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::SessionAttach {
                    target: Some(session_target(&target)),
                    cols: advertised.0,
                    rows: advertised.1,
                    label: None,
                },
            )
            .await?;
        }
        ManagerCommand::RenameSession { target, name } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::SessionRename {
                    target: Some(session_target(&target)),
                    name,
                },
            )
            .await?;
        }
        ManagerCommand::CloseSession { target } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::SessionClose {
                    targets: vec![session_target(&target)],
                },
            )
            .await?;
        }
        ManagerCommand::SelectWindow { session, window } => {
            if current_session.as_deref() != Some(session.as_str()) {
                send_action(
                    writer,
                    next_id,
                    pending,
                    &label,
                    Request::SessionAttach {
                        target: Some(session_target(&session)),
                        cols: advertised.0,
                        rows: advertised.1,
                        label: None,
                    },
                )
                .await?;
            }
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::WindowSelect {
                    session: Some(session_target(&session)),
                    selection: window_target(&window),
                },
            )
            .await?;
        }
        ManagerCommand::RenameWindow { target, name } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::WindowRename {
                    target: Some(window_target(&target)),
                    name,
                },
            )
            .await?;
        }
        ManagerCommand::CloseWindow { target } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::WindowClose {
                    target: None,
                    targets: vec![window_target(&target)],
                },
            )
            .await?;
        }
        ManagerCommand::ReorderWindowBefore { target, before } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::WindowReorder {
                    target: Some(window_target(&target)),
                    index: None,
                    before: Some(window_target(&before)),
                    after: None,
                },
            )
            .await?;
        }
        ManagerCommand::ReorderWindowAfter { target, after } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::WindowReorder {
                    target: Some(window_target(&target)),
                    index: None,
                    before: None,
                    after: Some(window_target(&after)),
                },
            )
            .await?;
        }
        ManagerCommand::SplitPane { target, direction } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::PaneSplit {
                    target: Some(pane_target(&target)),
                    direction,
                    size: None,
                    cwd: None,
                    command: None,
                    no_focus: false,
                },
            )
            .await?;
        }
        ManagerCommand::FocusPane {
            session,
            window,
            target,
        } => {
            if current_session.as_deref() != Some(session.as_str()) {
                send_action(
                    writer,
                    next_id,
                    pending,
                    &label,
                    Request::SessionAttach {
                        target: Some(session_target(&session)),
                        cols: advertised.0,
                        rows: advertised.1,
                        label: None,
                    },
                )
                .await?;
            }
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::WindowSelect {
                    session: Some(session_target(&session)),
                    selection: window_target(&window),
                },
            )
            .await?;
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::PaneSelect {
                    target: Some(pane_target(&target)),
                },
            )
            .await?;
        }
        ManagerCommand::FocusRelative { target, direction } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::PaneFocus {
                    target: target.as_deref().map(pane_target),
                    direction,
                },
            )
            .await?;
        }
        ManagerCommand::ClosePane { target } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::PaneClose {
                    target: None,
                    targets: vec![pane_target(&target)],
                },
            )
            .await?;
        }
        ManagerCommand::ZoomPane { target, mode } => {
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::PaneZoom {
                    target: Some(pane_target(&target)),
                    mode,
                },
            )
            .await?;
        }
        ManagerCommand::ResizePane { target, grow } => {
            let direction = resize_direction_for(snapshot, &target, grow);
            send_action(
                writer,
                next_id,
                pending,
                &label,
                Request::PaneResize {
                    target: Some(pane_target(&target)),
                    grow,
                    direction,
                    amount: PaneSize::Percent(5),
                },
            )
            .await?;
        }
    }
    Ok(())
}

async fn send_action(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    pending: &mut BTreeMap<u64, PendingKind>,
    label: &str,
    request: Request,
) -> Result<(), LugtermError> {
    send_request(
        writer,
        next_id,
        pending,
        PendingKind::Action {
            label: label.to_owned(),
        },
        request,
    )
    .await?;
    Ok(())
}

fn command_label(command: &ManagerCommand) -> String {
    match command {
        ManagerCommand::NewSession { .. } => "Session created".to_owned(),
        ManagerCommand::NewWindow { .. } => "Window created".to_owned(),
        ManagerCommand::SwitchSession { .. } => "Switched session".to_owned(),
        ManagerCommand::RenameSession { .. } => "Session renamed".to_owned(),
        ManagerCommand::CloseSession { .. } => "Session closed".to_owned(),
        ManagerCommand::SelectWindow { .. } => "Window selected".to_owned(),
        ManagerCommand::RenameWindow { .. } => "Window renamed".to_owned(),
        ManagerCommand::CloseWindow { .. } => "Window closed".to_owned(),
        ManagerCommand::ReorderWindowBefore { .. } | ManagerCommand::ReorderWindowAfter { .. } => {
            "Window reordered".to_owned()
        }
        ManagerCommand::SplitPane { direction, .. } => match direction {
            Direction::Down | Direction::Up => "Pane split down".to_owned(),
            Direction::Left | Direction::Right => "Pane split right".to_owned(),
        },
        ManagerCommand::FocusPane { .. } => "Pane focused".to_owned(),
        ManagerCommand::FocusRelative { .. } => "Pane focus moved".to_owned(),
        ManagerCommand::ClosePane { .. } => "Pane closed".to_owned(),
        ManagerCommand::ZoomPane { .. } => "Pane zoom toggled".to_owned(),
        ManagerCommand::ResizePane { grow, .. } => {
            if *grow {
                "Pane grown".to_owned()
            } else {
                "Pane shrunk".to_owned()
            }
        }
        ManagerCommand::Refresh => "State refreshed".to_owned(),
        ManagerCommand::CloseManager => "Manager closed".to_owned(),
    }
}

fn session_target(id: &str) -> String {
    id.to_owned()
}

fn window_target(id: &str) -> String {
    if id.starts_with('@') {
        return id.to_owned();
    }
    let raw = id.strip_prefix('w').unwrap_or(id);
    format!("@{raw}")
}

/// Picks a horizontal boundary when one exists, otherwise a vertical one.
/// Manager `+`/`-` have no direction key, so use the selected pane's geometry
/// from the latest snapshot and fall back to right for off-window panes.
fn resize_direction_for(snapshot: Option<&Snapshot>, pane_id: &str, grow: bool) -> Direction {
    let Some(pane) =
        snapshot.and_then(|snapshot| snapshot.panes.iter().find(|pane| pane.id == pane_id))
    else {
        return Direction::Right;
    };
    let width = snapshot.map_or(0, |snapshot| snapshot.width);
    let height = snapshot.map_or(0, |snapshot| snapshot.height);
    let has_right = pane.x.saturating_add(pane.width) < width;
    let has_left = pane.x > 0;
    let has_down = pane.y.saturating_add(pane.height) < height;
    let has_up = pane.y > 0;
    let horizontal = if grow {
        if has_right {
            Some(Direction::Right)
        } else if has_left {
            Some(Direction::Left)
        } else {
            None
        }
    } else if has_right {
        Some(Direction::Right)
    } else if has_left {
        Some(Direction::Left)
    } else {
        None
    };
    if let Some(direction) = horizontal {
        return direction;
    }
    if grow {
        if has_down {
            Direction::Down
        } else if has_up {
            Direction::Up
        } else {
            Direction::Right
        }
    } else if has_down {
        Direction::Down
    } else if has_up {
        Direction::Up
    } else {
        Direction::Right
    }
}

fn pane_target(id: &str) -> String {
    if id.starts_with('%') {
        return id.to_owned();
    }
    let raw = id.strip_prefix('p').unwrap_or(id);
    format!("%{raw}")
}

async fn sync_client_size(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    pending: &mut BTreeMap<u64, PendingKind>,
    snapshot: Option<&Snapshot>,
    cols: u16,
    rows: u16,
    advertised: &mut (u16, u16),
) -> Result<(), LugtermError> {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let visible = match snapshot {
        Some(snapshot) => status_visible(&snapshot.ui, cols, rows),
        None => status_visible(&UiConfig::default(), cols, rows),
    };
    let send_rows = if visible {
        rows
    } else {
        rows.saturating_add(1)
    };
    let desired = (cols, send_rows);
    if *advertised == desired {
        return Ok(());
    }
    *advertised = desired;
    send_request(
        writer,
        next_id,
        pending,
        PendingKind::Silent,
        Request::ClientResize {
            cols,
            rows: send_rows,
        },
    )
    .await?;
    Ok(())
}

fn empty_snapshot(cols: u16, rows: u16) -> Snapshot {
    let ui = UiConfig::default();
    let visible = status_visible(&ui, cols, rows);
    Snapshot {
        session_id: String::new(),
        session: String::new(),
        width: cols,
        height: rows.saturating_sub(u16::from(visible)),
        sessions: Vec::new(),
        windows: Vec::new(),
        active_window: None,
        active_window_index: None,
        panes: Vec::new(),
        active_pane: None,
        leader: "M-space".to_owned(),
        marked: Vec::new(),
        ui: Box::new(ui),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_frame(
    snapshot: Option<&Snapshot>,
    manager: &Manager,
    help: &HelpOverlay,
    workspace: &WorkspaceUi,
    cols: u16,
    rows: u16,
    color_mode: ColorMode,
    force_clear: bool,
    connected: bool,
) -> Result<(), LugtermError> {
    let fallback;
    let snapshot = match snapshot {
        Some(snapshot) => snapshot,
        None => {
            fallback = empty_snapshot(cols, rows);
            &fallback
        }
    };
    let mode = effective_mode(help, manager, workspace);
    let frame = build_frame_with_state(
        snapshot, manager, help, workspace, mode, cols, rows, connected, color_mode,
    );
    let mut out = String::new();
    if force_clear {
        out.push_str("\x1b[2J");
    }
    out.push_str(&frame.to_ansi(color_mode));
    let mut stdout = io::stdout().lock();
    stdout.write_all(out.as_bytes())?;
    stdout.flush()?;
    Ok(())
}

fn leader_matches(leader: LeaderKey, key: &KeyEvent) -> bool {
    if key.modifiers.contains(KeyModifiers::CONTROL) != leader.ctrl {
        return false;
    }
    if key.modifiers.contains(KeyModifiers::ALT) != leader.alt {
        return false;
    }
    matches!(key.code, KeyCode::Char(ch) if ch.eq_ignore_ascii_case(&leader.ch))
}

fn encode_key(key: &KeyEvent, app_cursor: bool) -> Vec<u8> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let mut bytes = Vec::new();
    match key.code {
        KeyCode::Char(ch) => {
            if ctrl {
                let code = match ch.to_ascii_lowercase() {
                    ' ' | '@' => 0,
                    'a'..='z' => (ch.to_ascii_lowercase() as u8) & 0x1f,
                    '[' => 27,
                    '\\' => 28,
                    ']' => 29,
                    '^' => 30,
                    '_' => 31,
                    _ => return bytes,
                };
                bytes.push(code);
            } else {
                if alt {
                    bytes.push(0x1b);
                }
                let mut buf = [0u8; 4];
                bytes.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
        }
        KeyCode::Enter => bytes.push(b'\r'),
        KeyCode::Tab => bytes.push(b'\t'),
        KeyCode::BackTab => bytes.extend_from_slice(b"\x1b[Z"),
        KeyCode::Backspace => bytes.push(0x7f),
        KeyCode::Esc => bytes.push(0x1b),
        KeyCode::Up => {
            bytes.extend_from_slice(if app_cursor { b"\x1bOA" } else { b"\x1b[A" });
        }
        KeyCode::Down => {
            bytes.extend_from_slice(if app_cursor { b"\x1bOB" } else { b"\x1b[B" });
        }
        KeyCode::Right => {
            bytes.extend_from_slice(if app_cursor { b"\x1bOC" } else { b"\x1b[C" });
        }
        KeyCode::Left => {
            bytes.extend_from_slice(if app_cursor { b"\x1bOD" } else { b"\x1b[D" });
        }
        KeyCode::Home => bytes.extend_from_slice(b"\x1b[H"),
        KeyCode::End => bytes.extend_from_slice(b"\x1b[F"),
        KeyCode::PageUp => bytes.extend_from_slice(b"\x1b[5~"),
        KeyCode::PageDown => bytes.extend_from_slice(b"\x1b[6~"),
        KeyCode::Insert => bytes.extend_from_slice(b"\x1b[2~"),
        KeyCode::Delete => bytes.extend_from_slice(b"\x1b[3~"),
        KeyCode::F(n) => {
            let sequence = match n {
                1 => "\x1bOP",
                2 => "\x1bOQ",
                3 => "\x1bOR",
                4 => "\x1bOS",
                5 => "\x1b[15~",
                6 => "\x1b[17~",
                7 => "\x1b[18~",
                8 => "\x1b[19~",
                9 => "\x1b[20~",
                10 => "\x1b[21~",
                11 => "\x1b[23~",
                12 => "\x1b[24~",
                _ => "",
            };
            bytes.extend_from_slice(sequence.as_bytes());
        }
        _ => {}
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_targets_map_to_cli_target_syntax() {
        assert_eq!(session_target("s2"), "s2");
        assert_eq!(window_target("w3"), "@3");
        assert_eq!(window_target("@3"), "@3");
        assert_eq!(pane_target("p9"), "%9");
        assert_eq!(pane_target("%9"), "%9");
    }

    #[test]
    fn alt_space_leader_matches_space_with_alt_only() {
        let leader = LeaderKey::parse("M-space").expect("leader");
        let alt_space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::ALT);
        assert!(leader_matches(leader, &alt_space));
        let ctrl_space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
        assert!(!leader_matches(leader, &ctrl_space));
        let plain_space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE);
        assert!(!leader_matches(leader, &plain_space));
    }

    #[test]
    fn normal_key_encoding_preserves_escape_and_terminal_sequences() {
        assert_eq!(
            encode_key(&KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), false),
            vec![0x1b]
        );
        assert_eq!(
            encode_key(
                &KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
                false
            ),
            vec![0x03]
        );
        assert_eq!(
            encode_key(&KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT), false),
            vec![0x1b, b'x']
        );
        assert_eq!(
            encode_key(&KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), false),
            b"\x1b[A".to_vec()
        );
        assert_eq!(
            encode_key(&KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), true),
            b"\x1bOA".to_vec()
        );
        assert_eq!(
            encode_key(&KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE), false),
            b"\x1b[5~".to_vec()
        );
        assert_eq!(
            encode_key(&KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), false),
            vec![b'\r']
        );
    }

    #[test]
    fn manager_command_labels_are_stable() {
        assert_eq!(
            command_label(&ManagerCommand::NewSession {
                name: "x".to_owned()
            }),
            "Session created"
        );
        assert_eq!(
            command_label(&ManagerCommand::ClosePane {
                target: "p1".to_owned()
            }),
            "Pane closed"
        );
    }
}
