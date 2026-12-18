//! Asynchronous server runtime: IPC accept loop, PTY workers, attach clients.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tokio::net::{UnixListener, UnixStream};
use tokio::process::Command as TokioCommand;
use tokio::sync::{mpsc, oneshot};

use lugterm_sdk::{PaneId, SessionId};

use lugterm_config::{self as config, paths::LugtermPaths};
use lugterm_engine::engine::{Effect, Engine, EngineError};
use lugterm_protocol::{
    ClientMessage, HookTestResult, PROTOCOL_VERSION, Request, ResponseData, RpcError, RpcResult,
    ServerMessage, ServerStatus,
};

use crate::RuntimeError;
use crate::ipc;
use crate::pty::{PtyEvent, PtyHandle};

const SNAPSHOT_INTERVAL_MS: u64 = 33;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const HOOK_TIMEOUT: Duration = Duration::from_secs(10);
const HOOK_RUN_TIMEOUT: Duration = Duration::from_secs(15);

enum ServerEvent {
    Connect {
        conn_id: u64,
        tx: mpsc::UnboundedSender<ServerMessage>,
    },
    Request {
        conn_id: u64,
        request: Request,
        reply: oneshot::Sender<RpcResult>,
    },
    Disconnect {
        conn_id: u64,
    },
}

struct ClientHandle {
    tx: mpsc::UnboundedSender<ServerMessage>,
    attachment: Option<ClientAttachment>,
}

struct ClientAttachment {
    session: SessionId,
    cols: u16,
    rows: u16,
}

struct ServerState {
    engine: Engine,
    ptys: HashMap<PaneId, PtyHandle>,
    clients: HashMap<u64, ClientHandle>,
    pty_tx: mpsc::UnboundedSender<PtyEvent>,
    dirty_sessions: BTreeSet<SessionId>,
    socket_path: PathBuf,
    config_path: PathBuf,
    config_override: Option<PathBuf>,
    started: Instant,
    shutdown: bool,
}

impl ServerState {
    fn mark_dirty(&mut self, session: SessionId) {
        self.dirty_sessions.insert(session);
    }

    fn mark_all_attached_dirty(&mut self) {
        let sessions: Vec<SessionId> = self
            .clients
            .values()
            .filter_map(|client| client.attachment.as_ref().map(|att| att.session))
            .collect();
        for session in sessions {
            self.dirty_sessions.insert(session);
        }
    }

    fn execute_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::SpawnPane {
                    pane_id,
                    cwd,
                    command,
                    cols,
                    rows,
                } => {
                    let shell = self.engine.config().shell.clone();
                    let env = self.engine.pane_env(pane_id);
                    match crate::pty::spawn_pane(
                        pane_id,
                        &shell,
                        cwd.as_deref(),
                        command.as_deref(),
                        cols,
                        rows,
                        &env,
                        self.pty_tx.clone(),
                    ) {
                        Ok(handle) => {
                            self.engine.set_pane_pid(pane_id, handle.pid);
                            self.ptys.insert(pane_id, handle);
                        }
                        Err(err) => {
                            tracing::warn!(%pane_id, "failed to spawn pane process: {err}");
                            let follow_up = self.engine.pane_exited(pane_id);
                            self.execute_effects(follow_up);
                        }
                    }
                }
                Effect::KillPane { pane_id } => {
                    if let Some(mut handle) = self.ptys.remove(&pane_id) {
                        handle.kill();
                    }
                    self.engine.set_pane_pid(pane_id, None);
                }
                Effect::WritePane { pane_id, data } => {
                    if let Some(handle) = self.ptys.get(&pane_id) {
                        handle.write(&data);
                    }
                }
                Effect::ResizePane {
                    pane_id,
                    cols,
                    rows,
                } => {
                    if let Some(handle) = self.ptys.get(&pane_id) {
                        handle.resize(cols, rows);
                    }
                }
                Effect::RunHook {
                    hook_id,
                    command,
                    env,
                } => {
                    let shell = self.engine.config().shell.clone();
                    tokio::spawn(async move {
                        let mut process = TokioCommand::new(shell);
                        process
                            .arg("-lc")
                            .arg(&command)
                            .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null());
                        match process.spawn() {
                            Ok(mut child) => {
                                match tokio::time::timeout(HOOK_RUN_TIMEOUT, child.wait()).await {
                                    Ok(_) => {}
                                    Err(_) => {
                                        let _ = child.kill().await;
                                        tracing::warn!(%hook_id, "hook command timed out");
                                    }
                                }
                            }
                            Err(err) => {
                                tracing::warn!(%hook_id, "failed to run hook: {err}");
                            }
                        }
                    });
                }
            }
        }
    }

    fn finish(&mut self, result: Result<(ResponseData, Vec<Effect>), EngineError>) -> RpcResult {
        match result {
            Ok((response, effects)) => {
                self.execute_effects(effects);
                self.mark_all_attached_dirty();
                RpcResult::Ok(response)
            }
            Err(err) => RpcResult::Error(err.into_rpc()),
        }
    }

    fn finish_without_dirty(
        &mut self,
        result: Result<(ResponseData, Vec<Effect>), EngineError>,
    ) -> RpcResult {
        match result {
            Ok((response, effects)) => {
                self.execute_effects(effects);
                RpcResult::Ok(response)
            }
            Err(err) => RpcResult::Error(err.into_rpc()),
        }
    }

    fn apply_session_client_size(&mut self, session_id: SessionId) {
        let mut cols: Option<u16> = None;
        let mut rows: Option<u16> = None;
        for client in self.clients.values() {
            let Some(attachment) = &client.attachment else {
                continue;
            };
            if attachment.session != session_id {
                continue;
            }
            let client_cols = attachment.cols.max(1);
            let client_rows = attachment.rows.saturating_sub(1).max(1);
            cols = Some(cols.map_or(client_cols, |current: u16| current.min(client_cols)));
            rows = Some(rows.map_or(client_rows, |current: u16| current.min(client_rows)));
        }
        if let (Some(cols), Some(rows)) = (cols, rows) {
            let effects = self.engine.set_session_size(session_id, cols, rows);
            self.execute_effects(effects);
            self.mark_dirty(session_id);
        }
    }

    fn flush_updates(&mut self) {
        if self.dirty_sessions.is_empty() {
            return;
        }
        let sessions: Vec<SessionId> = self.dirty_sessions.iter().copied().collect();
        self.dirty_sessions.clear();
        for session_id in sessions {
            let Some(snapshot) = self.engine.snapshot(session_id) else {
                continue;
            };
            for client in self.clients.values() {
                if client
                    .attachment
                    .as_ref()
                    .is_some_and(|attachment| attachment.session == session_id)
                {
                    let _ = client.tx.send(ServerMessage::Update {
                        snapshot: snapshot.clone(),
                    });
                }
            }
        }
    }

    fn handle_pty_event(&mut self, event: PtyEvent) {
        match event {
            PtyEvent::Output { pane_id, data } => {
                let effects = self.engine.feed_pane_output(pane_id, &data);
                self.execute_effects(effects);
                if let Some(session) = self.engine.pane_session(pane_id) {
                    self.mark_dirty(session);
                }
            }
            PtyEvent::Exited { pane_id } => {
                self.ptys.remove(&pane_id);
                let effects = self.engine.pane_exited(pane_id);
                self.execute_effects(effects);
                self.mark_all_attached_dirty();
                self.close_dangling_clients();
            }
        }
    }

    fn close_dangling_clients(&mut self) {
        let mut to_close = Vec::new();
        for (client_id, client) in &self.clients {
            if let Some(attachment) = &client.attachment
                && self.engine.session_name(attachment.session).is_none()
            {
                to_close.push(*client_id);
            }
        }
        for client_id in to_close {
            if let Some(client) = self.clients.get_mut(&client_id) {
                client.attachment = None;
                let _ = client.tx.send(ServerMessage::Closed {
                    reason: "session closed".to_owned(),
                });
            }
            let (_old, effects) = self.engine.detach_client_record(client_id);
            self.execute_effects(effects);
        }
        self.mark_all_attached_dirty();
    }

    fn disconnect_client(&mut self, conn_id: u64) {
        let Some(client) = self.clients.remove(&conn_id) else {
            return;
        };
        if let Some(attachment) = client.attachment {
            let (old, effects) = self.engine.detach_client_record(conn_id);
            self.execute_effects(effects);
            if let Some(session) = old {
                self.apply_session_client_size(session);
                self.mark_dirty(session);
            }
            let _ = attachment;
        }
    }

    async fn handle_event(&mut self, event: ServerEvent) {
        match event {
            ServerEvent::Connect { conn_id, tx } => {
                self.clients.insert(
                    conn_id,
                    ClientHandle {
                        tx,
                        attachment: None,
                    },
                );
            }
            ServerEvent::Disconnect { conn_id } => {
                self.disconnect_client(conn_id);
            }
            ServerEvent::Request {
                conn_id,
                request,
                reply,
            } => {
                let result = self.handle_request(conn_id, request).await;
                let _ = reply.send(result);
            }
        }
    }

    async fn handle_request(&mut self, conn_id: u64, request: Request) -> RpcResult {
        match request {
            Request::Ping => RpcResult::Ok(ResponseData::Pong {
                version: PROTOCOL_VERSION,
            }),
            Request::Status => {
                let status = ServerStatus {
                    version: env!("CARGO_PKG_VERSION").to_owned(),
                    protocol: PROTOCOL_VERSION,
                    pid: std::process::id(),
                    uptime_ms: self.started.elapsed().as_millis() as u64,
                    sessions: self.engine.session_count(),
                    clients: self.engine.attached_client_count(),
                    socket: self.socket_path.display().to_string(),
                    config: self.config_path.display().to_string(),
                    leader: self.engine.leader().to_owned(),
                };
                RpcResult::Ok(ResponseData::Status(status))
            }
            Request::SessionNew { name, cwd, command } => {
                let result = self.engine.session_new(name, cwd, command);
                let response = self.finish(result);
                self.close_dangling_clients();
                response
            }
            Request::SessionList => {
                let result = self.engine.session_list();
                self.finish_without_dirty(result)
            }
            Request::SessionAttach {
                target,
                cols,
                rows,
                label: _,
            } => self.handle_attach(conn_id, target, cols, rows),
            Request::SessionDetach { target } => {
                let session_id = match self.engine.resolve_session_id(target.as_deref()) {
                    Ok(id) => id,
                    Err(err) => return RpcResult::Error(err.into_rpc()),
                };
                let client_ids = self.engine.clients_on_session(session_id);
                for client_id in &client_ids {
                    if let Some(client) = self.clients.get_mut(client_id) {
                        client.attachment = None;
                        let _ = client.tx.send(ServerMessage::Closed {
                            reason: "detached".to_owned(),
                        });
                    }
                    let (_old, effects) = self.engine.detach_client_record(*client_id);
                    self.execute_effects(effects);
                }
                self.apply_session_client_size(session_id);
                self.mark_dirty(session_id);
                RpcResult::Ok(ResponseData::Ok)
            }
            Request::SessionSwitch { from, target } => {
                let target_id = match self.engine.resolve_session_id(Some(&target)) {
                    Ok(id) => id,
                    Err(err) => return RpcResult::Error(err.into_rpc()),
                };
                let source_id = match from.as_deref() {
                    Some(from) => match self.engine.resolve_session_id(Some(from)) {
                        Ok(id) => Some(id),
                        Err(err) => return RpcResult::Error(err.into_rpc()),
                    },
                    None => None,
                };
                let client_ids: Vec<u64> = self
                    .clients
                    .iter()
                    .filter_map(|(id, client)| {
                        let attachment = client.attachment.as_ref()?;
                        if source_id.is_none_or(|source| source == attachment.session) {
                            Some(*id)
                        } else {
                            None
                        }
                    })
                    .collect();
                let mut affected = BTreeSet::new();
                for client_id in client_ids {
                    let old_session = self
                        .clients
                        .get(&client_id)
                        .and_then(|client| client.attachment.as_ref())
                        .map(|attachment| attachment.session);
                    if let Some(client) = self.clients.get_mut(&client_id)
                        && let Some(attachment) = &mut client.attachment
                    {
                        attachment.session = target_id;
                    }
                    let (_old, effects) = self.engine.move_client_record(client_id, target_id);
                    self.execute_effects(effects);
                    if let Some(old) = old_session {
                        affected.insert(old);
                    }
                    affected.insert(target_id);
                }
                for session in affected {
                    self.apply_session_client_size(session);
                    self.mark_dirty(session);
                }
                RpcResult::Ok(ResponseData::Ok)
            }
            Request::SessionRename { target, name } => {
                let result = self.engine.session_rename(target.as_deref(), &name);
                self.finish(result)
            }
            Request::SessionClose { targets } => {
                let result = self.engine.session_close(targets);
                let response = self.finish(result);
                self.close_dangling_clients();
                response
            }
            Request::SessionExport { target, scrollback } => {
                let result = self.engine.session_export(target.as_deref(), scrollback);
                self.finish_without_dirty(result)
            }
            Request::SessionImport { data, name } => {
                let result = self.engine.session_import(&data, name);
                self.finish(result)
            }
            Request::SessionGroupAdd { group, targets } => {
                let result = self.engine.session_group_add(&group, targets);
                self.finish(result)
            }
            Request::SessionGroupRemove { group, targets } => {
                let result = self.engine.session_group_remove(&group, targets);
                self.finish(result)
            }
            Request::SessionGroupList => {
                let result = self.engine.session_group_list();
                self.finish_without_dirty(result)
            }
            Request::SessionGroupDelete { group } => {
                let result = self.engine.session_group_delete(&group);
                self.finish(result)
            }
            Request::WindowNew {
                target,
                name,
                cwd,
                command,
                index,
                no_focus,
            } => {
                let result =
                    self.engine
                        .window_new(target.as_deref(), name, cwd, command, index, no_focus);
                self.finish(result)
            }
            Request::WindowList { target } => {
                let result = self.engine.window_list(target.as_deref());
                self.finish_without_dirty(result)
            }
            Request::WindowSelect { session, selection } => {
                let result = self.engine.window_select(session.as_deref(), &selection);
                self.finish(result)
            }
            Request::WindowRename { target, name } => {
                let result = self.engine.window_rename(target.as_deref(), &name);
                self.finish(result)
            }
            Request::WindowClose { target, targets } => {
                let result = self.engine.window_close(target.as_deref(), targets);
                let response = self.finish(result);
                self.close_dangling_clients();
                response
            }
            Request::WindowReorder {
                target,
                index,
                before,
                after,
            } => {
                let result = self
                    .engine
                    .window_reorder(target.as_deref(), index, before, after);
                self.finish(result)
            }
            Request::WindowShift { target, offset } => {
                let result = self.engine.window_shift(target.as_deref(), offset);
                self.finish(result)
            }
            Request::WindowMove {
                target,
                to_session,
                index,
            } => {
                let result = self
                    .engine
                    .window_move(target.as_deref(), &to_session, index);
                let response = self.finish(result);
                self.close_dangling_clients();
                response
            }
            Request::PaneSplit {
                target,
                direction,
                size,
                cwd,
                command,
                no_focus,
            } => {
                let result = self.engine.pane_split(
                    target.as_deref(),
                    direction,
                    size,
                    cwd,
                    command,
                    no_focus,
                );
                self.finish(result)
            }
            Request::PaneClose { target, targets } => {
                let result = self.engine.pane_close(target.as_deref(), targets);
                let response = self.finish(result);
                self.close_dangling_clients();
                response
            }
            Request::PaneFocus { target, direction } => {
                let result = self.engine.pane_focus(target.as_deref(), direction);
                self.finish(result)
            }
            Request::PaneSwap { target, with } => {
                let result = self.engine.pane_swap(target.as_deref(), &with);
                self.finish(result)
            }
            Request::PaneMove {
                target,
                to_window,
                index,
                before,
                after,
            } => {
                let result =
                    self.engine
                        .pane_move(target.as_deref(), &to_window, index, before, after);
                let response = self.finish(result);
                self.close_dangling_clients();
                response
            }
            Request::PaneZoom { target, mode } => {
                let result = self.engine.pane_zoom(target.as_deref(), mode);
                self.finish(result)
            }
            Request::PaneResize {
                target,
                grow,
                direction,
                amount,
            } => {
                let result = self
                    .engine
                    .pane_resize(target.as_deref(), grow, direction, amount);
                self.finish(result)
            }
            Request::PaneList { target, all } => {
                let result = self.engine.pane_list(target.as_deref(), all);
                self.finish_without_dirty(result)
            }
            Request::PaneCapture {
                target,
                scrollback,
                lines,
            } => {
                let result = self
                    .engine
                    .pane_capture(target.as_deref(), scrollback, lines);
                self.finish_without_dirty(result)
            }
            Request::PaneHistory { target } => {
                let result = self.engine.pane_history(target.as_deref());
                self.finish_without_dirty(result)
            }
            Request::PaneSend { target, data } => {
                let result = self.engine.pane_send(target.as_deref(), data);
                self.finish(result)
            }
            Request::PaneHide { target } => {
                let result = self.engine.pane_set_hidden(target.as_deref(), true);
                self.finish(result)
            }
            Request::PaneShow { target } => {
                let result = self.engine.pane_set_hidden(target.as_deref(), false);
                self.finish(result)
            }
            Request::PaneMark { target } => {
                let result = self.engine.pane_mark(target.as_deref());
                self.finish(result)
            }
            Request::PaneSelect { target } => {
                let result = self.engine.pane_select(target.as_deref());
                self.finish(result)
            }
            Request::ManagerState => RpcResult::Ok(self.engine.manager_state()),
            Request::BufferList => {
                let result = self.engine.buffer_list();
                self.finish_without_dirty(result)
            }
            Request::BufferShow { name } => {
                let result = self.engine.buffer_show(&name);
                self.finish_without_dirty(result)
            }
            Request::BufferSet { name, data } => {
                let result = self.engine.buffer_set(&name, data);
                self.finish(result)
            }
            Request::BufferPaste {
                name,
                target,
                enter,
            } => {
                let result = self.engine.buffer_paste(&name, target.as_deref(), enter);
                self.finish(result)
            }
            Request::BufferDelete { names } => {
                let result = self.engine.buffer_delete(names);
                self.finish(result)
            }
            Request::HookList => {
                let result = self.engine.hook_list();
                self.finish_without_dirty(result)
            }
            Request::HookAdd { event, run } => {
                let result = self.engine.hook_add(&event, &run);
                self.finish(result)
            }
            Request::HookRemove { id } => {
                let result = self.engine.hook_remove(&id);
                self.finish(result)
            }
            Request::HookTest { event } => self.handle_hook_test(&event).await,
            Request::ReloadConfig => match config::load(self.config_override.as_deref()) {
                Ok((config, path)) => {
                    let (response, effects) = self.engine.reload_config(config, &path);
                    self.execute_effects(effects);
                    self.config_path = path;
                    self.mark_all_attached_dirty();
                    RpcResult::Ok(response)
                }
                Err(err) => RpcResult::Error(RpcError::new("config_error", err.to_string())),
            },
            Request::ServerStop => {
                self.shutdown = true;
                for client in self.clients.values() {
                    let _ = client.tx.send(ServerMessage::Closed {
                        reason: "server stopping".to_owned(),
                    });
                }
                RpcResult::Ok(ResponseData::Stopping)
            }
            Request::ClientInput { data } => {
                let Some(attachment) = self
                    .clients
                    .get(&conn_id)
                    .and_then(|client| client.attachment.as_ref())
                else {
                    return RpcResult::Error(RpcError::new(
                        "not_attached",
                        "client is not attached to a session",
                    ));
                };
                let Some(pane_id) = self.engine.active_pane_for_session(attachment.session) else {
                    return RpcResult::Ok(ResponseData::Ok);
                };
                self.execute_effects(vec![Effect::WritePane { pane_id, data }]);
                RpcResult::Ok(ResponseData::Ok)
            }
            Request::ClientResize { cols, rows } => {
                let Some(client) = self.clients.get_mut(&conn_id) else {
                    return RpcResult::Error(RpcError::new("not_connected", "unknown client"));
                };
                let Some(attachment) = &mut client.attachment else {
                    return RpcResult::Error(RpcError::new(
                        "not_attached",
                        "client is not attached to a session",
                    ));
                };
                attachment.cols = cols.max(1);
                attachment.rows = rows.max(1);
                let session = attachment.session;
                self.apply_session_client_size(session);
                self.mark_dirty(session);
                RpcResult::Ok(ResponseData::Ok)
            }
            Request::ClientDetach => {
                let session = self
                    .clients
                    .get_mut(&conn_id)
                    .and_then(|client| client.attachment.take())
                    .map(|attachment| attachment.session);
                if let Some(session) = session {
                    let (_old, effects) = self.engine.detach_client_record(conn_id);
                    self.execute_effects(effects);
                    self.apply_session_client_size(session);
                    self.mark_dirty(session);
                }
                RpcResult::Ok(ResponseData::Ok)
            }
        }
    }

    fn handle_attach(
        &mut self,
        conn_id: u64,
        target: Option<String>,
        cols: u16,
        rows: u16,
    ) -> RpcResult {
        let session_id = match self.engine.resolve_session_id(target.as_deref()) {
            Ok(id) => id,
            Err(err) => return RpcResult::Error(err.into_rpc()),
        };
        let mut old_session = None;
        if let Some(previous) = self
            .clients
            .get_mut(&conn_id)
            .and_then(|client| client.attachment.take())
        {
            old_session = Some(previous.session);
            let (_old, effects) = self.engine.detach_client_record(conn_id);
            self.execute_effects(effects);
        }
        if let Some(client) = self.clients.get_mut(&conn_id) {
            client.attachment = Some(ClientAttachment {
                session: session_id,
                cols: cols.max(1),
                rows: rows.max(1),
            });
        } else {
            return RpcResult::Error(RpcError::new(
                "not_connected",
                "connection closed before attach",
            ));
        }
        let effects = self.engine.attach_client_record(conn_id, session_id);
        self.execute_effects(effects);
        if let Some(old) = old_session {
            self.apply_session_client_size(old);
            self.mark_dirty(old);
        }
        self.apply_session_client_size(session_id);
        self.mark_dirty(session_id);
        let session_name = self
            .engine
            .session_name(session_id)
            .unwrap_or_else(|| session_id.to_string());
        RpcResult::Ok(ResponseData::Attached {
            client_id: conn_id,
            session: session_name,
        })
    }

    async fn handle_hook_test(&mut self, event: &str) -> RpcResult {
        let hooks = self.engine.hook_commands_for_test(event);
        let shell = self.engine.config().shell.clone();
        let mut results = Vec::new();
        for hook in hooks {
            let mut command = TokioCommand::new(&shell);
            command
                .arg("-lc")
                .arg(&hook.run)
                .env("LUGTERM_EVENT", event)
                .stdin(std::process::Stdio::null());
            match tokio::time::timeout(HOOK_TIMEOUT, command.output()).await {
                Ok(Ok(output)) => {
                    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
                    let err = String::from_utf8_lossy(&output.stderr);
                    if !err.is_empty() {
                        if !text.is_empty() {
                            text.push('\n');
                        }
                        text.push_str(&err);
                    }
                    results.push(HookTestResult {
                        id: hook.id,
                        run: hook.run,
                        exit_code: output.status.code(),
                        output: text.trim().to_owned(),
                    });
                }
                Ok(Err(err)) => results.push(HookTestResult {
                    id: hook.id,
                    run: hook.run,
                    exit_code: None,
                    output: format!("failed to spawn: {err}"),
                }),
                Err(_) => results.push(HookTestResult {
                    id: hook.id,
                    run: hook.run,
                    exit_code: None,
                    output: "timed out".to_owned(),
                }),
            }
        }
        RpcResult::Ok(ResponseData::HookTest { results })
    }

    fn shutdown_now(&mut self) {
        let names = self.engine.session_names();
        if !names.is_empty()
            && let Ok((_, effects)) = self.engine.session_close(names)
        {
            self.execute_effects(effects);
        }
        let panes: Vec<PaneId> = self.ptys.keys().copied().collect();
        for pane in panes {
            if let Some(mut handle) = self.ptys.remove(&pane) {
                handle.kill();
            }
        }
        for client in self.clients.values() {
            let _ = client.tx.send(ServerMessage::Closed {
                reason: "server stopped".to_owned(),
            });
        }
    }
}

async fn connection_loop(
    stream: UnixStream,
    conn_id: u64,
    ev_tx: mpsc::UnboundedSender<ServerEvent>,
) {
    let (mut reader, mut writer) = stream.into_split();

    let hello = tokio::time::timeout(
        HANDSHAKE_TIMEOUT,
        ipc::read_frame::<_, ClientMessage>(&mut reader),
    )
    .await;
    let version = match hello {
        Ok(Ok(Some(ClientMessage::Hello { version }))) => version,
        _ => {
            let _ = ipc::write_frame(
                &mut writer,
                &ServerMessage::Reject {
                    reason: "expected hello handshake".to_owned(),
                },
            )
            .await;
            return;
        }
    };
    if version != PROTOCOL_VERSION {
        let _ = ipc::write_frame(
            &mut writer,
            &ServerMessage::Reject {
                reason: format!(
                    "protocol version {version} is not supported (server protocol {PROTOCOL_VERSION})"
                ),
            },
        )
        .await;
        return;
    }
    if ipc::write_frame(
        &mut writer,
        &ServerMessage::Welcome {
            version: PROTOCOL_VERSION,
        },
    )
    .await
    .is_err()
    {
        return;
    }

    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<ServerMessage>();
    if ev_tx
        .send(ServerEvent::Connect {
            conn_id,
            tx: out_tx.clone(),
        })
        .is_err()
    {
        return;
    }

    // Read frames on a dedicated task: `read_frame` is not cancellation-safe,
    // and selecting it directly against outgoing snapshot pushes could drop a
    // partially-read request frame and desynchronize the connection under rapid
    // input with concurrent snapshot updates.
    let (in_tx, mut in_rx) = mpsc::unbounded_channel::<Result<Option<ClientMessage>, String>>();
    let reader_task = tokio::spawn(async move {
        loop {
            let frame = ipc::read_frame::<_, ClientMessage>(&mut reader).await;
            let terminal = !matches!(frame, Ok(Some(_)));
            let message = frame.map_err(|err| err.to_string());
            if in_tx.send(message).is_err() {
                break;
            }
            if terminal {
                break;
            }
        }
    });

    loop {
        tokio::select! {
            frame = in_rx.recv() => {
                match frame {
                    Some(Ok(Some(ClientMessage::Request { id, request }))) => {
                        let (reply_tx, reply_rx) = oneshot::channel();
                        if ev_tx
                            .send(ServerEvent::Request {
                                conn_id,
                                request,
                                reply: reply_tx,
                            })
                            .is_err()
                        {
                            break;
                        }
                        let Ok(result) = reply_rx.await else {
                            break;
                        };
                        let stopping = matches!(&result, RpcResult::Ok(ResponseData::Stopping));
                        if ipc::write_frame(&mut writer, &ServerMessage::Response { id, result })
                            .await
                            .is_err()
                        {
                            break;
                        }
                        if stopping {
                            break;
                        }
                    }
                    Some(Ok(Some(ClientMessage::Hello { .. }))) => continue,
                    Some(Ok(None)) | Some(Err(_)) | None => break,
                }
            }
            Some(push) = out_rx.recv() => {
                let closed = matches!(push, ServerMessage::Closed { .. });
                if ipc::write_frame(&mut writer, &push).await.is_err() {
                    break;
                }
                if closed {
                    break;
                }
            }
        }
    }
    reader_task.abort();
    let _ = ev_tx.send(ServerEvent::Disconnect { conn_id });
}

/// Runs the server until stopped, a shutdown request arrives, or SIGINT.
pub async fn run_server(
    socket_path: PathBuf,
    config_override: Option<PathBuf>,
) -> Result<(), RuntimeError> {
    let (config, config_path) = config::load(config_override.as_deref())?;
    let paths = LugtermPaths::resolve().map_err(|err| RuntimeError::Config(err.to_string()))?;
    let state_dir = paths.state_dir().to_path_buf();
    let _ = std::fs::create_dir_all(&state_dir);
    if let Some(parent) = socket_path.parent() {
        let _ = std::fs::create_dir_all(parent);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if parent == paths.runtime_dir() || parent.ends_with("lugterm") {
                let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
            }
        }
    }
    if socket_path.exists() {
        match std::os::unix::net::UnixStream::connect(&socket_path) {
            Ok(_) => {
                return Err(RuntimeError::Unavailable(format!(
                    "server is already running at {}",
                    socket_path.display()
                )));
            }
            Err(_) => {
                let _ = std::fs::remove_file(&socket_path);
            }
        }
    }
    let listener = UnixListener::bind(&socket_path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600));
    }

    let engine = Engine::new(config, Some(&state_dir));
    let (pty_tx, mut pty_rx) = mpsc::unbounded_channel::<PtyEvent>();
    let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<ServerEvent>();
    let mut state = ServerState {
        engine,
        ptys: HashMap::new(),
        clients: HashMap::new(),
        pty_tx,
        dirty_sessions: BTreeSet::new(),
        socket_path: socket_path.clone(),
        config_path,
        config_override,
        started: Instant::now(),
        shutdown: false,
    };
    tracing::info!(socket = %socket_path.display(), "lugterm server listening");

    let mut ticker = tokio::time::interval(Duration::from_millis(SNAPSHOT_INTERVAL_MS));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut next_conn_id = 1u64;
    loop {
        tokio::select! {
            accept = listener.accept() => {
                match accept {
                    Ok((stream, _)) => {
                        let conn_id = next_conn_id;
                        next_conn_id += 1;
                        let tx = ev_tx.clone();
                        tokio::spawn(connection_loop(stream, conn_id, tx));
                    }
                    Err(err) => {
                        tracing::warn!(%err, "failed to accept connection");
                    }
                }
            }
            Some(event) = ev_rx.recv() => {
                state.handle_event(event).await;
                if state.shutdown {
                    break;
                }
            }
            Some(event) = pty_rx.recv() => {
                state.handle_pty_event(event);
            }
            _ = ticker.tick() => {
                state.flush_updates();
            }
            _ = tokio::signal::ctrl_c() => {
                state.shutdown = true;
                break;
            }
        }
    }

    // Allow the Stopping response and Closed pushes to flush.
    tokio::time::sleep(Duration::from_millis(50)).await;
    state.shutdown_now();
    let _ = std::fs::remove_file(&socket_path);
    tracing::info!("lugterm server stopped");
    Ok(())
}

/// Resolves the socket path for a CLI invocation.
pub fn resolve_socket_path(override_path: Option<&Path>) -> Result<PathBuf, RuntimeError> {
    let mut paths = LugtermPaths::resolve().map_err(|err| RuntimeError::Config(err.to_string()))?;
    if let Some(path) = override_path {
        paths.override_socket(path);
    }
    Ok(paths.socket_path().to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_socket_path_prefers_override() {
        let path = resolve_socket_path(Some(Path::new("/tmp/lugterm-test.sock"))).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/lugterm-test.sock"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn concurrent_push_frames_do_not_drop_request_frames() {
        let (server_stream, client_stream) = UnixStream::pair().unwrap();
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<ServerEvent>();
        let server_task = tokio::spawn(connection_loop(server_stream, 7, ev_tx));
        let (mut client_reader, mut client_writer) = client_stream.into_split();

        ipc::write_frame(
            &mut client_writer,
            &ClientMessage::Hello {
                version: PROTOCOL_VERSION,
            },
        )
        .await
        .unwrap();
        let welcome = tokio::time::timeout(
            Duration::from_secs(5),
            ipc::read_frame::<_, ServerMessage>(&mut client_reader),
        )
        .await
        .unwrap()
        .unwrap()
        .unwrap();
        assert!(matches!(
            welcome,
            ServerMessage::Welcome { version } if version == PROTOCOL_VERSION
        ));

        // Server actor: reply to every request while also pushing unsolicited
        // frames onto the client connection, exercising the concurrent
        // read/write path that previously cancelled in-flight read_frame calls.
        let actor = tokio::spawn(async move {
            let mut push_tx = None;
            while let Some(event) = ev_rx.recv().await {
                match event {
                    ServerEvent::Connect { tx, .. } => push_tx = Some(tx),
                    ServerEvent::Request { reply, .. } => {
                        if let Some(tx) = &push_tx {
                            for _ in 0..6 {
                                let _ = tx.send(ServerMessage::Welcome {
                                    version: PROTOCOL_VERSION,
                                });
                            }
                        }
                        let _ = reply.send(RpcResult::Ok(ResponseData::Pong {
                            version: PROTOCOL_VERSION,
                        }));
                    }
                    ServerEvent::Disconnect { .. } => break,
                }
            }
        });

        const REQUESTS: u64 = 120;
        let writer = tokio::spawn(async move {
            for id in 1..=REQUESTS {
                ipc::write_frame(
                    &mut client_writer,
                    &ClientMessage::Request {
                        id,
                        request: Request::Ping,
                    },
                )
                .await
                .unwrap();
                tokio::task::yield_now().await;
            }
            client_writer
        });

        let mut responses = BTreeSet::new();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while responses.len() < REQUESTS as usize {
            let frame = tokio::time::timeout_at(
                deadline,
                ipc::read_frame::<_, ServerMessage>(&mut client_reader),
            )
            .await
            .expect("timed out waiting for responses")
            .expect("connection stayed alive")
            .expect("frame present");
            if let ServerMessage::Response { id, result } = frame {
                assert!(matches!(
                    result,
                    RpcResult::Ok(ResponseData::Pong { version })
                        if version == PROTOCOL_VERSION
                ));
                assert!(responses.insert(id), "duplicate response id {id}");
            }
        }
        assert_eq!(responses.len(), REQUESTS as usize);
        writer.await.unwrap();
        server_task.abort();
        actor.abort();
    }
}
