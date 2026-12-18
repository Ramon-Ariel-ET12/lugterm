#![allow(dead_code)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const BIN: &str = env!("CARGO_BIN_EXE_lugterm");

/// Binary under test. Defaults to Cargo's debug binary; set `LUGTERM_TEST_BIN`
/// to validate a Release build through the same integration harness.
pub fn binary_path() -> String {
    std::env::var("LUGTERM_TEST_BIN").unwrap_or_else(|_| BIN.to_owned())
}

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub struct TestEnv {
    pub root: PathBuf,
    pub socket: PathBuf,
}

impl TestEnv {
    pub fn new(label: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("lugterm-it-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["", "run", "config", "data", "state", "cache"] {
            let _ = fs::create_dir_all(root.join(dir));
        }
        let socket = root.join("sock");
        Self { root, socket }
    }

    pub fn base_command(&self) -> Command {
        let mut command = Command::new(binary_path());
        command
            .env_clear()
            .env("HOME", &self.root)
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("PATH", "/usr/bin:/bin:/usr/local/bin")
            .env("LANG", "C.UTF-8")
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_STATE_HOME", self.root.join("state"))
            .env("XDG_CACHE_HOME", self.root.join("cache"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("LUGTERM_SOCKET", &self.socket)
            .arg("--socket")
            .arg(&self.socket);
        command
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = self.base_command();
        command.args(args);
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().expect("spawn lugterm")
    }

    pub fn run_input(&self, args: &[&str], input: &str) -> Output {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn lugterm");
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(input.as_bytes());
        }
        child.wait_with_output().expect("wait lugterm")
    }

    pub fn run_with_config(&self, config: Option<&Path>, args: &[&str]) -> Output {
        let mut command = Command::new(binary_path());
        command
            .env_clear()
            .env("HOME", &self.root)
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("PATH", "/usr/bin:/bin:/usr/local/bin")
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_STATE_HOME", self.root.join("state"))
            .env("XDG_CACHE_HOME", self.root.join("cache"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .arg("--socket")
            .arg(&self.socket);
        if let Some(config) = config {
            command.arg("--config").arg(config);
        }
        command.args(args);
        command.output().expect("spawn lugterm")
    }

    pub fn start_server(&self) -> Output {
        self.run(&["server", "start"])
    }

    pub fn start_server_json(&self) -> serde_json::Value {
        let output = self.run(&["--json", "server", "start"]);
        assert_success(&output, "server start --json");
        serde_json::from_slice(&output.stdout).expect("status json")
    }

    pub fn stop_server(&self) {
        let _ = self.run(&["server", "stop", "--yes"]);
    }

    pub fn json_output(&self, args: &[&str]) -> serde_json::Value {
        let mut full = vec!["--json"];
        full.extend_from_slice(args);
        let output = self.run(&full);
        assert_success(&output, &format!("{args:?}"));
        serde_json::from_slice(&output.stdout).expect("valid json output")
    }

    pub fn wait_until<F: FnMut() -> bool>(&self, timeout_ms: u64, mut condition: F) -> bool {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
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

    pub fn capture(&self, target: &str) -> String {
        let output = self.run(&["pane", "capture", "-t", target]);
        assert_success(&output, "pane capture");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    pub fn wait_capture(&self, target: &str, needle: &str) -> String {
        let mut last = String::new();
        let found = self.wait_until(10_000, || {
            let output = self.run(&["pane", "capture", "-t", target]);
            if output.status.success() {
                last = String::from_utf8_lossy(&output.stdout).into_owned();
                last.contains(needle)
            } else {
                false
            }
        });
        assert!(found, "expected '{needle}' in capture, got:\n{last}");
        last
    }

    pub fn session_exists(&self, name: &str) -> bool {
        let output = self.run(&["--json", "session", "list"]);
        if !output.status.success() {
            return false;
        }
        let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        value
            .get("sessions")
            .and_then(|sessions| sessions.as_array())
            .is_some_and(|sessions| sessions.iter().any(|s| s["name"] == name))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        if self.socket.exists() {
            let _ = self.run(&["server", "stop", "--yes"]);
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn assert_success(output: &Output, context: &str) {
    assert!(
        output.status.success(),
        "{context} failed: {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
