//! PTY allocation, process spawning, and reader threads.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use tokio::sync::mpsc::UnboundedSender;

use lugterm_sdk::PaneId;

/// Event emitted from a PTY thread to the server event loop.
#[derive(Debug)]
pub enum PtyEvent {
    /// Output bytes read from the PTY.
    Output {
        /// Pane that produced output.
        pane_id: PaneId,
        /// Raw output bytes.
        data: Vec<u8>,
    },
    /// Child process exited or PTY closed.
    Exited {
        /// Pane whose process exited.
        pane_id: PaneId,
    },
}

/// Live PTY handle managed by the server.
pub struct PtyHandle {
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    process_group: Option<i32>,
    /// Process id of the child when available.
    pub pid: Option<u32>,
}

impl PtyHandle {
    /// Writes bytes to the PTY.
    pub fn write(&self, data: &[u8]) {
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writer.write_all(data);
            let _ = writer.flush();
        }
    }

    /// Resizes the PTY.
    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.master.resize(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        });
    }

    /// Terminates the child process and its process group.
    pub fn kill(&mut self) {
        #[cfg(unix)]
        if let Some(pgid) = self.process_group {
            let pid = nix::unistd::Pid::from_raw(pgid);
            let _ = nix::sys::signal::killpg(pid, nix::sys::signal::Signal::SIGTERM);
        }
        let _ = self.killer.kill();
        #[cfg(unix)]
        if let Some(pgid) = self.process_group {
            let pid = nix::unistd::Pid::from_raw(pgid);
            let _ = nix::sys::signal::killpg(pid, nix::sys::signal::Signal::SIGKILL);
        }
    }
}

/// Spawns a shell or command inside a new PTY.
#[allow(clippy::too_many_arguments)]
pub fn spawn_pane(
    pane_id: PaneId,
    shell: &str,
    cwd: Option<&Path>,
    command: Option<&str>,
    cols: u16,
    rows: u16,
    env: &[(String, String)],
    events: UnboundedSender<PtyEvent>,
) -> Result<PtyHandle, String> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|err| format!("cannot allocate PTY: {err}"))?;

    let mut builder = CommandBuilder::new(shell);
    if let Some(command) = command {
        builder.arg("-lc");
        builder.arg(command);
    }
    builder.env("TERM", "xterm-256color");
    builder.env("COLORTERM", "truecolor");
    for (key, value) in env {
        builder.env(key, value);
    }
    if let Some(cwd) = cwd {
        builder.cwd(PathBuf::from(cwd));
    }

    let mut child = pair
        .slave
        .spawn_command(builder)
        .map_err(|err| format!("cannot spawn '{shell}': {err}"))?;
    drop(pair.slave);

    let master = pair.master;
    let reader = master
        .try_clone_reader()
        .map_err(|err| format!("cannot clone PTY reader: {err}"))?;
    let writer = master
        .take_writer()
        .map_err(|err| format!("cannot take PTY writer: {err}"))?;
    let killer = child.clone_killer();
    let pid = child.process_id();
    #[cfg(unix)]
    let process_group = master
        .process_group_leader()
        .or_else(|| pid.map(|pid| pid as i32));
    #[cfg(not(unix))]
    let process_group = None;

    let output_events = events.clone();
    let _ = thread::Builder::new()
        .name(format!("lugterm-pty-read-{pane_id}"))
        .spawn(move || {
            let mut reader = reader;
            let mut buffer = [0u8; 8192];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        if output_events
                            .send(PtyEvent::Output {
                                pane_id,
                                data: buffer[..count].to_vec(),
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });

    let exit_events = events;
    let _ = thread::Builder::new()
        .name(format!("lugterm-pty-wait-{pane_id}"))
        .spawn(move || {
            let _ = child.wait();
            let _ = exit_events.send(PtyEvent::Exited { pane_id });
        });

    Ok(PtyHandle {
        master,
        writer: Arc::new(Mutex::new(writer)),
        killer,
        process_group,
        pid,
    })
}
