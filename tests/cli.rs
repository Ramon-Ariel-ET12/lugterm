//! End-to-end tests for the `lugterm` binary.
//!
//! These tests run the real binary with a cleared environment so no host
//! configuration leaks into assertions.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_lugterm");

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("lugterm-test-{label}-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn lugterm<I, S>(args: I) -> Command
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = Command::new(BIN);
    command.args(args).env_clear();
    command
}

fn run(mut command: Command) -> Output {
    command.output().unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn version_flag_prints_package_version() {
    let output = run(lugterm(["--version"]));
    assert!(output.status.success());
    assert_eq!(
        stdout(&output).trim(),
        format!("lugterm {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn help_lists_implemented_commands() {
    let output = run(lugterm(["--help"]));
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("doctor"));
    assert!(text.contains("completion"));
    assert!(text.contains("--json"));
    assert!(text.contains("--verbose"));
}

#[test]
fn no_arguments_shows_help_and_usage_error_exit_code() {
    let output = run(lugterm(Vec::<&str>::new()));
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("Usage: lugterm"));
}

#[test]
fn unknown_subcommand_exits_with_usage_code() {
    let output = run(lugterm(["teleport"]));
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("unrecognized subcommand"));
}

#[test]
fn doctor_json_reports_checks_in_isolated_environment() {
    let home = TempDir::new("doctor-json");
    let mut command = lugterm(["doctor", "--json"]);
    command
        .env("HOME", home.path())
        .env("XDG_RUNTIME_DIR", home.path().join("run"));
    let output = run(command);
    assert!(
        output.status.success(),
        "doctor failed: {}",
        stderr(&output)
    );

    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    let status = report["status"].as_str().unwrap();
    assert!(matches!(status, "ok" | "warn"));

    let checks = report["checks"].as_array().unwrap();
    let names: Vec<&str> = checks
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"version"));
    assert!(names.contains(&"config_dir"));
    assert!(names.contains(&"data_dir"));
    assert!(names.contains(&"cache_dir"));
    assert!(names.contains(&"state_dir"));
    assert!(names.contains(&"socket"));
    assert!(names.contains(&"terminal"));
}

#[test]
fn doctor_human_output_is_readable() {
    let home = TempDir::new("doctor-human");
    let output = run({
        let mut command = lugterm(["doctor"]);
        command.env("HOME", home.path());
        command
    });
    assert!(output.status.success());
    let text = stdout(&output);
    assert!(text.contains("[ok] version:"));
    assert!(text.contains("config_dir"));
    assert!(text.contains("overall:"));
}

#[test]
fn doctor_creates_no_directories() {
    let home = TempDir::new("doctor-readonly");
    let output = run({
        let mut command = lugterm(["doctor"]);
        command.env("HOME", home.path());
        command
    });
    assert!(output.status.success());
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn doctor_json_fails_without_home() {
    let output = run(lugterm(["doctor", "--json"]));
    assert_eq!(output.status.code(), Some(1));

    let report: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    assert_eq!(report["status"], "fail");
    let checks = report["checks"].as_array().unwrap();
    let paths = checks
        .iter()
        .find(|check| check["name"] == "paths")
        .expect("paths check should be present");
    assert_eq!(paths["status"], "fail");
    assert!(paths["detail"].as_str().unwrap().contains("home directory"));
}

#[test]
fn human_doctor_failure_exits_one() {
    let output = run(lugterm(["doctor"]));
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(text.contains("[fail] paths:"));
}

#[test]
fn completion_generates_script_for_each_required_shell() {
    for shell in ["bash", "zsh", "fish", "nushell"] {
        let output = run(lugterm(["completion", shell]));
        assert!(
            output.status.success(),
            "completion {shell} failed: {}",
            stderr(&output)
        );
        let script = stdout(&output);
        assert!(
            script.contains("lugterm"),
            "completion script for {shell} should mention lugterm"
        );
        assert!(
            script.lines().count() > 2,
            "completion script for {shell} is unexpectedly short"
        );
    }
}

#[test]
fn completion_rejects_unknown_shell_with_usage_code() {
    let output = run(lugterm(["completion", "tcsh"]));
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("invalid value"));
}

#[test]
fn usage_errors_render_as_json_when_json_is_requested() {
    let output = run(lugterm(["completion", "tcsh", "--json"]));
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());

    let error: serde_json::Value = serde_json::from_str(&stderr(&output)).unwrap();
    assert_eq!(error["error"]["code"], "usage_error");
    assert_eq!(error["error"]["exit"], 2);
    assert!(error["error"]["message"].as_str().unwrap().contains("tcsh"));
}

#[test]
fn usage_errors_stay_human_readable_without_json() {
    let output = run(lugterm(["completion", "tcsh"]));
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let text = stderr(&output);
    assert!(text.contains("invalid value"));
    assert!(!text.starts_with('{'));
}
