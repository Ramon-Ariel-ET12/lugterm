//! Isolated tmux host used as an external terminal harness for TUI tests.
//!
//! tmux is only a black-box terminal driver here: it starts a Lugterm attach
//! client in a detached isolated server, delivers real bytes with
//! `send-keys`, and captures the rendered terminal grid with `capture-pane`.
//! Production Lugterm never invokes tmux, and the user's tmux configuration and
//! servers are never touched.
#![allow(dead_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::common::{TestEnv, binary_path};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub fn tmux_available() -> bool {
    Command::new("tmux")
        .arg("-V")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

pub struct TmuxHost {
    name: String,
    tmpdir: PathBuf,
}

impl TmuxHost {
    pub fn new(label: &str) -> Option<Self> {
        if !tmux_available() {
            eprintln!("tmux is not available; skipping tmux TUI harness test");
            return None;
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let name = format!("lugterm-tui-{label}-{}-{id}", std::process::id());
        let tmpdir = std::env::temp_dir().join(format!(
            "lugterm-tui-tmux-{label}-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmpdir);
        fs::create_dir_all(&tmpdir).expect("create tmux tmpdir");
        Some(Self { name, tmpdir })
    }

    fn base_command(&self) -> Command {
        let mut command = Command::new("tmux");
        command
            .env_clear()
            .env("HOME", &self.tmpdir)
            .env("PATH", "/usr/bin:/bin:/usr/local/bin")
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("LANG", "C.UTF-8")
            .env("TMUX_TMPDIR", &self.tmpdir)
            .arg("-L")
            .arg(&self.name)
            .arg("-f")
            .arg("/dev/null");
        command
    }

    pub fn run<I, S>(&self, args: I) -> Output
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = self.base_command();
        command.args(args);
        command.output().expect("run isolated tmux")
    }

    pub fn ok<I, S>(&self, args: I) -> String
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "tmux command failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }
}

/// Cursor state reported by the tmux host terminal for the attach client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalCursor {
    pub x: u16,
    pub y: u16,
    pub visible: bool,
}

impl Drop for TmuxHost {
    fn drop(&mut self) {
        let _ = self.run(["kill-server"]);
        let _ = fs::remove_dir_all(&self.tmpdir);
    }
}

/// A detached tmux session hosting a Lugterm attach client.
pub struct TmuxTui {
    host: TmuxHost,
    session: String,
    cols: u16,
    rows: u16,
}

impl TmuxTui {
    pub fn spawn(
        env: &TestEnv,
        session: &str,
        cols: u16,
        rows: u16,
        config: Option<&Path>,
    ) -> Option<Self> {
        let host = TmuxHost::new("pty")?;
        let tmux_session = "host".to_owned();
        let launcher = env.root.join("attach-launcher.sh");
        let config_arg = config
            .map(|path| format!("--config {} ", quote(path.to_str().unwrap())))
            .unwrap_or_default();
        let script = format!(
            "#!/bin/sh\nexport HOME={}\nexport SHELL=/bin/sh\nexport TERM=xterm-256color\nexport COLORTERM=truecolor\nexport LANG=C.UTF-8\nexport PATH=/usr/bin:/bin:/usr/local/bin\nexport XDG_CONFIG_HOME={}\nexport XDG_DATA_HOME={}\nexport XDG_STATE_HOME={}\nexport XDG_CACHE_HOME={}\nexport XDG_RUNTIME_DIR={}\nexport LUGTERM_SOCKET={}\n{} --socket {} {} \"$@\"\nrc=$?\nprintf '\\n[lugterm exited %s]\\n' \"$rc\"\nsleep 30\n",
            quote(env.root.to_str().unwrap()),
            quote(env.root.join("config").to_str().unwrap()),
            quote(env.root.join("data").to_str().unwrap()),
            quote(env.root.join("state").to_str().unwrap()),
            quote(env.root.join("cache").to_str().unwrap()),
            quote(env.root.join("run").to_str().unwrap()),
            quote(env.socket.to_str().unwrap()),
            quote(&binary_path()),
            quote(env.socket.to_str().unwrap()),
            config_arg,
        );
        fs::write(&launcher, script).expect("write attach launcher");
        let mut permissions = fs::metadata(&launcher)
            .expect("launcher metadata")
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&launcher, permissions).expect("chmod launcher");

        let output = host.run([
            "new-session".to_owned(),
            "-d".to_owned(),
            "-s".to_owned(),
            tmux_session.clone(),
            "-x".to_owned(),
            cols.to_string(),
            "-y".to_owned(),
            rows.to_string(),
            launcher.to_str().unwrap().to_owned(),
            "attach".to_owned(),
            session.to_owned(),
        ]);
        assert!(
            output.status.success(),
            "tmux new-session failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Some(Self {
            host,
            session: tmux_session,
            cols,
            rows,
        })
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    pub fn send_text(&self, text: &str) {
        // tmux parses `;` as a command separator even after `-l`; escaping it
        // in the argv token makes tmux deliver the literal character.
        let escaped = text.replace(';', "\\;");
        self.host
            .ok(["send-keys", "-t", &self.session, "-l", escaped.as_str()]);
    }

    pub fn send_key(&self, key: &str) {
        self.host.ok(["send-keys", "-t", &self.session, key]);
    }

    pub fn send_keys(&self, keys: &[&str]) {
        let mut args = vec!["send-keys", "-t", &self.session];
        args.extend_from_slice(keys);
        self.host.ok(args);
    }

    /// Sends the Alt+Space leader followed by a literal action key.
    pub fn leader(&self, key: &str) {
        self.send_text("\x1b ");
        self.send_text(key);
    }

    /// Sends only the Alt+Space leader and leaves leader state pending.
    pub fn begin_leader(&self) {
        self.send_text("\x1b ");
    }

    pub fn capture(&self) -> String {
        self.host.ok(["capture-pane", "-p", "-t", &self.session])
    }

    /// Captures the terminal grid including SGR style sequences.
    pub fn capture_ansi(&self) -> String {
        self.host
            .ok(["capture-pane", "-p", "-e", "-t", &self.session])
    }

    /// Returns the host terminal's visible cursor state (0-based x/y + flag).
    pub fn cursor_state(&self) -> Option<TerminalCursor> {
        let raw = self.host.ok([
            "display-message",
            "-p",
            "-t",
            &self.session,
            "#{cursor_x},#{cursor_y},#{cursor_flag}",
        ]);
        let mut parts = raw.trim().split(',');
        let x = parts.next()?.parse::<u16>().ok()?;
        let y = parts.next()?.parse::<u16>().ok()?;
        let flag = parts.next()?.parse::<u8>().ok()?;
        Some(TerminalCursor {
            x,
            y,
            visible: flag != 0,
        })
    }

    pub fn wait_cursor(
        &self,
        timeout: Duration,
        mut predicate: impl FnMut(TerminalCursor) -> bool,
    ) -> Option<TerminalCursor> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(cursor) = self.cursor_state()
                && predicate(cursor)
            {
                return Some(cursor);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    pub fn wait_screen(&self, needle: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.capture().contains(needle) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    pub fn wait_screen_absent(&self, needle: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if !self.capture().contains(needle) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    pub fn wait_until(&self, timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if condition() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let output = self.host.run([
            "resize-window".to_owned(),
            "-t".to_owned(),
            self.session.clone(),
            "-x".to_owned(),
            cols.to_string(),
            "-y".to_owned(),
            rows.to_string(),
        ]);
        assert!(
            output.status.success(),
            "tmux resize-window failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        self.cols = cols;
        self.rows = rows;
    }

    pub fn status_text(&self) -> String {
        self.capture()
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .trim_end()
            .to_owned()
    }
}
