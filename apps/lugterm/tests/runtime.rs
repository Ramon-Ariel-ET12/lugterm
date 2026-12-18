//! Native integration tests for the real Lugterm runtime.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use nix::sys::signal::kill;
use nix::unistd::Pid;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use common::{TestEnv, assert_success, binary_path, stderr, stdout};

fn process_alive(pid: u32) -> bool {
    match kill(Pid::from_raw(pid as i32), None) {
        Ok(()) => true,
        Err(nix::errno::Errno::EPERM) => true,
        Err(_) => false,
    }
}

fn is_canonical(termios: Option<&nix028::sys::termios::Termios>) -> bool {
    termios.is_some_and(|termios| termios.local_flags.bits() & libc::ICANON != 0)
}

struct AttachPty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    output: Arc<Mutex<Vec<u8>>>,
}

impl AttachPty {
    fn spawn(env: &TestEnv, session: &str, cols: u16, rows: u16) -> Self {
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
        builder.args(["--socket", env.socket.to_str().unwrap(), "attach", session]);
        builder.env("HOME", &env.root);
        builder.env("SHELL", "/bin/sh");
        builder.env("TERM", "xterm-256color");
        builder.env("PATH", "/usr/bin:/bin:/usr/local/bin");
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
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        let _ = self.writer.write_all(bytes);
        let _ = self.writer.flush();
    }

    fn output_string(&self) -> String {
        let guard = self.output.lock().expect("output lock");
        String::from_utf8_lossy(&guard).into_owned()
    }

    fn output_bytes(&self) -> Vec<u8> {
        self.output.lock().expect("output lock").clone()
    }

    fn wait_output(&mut self, needle: &str, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            if self.output_string().contains(needle) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(40));
        }
    }

    fn resize(&self, cols: u16, rows: u16) {
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("resize pty");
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

    fn canonical_termios(&self) -> bool {
        is_canonical(self.master.get_termios().as_ref())
    }
}

impl Drop for AttachPty {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[test]
fn server_lifecycle_auto_start_and_cleanup() {
    let env = TestEnv::new("lifecycle");
    let status = env.start_server_json();
    assert_eq!(status["type"], "status");
    assert_eq!(status["protocol"], 1);
    let pid = status["pid"].as_u64().expect("pid") as u32;
    assert!(env.socket.exists());
    assert!(process_alive(pid));

    // Idempotent second start.
    let again = env.run(&["--json", "server", "start"]);
    assert_success(&again, "server start again");

    // A session command can also auto-start a server.
    let auto = TestEnv::new("autostart");
    let output = auto.run(&["session", "new", "auto", "-d", "--cmd", "sh"]);
    assert_success(&output, "auto-start session new");
    let status = auto.json_output(&["status"]);
    assert_eq!(status["sessions"], 1);
    auto.stop_server();

    // Stop cleans up socket and server process.
    let stop = env.run(&["server", "stop", "--yes"]);
    assert_success(&stop, "server stop");
    assert!(env.wait_until(3000, || !env.socket.exists()));
    assert!(env.wait_until(3000, || !process_alive(pid)));
    let stopped = env.run(&["status"]);
    assert_eq!(stopped.status.code(), Some(3));
    assert!(!stdout(&stopped).contains("server running"));
}

#[test]
fn process_spawns_output_input_and_termination_are_handled() {
    let env = TestEnv::new("process");
    env.start_server();
    let started = env.run(&[
        "session",
        "new",
        "job",
        "-d",
        "--cmd",
        "sh -c 'echo process-started; sleep 30'",
    ]);
    assert_success(&started, "session new job");
    env.wait_capture("job", "process-started");

    let panes = env.json_output(&["pane", "list", "-t", "job"]);
    let pane = &panes["panes"][0];
    let pid = pane["pid"].as_u64().expect("pane pid") as u32;
    assert!(process_alive(pid));

    // A short-lived process closes its pane/window/session automatically.
    let ephemeral = env.run(&[
        "session",
        "new",
        "ephemeral",
        "-d",
        "--cmd",
        "sh -c 'echo done; exit 0'",
    ]);
    assert_success(&ephemeral, "ephemeral session");
    assert!(env.wait_until(5000, || !env.session_exists("ephemeral")));

    // Closing the last pane closes its window and session immediately.
    let cascade = env.run(&["session", "new", "cascade", "-d", "--cmd", "sh"]);
    assert_success(&cascade, "cascade session");
    let close = env.run(&["pane", "close", "-t", "cascade:1.1", "--yes"]);
    assert_success(&close, "close cascade pane");
    assert!(env.wait_until(3000, || !env.session_exists("cascade")));
    assert!(env.session_exists("job"));
    let _ = pid;
}

#[test]
fn sessions_windows_and_panes_work_end_to_end() {
    let env = TestEnv::new("workflow");
    env.start_server();

    for name in ["dev", "other"] {
        let created = env.run(&["session", "new", name, "-d", "--cmd", "sh"]);
        assert_success(&created, &format!("create {name}"));
    }
    let listed = env.json_output(&["session", "list"]);
    assert_eq!(listed["sessions"].as_array().unwrap().len(), 2);

    let renamed = env.run(&["session", "rename", "work", "-t", "dev"]);
    assert_success(&renamed, "rename session");
    assert!(env.session_exists("work"));
    assert!(!env.session_exists("dev"));

    // Windows: new, list, select, rename, reorder, move, close.
    let new_window = env.run(&["window", "new", "editor", "-t", "work"]);
    assert_success(&new_window, "window new");
    let windows = env.json_output(&["window", "list", "-t", "work"]);
    assert_eq!(windows["windows"].as_array().unwrap().len(), 2);
    assert_eq!(windows["windows"][1]["name"], "editor");
    assert_eq!(windows["windows"][1]["active"], true);

    let prev = env.run(&["window", "select", "prev", "-t", "work"]);
    assert_success(&prev, "window select prev");
    let windows = env.json_output(&["window", "list", "-t", "work"]);
    assert_eq!(windows["windows"][0]["active"], true);

    let next = env.run(&["window", "select", "next", "-t", "work"]);
    assert_success(&next, "window select next");
    let last = env.run(&["window", "select", "last", "-t", "work"]);
    assert_success(&last, "window select last");

    let rename_window = env.run(&["window", "rename", "logs", "-t", "work:2"]);
    assert_success(&rename_window, "window rename");
    let reorder = env.run(&["window", "reorder", "-t", "work:2", "--index", "1"]);
    assert_success(&reorder, "window reorder");
    let windows = env.json_output(&["window", "list", "-t", "work"]);
    assert_eq!(windows["windows"][0]["name"], "logs");

    let move_window = env.run(&["window", "move", "-t", "work:1", "--to-session", "other"]);
    assert_success(&move_window, "window move");
    let work_windows = env.json_output(&["window", "list", "-t", "work"]);
    let other_windows = env.json_output(&["window", "list", "-t", "other"]);
    assert_eq!(work_windows["windows"].as_array().unwrap().len(), 1);
    assert_eq!(other_windows["windows"].as_array().unwrap().len(), 2);

    // Panes: split, focus, resize, swap, zoom, hide/show, mark, move, close.
    let split = env.run(&["pane", "split", "-t", "work", "--direction", "right"]);
    assert_success(&split, "pane split right");
    let panes = env.json_output(&["pane", "list", "-t", "work"]);
    assert_eq!(panes["panes"].as_array().unwrap().len(), 2);
    assert_eq!(panes["panes"][0]["width"], 40);
    assert_eq!(panes["panes"][1]["width"], 40);
    assert_eq!(panes["panes"][1]["active"], true);

    let focus = env.run(&["pane", "focus", "-t", "work:1.2", "left"]);
    assert_success(&focus, "pane focus left");
    let panes = env.json_output(&["pane", "list", "-t", "work"]);
    assert_eq!(panes["panes"][0]["active"], true);

    let resize = env.run(&[
        "pane", "resize", "-t", "work:1.1", "--grow", "right", "--by", "10%",
    ]);
    assert_success(&resize, "pane resize");
    let panes = env.json_output(&["pane", "list", "-t", "work"]);
    assert!(panes["panes"][0]["width"].as_u64().unwrap() > 40);
    assert!(panes["panes"][1]["width"].as_u64().unwrap() < 40);

    // Independent input/output in both panes.
    let send_one = env.run(&[
        "pane",
        "send",
        "-t",
        "work:1.1",
        "echo pane-one-marker",
        "--enter",
    ]);
    assert_success(&send_one, "send pane one");
    let send_two = env.run(&[
        "pane",
        "send",
        "-t",
        "work:1.2",
        "echo pane-two-marker",
        "--enter",
    ]);
    assert_success(&send_two, "send pane two");
    env.wait_capture("work:1.1", "pane-one-marker");
    env.wait_capture("work:1.2", "pane-two-marker");
    assert!(!env.capture("work:1.1").contains("pane-two-marker"));
    assert!(!env.capture("work:1.2").contains("pane-one-marker"));

    let mark = env.run(&["pane", "mark", "-t", "work:1.1"]);
    assert_success(&mark, "pane mark");
    let panes = env.json_output(&["pane", "list", "-t", "work"]);
    assert_eq!(panes["panes"][0]["marked"], true);

    let before_swap: Vec<String> = panes["panes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pane| pane["id"].as_str().unwrap().to_owned())
        .collect();
    let swap = env.run(&["pane", "swap", "-t", "work:1.1", "--with", "work:1.2"]);
    assert_success(&swap, "pane swap");
    let panes = env.json_output(&["pane", "list", "-t", "work"]);
    let after_swap: Vec<String> = panes["panes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pane| pane["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        after_swap,
        vec![before_swap[1].clone(), before_swap[0].clone()]
    );

    let zoom = env.run(&["pane", "zoom", "-t", "work:1.1"]);
    assert_success(&zoom, "pane zoom");
    let panes = env.json_output(&["pane", "list", "-t", "work"]);
    let zoomed = panes["panes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pane| pane["zoomed"] == true)
        .expect("zoomed pane");
    assert_eq!(zoomed["width"], 80);
    assert_eq!(zoomed["height"], 24);
    let unzoom = env.run(&["pane", "zoom", "-t", "work:1.1", "--off"]);
    assert_success(&unzoom, "pane unzoom");

    let hide_target = format!("%{}", before_swap[0].trim_start_matches('p'));
    let hide = env.run(&["pane", "hide", "-t", &hide_target]);
    assert_success(&hide, "pane hide");
    let panes = env.json_output(&["pane", "list", "-t", "work"]);
    let hidden = panes["panes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pane| pane["id"] == before_swap[0])
        .unwrap();
    assert_eq!(hidden["hidden"], true);
    let show = env.run(&["pane", "show", "-t", &hide_target]);
    assert_success(&show, "pane show");

    // Move a pane into a second window.
    let new_win = env.run(&["window", "new", "target", "-t", "work"]);
    assert_success(&new_win, "target window");
    let panes = env.json_output(&["pane", "list", "--all"]);
    let work_panes: Vec<&serde_json::Value> = panes["panes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|pane| pane["session"] == "work")
        .collect();
    let pane_to_move = work_panes
        .iter()
        .find(|pane| pane["window_index"] == 1)
        .expect("pane in window 1");
    let pane_target = format!(
        "work:{}.{}",
        pane_to_move["window_index"], pane_to_move["index"]
    );
    let move_pane = env.run(&["pane", "move", "-t", &pane_target, "--to", "work:2"]);
    assert_success(&move_pane, "pane move");

    let close_window = env.run(&["window", "close", "-t", "work:2", "--yes"]);
    assert_success(&close_window, "window close");
    let close_session = env.run(&["session", "close", "other", "--yes"]);
    assert_success(&close_session, "session close");
    assert!(!env.session_exists("other"));
}

#[test]
fn attach_ptty_input_resize_detach_reattach_and_terminal_restore() {
    let env = TestEnv::new("attach");
    env.start_server();
    let created = env.run(&["session", "new", "attachsess", "-d", "--cmd", "sh"]);
    assert_success(&created, "create attach session");

    let mut pty = AttachPty::spawn(&env, "attachsess", 80, 24);
    assert!(
        pty.wait_output("attachsess", Duration::from_secs(10)),
        "no initial frame: {}",
        pty.output_string()
    );
    assert!(pty.wait_output("1:shell", Duration::from_secs(2)));
    assert!(
        env.wait_until(2000, || pty
            .output_bytes()
            .windows(6)
            .any(|w| w == b"\x1b[?25l")),
        "attach frame missing cursor control"
    );
    assert!(
        !pty.canonical_termios(),
        "attach client should set raw mode"
    );

    pty.write(b"echo attach-marker\r");
    assert!(
        pty.wait_output("attach-marker", Duration::from_secs(10)),
        "attach marker missing: {}",
        pty.output_string()
    );
    env.wait_capture("attachsess", "attach-marker");

    pty.resize(100, 30);
    assert!(
        env.wait_until(3000, || {
            let panes = env.json_output(&["pane", "list", "-t", "attachsess"]);
            panes["panes"][0]["width"] == 100 && panes["panes"][0]["height"] == 29
        }),
        "resize did not propagate: {:?}",
        env.json_output(&["pane", "list", "-t", "attachsess"])
    );

    let session = env.json_output(&["session", "list"]);
    assert_eq!(session["sessions"][0]["attached_clients"], 1);

    // Prefix Alt-Space (M-space default leader) then d detaches without killing the session.
    pty.write(b"\x1b d");
    let status = pty.wait_exit(Duration::from_secs(10));
    assert!(
        status.is_some_and(|status| status.success()),
        "detach failed"
    );
    assert!(
        env.wait_until(2000, || pty.canonical_termios()),
        "terminal was not restored to canonical mode"
    );
    assert!(env.session_exists("attachsess"));
    let session = env.json_output(&["session", "list"]);
    assert_eq!(session["sessions"][0]["attached_clients"], 0);
    let panes = env.json_output(&["pane", "list", "-t", "attachsess"]);
    let pid = panes["panes"][0]["pid"].as_u64().unwrap() as u32;
    assert!(process_alive(pid), "process died on detach");

    // Reconnect and continue in the same process.
    let mut pty2 = AttachPty::spawn(&env, "attachsess", 80, 24);
    assert!(
        pty2.wait_output("attachsess", Duration::from_secs(10)),
        "second attach received no frame: {}",
        pty2.output_string()
    );
    pty2.write(b"echo reattach-marker\r");
    assert!(
        pty2.wait_output("reattach-marker", Duration::from_secs(10)),
        "reattach marker missing: {}",
        pty2.output_string()
    );
    env.wait_capture("attachsess", "reattach-marker");
    pty2.write(b"\x1b c");
    assert!(
        env.wait_until(4000, || {
            let windows = env.json_output(&["window", "list", "-t", "attachsess"]);
            windows["windows"].as_array().is_some_and(|w| w.len() == 2)
        }),
        "prefix c did not create a window"
    );
    pty2.write(b"\x1b %");
    assert!(
        env.wait_until(4000, || {
            let panes = env.json_output(&["pane", "list", "-t", "attachsess"]);
            panes["panes"].as_array().is_some_and(|p| p.len() == 2)
        }),
        "prefix % did not split pane"
    );
    pty2.write(b"\x1b d");
    assert!(
        pty2.wait_exit(Duration::from_secs(10))
            .is_some_and(|s| s.success())
    );
}

#[test]
fn cli_detach_disconnects_attached_client() {
    let env = TestEnv::new("cli-detach");
    env.start_server();
    let created = env.run(&["session", "new", "detachme", "-d", "--cmd", "sh"]);
    assert_success(&created, "create session");
    let mut pty = AttachPty::spawn(&env, "detachme", 80, 24);
    assert!(pty.wait_output("detachme", Duration::from_secs(10)));
    let detach = env.run(&["session", "detach", "-t", "detachme"]);
    assert_success(&detach, "session detach");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|status| status.success())
    );
    assert!(env.session_exists("detachme"));
    let session = env.json_output(&["session", "list"]);
    assert_eq!(session["sessions"][0]["attached_clients"], 0);
}

#[test]
fn buffers_groups_hooks_export_import_and_config_reload() {
    let env = TestEnv::new("features");
    env.start_server();
    assert_success(
        &env.run(&["session", "new", "alpha", "-d", "--cmd", "sh"]),
        "alpha",
    );
    assert_success(
        &env.run(&["session", "new", "beta", "-d", "--cmd", "sh"]),
        "beta",
    );

    // Buffers.
    let set = env.run_input(&["buffer", "set", "note"], "buffer-data-42");
    assert_success(&set, "buffer set");
    let listed = env.json_output(&["buffer", "list"]);
    assert_eq!(listed["buffers"][0]["name"], "note");
    let shown = env.run(&["buffer", "show", "note"]);
    assert_success(&shown, "buffer show");
    assert_eq!(stdout(&shown), "buffer-data-42");
    assert_success(
        &env.run(&["buffer", "paste", "note", "-t", "alpha", "--enter"]),
        "buffer paste",
    );
    env.wait_capture("alpha", "buffer-data-42");
    let capture_file = env.root.join("capture.txt");
    assert_success(
        &env.run(&[
            "pane",
            "capture",
            "-t",
            "alpha",
            "--to",
            capture_file.to_str().unwrap(),
        ]),
        "capture to file",
    );
    assert!(
        std::fs::read_to_string(&capture_file)
            .unwrap()
            .contains("buffer-data-42")
    );
    assert_success(
        &env.run(&["pane", "capture", "-t", "alpha", "--to-buffer", "snap"]),
        "capture to buffer",
    );
    let snap = env.run(&["buffer", "show", "snap"]);
    assert_success(&snap, "show snap buffer");
    assert!(stdout(&snap).contains("buffer-data-42"));
    assert_success(&env.run(&["buffer", "delete", "note"]), "buffer delete");

    // Groups.
    assert_success(
        &env.run(&["session", "group", "add", "team", "alpha", "beta"]),
        "group add",
    );
    let groups = env.json_output(&["session", "group", "list"]);
    assert_eq!(groups["groups"][0]["name"], "team");
    assert_eq!(groups["groups"][0]["sessions"].as_array().unwrap().len(), 2);
    assert_success(
        &env.run(&["session", "group", "remove", "team", "beta"]),
        "group remove",
    );
    assert_success(
        &env.run(&["session", "group", "delete", "team"]),
        "group delete",
    );
    let groups = env.json_output(&["session", "group", "list"]);
    assert!(groups["groups"].as_array().unwrap().is_empty());

    // Hooks.
    let add = env.run(&[
        "hook",
        "add",
        "session-created",
        "--run",
        "echo hook-output",
    ]);
    assert_success(&add, "hook add");
    let hooks = env.json_output(&["hook", "list"]);
    assert_eq!(hooks["hooks"].as_array().unwrap().len(), 1);
    let tested = env.run(&["hook", "test", "session-created"]);
    assert_success(&tested, "hook test");
    assert!(stdout(&tested).contains("hook-output"));
    let hook_id = hooks["hooks"][0]["id"].as_str().unwrap().to_owned();
    assert_success(&env.run(&["hook", "remove", &hook_id]), "hook remove");

    // Export/import round trip.
    assert_success(
        &env.run(&["window", "new", "extra", "-t", "alpha"]),
        "alpha window",
    );
    assert_success(
        &env.run(&["pane", "split", "-t", "alpha", "--direction", "down"]),
        "alpha split",
    );
    let exported = env.run(&["session", "export", "-t", "alpha"]);
    assert_success(&exported, "session export");
    let data = stdout(&exported);
    let imported = env.run_input(&["session", "import", "--name", "copy"], &data);
    assert_success(&imported, "session import");
    assert!(env.session_exists("copy"));
    let copy_windows = env.json_output(&["window", "list", "-t", "copy"]);
    assert_eq!(copy_windows["windows"].as_array().unwrap().len(), 2);
    let copy_panes = env.json_output(&["pane", "list", "-t", "copy"]);
    assert_eq!(copy_panes["panes"].as_array().unwrap().len(), 2);

    // Config reload and configured hook execution.
    let hook_file = env.root.join("hook-fired.txt");
    let config = env.root.join("custom.kdl");
    std::fs::write(
        &config,
        format!(
            "leader \"C-a\"\nscrollback 2000\nhooks {{\n  event \"session-created\" {{ run \"echo fired > {}\" }}\n}}\n",
            hook_file.display()
        ),
    )
    .unwrap();
    let default_config = env.root.join("config/lugterm/config.kdl");
    std::fs::create_dir_all(default_config.parent().unwrap()).unwrap();
    std::fs::write(&default_config, std::fs::read_to_string(&config).unwrap()).unwrap();
    let reload = env.run(&["server", "reload"]);
    assert_success(&reload, "server reload");
    let status = env.json_output(&["status"]);
    assert_eq!(status["leader"], "C-a");
    assert!(stdout(&reload).contains("leader C-a"));
    assert_success(
        &env.run(&["session", "new", "hooktest", "-d", "--cmd", "sh"]),
        "hook session",
    );
    assert!(
        env.wait_until(4000, || hook_file.exists()),
        "configured session-created hook did not run"
    );
    // Leader from reconfigured server applies to attach (Ctrl-a d detaches).
    let mut pty = AttachPty::spawn(&env, "hooktest", 80, 24);
    assert!(pty.wait_output("hooktest", Duration::from_secs(10)));
    pty.write(b"\x01d");
    assert!(
        pty.wait_exit(Duration::from_secs(10))
            .is_some_and(|s| s.success())
    );
}

#[test]
fn server_shutdown_kills_child_processes_and_removes_socket() {
    let env = TestEnv::new("cleanup");
    env.start_server();
    let pid_file = env.root.join("child.pid");
    let command = format!("sh -c 'echo $$ > {}; sleep 60'", pid_file.display());
    let created = env.run(&["session", "new", "sleepy", "-d", "--cmd", &command]);
    assert_success(&created, "create sleepy session");
    assert!(env.wait_until(4000, || pid_file.exists()));
    let pid_text = std::fs::read_to_string(&pid_file).unwrap();
    let pid: u32 = pid_text.trim().parse().expect("child pid");
    assert!(process_alive(pid));

    let stop = env.run(&["server", "stop", "--yes"]);
    assert_success(&stop, "server stop");
    assert!(env.wait_until(4000, || !env.socket.exists()));
    assert!(
        env.wait_until(4000, || !process_alive(pid)),
        "child process {pid} survived server shutdown"
    );
    let status = env.run(&["status"]);
    assert_eq!(status.status.code(), Some(3));
    assert!(!stderr(&status).contains("panicked"));
}

#[test]
fn multiple_clients_use_smallest_size_and_session_switch_moves_clients() {
    let env = TestEnv::new("multiclient");
    env.start_server();
    assert_success(
        &env.run(&["session", "new", "shared", "-d", "--cmd", "sh"]),
        "shared",
    );
    assert_success(
        &env.run(&["session", "new", "other", "-d", "--cmd", "sh"]),
        "other",
    );

    let mut small = AttachPty::spawn(&env, "shared", 80, 24);
    assert!(small.wait_output("shared", Duration::from_secs(10)));
    assert!(env.wait_until(3000, || {
        let panes = env.json_output(&["pane", "list", "-t", "shared"]);
        panes["panes"][0]["width"] == 80 && panes["panes"][0]["height"] == 23
    }));

    let mut large = AttachPty::spawn(&env, "shared", 100, 30);
    assert!(large.wait_output("shared", Duration::from_secs(10)));
    // Smallest attached client wins.
    let panes = env.json_output(&["pane", "list", "-t", "shared"]);
    assert_eq!(panes["panes"][0]["width"], 80);
    assert_eq!(panes["panes"][0]["height"], 23);

    large.write(b"echo both-clients\r");
    assert!(large.wait_output("both-clients", Duration::from_secs(10)));
    assert!(small.wait_output("both-clients", Duration::from_secs(10)));

    // Detaching the small client grows the pane to the remaining client's size.
    small.write(b"\x1b d");
    assert!(
        small
            .wait_exit(Duration::from_secs(10))
            .is_some_and(|s| s.success())
    );
    assert!(
        env.wait_until(3000, || {
            let panes = env.json_output(&["pane", "list", "-t", "shared"]);
            panes["panes"][0]["width"] == 100 && panes["panes"][0]["height"] == 29
        }),
        "remaining client size was not applied"
    );

    // External switch moves attached clients to the other session.
    let switched = env.run(&["session", "switch", "other"]);
    assert_success(&switched, "session switch");
    assert!(
        large.wait_output("other", Duration::from_secs(10)),
        "client did not render switched session: {}",
        large.output_string()
    );
    let sessions = env.json_output(&["session", "list"]);
    let other = sessions["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "other")
        .unwrap();
    let shared = sessions["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "shared")
        .unwrap();
    assert_eq!(other["attached_clients"], 1);
    assert_eq!(shared["attached_clients"], 0);
    large.write(b"\x1b d");
    assert!(
        large
            .wait_exit(Duration::from_secs(10))
            .is_some_and(|s| s.success())
    );
}

#[test]
fn send_stdin_keys_and_scrollback_capture_work() {
    let env = TestEnv::new("io");
    env.start_server();
    assert_success(
        &env.run(&["session", "new", "io", "-d", "--cmd", "sh"]),
        "io session",
    );
    let sent = env.run_input(
        &["pane", "send", "-t", "io", "--stdin", "--enter"],
        "echo stdin-marker\n",
    );
    assert_success(&sent, "pane send stdin");
    env.wait_capture("io", "stdin-marker");

    let sent = env.run(&[
        "pane",
        "send",
        "-t",
        "io",
        "echo AAA; seq 1 60; echo ZZZ",
        "--enter",
    ]);
    assert_success(&sent, "pane send scrollback command");
    env.wait_capture("io", "ZZZ");
    let captured = env.capture("io");
    let full = env.run(&[
        "pane",
        "capture",
        "-t",
        "io",
        "--scrollback",
        "--lines",
        "500",
    ]);
    assert_success(&full, "capture scrollback");
    let full_text = stdout(&full);
    assert!(
        full_text.contains("AAA"),
        "scrollback lost early output: {full_text}"
    );
    assert!(full_text.contains("ZZZ"));
    assert!(captured.contains("ZZZ"));

    // Key notation: Ctrl-C terminates the foreground process.
    assert_success(
        &env.run(&["session", "new", "keyjob", "-d", "--cmd", "sleep 30"]),
        "keyjob",
    );
    let panes = env.json_output(&["pane", "list", "-t", "keyjob"]);
    let pid = panes["panes"][0]["pid"].as_u64().unwrap() as u32;
    assert!(process_alive(pid));
    // Wait until the spawned sleep is actually running/foreground before
    // interrupting it; sending C-c immediately after spawn can race process
    // setup under load.
    assert!(
        env.wait_until(3000, || {
            let panes = env.json_output(&["pane", "list", "-t", "keyjob"]);
            panes["panes"]
                .as_array()
                .and_then(|panes| panes.first())
                .is_some_and(|pane| pane["activity"]["state"] == "running")
        }),
        "keyjob never became running"
    );
    let keys = env.run(&["pane", "send", "-t", "keyjob", "--keys", "C-c"]);
    assert_success(&keys, "send ctrl-c");
    if env.session_exists("keyjob") {
        // Retry once if the foreground process group was not yet attached.
        let retry = env.run(&["pane", "send", "-t", "keyjob", "--keys", "C-c"]);
        assert_success(&retry, "retry ctrl-c");
    }
    assert!(
        env.wait_until(5000, || !env.session_exists("keyjob")),
        "session with interrupted process should close"
    );
    assert!(env.wait_until(3000, || !process_alive(pid)));
}

#[test]
fn server_restart_starts_new_process_and_terminates_sessions() {
    let env = TestEnv::new("restart");
    let first = env.start_server_json();
    let first_pid = first["pid"].as_u64().unwrap() as u32;
    assert_success(
        &env.run(&["session", "new", "before", "-d", "--cmd", "sh"]),
        "before restart",
    );
    assert!(env.session_exists("before"));
    let restart = env.run(&["server", "restart", "--yes"]);
    assert_success(&restart, "server restart");
    let status = env.json_output(&["status"]);
    let second_pid = status["pid"].as_u64().unwrap() as u32;
    assert_ne!(first_pid, second_pid);
    assert_eq!(status["sessions"], 0);
    assert!(!env.session_exists("before"));
    assert!(env.wait_until(3000, || !process_alive(first_pid)));
}
