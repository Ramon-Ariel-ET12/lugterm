//! Interactive attach client: renders pane snapshots and forwards input.

use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use crossterm::cursor::{Hide, Show};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::queue;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use tokio::sync::mpsc;

use crate::client::{self, ConnectionOptions};
use crate::config::LeaderKey;
use crate::error::LugtermError;
use crate::ipc;
use crate::layout::{Direction, FocusDirection};
use crate::protocol::{ClientMessage, Request, ResponseData, RpcResult, ServerMessage, Snapshot};

const READ_TIMEOUT: Duration = Duration::from_secs(5);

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

/// Attaches to a Lugterm session interactively.
pub async fn attach(
    socket_override: Option<&Path>,
    config_override: Option<&Path>,
    target: Option<String>,
) -> Result<u8, LugtermError> {
    let options = ConnectionOptions::new(socket_override, config_override, true)?;
    let mut stream = client::connect(&options).await?;
    let (cols, rows) = crossterm::terminal::size()?;
    let attach_request = Request::SessionAttach {
        target,
        cols,
        rows,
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
    let attached_session;
    loop {
        let message = tokio::time::timeout(
            READ_TIMEOUT,
            ipc::read_frame::<_, ServerMessage>(&mut stream),
        )
        .await
        .map_err(|_| LugtermError::Unavailable("attach request timed out".to_owned()))??;
        match message {
            Some(ServerMessage::Response {
                id: 1,
                result: RpcResult::Ok(ResponseData::Attached { session, .. }),
            }) => {
                attached_session = session;
                break;
            }
            Some(ServerMessage::Response {
                id: 1,
                result: RpcResult::Error(err),
            }) => return Err(client::map_rpc_error(err)),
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
                        Err(_) => break,
                    },
                    Ok(false) => continue,
                    Err(_) => break,
                }
            }
        });

    let mut next_id = 2u64;
    let mut snapshot = initial_snapshot;
    let mut terminal_cols = cols;
    let mut terminal_rows = rows;
    let mut prefix_pending = false;
    let mut should_detach = false;

    if let Some(current) = &snapshot {
        render(current, terminal_cols, terminal_rows)?;
    } else {
        let mut stdout = io::stdout();
        queue!(
            stdout,
            crossterm::terminal::Clear(crossterm::terminal::ClearType::All)
        )?;
        stdout.flush()?;
    }

    loop {
        tokio::select! {
            frame = tokio::time::timeout(READ_TIMEOUT, ipc::read_frame::<_, ServerMessage>(&mut reader)) => {
                match frame {
                    Ok(Ok(Some(ServerMessage::Update { snapshot: next }))) => {
                        render(&next, terminal_cols, terminal_rows)?;
                        snapshot = Some(next);
                    }
                    Ok(Ok(Some(ServerMessage::Response { .. }))) => {}
                    Ok(Ok(Some(ServerMessage::Closed { reason }))) => {
                        tracing::debug!(%reason, "detached by server");
                        break;
                    }
                    Ok(Ok(Some(_))) => {}
                    Ok(Ok(None)) => break,
                    Ok(Err(_)) => break,
                    Err(_) => continue,
                }
            }
            Some(event) = event_rx.recv() => {
                match event {
                    Event::Resize(cols, rows) => {
                        terminal_cols = cols;
                        terminal_rows = rows;
                        send_request(
                            &mut writer,
                            &mut next_id,
                            Request::ClientResize { cols, rows },
                        )
                        .await?;
                        if let Some(current) = &snapshot {
                            render(current, terminal_cols, terminal_rows)?;
                        }
                    }
                    Event::Key(key) => {
                        if key.kind == KeyEventKind::Release {
                            continue;
                        }
                        let leader = snapshot
                            .as_ref()
                            .and_then(|snap| LeaderKey::parse(&snap.leader))
                            .unwrap_or(LeaderKey { ctrl: true, alt: false, ch: 'b' });
                        if !prefix_pending && leader_matches(leader, &key) {
                            prefix_pending = true;
                            continue;
                        }
                        if prefix_pending {
                            prefix_pending = false;
                            if let Some(action) = prefix_action(&key, &attached_session) {
                                match action {
                                    AttachAction::Detach => {
                                        send_request(&mut writer, &mut next_id, Request::ClientDetach).await?;
                                        should_detach = true;
                                    }
                                    AttachAction::Request(request) => {
                                        send_request(&mut writer, &mut next_id, request).await?;
                                    }
                                }
                                if should_detach {
                                    break;
                                }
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
                        if !bytes.is_empty() {
                            send_request(
                                &mut writer,
                                &mut next_id,
                                Request::ClientInput { data: bytes },
                            )
                            .await?;
                        }
                    }
                    Event::Paste(text) => {
                        send_request(
                            &mut writer,
                            &mut next_id,
                            Request::ClientInput { data: text.into_bytes() },
                        )
                        .await?;
                    }
                    _ => {}
                }
            }
        }
    }
    drop(guard);
    Ok(0)
}

async fn send_request(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    next_id: &mut u64,
    request: Request,
) -> Result<(), LugtermError> {
    let id = *next_id;
    *next_id += 1;
    ipc::write_frame(writer, &ClientMessage::Request { id, request }).await
}

enum AttachAction {
    Detach,
    Request(Request),
}

fn prefix_action(key: &KeyEvent, session: &str) -> Option<AttachAction> {
    let target = Some(session.to_owned());
    match key.code {
        KeyCode::Char('d') => Some(AttachAction::Detach),
        KeyCode::Char('c') => Some(AttachAction::Request(Request::WindowNew {
            target,
            name: None,
            cwd: None,
            command: None,
            index: None,
            no_focus: false,
        })),
        KeyCode::Char('n') => Some(AttachAction::Request(Request::WindowSelect {
            session: Some(session.to_owned()),
            selection: "next".to_owned(),
        })),
        KeyCode::Char('p') => Some(AttachAction::Request(Request::WindowSelect {
            session: Some(session.to_owned()),
            selection: "prev".to_owned(),
        })),
        KeyCode::Char('%') => Some(AttachAction::Request(Request::PaneSplit {
            target,
            direction: Direction::Right,
            size: None,
            cwd: None,
            command: None,
            no_focus: false,
        })),
        KeyCode::Char('"') => Some(AttachAction::Request(Request::PaneSplit {
            target,
            direction: Direction::Down,
            size: None,
            cwd: None,
            command: None,
            no_focus: false,
        })),
        KeyCode::Char('h') | KeyCode::Left => Some(AttachAction::Request(Request::PaneFocus {
            target,
            direction: FocusDirection::Left,
        })),
        KeyCode::Char('j') | KeyCode::Down => Some(AttachAction::Request(Request::PaneFocus {
            target,
            direction: FocusDirection::Down,
        })),
        KeyCode::Char('k') | KeyCode::Up => Some(AttachAction::Request(Request::PaneFocus {
            target,
            direction: FocusDirection::Up,
        })),
        KeyCode::Char('l') | KeyCode::Right => Some(AttachAction::Request(Request::PaneFocus {
            target,
            direction: FocusDirection::Right,
        })),
        KeyCode::Char('o') => Some(AttachAction::Request(Request::PaneFocus {
            target,
            direction: FocusDirection::Next,
        })),
        KeyCode::Char(';') => Some(AttachAction::Request(Request::PaneFocus {
            target,
            direction: FocusDirection::Last,
        })),
        KeyCode::Char('x') => Some(AttachAction::Request(Request::PaneClose {
            target,
            targets: Vec::new(),
        })),
        KeyCode::Char('z') => Some(AttachAction::Request(Request::PaneZoom {
            target,
            mode: None,
        })),
        _ => None,
    }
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

fn render(snapshot: &Snapshot, terminal_cols: u16, terminal_rows: u16) -> Result<(), LugtermError> {
    let mut out = String::new();
    out.push_str("\x1b[?25l\x1b[H\x1b[2J");
    for pane in &snapshot.panes {
        for (row_index, line) in pane.lines.iter().enumerate() {
            if row_index >= pane.height as usize {
                break;
            }
            let y = pane.y.saturating_add(row_index as u16) + 1;
            let x = pane.x + 1;
            out.push_str(&format!("\x1b[{y};{x}H{line}"));
        }
    }
    let status_row = terminal_rows.max(1);
    let window_list = snapshot
        .windows
        .iter()
        .map(|window| {
            if window.active {
                format!("[{}:{}]", window.index, window.name)
            } else {
                format!("{}:{}", window.index, window.name)
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let status = format!(
        " {} | {} | ^b: d detach c window n/p window %/\" split h/j/k/l focus o next x close z zoom",
        snapshot.session, window_list
    );
    let truncated: String = status.chars().take(terminal_cols as usize).collect();
    let padded = format!("{truncated:<width$}", width = terminal_cols as usize);
    out.push_str(&format!("\x1b[{status_row};1H\x1b[7m{padded}\x1b[0m"));
    if let Some(active) = snapshot.panes.iter().find(|pane| pane.active)
        && active.cursor_visible
    {
        let x = active.x + active.cursor_x.min(active.width.saturating_sub(1)) + 1;
        let y = active.y + active.cursor_y.min(active.height.saturating_sub(1)) + 1;
        out.push_str(&format!("\x1b[{y};{x}H\x1b[?25h"));
    }
    let mut stdout = io::stdout().lock();
    stdout.write_all(out.as_bytes())?;
    stdout.flush()?;
    Ok(())
}
