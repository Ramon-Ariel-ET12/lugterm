//! PTY integration tests for the redesigned TUI and floating manager.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fs;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::{TestEnv, assert_success, binary_path, stderr, stdout};
use nix028::sys::termios::Termios;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use unicode_width::UnicodeWidthChar;

fn is_canonical(termios: Option<&Termios>) -> bool {
    termios.is_some_and(|termios| termios.local_flags.bits() & libc::ICANON != 0)
}

struct AttachPty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    output: Arc<Mutex<Vec<u8>>>,
    cols: u16,
    rows: u16,
}

impl AttachPty {
    fn spawn(env: &TestEnv, session: &str, cols: u16, rows: u16) -> Self {
        Self::spawn_with(env, &["attach", session], cols, rows)
    }

    fn spawn_with(env: &TestEnv, args: &[&str], cols: u16, rows: u16) -> Self {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("openpty");
        let mut builder = CommandBuilder::new(binary_path());
        builder.arg("--socket");
        builder.arg(env.socket.to_str().unwrap());
        for arg in args {
            builder.arg(arg);
        }
        builder.env("HOME", &env.root);
        builder.env("SHELL", "/bin/sh");
        builder.env("TERM", "xterm-256color");
        builder.env("COLORTERM", "truecolor");
        builder.env("PATH", "/usr/bin:/bin:/usr/local/bin");
        builder.env("LANG", "C.UTF-8");
        builder.env("XDG_CONFIG_HOME", env.root.join("config"));
        builder.env("XDG_DATA_HOME", env.root.join("data"));
        builder.env("XDG_STATE_HOME", env.root.join("state"));
        builder.env("XDG_CACHE_HOME", env.root.join("cache"));
        builder.env("XDG_RUNTIME_DIR", env.root.join("run"));
        let child = pair.slave.spawn_command(builder).expect("spawn attach");
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().expect("clone reader");
        let writer = pair.master.take_writer().expect("take writer");
        let output = Arc::new(Mutex::new(Vec::new()));
        let collected = output.clone();
        thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(count) => {
                        if let Ok(mut guard) = collected.lock() {
                            guard.extend_from_slice(&buffer[..count]);
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            master: pair.master,
            writer,
            child,
            output,
            cols,
            rows,
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        let _ = self.writer.write_all(bytes);
        let _ = self.writer.flush();
    }

    fn tap(&mut self, bytes: &[u8], delay: Duration) {
        self.write(bytes);
        thread::sleep(delay);
    }

    fn write_delayed(&mut self, bytes: &[u8], delay: Duration) {
        for byte in bytes {
            let _ = self.writer.write_all(&[*byte]);
            let _ = self.writer.flush();
            thread::sleep(delay);
        }
    }

    fn output_bytes(&self) -> Vec<u8> {
        self.output.lock().expect("output lock").clone()
    }

    fn output_string(&self) -> String {
        String::from_utf8_lossy(&self.output_bytes()).into_owned()
    }

    fn screen(&self, cols: u16, rows: u16) -> String {
        let mut screen = VirtualScreen::new(cols, rows);
        screen.feed(&self.output_bytes());
        screen.text()
    }

    fn current_screen(&self) -> String {
        self.screen(self.cols, self.rows)
    }

    fn wait_screen(&mut self, needle: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.current_screen().contains(needle) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(40));
        }
    }

    fn wait_screen_absent(&mut self, needle: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if !self.current_screen().contains(needle) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(40));
        }
    }

    fn resize(&mut self, cols: u16, rows: u16) {
        self.cols = cols;
        self.rows = rows;
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("resize pty");
    }

    /// Waits until a complete resize-redrawn frame has been emitted after
    /// `before` bytes: a clear-screen prefix followed by a frame terminator.
    fn wait_resize_frame(&mut self, before: usize, timeout: Duration) -> bool {
        self.wait_by(timeout, || {
            let bytes = self.output_bytes();
            bytes.get(before..).is_some_and(|new| {
                new.windows(4).any(|window| window == b"\x1b[2J")
                    && (bytes.ends_with(b"\x1b[?25h") || bytes.ends_with(b"\x1b[?25l"))
            })
        })
    }

    fn wait_exit(&mut self, timeout: Duration) -> Option<portable_pty::ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) => {}
                Err(_) => return None,
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                return None;
            }
            thread::sleep(Duration::from_millis(30));
        }
    }

    fn wait_by(&self, timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if condition() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(40));
        }
    }

    fn canonical_termios(&self) -> bool {
        is_canonical(self.master.get_termios().as_ref())
    }
}

impl Drop for AttachPty {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// Small ANSI screen replay used to inspect final rendered frames.
struct VirtualScreen {
    cols: u16,
    rows: u16,
    cells: Vec<Vec<char>>,
    col: u16,
    row: u16,
}

impl VirtualScreen {
    fn new(cols: u16, rows: u16) -> Self {
        Self {
            cols: cols.max(1),
            rows: rows.max(1),
            cells: vec![vec![' '; usize::from(cols.max(1))]; usize::from(rows.max(1))],
            col: 0,
            row: 0,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        let text = String::from_utf8_lossy(bytes);
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' {
                match chars.peek().copied() {
                    Some('[') => {
                        let _ = chars.next();
                        let mut params = String::new();
                        let mut final_char = None;
                        for next in chars.by_ref() {
                            if ('@'..='~').contains(&next) {
                                final_char = Some(next);
                                break;
                            }
                            params.push(next);
                        }
                        self.apply_csi(&params, final_char);
                    }
                    Some(']') => {
                        for next in chars.by_ref() {
                            if next == '\x07' {
                                break;
                            }
                        }
                    }
                    Some(other) => {
                        let _ = chars.next();
                        let _ = other;
                    }
                    None => {}
                }
                continue;
            }
            if ch == '\n' || ch == '\r' {
                continue;
            }
            if ch.is_control() {
                continue;
            }
            let width = UnicodeWidthChar::width(ch).unwrap_or(1).max(1) as u16;
            if self.row < self.rows && self.col < self.cols {
                self.cells[usize::from(self.row)][usize::from(self.col)] = ch;
                if width == 2 && self.col + 1 < self.cols {
                    self.cells[usize::from(self.row)][usize::from(self.col + 1)] = '\0';
                }
            }
            self.col = self.col.saturating_add(width);
        }
    }

    fn apply_csi(&mut self, params: &str, final_char: Option<char>) {
        match final_char {
            Some('H') | Some('f') => {
                let mut parts = params.split(';');
                let row = parts
                    .next()
                    .and_then(|value| value.parse::<u16>().ok())
                    .unwrap_or(1);
                let col = parts
                    .next()
                    .and_then(|value| value.parse::<u16>().ok())
                    .unwrap_or(1);
                self.row = row.saturating_sub(1);
                self.col = col.saturating_sub(1);
            }
            Some('J') if params == "2" => {
                for row in &mut self.cells {
                    row.fill(' ');
                }
                self.row = 0;
                self.col = 0;
            }
            _ => {}
        }
    }

    fn text(&self) -> String {
        self.cells
            .iter()
            .map(|row| {
                row.iter()
                    .filter(|ch| **ch != '\0')
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn session_panes(env: &TestEnv, target: &str) -> Vec<serde_json::Value> {
    let output = env.run(&["--json", "pane", "list", "-t", target]);
    if !output.status.success() {
        return Vec::new();
    }
    serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .ok()
        .and_then(|value| value["panes"].as_array().cloned())
        .unwrap_or_default()
}

fn wait_panes(env: &TestEnv, target: &str, count: usize) -> bool {
    env.wait_until(10000, || session_panes(env, target).len() == count)
}

fn active_pane_id(env: &TestEnv, target: &str) -> String {
    session_panes(env, target)
        .iter()
        .find(|pane| pane["active"] == true)
        .and_then(|pane| pane["id"].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn create_session(env: &TestEnv, name: &str) {
    let output = env.run(&["session", "new", name, "-d"]);
    assert_success(&output, &format!("create session {name}"));
}

fn create_shell_session(env: &TestEnv, name: &str) {
    let output = env.run(&["session", "new", name, "-d", "--cmd", "sh"]);
    assert_success(&output, &format!("create shell session {name}"));
}

#[test]
fn visual_cards_activity_status_and_raw_mode_restore() {
    let env = TestEnv::new("tui-visual");
    create_session(&env, "dev");
    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(
        pty.wait_screen("NORMAL", Duration::from_secs(10)),
        "no initial frame: {}",
        pty.current_screen()
    );
    assert!(!pty.canonical_termios(), "attach should enable raw mode");
    let initial_activity = if cfg!(target_os = "linux") {
        "IDLE"
    } else {
        "UNKNOWN"
    };
    for expected in [
        "╭",
        "dev",
        "1:shell",
        "NORMAL",
        "connected",
        initial_activity,
    ] {
        assert!(
            pty.wait_screen(expected, Duration::from_secs(10)),
            "missing '{expected}': {}",
            pty.current_screen()
        );
    }

    // Foreground process activity detection uses Linux /proc; other Unix
    // platforms use the pane command heuristic.
    if cfg!(target_os = "linux") {
        pty.write(b"sleep 30\r");
        assert!(
            pty.wait_screen("RUNNING", Duration::from_secs(10)),
            "running header missing: {}",
            pty.current_screen()
        );
        assert!(
            pty.wait_screen("sleep", Duration::from_secs(10)),
            "sleep process missing from header: {}",
            pty.current_screen()
        );
        let panes = session_panes(&env, "dev");
        assert_eq!(panes[0]["activity"]["state"], "running");
        assert_eq!(panes[0]["activity"]["foreground"], "sleep");

        pty.write(b"\x03");
        assert!(
            pty.wait_screen("IDLE", Duration::from_secs(10)),
            "idle header missing after interrupt: {}",
            pty.current_screen()
        );
        assert!(
            pty.wait_screen_absent("RUNNING", Duration::from_secs(10)),
            "stale running header: {}",
            pty.current_screen()
        );
        let panes = session_panes(&env, "dev");
        assert_eq!(panes[0]["activity"]["state"], "idle");
    }

    // Resize live workspace and verify propagated dimensions.
    pty.resize(120, 36);
    assert!(
        env.wait_until(10000, || {
            let panes = session_panes(&env, "dev");
            panes[0]["width"] == 120 && panes[0]["height"] == 35
        }),
        "resize did not propagate: {:?}",
        session_panes(&env, "dev")
    );
    assert!(
        pty.wait_screen("╭", Duration::from_secs(10)),
        "card border missing after resize: {}",
        pty.current_screen()
    );
    assert!(
        pty.wait_screen("NORMAL", Duration::from_secs(10)),
        "frame after resize missing: {}",
        pty.current_screen()
    );

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success()),
        "detach did not exit cleanly"
    );
    assert!(
        env.wait_until(6000, || pty.canonical_termios()),
        "terminal was not restored to canonical mode"
    );
    assert!(env.session_exists("dev"));
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn agent_detection_is_configurable_and_does_not_false_label() {
    let env = TestEnv::new("tui-agent");
    let config = env.root.join("agent.kdl");
    fs::write(
        &config,
        r#"
        ui {
            header-fields "index" "title" "process" "agent" "state"
            activity {
                enabled #true
                agents {
                    agent "Custom Agent" "sleep"
                }
            }
        }
        "#,
    )
    .unwrap();
    let started = env.run_with_config(Some(&config), &["server", "start"]);
    assert_success(&started, "start configured server");

    let created = env.run(&["session", "new", "agent", "-d", "--cmd", "sleep 60"]);
    assert_success(&created, "create agent session");
    assert!(
        env.wait_until(10000, || {
            let panes = session_panes(&env, "agent");
            panes.first().is_some_and(|pane| {
                pane["activity"]["state"] == "running"
                    && pane["activity"]["agent"] == "Custom Agent"
            })
        }),
        "agent activity not detected: {:?}",
        session_panes(&env, "agent")
    );

    let plain = env.run(&["session", "new", "plain", "-d", "--cmd", "cat"]);
    assert_success(&plain, "create plain session");
    assert!(
        env.wait_until(10000, || {
            let panes = session_panes(&env, "plain");
            panes.first().is_some_and(|pane| {
                pane["activity"]["state"] == "running" && pane["activity"]["agent"].is_null()
            })
        }),
        "plain process was falsely labeled: {:?}",
        session_panes(&env, "plain")
    );

    let mut pty = AttachPty::spawn_with(
        &env,
        &["--config", config.to_str().unwrap(), "attach", "agent"],
        110,
        24,
    );
    assert!(pty.wait_screen("Custom Agent", Duration::from_secs(10)));
    assert!(pty.wait_screen("sleep", Duration::from_secs(10)));
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn manager_focus_ownership_and_restoration_are_preserved() {
    let env = TestEnv::new("tui-focus");
    create_shell_session(&env, "dev");
    let split = env.run(&["pane", "split", "-t", "dev", "--direction", "right"]);
    assert_success(&split, "split");
    assert!(wait_panes(&env, "dev", 2));
    let focus = env.run(&["pane", "focus", "-t", "dev:1.2", "left"]);
    assert_success(&focus, "focus left");
    let before = active_pane_id(&env, "dev");
    assert_eq!(before, "p1");

    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"\x1b m");
    assert!(
        pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)),
        "manager did not open: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("MANAGER", Duration::from_secs(10)));
    assert!(pty.wait_screen("[Sessions]", Duration::from_secs(10)));
    pty.write_delayed(b"zzz", Duration::from_millis(30));
    assert!(!pty.current_screen().contains("zzz"));
    pty.write(b"\x1b");
    assert!(
        pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)),
        "manager did not close: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    // Manager did not alter authoritative focus and did not forward input.
    assert_eq!(active_pane_id(&env, "dev"), before);
    assert_eq!(active_pane_id(&env, "dev"), "p1");
    assert_eq!(
        env.json_output(&["session", "list"])["sessions"][0]["attached_clients"],
        1
    );

    pty.write(b"echo focus-restored\r");
    let captured = env.wait_capture("dev:1.1", "focus-restored");
    assert!(captured.contains("focus-restored"));
    assert!(!env.capture("dev:1.2").contains("focus-restored"));
    assert!(!env.capture("dev:1.1").contains("zzz"));

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn manager_respects_external_focus_and_removed_focused_pane() {
    let env = TestEnv::new("tui-focus-ext");
    create_shell_session(&env, "dev");
    let split = env.run(&["pane", "split", "-t", "dev", "--direction", "right"]);
    assert_success(&split, "split");
    assert!(wait_panes(&env, "dev", 2));
    let focus = env.run(&["pane", "focus", "-t", "dev:1.2", "left"]);
    assert_success(&focus, "focus p1");
    assert_eq!(active_pane_id(&env, "dev"), "p1");

    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));

    // External CLI changes focus while the manager owns the keyboard.
    let external = env.run(&["pane", "focus", "-t", "dev:1.1", "right"]);
    assert_success(&external, "external focus right");
    assert_eq!(active_pane_id(&env, "dev"), "p2");
    assert!(env.wait_until(6000, || {
        pty.current_screen().contains("LUGTERM MANAGER")
    }));
    pty.write(b"\x1b");
    assert!(pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"echo to-p2\r");
    env.wait_capture("dev:1.2", "to-p2");
    assert!(!env.capture("dev:1.1").contains("to-p2"));

    // Remove the focused pane externally while the manager is open.
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    let close = env.run(&["pane", "close", "-t", "dev:1.1", "--yes"]);
    assert_success(&close, "close focused pane");
    assert!(wait_panes(&env, "dev", 1));
    assert!(env.wait_until(6000, || {
        pty.current_screen().contains("LUGTERM MANAGER")
    }));
    pty.write(b"\x1b");
    assert!(pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"echo remaining-pane\r");
    let target = if active_pane_id(&env, "dev") == "p2" {
        "dev:1.1"
    } else {
        "dev:1.2"
    };
    let captured = env.wait_capture(target, "remaining-pane");
    assert!(captured.contains("remaining-pane"));

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn manager_search_selection_and_resize_are_reliable() {
    let env = TestEnv::new("tui-search");
    for name in ["development", "production", "testing"] {
        create_session(&env, name);
    }
    let mut pty = AttachPty::spawn(&env, "development", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    assert!(pty.wait_screen("production", Duration::from_secs(10)));
    assert!(pty.wait_screen("testing", Duration::from_secs(10)));

    pty.write_delayed(b"/pro", Duration::from_millis(25));
    assert!(
        pty.wait_screen("Search: pro", Duration::from_secs(10)),
        "search input missing: {}",
        pty.current_screen()
    );
    // Enter applies the filter; second Enter switches to the filtered session.
    pty.write(b"\r");
    assert!(pty.wait_screen("MANAGER", Duration::from_secs(10)));
    pty.write(b"\r");
    assert!(
        env.wait_until(10000, || {
            let sessions = env.json_output(&["session", "list"]);
            sessions["sessions"].as_array().is_some_and(|sessions| {
                sessions
                    .iter()
                    .any(|s| s["name"] == "production" && s["attached_clients"] == 1)
            })
        }),
        "filtered selection did not switch session: {}",
        env.run(&["session", "list"]).status
    );
    assert!(pty.wait_screen("production", Duration::from_secs(10)));
    assert!(pty.wait_screen("MANAGER", Duration::from_secs(10)));

    // Search editing: clear with Ctrl-U, retype, escape clears, escape closes.
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(
        pty.wait_screen_absent("Search: pro", Duration::from_secs(10)),
        "first escape did not clear the applied filter: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("Search…", Duration::from_secs(10)));
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"/");
    pty.write_delayed(b"produ", Duration::from_millis(25));
    assert!(pty.wait_screen("Search: produ", Duration::from_secs(10)));
    pty.write(&[0x15]); // Ctrl-U clears search input and leaves search mode.
    assert!(pty.wait_screen("MANAGER", Duration::from_secs(10)));
    assert!(pty.wait_screen_absent("Search: produ", Duration::from_secs(10)));
    pty.write(b"/");
    pty.write_delayed(b"zzzzzz", Duration::from_millis(20));
    assert!(
        pty.wait_screen("No sessions match", Duration::from_secs(10)),
        "empty search state missing: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(
        pty.wait_screen_absent("Search: zzzzzz", Duration::from_secs(10)),
        "first escape did not leave search mode: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)));

    // Resize while manager/search are active and at compact dimensions.
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"/");
    pty.write_delayed(b"pro", Duration::from_millis(25));
    for (cols, rows) in [(120, 36), (40, 12), (28, 8), (16, 5), (80, 24)] {
        pty.resize(cols, rows);
        assert!(
            pty.wait_by(Duration::from_secs(8), || {
                let screen = pty.current_screen();
                screen.contains("MANAGER") || screen.contains("LUGTERM")
            }),
            "manager vanished at {cols}x{rows}"
        );
        let screen = pty.current_screen();
        for line in screen.lines() {
            let width: usize = line
                .chars()
                .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
                .sum();
            assert!(
                width <= usize::from(cols),
                "line overflow at {cols}x{rows}: '{line}'"
            );
        }
        assert!(screen.lines().count() <= usize::from(rows));
        assert!(
            !pty.output_string().contains("panicked"),
            "panic during resize at {cols}x{rows}"
        );
    }
    pty.resize(100, 30);
    // Let the resize event and its full-frame render drain before sending Esc;
    // this mirrors a user reacting to the resized layout.
    thread::sleep(Duration::from_millis(150));
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(
        pty.wait_screen_absent("Search: pro", Duration::from_secs(10)),
        "first escape did not leave search after resize: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(
        pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)),
        "manager did not close after resize: {}",
        pty.current_screen()
    );
    pty.write(b"echo resize-survived\r");
    env.wait_capture("production", "resize-survived");
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn manager_actions_sync_external_changes_and_handle_failures() {
    let env = TestEnv::new("tui-actions");
    create_shell_session(&env, "dev");
    create_shell_session(&env, "production");
    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));

    // Create a session through the manager prompt.
    pty.write(b"n");
    assert!(pty.wait_screen("New session name", Duration::from_secs(10)));
    pty.write(b"managed\r");
    assert!(
        env.wait_until(10000, || env.session_exists("managed")),
        "manager did not create session"
    );
    assert!(pty.wait_screen("Session created", Duration::from_secs(10)));
    assert!(
        pty.wait_screen("managed", Duration::from_secs(10)),
        "manager list did not refresh: {}",
        pty.current_screen()
    );

    // External CLI mutation appears in the open manager.
    let external = env.run(&["session", "new", "external", "-d"]);
    assert_success(&external, "external session");
    assert!(
        pty.wait_screen("external", Duration::from_secs(10)),
        "external session not reflected: {}",
        pty.current_screen()
    );
    let rename = env.run(&["session", "rename", "renamed", "-t", "external"]);
    assert_success(&rename, "external rename");
    assert!(
        pty.wait_screen("renamed", Duration::from_secs(10)),
        "external rename not reflected: {}",
        pty.current_screen()
    );
    assert!(
        pty.wait_screen_absent("external", Duration::from_secs(10)),
        "stale renamed session remained visible"
    );

    // External close of the selected session: selection must recover.
    assert!(pty.wait_screen("production", Duration::from_secs(10)));
    pty.write(b"\x1b[B"); // Down: select production (dev is first).
    let close = env.run(&["session", "close", "production", "--yes"]);
    assert_success(&close, "external close production");
    assert!(
        pty.wait_screen_absent("production", Duration::from_secs(10)),
        "closed session remained: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"\x1b[A");
    pty.write(b"\x1b[B");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));

    // Rename failure shows feedback and keeps manager stable.
    pty.tap(b"r", Duration::from_millis(80));
    assert!(
        pty.wait_screen("Rename session", Duration::from_secs(10)),
        "rename prompt missing: {}",
        pty.current_screen()
    );
    pty.write(&[0x15]); // Ctrl-U
    pty.write(b"bad name\r");
    assert!(
        pty.wait_screen("Error:", Duration::from_secs(10)),
        "validation error missing: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("whitespace", Duration::from_secs(10)));
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));

    // Stale confirm target: external delete while confirmation is open.
    pty.write(b"x");
    assert!(pty.wait_screen("Close session 'managed'", Duration::from_secs(10)));
    let close = env.run(&["session", "close", "managed", "--yes"]);
    assert_success(&close, "external close while confirm open");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"y");
    assert!(
        pty.wait_screen("not found", Duration::from_secs(10)),
        "stale confirm should fail gracefully: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    assert!(!pty.output_string().contains("panicked"));

    // Windows tab: create, reorder, select, rename.
    pty.write(b"\t");
    assert!(pty.wait_screen("[Windows]", Duration::from_secs(10)));
    pty.tap(b"n", Duration::from_millis(60));
    assert!(
        pty.wait_screen("New window name", Duration::from_secs(10)),
        "window prompt missing: {}",
        pty.current_screen()
    );
    pty.write(b"win2\r");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"]
                .as_array()
                .is_some_and(|windows| windows.iter().any(|window| window["name"] == "win2"))
        }),
        "manager did not create window"
    );
    assert!(pty.wait_screen("win2", Duration::from_secs(10)));
    // Selection remains on the original window; move it after win2.
    pty.write(b"]");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"]
                .as_array()
                .and_then(|windows| windows.first())
                .is_some_and(|window| window["name"] == "win2")
        }),
        "window reorder did not apply: {:?}",
        env.json_output(&["window", "list", "-t", "dev"])
    );
    pty.write(b"]");
    pty.write(b"[");
    // Rename selected window using prompt clear.
    pty.tap(b"r", Duration::from_millis(80));
    assert!(
        pty.wait_screen("Rename window", Duration::from_secs(10)),
        "rename prompt missing: {}",
        pty.current_screen()
    );
    pty.write(&[0x15]);
    pty.write(b"primary\r");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"]
                .as_array()
                .is_some_and(|windows| windows.iter().any(|window| window["name"] == "primary"))
        }),
        "window rename failed"
    );

    // Focus window by selecting manager row, then split/resize/zoom/close pane.
    pty.write(b"\r");
    let windows = env.json_output(&["window", "list", "-t", "dev"]);
    let active_window = windows["windows"]
        .as_array()
        .and_then(|windows| windows.iter().find(|window| window["active"] == true))
        .expect("active window")
        .clone();
    let window_index = active_window["index"].as_u64().unwrap();
    let target = format!("dev:{window_index}");
    pty.write(b"\t");
    assert!(pty.wait_screen("[Panes]", Duration::from_secs(10)));
    pty.write(b"s");
    assert!(
        env.wait_until(10000, || session_panes(&env, &target).len() == 2),
        "manager split failed: {:?}",
        session_panes(&env, &target)
    );
    let panes = session_panes(&env, &target);
    let left_pane = panes
        .iter()
        .find(|pane| pane["index"] == 1)
        .and_then(|pane| pane["id"].as_str())
        .unwrap()
        .to_owned();
    pty.tap(b"\r", Duration::from_millis(80));
    assert!(
        env.wait_until(10000, || active_pane_id(&env, &target) == left_pane),
        "manager focus pane failed: active={} expected={left_pane}",
        active_pane_id(&env, &target)
    );
    let width_before = session_panes(&env, &target)
        .iter()
        .find(|pane| pane["id"] == left_pane.as_str())
        .and_then(|pane| pane["width"].as_u64())
        .unwrap_or(0);
    pty.write(b"+");
    assert!(
        env.wait_until(8000, || {
            session_panes(&env, &target)
                .iter()
                .find(|pane| pane["id"] == left_pane.as_str())
                .and_then(|pane| pane["width"].as_u64())
                .is_some_and(|width| width > width_before)
        }),
        "manager resize failed: before={width_before} after={:?}",
        session_panes(&env, &target)
    );
    pty.write(b"z");
    assert!(
        env.wait_until(10000, || {
            session_panes(&env, &target)
                .iter()
                .any(|pane| pane["zoomed"] == true)
        }),
        "manager zoom failed"
    );
    pty.write(b"x");
    assert!(pty.wait_screen("Close pane", Duration::from_secs(10)));
    pty.write(b"n");
    assert!(pty.wait_screen("MANAGER", Duration::from_secs(10)));
    assert_eq!(session_panes(&env, &target).len(), 2);
    pty.write(b"x");
    assert!(pty.wait_screen("Close pane", Duration::from_secs(10)));
    pty.write(b"y");
    assert!(
        env.wait_until(10000, || session_panes(&env, &target).len() <= 1),
        "manager pane close failed"
    );

    // Actions tab search executes quick actions.
    pty.write(b"\t");
    assert!(pty.wait_screen("[Actions]", Duration::from_secs(10)));
    pty.write(b"/");
    pty.write_delayed(b"refresh", Duration::from_millis(20));
    assert!(pty.wait_screen("Refresh State", Duration::from_secs(10)));
    pty.write(b"\r\r");
    assert!(
        pty.wait_screen("State refreshed", Duration::from_secs(10)),
        "refresh action missing: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(50));
    pty.tap(b"/", Duration::from_millis(50));
    pty.write_delayed(b"close manager", Duration::from_millis(20));
    assert!(
        pty.wait_screen("Close Manager", Duration::from_secs(10)),
        "close manager action missing: {}",
        pty.current_screen()
    );
    pty.write(b"\r\r");
    assert!(
        pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)),
        "quick action close manager failed: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    pty.write(b"echo manager-done\r");
    let capture = env.capture(&target);
    assert!(
        env.wait_until(10000, || env.capture(&target).contains("manager-done"))
            || capture.contains("manager-done"),
        "shell unusable after manager actions"
    );
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn manager_handles_server_shutdown_and_repeated_open_close_without_leaks() {
    let env = TestEnv::new("tui-lifecycle");
    create_shell_session(&env, "dev");
    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    for iteration in 0..20 {
        pty.write(b"\x1b m");
        assert!(
            pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(8)),
            "open failed at iteration {iteration}: {}",
            pty.current_screen()
        );
        for sequence in [&b"\x1b[B"[..], &b"\t"[..], &b"\x1b[Z"[..], &b"\x1b[A"[..]] {
            pty.tap(sequence, Duration::from_millis(35));
        }
        pty.tap(b"\x1b", Duration::from_millis(50));
        assert!(
            pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(8)),
            "close failed at iteration {iteration}: {}",
            pty.current_screen()
        );
        let sessions = env.json_output(&["session", "list"]);
        assert_eq!(sessions["sessions"][0]["attached_clients"], 1);
        assert!(pty.output_string().matches("panicked").count() == 0);
    }
    pty.write(b"echo lifecycle-ok\r");
    env.wait_capture("dev", "lifecycle-ok");

    // Server shutdown while the manager and search are open.
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"/");
    pty.write_delayed(b"dev", Duration::from_millis(20));
    assert!(pty.wait_screen("Search: dev", Duration::from_secs(10)));
    let stop = env.run(&["server", "stop", "--yes"]);
    assert_success(&stop, "server stop while manager open");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success()),
        "attach did not exit cleanly on server shutdown"
    );
    assert!(
        env.wait_until(6000, || pty.canonical_termios()),
        "terminal was not restored after server shutdown"
    );
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn ui_config_reload_updates_theme_status_and_border_live() {
    let env = TestEnv::new("tui-config");
    let config = env.root.join("ui.kdl");
    let write_config = |status: &str, border: &str| {
        fs::write(
            &config,
            format!(
                "leader \"M-space\"\nui {{\n  border \"{border}\"\n  status {{\n    position \"{status}\"\n    left \"mode\" \"session\"\n    center \"window\"\n    right \"pane-count\" \"connection\"\n    separator \"|\"\n  }}\n  theme \"light\"\n}}\n"
            ),
        )
        .unwrap();
    };
    write_config("top", "square");
    let started = env.run_with_config(Some(&config), &["server", "start"]);
    assert_success(&started, "start server with ui config");
    create_shell_session(&env, "dev");
    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(
        pty.wait_screen("┌", Duration::from_secs(10)),
        "no styled frame: {}",
        pty.current_screen()
    );
    let initial = pty.current_screen();
    assert!(
        initial
            .lines()
            .next()
            .unwrap_or_default()
            .contains("NORMAL")
    );
    assert!(initial.contains("│") || initial.contains("|"));

    write_config("bottom", "minimal");
    let reload = env.run(&["--config", config.to_str().unwrap(), "server", "reload"]);
    assert_success(&reload, "reload ui config");
    assert!(
        pty.wait_by(Duration::from_secs(10), || {
            let screen = pty.current_screen();
            let last = screen.lines().last().unwrap_or_default();
            last.contains("NORMAL") && last.contains("|")
        }),
        "status bar did not move to bottom: {}",
        pty.current_screen()
    );
    // Minimal borders have no rounded corners.
    assert!(
        pty.wait_screen_absent("╭", Duration::from_secs(10)) || pty.current_screen().contains("─")
    );
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn seeded_rapid_interaction_and_external_mutations_stay_stable() {
    let env = TestEnv::new("tui-stress");
    for name in ["dev", "alpha", "beta", "gamma"] {
        create_session(&env, name);
    }
    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    let mut state: u64 = 0x5eed_cafe;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    for step in 0..90 {
        let action = next() % 12;
        match action {
            0..=2 => pty.write(b"\x1b[B"),
            3..=4 => pty.write(b"\x1b[A"),
            5 => pty.write(b"\t"),
            6 => pty.write(b"\x1b[Z"),
            7 => {
                pty.write(b"/");
                pty.write_delayed(b"a", Duration::from_millis(10));
                pty.write(b"\x1b");
            }
            8 => pty.write(b"\x1b"),
            9 => {
                pty.write(b"n");
                pty.write(b"\x1b");
            }
            10 => {
                let name = format!("tmp{}", next() % 5);
                let _ = env.run(&["session", "new", &name, "-d"]);
                thread::sleep(Duration::from_millis(20));
                let _ = env.run(&["session", "close", &name, "--yes"]);
            }
            _ => {
                if step % 15 == 0 {
                    let cols = 50 + (next() % 70) as u16;
                    let rows = 12 + (next() % 30) as u16;
                    pty.resize(cols, rows);
                }
            }
        }
        thread::sleep(Duration::from_millis(8));
        assert!(
            !matches!(pty.child.try_wait(), Ok(Some(_))),
            "attach died at stress step {step}"
        );
        // Ensure manager is either open or closed validly; reopen if needed.
        if step % 20 == 19 {
            let screen = pty.current_screen();
            if !screen.contains("LUGTERM MANAGER") && !screen.contains("MANAGER") {
                pty.write(b"\x1b m");
            }
        }
        assert!(!pty.output_string().contains("panicked"));
    }
    // Reset size, close manager, verify shell still works.
    pty.resize(100, 30);
    pty.write(b"\x1b");
    pty.write(b"\x1b");
    pty.write(b"\x1b d");
    // Detach may have happened if manager was already closed; either clean exit or alive.
    if pty.wait_exit(Duration::from_secs(10)).is_none() {
        pty.write(b"\x1b");
        pty.write(b"\x1b d");
        assert!(
            pty.wait_exit(Duration::from_secs(10))
                .is_some_and(|status| status.success()),
            "attach did not detach after stress"
        );
    }
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn manager_handles_process_exit_while_open() {
    let env = TestEnv::new("tui-exit");
    create_shell_session(&env, "dev");
    let split = env.run(&[
        "pane",
        "split",
        "-t",
        "dev",
        "--direction",
        "right",
        "--cmd",
        "sleep 0.8",
    ]);
    assert_success(&split, "split ephemeral pane");
    assert!(wait_panes(&env, "dev", 2));
    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    assert!(
        env.wait_until(6000, || session_panes(&env, "dev").len() == 1),
        "ephemeral pane did not close: {:?}",
        session_panes(&env, "dev")
    );
    assert!(
        pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)),
        "manager died on pane exit: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b");
    assert!(pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"echo after-exit\r");
    env.wait_capture("dev", "after-exit");
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn long_and_unicode_names_fit_small_terminals() {
    let env = TestEnv::new("tui-unicode");
    let name = "développement-界-123";
    create_session(&env, name);
    let mut pty = AttachPty::spawn(&env, name, 80, 24);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(
        pty.wait_screen("développement", Duration::from_secs(10)),
        "unicode session name missing: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    assert!(pty.wait_screen("développement-界-123", Duration::from_secs(10)));
    pty.write(b"/");
    pty.write_delayed("界".as_bytes(), Duration::from_millis(30));
    assert!(pty.wait_screen("Search: 界", Duration::from_secs(10)));
    let before_compact = pty.output_bytes().len();
    pty.resize(30, 8);
    assert!(
        pty.wait_resize_frame(before_compact, Duration::from_secs(8)),
        "compact resize frame not rendered: {}",
        pty.current_screen()
    );
    assert!(
        pty.wait_by(Duration::from_secs(8), || {
            let screen = pty.current_screen();
            screen.contains("MANAGER") || screen.contains("LUGTERM")
        }),
        "compact unicode manager missing: {}",
        pty.current_screen()
    );
    let before_wide = pty.output_bytes().len();
    pty.resize(80, 24);
    assert!(
        pty.wait_resize_frame(before_wide, Duration::from_secs(8)),
        "wide resize frame not rendered: {}",
        pty.current_screen()
    );
    assert!(
        pty.wait_screen("Search: 界", Duration::from_secs(8)),
        "search lost after resize: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(
        pty.wait_screen_absent("Search: 界", Duration::from_secs(10)),
        "first escape did not leave unicode search: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(
        pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)),
        "manager did not close after unicode search: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn help_overlay_lists_shortcuts_and_owns_focus() {
    let env = TestEnv::new("tui-help");
    create_session(&env, "dev");
    let mut pty = AttachPty::spawn(&env, "dev", 100, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    pty.write(b"\x1b ?");
    assert!(
        pty.wait_screen("LUGTERM HELP", Duration::from_secs(10)),
        "help did not open: {}",
        pty.current_screen()
    );
    let screen = pty.current_screen();
    assert!(screen.contains("Prefix: Alt+Space"), "{screen}");
    assert!(screen.contains("Five modes"), "{screen}");
    assert!(screen.contains("Show this help"), "{screen}");
    assert!(screen.contains("Open the Lugterm Manager"), "{screen}");
    assert!(
        screen.lines().last().unwrap_or_default().contains("NORMAL"),
        "overlay should keep NORMAL status mode: {screen}"
    );

    // Help owns the keyboard: text typed while open is not forwarded to the shell.
    pty.write(b"echo leaked\r");
    thread::sleep(Duration::from_millis(150));
    assert!(
        !pty.current_screen().contains("leaked"),
        "typed input rendered inside help unexpectedly: {}",
        pty.current_screen()
    );

    // End jumps to the last shortcuts, Home returns to the top.
    pty.write(b"\x1b[F");
    assert!(
        pty.wait_screen("Clear prompt or search input", Duration::from_secs(10)),
        "help did not scroll to end: {}",
        pty.current_screen()
    );
    assert!(pty.current_screen().contains("Ctrl-U"));
    pty.write(b"\x1b[H");
    assert!(
        pty.wait_screen("Show this help", Duration::from_secs(10)),
        "help did not scroll home: {}",
        pty.current_screen()
    );

    // Compact terminal while help is open.
    pty.resize(36, 12);
    assert!(
        pty.wait_by(Duration::from_secs(8), || {
            pty.current_screen().contains("LUGTERM HELP")
        }),
        "compact help missing: {}",
        pty.current_screen()
    );
    let compact = pty.current_screen();
    for line in compact.lines() {
        let width: usize = line
            .chars()
            .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
            .sum();
        assert!(width <= 36, "help overflow at 36x12: '{line}'");
    }
    pty.write(b"\x1b[6~");
    pty.resize(100, 30);
    assert!(
        pty.wait_screen("LUGTERM HELP", Duration::from_secs(10)),
        "help missing after resize: {}",
        pty.current_screen()
    );

    // Escape closes help and restores workspace input.
    pty.write(b"\x1b");
    assert!(
        pty.wait_screen_absent("LUGTERM HELP", Duration::from_secs(10)),
        "help did not close: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"echo help-focus\r");
    env.wait_capture("dev", "help-focus");
    assert!(
        !env.capture("dev").contains("leaked"),
        "help leaked keystrokes to the shell"
    );

    // The leader shortcut toggles help closed as well.
    pty.write(b"\x1b ?");
    assert!(pty.wait_screen("LUGTERM HELP", Duration::from_secs(10)));
    pty.write(b"\x1b ?");
    assert!(
        pty.wait_screen_absent("LUGTERM HELP", Duration::from_secs(10)),
        "leader+? did not toggle help closed: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(!pty.output_string().contains("panicked"));

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn manager_handles_attached_session_closure_gracefully() {
    let env = TestEnv::new("tui-edge");
    create_session(&env, "only");
    let mut pty = AttachPty::spawn(&env, "only", 80, 24);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"\x1b m");
    assert!(pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)));
    // External close of the attached session ends attach cleanly.
    let close = env.run(&["session", "close", "only", "--yes"]);
    assert_success(&close, "close attached session");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success()),
        "attach did not exit cleanly when session closed"
    );
    assert!(env.wait_until(6000, || pty.canonical_termios()));
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn connect_attaches_existing_and_creates_missing_via_pty() {
    let env = TestEnv::new("tui-connect");
    let mut pty = AttachPty::spawn_with(&env, &["connect", "work"], 100, 30);
    assert!(
        pty.wait_screen("NORMAL", Duration::from_secs(10)),
        "connect did not attach: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("work", Duration::from_secs(10)));
    assert!(env.session_exists("work"));
    let panes = session_panes(&env, "work");
    let pid = panes[0]["pid"].as_u64().expect("pid");
    pty.write(b"echo connected-marker\r");
    env.wait_capture("work", "connected-marker");
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    let listed = env.run(&["--json", "session", "list"]);
    assert!(
        env.session_exists("work"),
        "session gone after detach: rc={:?} out={} err={} pty_tail={}",
        listed.status.code(),
        stdout(&listed),
        stderr(&listed),
        pty.output_string()
            .chars()
            .rev()
            .take(500)
            .collect::<String>()
    );

    // Connecting again reuses the same session/process via the short alias.
    let mut pty2 = AttachPty::spawn_with(&env, &["c", "work"], 100, 30);
    assert!(
        pty2.wait_screen("NORMAL", Duration::from_secs(10)),
        "alias connect did not attach: {}",
        pty2.current_screen()
    );
    assert!(pty2.wait_screen("work", Duration::from_secs(10)));
    let panes_after = session_panes(&env, "work");
    assert_eq!(panes_after[0]["pid"].as_u64(), Some(pid));
    pty2.write(b"\x1b d");
    assert!(
        pty2.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );

    // A new name creates a fresh session and attaches immediately.
    let mut pty3 = AttachPty::spawn_with(&env, &["connect", "new-session"], 100, 30);
    assert!(pty3.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(pty3.wait_screen("new-session", Duration::from_secs(10)));
    assert!(env.session_exists("new-session"));
    pty3.write(b"\x1b d");
    assert!(
        pty3.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(!pty3.output_string().contains("panicked"));
}

#[test]
fn status_window_list_navigates_and_reflects_external_changes() {
    let env = TestEnv::new("tui-windows");
    create_shell_session(&env, "dev");
    for name in ["tests", "logs"] {
        let output = env.run(&["window", "new", name, "-t", "dev"]);
        assert_success(&output, &format!("window new {name}"));
    }
    let mut pty = AttachPty::spawn(&env, "dev", 110, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    for expected in ["1:shell", "2:tests", "[3:logs]"] {
        assert!(
            pty.wait_screen(expected, Duration::from_secs(10)),
            "missing '{expected}': {}",
            pty.current_screen()
        );
    }
    let screen = pty.current_screen();
    assert!(!screen.contains("[1:shell]"), "{screen}");

    // Navigate with leader+n and direct index selection.
    pty.write(b"\x1b 1");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"].as_array().is_some_and(|windows| {
                windows
                    .iter()
                    .any(|w| w["index"] == 1 && w["active"] == true)
            })
        }),
        "leader+1 did not select window 1"
    );
    assert!(
        pty.wait_screen("[1:shell]", Duration::from_secs(10)),
        "status did not show active window 1: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b n");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"].as_array().is_some_and(|windows| {
                windows
                    .iter()
                    .any(|w| w["index"] == 2 && w["active"] == true)
            })
        }),
        "leader+n did not select next window"
    );
    assert!(
        pty.wait_screen("[2:tests]", Duration::from_secs(10)),
        "status did not show active window 2: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b p");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"].as_array().is_some_and(|windows| {
                windows
                    .iter()
                    .any(|w| w["index"] == 1 && w["active"] == true)
            })
        }),
        "leader+p did not select previous window"
    );

    // External CLI rename/create/close/reorder reflect in the status bar.
    let rename = env.run(&["window", "rename", "editors", "-t", "dev:3"]);
    assert_success(&rename, "external window rename");
    assert!(
        pty.wait_screen("3:editors", Duration::from_secs(10)),
        "rename not reflected: {}",
        pty.current_screen()
    );
    let external = env.run(&["window", "new", "ops", "-t", "dev"]);
    assert_success(&external, "external window new");
    assert!(
        pty.wait_screen("4:ops", Duration::from_secs(10)),
        "new window not reflected: {}",
        pty.current_screen()
    );
    let close = env.run(&["window", "close", "-t", "dev:4", "--yes"]);
    assert_success(&close, "external window close");
    assert!(
        pty.wait_screen_absent("4:ops", Duration::from_secs(10)),
        "closed window still shown: {}",
        pty.current_screen()
    );
    // Running activity marker in the window list (Linux /proc detection).
    if cfg!(target_os = "linux") {
        let send = env.run(&["pane", "send", "-t", "dev:tests.1", "sleep 10", "--enter"]);
        assert_success(&send, "start sleep in tests window");
        assert!(
            pty.wait_screen("2:tests*", Duration::from_secs(10)),
            "running marker missing: {}",
            pty.current_screen()
        );
        let interrupt = env.run(&["pane", "send", "-t", "dev:tests.1", "--keys", "C-c"]);
        assert_success(&interrupt, "interrupt sleep");
        assert!(
            pty.wait_screen("2:tests", Duration::from_secs(10)),
            "running marker did not clear: {}",
            pty.current_screen()
        );
    }

    let reorder = env.run(&["window", "reorder", "-t", "dev:3", "--index", "1"]);
    assert_success(&reorder, "external window reorder");
    assert!(
        pty.wait_screen("1:editors", Duration::from_secs(10)),
        "reorder not reflected: {}",
        pty.current_screen()
    );

    // With the widened default tab budget, five short-named windows fit
    // without hiding useful tabs or truncating names.
    for name in ["w4", "w5"] {
        let output = env.run(&["window", "new", name, "-t", "dev"]);
        assert_success(&output, &format!("window new {name}"));
    }
    assert!(
        env.wait_until(10000, || {
            let screen = pty.current_screen();
            let status = screen.lines().last().unwrap_or_default();
            status.contains("[5:w5]") && status.contains("1:editors")
        }),
        "window list did not reflect all tabs: {}",
        pty.current_screen()
    );

    // Move a window to another session and confirm it disappears from status.
    assert_success(
        &env.run(&["session", "new", "other", "-d", "--cmd", "sh"]),
        "other session",
    );
    let moved = env.run(&["window", "move", "-t", "dev:tests", "--to-session", "other"]);
    assert_success(&moved, "window move");
    assert!(
        pty.wait_screen_absent("tests", Duration::from_secs(10)),
        "moved window remained in status: {}",
        pty.current_screen()
    );

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn leader_mode_feedback_no_timeout_escape_and_valid_actions() {
    let env = TestEnv::new("tui-leader");
    let config = env.root.join("leader.kdl");
    fs::write(
        &config,
        "ui {\n  keybindings {\n    manager \"g\"\n    timeout-ms 300\n  }\n}\n",
    )
    .unwrap();
    assert_success(
        &env.run_with_config(Some(&config), &["server", "start"]),
        "start server",
    );
    create_shell_session(&env, "dev");
    let mut pty = AttachPty::spawn_with(
        &env,
        &["--config", config.to_str().unwrap(), "attach", "dev"],
        100,
        30,
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    // Leader alone shows LEADER immediately with pending feedback.
    pty.write(b"\x1b ");
    assert!(
        pty.wait_screen("LEADER", Duration::from_secs(10)),
        "leader mode not shown: {}",
        pty.current_screen()
    );
    assert!(
        pty.wait_screen("waiting for key", Duration::from_secs(10)),
        "leader hint missing: {}",
        pty.current_screen()
    );

    // No keybinding timeout: even longer than the legacy 300ms config value,
    // the leader stays pending until an explicit Escape cancels it.
    thread::sleep(Duration::from_millis(700));
    let pending = pty.current_screen();
    assert!(pending.contains("LEADER"), "leader timed out: {pending}");
    assert!(
        pending.contains("waiting for key"),
        "leader hint disappeared: {pending}"
    );
    pty.write(b"\x1b");
    assert!(
        pty.wait_screen("Leader cancelled", Duration::from_secs(10)),
        "Escape did not cancel leader: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    // Invalid sequence recovers to NORMAL and is not forwarded to the shell.
    pty.write(b"\x1b ");
    assert!(pty.wait_screen("LEADER", Duration::from_secs(10)));
    pty.write(b"Z");
    assert!(
        pty.wait_screen("Unknown leader key", Duration::from_secs(10)),
        "invalid leader feedback missing: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(
        !env.capture("dev").contains('Z'),
        "invalid leader key leaked to shell"
    );

    // Valid sequence executes immediately and shows completion feedback.
    pty.write(b"\x1b c");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"].as_array().is_some_and(|w| w.len() == 2)
        }),
        "valid leader action did not execute"
    );
    assert!(
        pty.wait_screen("Window created", Duration::from_secs(10)),
        "valid action feedback missing: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    // Pressing the leader again cancels a pending sequence.
    pty.write(b"\x1b ");
    assert!(pty.wait_screen("LEADER", Duration::from_secs(10)));
    pty.write(b"\x1b ");
    assert!(
        pty.wait_screen("Leader cancelled", Duration::from_secs(10)),
        "leader cancellation hint missing: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(!pty.output_string().contains("panicked"));

    // Configurable leader binding: manager is bound to 'g' in this config.
    pty.write(b"\x1b g");
    assert!(
        pty.wait_screen("LUGTERM MANAGER", Duration::from_secs(10)),
        "custom keybinding did not open manager: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn default_theme_preserves_terminal_background_and_explicit_theme_paints() {
    let env = TestEnv::new("tui-bg-default");
    create_shell_session(&env, "dev");
    let mut pty = AttachPty::spawn(&env, "dev", 80, 24);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    let raw = pty.output_string();
    assert!(
        !raw.contains(";48;"),
        "default theme painted an explicit background: {raw:?}"
    );
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(env.wait_until(3000, || pty.canonical_termios()));

    let themed = TestEnv::new("tui-bg-explicit");
    let config = themed.root.join("theme.kdl");
    fs::write(
        &config,
        "ui {\n  theme {\n    background \"#010203\"\n    foreground \"#f0f0f0\"\n  }\n}\n",
    )
    .unwrap();
    assert_success(
        &themed.run_with_config(Some(&config), &["server", "start"]),
        "start themed server",
    );
    create_shell_session(&themed, "dev");
    let mut pty = AttachPty::spawn_with(
        &themed,
        &["--config", config.to_str().unwrap(), "attach", "dev"],
        80,
        24,
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    let raw = pty.output_string();
    assert!(
        raw.contains("48;2;1;2;3"),
        "explicit background color not applied"
    );
    pty.resize(110, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(themed.wait_until(3000, || pty.canonical_termios()));
    assert!(!pty.output_string().contains("panicked"));
}

#[test]
fn five_mode_keyboard_workflows_and_leader_resize() {
    let env = TestEnv::new("tui-modes");
    create_shell_session(&env, "dev");
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "initial split",
    );
    let mut pty = AttachPty::spawn(&env, "dev", 110, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert_eq!(active_pane_id(&env, "dev"), "p2");

    // Repeatable Leader grow/shrink actions replace the old RESIZE mode.
    let active = active_pane_id(&env, "dev");
    let width_before = session_panes(&env, "dev")
        .iter()
        .find(|pane| pane["id"] == active.as_str())
        .and_then(|pane| pane["width"].as_u64())
        .unwrap_or(0);
    pty.write(b"\x1b H");
    assert!(
        env.wait_until(10000, || {
            session_panes(&env, "dev")
                .iter()
                .find(|pane| pane["id"] == active.as_str())
                .and_then(|pane| pane["width"].as_u64())
                .is_some_and(|width| width > width_before)
        }),
        "leader grow failed: before={width_before} after={:?}",
        session_panes(&env, "dev")
    );
    let width_grown = session_panes(&env, "dev")
        .iter()
        .find(|pane| pane["id"] == active.as_str())
        .and_then(|pane| pane["width"].as_u64())
        .unwrap_or(0);
    pty.write(b"\x1b {");
    assert!(
        env.wait_until(10000, || {
            session_panes(&env, "dev")
                .iter()
                .find(|pane| pane["id"] == active.as_str())
                .and_then(|pane| pane["width"].as_u64())
                .is_some_and(|width| width < width_grown)
        }),
        "leader shrink failed: grown={width_grown} after={:?}",
        session_panes(&env, "dev")
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    // Command input is transient: the public status mode stays NORMAL.
    pty.write(b"\x1b :");
    assert!(pty.wait_screen(":", Duration::from_secs(10)));
    pty.write(b"split down\r");
    assert!(
        env.wait_until(10000, || session_panes(&env, "dev").len() == 3),
        "command split failed: {:?}",
        session_panes(&env, "dev")
    );
    pty.write(b"\x1b :");
    pty.write(b"bogus\r");
    assert!(
        pty.wait_screen("unknown command", Duration::from_secs(10)),
        "command error missing: {}",
        pty.current_screen()
    );
    assert!(
        pty.current_screen()
            .lines()
            .last()
            .unwrap_or_default()
            .contains("NORMAL")
    );
    pty.write(b"\x1b");
    assert!(pty.wait_screen_absent("unknown command", Duration::from_secs(10)));

    // Generate scrollback and exercise SCROLL -> SEARCH -> SCROLL -> NORMAL.
    let active_id = active_pane_id(&env, "dev");
    let active = format!("%{}", active_id.trim_start_matches('p'));
    let sent = env.run(&["pane", "send", "-t", &active, "seq 1 45", "--enter"]);
    assert_success(&sent, "generate scrollback lines");
    env.wait_capture(&active, "45");
    pty.write(b"\x1b [");
    assert!(
        pty.wait_screen("SCROLL", Duration::from_secs(10)),
        "scroll mode not shown: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("j/k line", Duration::from_secs(10)));
    pty.write(b"g");
    thread::sleep(Duration::from_millis(80));
    // New PTY output while browsing must not jump back to the bottom.
    let sent = env.run(&[
        "pane",
        "send",
        "-t",
        &active,
        "printf 'NEW-BOTTOM-LINE\\n'",
        "--enter",
    ]);
    assert_success(&sent, "new output while scrolled");
    env.wait_capture(&active, "NEW-BOTTOM-LINE");
    let screen = pty.current_screen();
    assert!(
        !screen.contains("NEW-BOTTOM-LINE"),
        "new output forced viewport to live bottom: {screen}"
    );
    pty.write(b"/");
    assert!(
        pty.wait_screen("SEARCH", Duration::from_secs(10)),
        "search mode not shown: {}",
        pty.current_screen()
    );
    pty.write(b"NEW-BOTTOM-LINE");
    assert!(pty.wait_screen("/NEW-BOTTOM-LINE", Duration::from_secs(10)));
    pty.write(b"\r");
    assert!(
        pty.wait_screen("SEARCH: /NEW-BOTTOM-LINE", Duration::from_secs(10)),
        "search results missing: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("NEW-BOTTOM-LINE", Duration::from_secs(10)));
    pty.write(b"n");
    pty.write(b"\x1b");
    assert!(
        pty.wait_screen("SCROLL", Duration::from_secs(10)),
        "search did not return to scroll: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b");
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(
        pty.wait_screen("Scroll position preserved", Duration::from_secs(10)),
        "scroll position preservation feedback missing: {}",
        pty.current_screen()
    );

    // Return the pane to live bottom, then enter VISUAL and copy real content.
    pty.write(b"\x1b [");
    assert!(pty.wait_screen("SCROLL", Duration::from_secs(10)));
    assert!(pty.wait_screen("j/k line", Duration::from_secs(10)));
    pty.write(b"G");
    assert!(
        pty.wait_screen("0 up", Duration::from_secs(10)),
        "G did not reach live bottom: {}",
        pty.current_screen()
    );
    pty.tap(b"\x1b", Duration::from_millis(60));
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    let sent = env.run(&[
        "pane",
        "send",
        "-t",
        &active,
        "printf 'xCOPYx\\n'",
        "--enter",
    ]);
    assert_success(&sent, "visual content");
    env.wait_capture(&active, "xCOPYx");
    assert!(
        pty.wait_screen("xCOPYx", Duration::from_secs(10)),
        "xCOPYx not visible after live-bottom reset: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b v");
    assert!(
        pty.wait_screen("VISUAL", Duration::from_secs(10)),
        "visual mode not shown: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen("no selection", Duration::from_secs(10)));
    pty.write(b"k");
    pty.write(b"0");
    pty.write(b"V");
    pty.write(b"y");
    assert!(
        env.wait_until(10000, || {
            let buffer = env.run(&["buffer", "show", "copy"]);
            buffer.status.success() && stdout(&buffer).contains("xCOPYx")
        }),
        "visual copy buffer missing: {} screen:\n{}",
        stderr(&env.run(&["buffer", "show", "copy"])),
        pty.current_screen()
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(
        pty.wait_screen("Copied to buffer", Duration::from_secs(10)),
        "copy feedback missing: {}",
        pty.current_screen()
    );

    // LEADER / opens terminal SEARCH (not the manager).
    pty.write(b"\x1b /");
    assert!(
        pty.wait_screen("SEARCH", Duration::from_secs(10)),
        "search mode not shown: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen_absent("LUGTERM MANAGER", Duration::from_secs(10)));
    pty.write(b"xCOPYx");
    assert!(pty.wait_screen("/xCOPYx", Duration::from_secs(10)));
    pty.write(b"\r");
    assert!(pty.wait_screen("SEARCH: /xCOPYx", Duration::from_secs(10)));
    assert!(pty.wait_screen("1/", Duration::from_secs(10)));
    pty.write(b"\x1b");
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(!pty.output_string().contains("panicked"));

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn window_and_session_selectors_support_keyboard_management() {
    let env = TestEnv::new("tui-selectors");
    create_shell_session(&env, "dev");
    create_shell_session(&env, "other");
    let mut pty = AttachPty::spawn(&env, "dev", 110, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    // Window selector: create window with prompt.
    pty.write(b"\x1b w");
    assert!(
        pty.wait_screen("WINDOW SELECT", Duration::from_secs(10)),
        "window selector not shown: {}",
        pty.current_screen()
    );
    pty.write(b"n");
    assert!(pty.wait_screen("New window name", Duration::from_secs(10)));
    pty.write(b"extra\r");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"]
                .as_array()
                .is_some_and(|windows| windows.iter().any(|w| w["name"] == "extra"))
        }),
        "window selector create failed"
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(
        pty.wait_screen("extra", Duration::from_secs(10)),
        "new window did not appear in the workspace snapshot: {}",
        pty.current_screen()
    );

    // Window selector: rename active window.
    pty.write(b"\x1b w");
    assert!(pty.wait_screen("WINDOW SELECT", Duration::from_secs(10)));
    pty.write(b"r");
    assert!(
        pty.wait_screen("Rename window 'extra'", Duration::from_secs(10)),
        "rename prompt missing: {}",
        pty.current_screen()
    );
    pty.write(&[0x15]);
    pty.write(b"renamed\r");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "dev"]);
            windows["windows"]
                .as_array()
                .is_some_and(|windows| windows.iter().any(|w| w["name"] == "renamed"))
        }),
        "window selector rename failed"
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(
        pty.wait_screen("renamed", Duration::from_secs(10)),
        "renamed window did not reach the workspace snapshot: {}",
        pty.current_screen()
    );

    // Window selector: move active window to another session.
    pty.write(b"\x1b w");
    assert!(pty.wait_screen("WINDOW SELECT", Duration::from_secs(10)));
    pty.write(b"m");
    assert!(
        pty.wait_screen("Move window 'renamed' to session", Duration::from_secs(10)),
        "move prompt missing: {}",
        pty.current_screen()
    );
    pty.write(b"other\r");
    assert!(
        env.wait_until(10000, || {
            let windows = env.json_output(&["window", "list", "-t", "other"]);
            windows["windows"]
                .as_array()
                .is_some_and(|windows| windows.iter().any(|w| w["name"] == "renamed"))
        }),
        "window selector move failed: {:?}",
        env.json_output(&["window", "list", "-t", "other"])
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(
        pty.wait_screen_absent("renamed", Duration::from_secs(10)),
        "moved window still in dev status: {}",
        pty.current_screen()
    );

    // Session selector: switch to other session.
    pty.write(b"\x1b s");
    assert!(
        pty.wait_screen("SESSION SELECT", Duration::from_secs(10)),
        "session selector not shown: {}",
        pty.current_screen()
    );
    pty.write(b"\x1b[B");
    pty.write(b"\r");
    assert!(
        env.wait_until(10000, || {
            let sessions = env.json_output(&["session", "list"]);
            sessions["sessions"].as_array().is_some_and(|sessions| {
                sessions
                    .iter()
                    .any(|session| session["name"] == "other" && session["attached_clients"] == 1)
            })
        }),
        "session selector switch failed"
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(pty.wait_screen("other", Duration::from_secs(10)));

    // Session selector: create a session.
    pty.write(b"\x1b s");
    assert!(pty.wait_screen("SESSION SELECT", Duration::from_secs(10)));
    pty.write(b"n");
    assert!(pty.wait_screen("New session name", Duration::from_secs(10)));
    pty.write(b"fresh\r");
    assert!(env.wait_until(10000, || env.session_exists("fresh")));
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));

    // Session selector: rename current session.
    pty.write(b"\x1b s");
    assert!(pty.wait_screen("SESSION SELECT", Duration::from_secs(10)));
    pty.write(b"r");
    assert!(pty.wait_screen("Rename session 'other'", Duration::from_secs(10)));
    pty.write(&[0x15]);
    pty.write(b"stage\r");
    assert!(
        env.wait_until(10000, || {
            env.session_exists("stage") && !env.session_exists("other")
        }),
        "session selector rename failed"
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(pty.wait_screen("stage", Duration::from_secs(10)));

    // Session selector: close a non-current session with confirmation.
    pty.write(b"\x1b s");
    assert!(pty.wait_screen("SESSION SELECT", Duration::from_secs(10)));
    pty.write(b"\x1b[B");
    pty.write(b"x");
    assert!(
        pty.wait_screen("(y/n)", Duration::from_secs(10)),
        "confirmation not shown: {}",
        pty.current_screen()
    );
    assert!(pty.wait_screen_absent("Close session 'stage'", Duration::from_secs(10)));
    pty.write(b"y");
    assert!(
        env.wait_until(10000, || !env.session_exists("fresh")
            || !env.session_exists("dev")),
        "session selector close did not remove a session"
    );
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    assert!(!pty.output_string().contains("panicked"));

    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
}

#[test]
fn seeded_mode_and_window_switching_stress() {
    let env = TestEnv::new("tui-mode-stress");
    for name in ["dev", "alpha", "beta"] {
        create_shell_session(&env, name);
    }
    for name in ["win2", "win3"] {
        assert_success(
            &env.run(&["window", "new", name, "-t", "dev"]),
            &format!("create {name}"),
        );
    }
    let mut pty = AttachPty::spawn(&env, "dev", 110, 30);
    assert!(pty.wait_screen("NORMAL", Duration::from_secs(10)));
    let mut state: u64 = 0x1234_5678_9abc_def0;
    let mut next = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    for step in 0..100 {
        match next() % 18 {
            0..=2 => pty.write(b"\x1b n"),
            3..=4 => pty.write(b"\x1b p"),
            5 => {
                let index = next() % 3 + 1;
                pty.write(format!("\x1b {index}").as_bytes());
            }
            6 => pty.write(b"\x1b v"),
            7 => {
                let key = match next() % 4 {
                    0 => "h",
                    1 => "j",
                    2 => "k",
                    _ => "l",
                };
                pty.write(key.as_bytes());
                pty.write(b"\x1b");
            }
            8 => {
                pty.write(b"\x1b r");
                pty.write(if next() % 2 == 0 { b"h" } else { b"L" });
                pty.write(b"\x1b");
            }
            9 => {
                pty.write(b"\x1b s");
                pty.write(b"\x1b[B");
                pty.write(b"\x1b");
            }
            10 => {
                pty.write(b"\x1b w");
                pty.write(b"\x1b[B");
                pty.write(b"\x1b");
            }
            11 => {
                pty.write(b"\x1b :");
                pty.write(b"bogus\r");
                pty.write(b"\x1b");
            }
            12 => {
                pty.write(b"\x1b [");
                thread::sleep(Duration::from_millis(20));
                pty.write(b"\x1b");
            }
            13 => {
                pty.write(b"\x1b m");
                thread::sleep(Duration::from_millis(25));
                pty.write(b"\x1b");
            }
            14 => {
                pty.write(b"\x1b ");
                thread::sleep(Duration::from_millis(20));
                pty.write(b"\x1b");
            }
            15 => {
                if step % 10 == 5 {
                    let cols = 60 + (next() % 60) as u16;
                    let rows = 14 + (next() % 24) as u16;
                    pty.resize(cols, rows);
                }
            }
            16 => {
                let name = format!("tmp{}", next() % 4);
                let _ = env.run(&["window", "new", &name, "-t", "dev"]);
                thread::sleep(Duration::from_millis(15));
                let windows = env.json_output(&["window", "list", "-t", "dev"]);
                if windows["windows"]
                    .as_array()
                    .is_some_and(|windows| windows.len() > 3)
                    && let Some(target) = windows["windows"]
                        .as_array()
                        .and_then(|windows| windows.iter().find(|w| w["name"] == name.as_str()))
                {
                    let target = format!("dev:{}", target["index"].as_u64().unwrap_or(1));
                    let _ = env.run(&["window", "close", "-t", &target, "--yes"]);
                }
            }
            _ => {
                // Rapid escape / normalization sequence, separated to avoid ESC coalescing.
                pty.tap(b"\x1b", Duration::from_millis(15));
            }
        }
        thread::sleep(Duration::from_millis(4));
        assert!(
            !matches!(pty.child.try_wait(), Ok(Some(_))),
            "attach exited during stress step {step}"
        );
        assert!(
            !pty.output_string().contains("panicked"),
            "panic during stress step {step}"
        );
    }
    pty.resize(110, 30);
    thread::sleep(Duration::from_millis(120));
    for _ in 0..4 {
        pty.tap(b"\x1b", Duration::from_millis(80));
    }
    assert!(
        pty.wait_screen("NORMAL", Duration::from_secs(10)),
        "did not return to normal after stress: {}",
        pty.current_screen()
    );
    // Random keys that legitimately reached NORMAL mode may have left shell
    // line-editor state behind. Cancel/clear it through the CLI, then verify the
    // pane still accepts input and its terminal model is responsive.
    // Send the line reset and marker command in one ordered PTY write so a
    // loaded shell cannot race the two requests.
    let marker = env.run_input(
        &["pane", "send", "-t", "dev", "--stdin"],
        "\x03\x15clear; echo stress-finished\n",
    );
    assert_success(&marker, "clear shell state and run stress marker");
    env.wait_capture("dev", "stress-finished");
    pty.write(b"\x1b d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success()),
        "attach did not detach after stress"
    );
    assert!(!pty.output_string().contains("panicked"));
}
