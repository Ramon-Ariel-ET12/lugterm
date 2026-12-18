//! Black-box behavioral comparisons using the installed tmux executable.
//!
//! tmux is used only as a testing reference on an isolated temporary socket
//! directory; Lugterm never shells out to tmux in production code.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use common::{TestEnv, assert_success};

static TMUX_ID: AtomicU64 = AtomicU64::new(0);

fn tmux_available() -> bool {
    Command::new("tmux")
        .arg("-V")
        .output()
        .is_ok_and(|output| output.status.success())
}

struct TmuxServer {
    name: String,
    tmpdir: PathBuf,
}

impl TmuxServer {
    fn new(label: &str) -> Option<Self> {
        if !tmux_available() {
            eprintln!("tmux is not available; skipping black-box comparison test");
            return None;
        }
        let id = TMUX_ID.fetch_add(1, Ordering::Relaxed);
        let name = format!("lugterm-compare-{}-{id}", std::process::id());
        let tmpdir =
            std::env::temp_dir().join(format!("lugterm-tmux-{label}-{}-{id}", std::process::id()));
        let _ = fs::create_dir_all(&tmpdir);
        let server = Self { name, tmpdir };
        // Align tmux's user-visible 1-based window/pane indexing with Lugterm.
        let _ = server.run(&["start-server"]);
        let base = server.run(&["set-option", "-g", "base-index", "1"]);
        let panes = server.run(&["set-option", "-g", "pane-base-index", "1"]);
        if !base.status.success() || !panes.status.success() {
            eprintln!(
                "tmux is not available or failed to configure; skipping black-box comparison test"
            );
            return None;
        }
        Some(server)
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut command = Command::new("tmux");
        command
            .env_clear()
            .env("HOME", &self.tmpdir)
            .env("PATH", "/usr/bin:/bin:/usr/local/bin")
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("TMUX_TMPDIR", &self.tmpdir)
            .arg("-L")
            .arg(&self.name)
            .arg("-f")
            .arg("/dev/null");
        command.args(args);
        command.output().expect("run tmux")
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "tmux {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn lines(&self, args: &[&str]) -> Vec<String> {
        self.ok(args)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn window_count(&self, session: &str) -> usize {
        self.lines(&["list-windows", "-t", session, "-F", "#{window_index}"])
            .len()
    }

    fn pane_count(&self, target: &str) -> usize {
        self.lines(&["list-panes", "-t", target, "-F", "#{pane_index}"])
            .len()
    }

    fn pane_field(&self, target: &str, format: &str) -> String {
        self.ok(&["display-message", "-p", "-t", target, format])
            .trim()
            .to_owned()
    }

    fn pane_dimension(&self, target: &str, field: &str) -> u32 {
        let format = format!("#{{{field}}}");
        self.pane_field(target, &format).parse().unwrap_or(0)
    }

    fn wait_capture(&self, target: &str, needle: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = self.run(&["capture-pane", "-p", "-t", target]);
            if output.status.success() && String::from_utf8_lossy(&output.stdout).contains(needle) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for TmuxServer {
    fn drop(&mut self) {
        let _ = self.run(&["kill-server"]);
        let _ = fs::remove_dir_all(&self.tmpdir);
    }
}

fn session_names_env(env: &TestEnv) -> Vec<String> {
    env.json_output(&["session", "list"])["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|session| session["name"].as_str().unwrap().to_owned())
        .collect()
}

fn window_list(env: &TestEnv, session: &str) -> Vec<serde_json::Value> {
    env.json_output(&["window", "list", "-t", session])["windows"]
        .as_array()
        .unwrap()
        .clone()
}

fn pane_list(env: &TestEnv, target: &str) -> Vec<serde_json::Value> {
    env.json_output(&["pane", "list", "-t", target])["panes"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn session_and_window_lifecycle_matches_tmux() {
    let Some(tmux) = TmuxServer::new("sessions") else {
        return;
    };
    let env = TestEnv::new("tmux-sessions");
    env.start_server();

    // Create baseline sessions in both.
    let tmux_new = tmux.run(&["new-session", "-d", "-s", "base", "sh"]);
    assert!(tmux_new.status.success());
    let lug_new = env.run(&["session", "new", "base", "-d", "--cmd", "sh"]);
    assert_success(&lug_new, "lugterm new session");

    assert!(
        tmux.lines(&["list-sessions", "-F", "#{session_name}"])
            .contains(&"base".to_owned())
    );
    assert_eq!(session_names_env(&env), vec!["base"]);

    // New window and select window 2.
    assert!(
        tmux.run(&["new-window", "-t", "base", "-n", "extra", "sh"])
            .status
            .success()
    );
    assert_success(
        &env.run(&["window", "new", "extra", "-t", "base"]),
        "lugterm window new",
    );
    assert_eq!(tmux.window_count("base"), 2);
    assert_eq!(window_list(&env, "base").len(), 2);

    assert!(
        tmux.run(&["select-window", "-t", "base:2"])
            .status
            .success()
    );
    assert_success(
        &env.run(&["window", "select", "-t", "base", "2"]),
        "lugterm window select 2",
    );
    let tmux_active: Vec<String> = tmux.lines(&[
        "list-windows",
        "-t",
        "base",
        "-F",
        "#{window_index} #{window_active}",
    ]);
    assert!(tmux_active.contains(&"2 1".to_owned()));
    let lug_windows = window_list(&env, "base");
    let lug_active = lug_windows
        .iter()
        .find(|window| window["active"] == true)
        .expect("active window");
    assert_eq!(lug_active["index"], 2);

    // Rename window 2 in both.
    assert!(
        tmux.run(&["rename-window", "-t", "base:2", "logs"])
            .status
            .success()
    );
    assert_success(
        &env.run(&["window", "rename", "logs", "-t", "base:2"]),
        "lugterm window rename",
    );
    let tmux_names = tmux.lines(&[
        "list-windows",
        "-t",
        "base",
        "-F",
        "#{window_index}:#{window_name}",
    ]);
    assert!(tmux_names.contains(&"2:logs".to_owned()));
    let lug_windows = window_list(&env, "base");
    assert_eq!(lug_windows[1]["name"], "logs");

    // Close window 2 in both.
    assert!(tmux.run(&["kill-window", "-t", "base:2"]).status.success());
    assert_success(
        &env.run(&["window", "close", "-t", "base:2", "--yes"]),
        "lugterm window close",
    );
    assert_eq!(tmux.window_count("base"), 1);
    assert_eq!(window_list(&env, "base").len(), 1);

    // Close session in both.
    assert!(tmux.run(&["kill-session", "-t", "base"]).status.success());
    assert_success(
        &env.run(&["session", "close", "base", "--yes"]),
        "lugterm session close",
    );
    assert!(
        !tmux
            .lines(&["list-sessions", "-F", "#{session_name}"])
            .contains(&"base".to_owned())
    );
    assert!(!session_names_env(&env).contains(&"base".to_owned()));
}

#[test]
fn pane_split_focus_resize_input_capture_and_close_match_tmux() {
    let Some(tmux) = TmuxServer::new("panes") else {
        return;
    };
    let env = TestEnv::new("tmux-panes");
    env.start_server();

    // Baseline session with one pane.
    assert!(
        tmux.run(&[
            "new-session",
            "-d",
            "-s",
            "work",
            "-x",
            "80",
            "-y",
            "24",
            "sh"
        ])
        .status
        .success()
    );
    assert_success(
        &env.run(&["session", "new", "work", "-d", "--cmd", "sh"]),
        "lugterm session",
    );
    assert_eq!(tmux.pane_count("work:1"), 1);
    assert_eq!(pane_list(&env, "work").len(), 1);

    // Horizontal split (new pane to the right).
    assert!(
        tmux.run(&["split-window", "-h", "-t", "work:1", "sh"])
            .status
            .success()
    );
    assert_success(
        &env.run(&["pane", "split", "-t", "work", "--direction", "right"]),
        "lugterm split",
    );
    assert_eq!(tmux.pane_count("work:1"), 2);
    assert_eq!(pane_list(&env, "work").len(), 2);

    // Focus right pane.
    assert!(
        tmux.run(&["select-pane", "-t", "work:1.2"])
            .status
            .success()
    );
    assert_success(
        &env.run(&["pane", "focus", "-t", "work:1.1", "right"]),
        "lugterm focus right",
    );
    let tmux_focus = tmux.lines(&[
        "list-panes",
        "-t",
        "work:1",
        "-F",
        "#{pane_index} #{pane_active}",
    ]);
    assert!(tmux_focus.contains(&"2 1".to_owned()), "{tmux_focus:?}");
    let lug_panes = pane_list(&env, "work");
    assert_eq!(
        lug_panes
            .iter()
            .find(|pane| pane["active"] == true)
            .unwrap()["index"],
        2
    );

    // Grow left pane width in both.
    let tmux_width_before = tmux.pane_dimension("work:1.1", "pane_width");
    assert!(
        tmux.run(&["resize-pane", "-t", "work:1.1", "-R", "5"])
            .status
            .success()
    );
    let tmux_width_after = tmux.pane_dimension("work:1.1", "pane_width");
    assert!(tmux_width_after > tmux_width_before);

    let lug_panes = pane_list(&env, "work");
    let lug_width_before = lug_panes[0]["width"].as_u64().unwrap();
    assert_success(
        &env.run(&[
            "pane", "resize", "-t", "work:1.1", "--grow", "right", "--by", "10%",
        ]),
        "lugterm resize",
    );
    let lug_width_after = pane_list(&env, "work")[0]["width"].as_u64().unwrap();
    assert!(lug_width_after > lug_width_before);

    // Input forwarding and capture in pane 1.
    assert!(
        tmux.run(&[
            "send-keys",
            "-t",
            "work:1.1",
            "echo compare-marker",
            "Enter"
        ])
        .status
        .success()
    );
    assert!(tmux.wait_capture("work:1.1", "compare-marker"));
    assert_success(
        &env.run(&[
            "pane",
            "send",
            "-t",
            "work:1.1",
            "echo compare-marker",
            "--enter",
        ]),
        "lugterm send",
    );
    env.wait_capture("work:1.1", "compare-marker");

    // Vertical split of pane 1 shrinks its height in both.
    let tmux_height_before = tmux.pane_dimension("work:1.1", "pane_height");
    assert!(
        tmux.run(&["split-window", "-v", "-t", "work:1.1", "sh"])
            .status
            .success()
    );
    let tmux_height_after = tmux.pane_dimension("work:1.1", "pane_height");
    assert!(tmux_height_after < tmux_height_before);

    let lug_height_before = pane_list(&env, "work")[0]["height"].as_u64().unwrap();
    assert_success(
        &env.run(&["pane", "split", "-t", "work:1.1", "--direction", "down"]),
        "lugterm split down",
    );
    assert_eq!(tmux.pane_count("work:1"), 3);
    assert_eq!(pane_list(&env, "work").len(), 3);
    let lug_height_after = pane_list(&env, "work")[0]["height"].as_u64().unwrap();
    assert!(lug_height_after < lug_height_before);

    // Close a pane in both and compare counts.
    assert!(tmux.run(&["kill-pane", "-t", "work:1.1"]).status.success());
    assert_success(
        &env.run(&["pane", "close", "-t", "work:1.1", "--yes"]),
        "lugterm pane close",
    );
    assert_eq!(tmux.pane_count("work:1"), 2);
    assert_eq!(pane_list(&env, "work").len(), 2);
}
