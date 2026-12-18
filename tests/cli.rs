//! End-to-end tests for the `lugterm` binary.
//!
//! These tests run the real binary with a cleared environment so no host
//! configuration leaks into assertions.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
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

fn run_args(args: &[&str]) -> Output {
    run(lugterm(args))
}

fn run_with_home(args: &[&str], home: &Path) -> Output {
    let mut command = lugterm(args);
    command
        .env("HOME", home)
        .env("XDG_RUNTIME_DIR", home.join("run"));
    run(command)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn assert_success(output: &Output, context: &str) -> String {
    assert!(
        output.status.success(),
        "{context} failed with {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        stdout(output),
        stderr(output)
    );
    stdout(output)
}

fn parse_json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).expect("valid JSON")
}

fn object_keys(value: &serde_json::Value) -> Vec<String> {
    value
        .as_object()
        .expect("object")
        .keys()
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .collect()
}

fn sorted_keys(value: &serde_json::Value) -> Vec<String> {
    let mut keys = object_keys(value);
    keys.sort();
    keys
}

#[test]
fn version_flag_prints_package_version() {
    let output = run_args(&["--version"]);
    assert!(output.status.success());
    assert_eq!(
        stdout(&output).trim(),
        format!("lugterm {}", env!("CARGO_PKG_VERSION"))
    );
    assert!(stderr(&output).is_empty());
}

#[test]
fn no_arguments_prints_root_help_and_succeeds() {
    let output = run_args(&[]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stderr(&output).is_empty());
    let text = stdout(&output);
    assert!(text.contains("USAGE:"));
    assert!(text.contains("IMPLEMENTED COMMANDS:"));
    assert!(text.contains("PLANNED COMMANDS"));
    assert!(text.contains("GLOBAL OPTIONS:"));
    assert!(text.contains("EXAMPLES:"));
    assert!(text.contains("help --all"));
}

#[test]
fn help_flags_and_help_command_match_root_help() {
    let bare = stdout(&run_args(&[]));
    for args in [vec!["--help"], vec!["-h"], vec!["help"]] {
        let output = run_args(&args);
        assert_eq!(output.status.code(), Some(0), "args: {args:?}");
        assert!(stderr(&output).is_empty(), "args: {args:?}");
        assert_eq!(stdout(&output), bare, "args: {args:?}");
    }
}

#[test]
fn root_help_documents_commands_aliases_options_and_guidance() {
    let output = run_args(&["--help"]);
    let text = assert_success(&output, "root help");

    for expected in [
        "doctor, doc",
        "completion, comp",
        "commands",
        "help",
        "man",
        "session, s",
        "window, w",
        "pane, p",
        "buffer, b",
        "config, cfg",
        "server, srv",
        "hook, hk",
        "status, st",
        "new",
        "ls",
        "attach, a",
        "detach",
        "kill",
        "split",
        "-t, --target <TARGET>",
        "-o, --output <FORMAT>",
        "--json",
        "-q, --quiet",
        "-v, --verbose",
        "-y, --yes",
        "-f, --force",
        "--dry-run",
        "--color <WHEN>",
        "--config <PATH>",
        "--socket <PATH>",
        "--timeout <TIME>",
        "-h, --help",
        "-V, --version",
        "Use 'lugterm <COMMAND> --help'",
        "Use 'lugterm help --all'",
    ] {
        assert!(text.contains(expected), "root help missing: {expected}");
    }
    assert!(text.contains("not operational in this build"));
}

#[test]
fn help_all_renders_complete_reference() {
    let output = run_args(&["help", "--all"]);
    let text = assert_success(&output, "help --all");

    for expected in [
        "GLOBAL OPTIONS",
        "IMPLEMENTED COMMANDS",
        "PLANNED COMMANDS (registered; not operational in this build)",
        "lugterm doctor [OPTIONS]",
        "lugterm completion [OPTIONS] <SHELL>",
        "lugterm commands [OPTIONS]",
        "lugterm help [OPTIONS] [COMMAND]...",
        "lugterm man [OPTIONS] [COMMAND]...",
        "lugterm session [OPTIONS] <COMMAND>",
        "lugterm session new [OPTIONS] [NAME]",
        "lugterm session close [OPTIONS] [SESSION]...",
        "lugterm window reorder [OPTIONS]",
        "lugterm pane split [OPTIONS]",
        "lugterm pane resize [OPTIONS]",
        "lugterm pane capture [OPTIONS]",
        "lugterm buffer paste [OPTIONS] <NAME>",
        "lugterm config validate [OPTIONS] [FILE]",
        "lugterm server restart [OPTIONS]",
        "lugterm hook add [OPTIONS] --run <COMMAND> <EVENT>",
        "lugterm status [OPTIONS]",
        "--direction <DIRECTION>",
        "[default: right]",
        "[possible values: right, down, left, up]",
        "--effective",
        "aliases: new, s n, s new, session n",
        "status: implemented",
        "status: planned",
        "the session runtime is not implemented yet",
    ] {
        assert!(text.contains(expected), "help --all missing: {expected}");
    }
}

#[test]
fn help_all_rejects_command_path() {
    let output = run_args(&["help", "--all", "session"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    assert!(stderr(&output).contains("cannot combine --all with a command path"));
}

#[test]
fn commands_lists_implemented_by_default() {
    let output = run_args(&["commands"]);
    let text = assert_success(&output, "commands");
    assert!(text.contains("IMPLEMENTED COMMANDS"));
    for expected in [
        "doctor",
        "completion",
        "commands",
        "help",
        "man",
        "doc",
        "comp",
    ] {
        assert!(
            text.contains(expected),
            "commands output missing {expected}"
        );
    }
    assert!(!text.contains("session new"));
    assert!(text.contains("commands --all"));
}

#[test]
fn commands_all_includes_planned_entries_and_aliases() {
    let output = run_args(&["commands", "--all"]);
    let text = assert_success(&output, "commands --all");
    assert!(text.contains("PLANNED COMMANDS"));
    for expected in [
        "session new",
        "s n",
        "pane split",
        "p sp",
        "config validate",
        "server status",
        "hook add",
        "status",
    ] {
        assert!(text.contains(expected), "commands --all missing {expected}");
    }
}

#[test]
fn commands_json_has_stable_envelope_and_only_implemented_by_default() {
    let output = run_args(&["commands", "--json"]);
    let text = assert_success(&output, "commands --json");
    assert!(stderr(&output).is_empty());
    let value = parse_json(&text);
    assert_eq!(
        sorted_keys(&value),
        vec![
            "data".to_owned(),
            "ok".to_owned(),
            "schema_version".to_owned()
        ]
    );
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["ok"], true);
    let commands = value["data"]["commands"].as_array().unwrap();
    assert!(commands.len() >= 5);
    for command in commands {
        assert_eq!(command["status"], "implemented");
        assert_eq!(
            sorted_keys(command),
            vec![
                "aliases".to_owned(),
                "kind".to_owned(),
                "path".to_owned(),
                "status".to_owned(),
                "summary".to_owned()
            ]
        );
    }
    let doctor = commands
        .iter()
        .find(|command| command["path"] == "doctor")
        .expect("doctor entry");
    assert_eq!(doctor["aliases"], serde_json::json!(["doc"]));
    assert_eq!(doctor["kind"], "command");
}

#[test]
fn commands_all_json_exposes_planned_commands_and_aliases() {
    let output = run_args(&["commands", "--all", "--json"]);
    let value = parse_json(&assert_success(&output, "commands --all --json"));
    let commands = value["data"]["commands"].as_array().unwrap();

    let session = commands
        .iter()
        .find(|command| command["path"] == "session")
        .unwrap();
    assert_eq!(session["kind"], "group");
    assert_eq!(session["status"], "planned");
    assert_eq!(session["aliases"], serde_json::json!(["s"]));

    let session_new = commands
        .iter()
        .find(|command| command["path"] == "session new")
        .unwrap();
    assert_eq!(session_new["kind"], "command");
    assert_eq!(session_new["status"], "planned");
    let aliases = session_new["aliases"].as_array().unwrap();
    for expected in ["new", "s n", "s new", "session n"] {
        assert!(
            aliases.iter().any(|alias| alias == expected),
            "missing alias {expected}: {aliases:?}"
        );
    }

    let doctor = commands
        .iter()
        .find(|command| command["path"] == "doctor")
        .unwrap();
    assert_eq!(doctor["status"], "implemented");
}

#[test]
fn commands_jsonl_emits_one_envelope_per_line() {
    let output = run_args(&["commands", "--all", "-o", "jsonl"]);
    let text = assert_success(&output, "commands --all -o jsonl");
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() >= 60);
    for line in &lines {
        let value = parse_json(line);
        assert_eq!(
            sorted_keys(&value),
            vec![
                "data".to_owned(),
                "ok".to_owned(),
                "schema_version".to_owned()
            ]
        );
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["ok"], true);
        assert!(value["data"]["path"].as_str().is_some());
    }
}

#[test]
fn nested_help_works_for_every_registered_command() {
    let listing = run_args(&["commands", "--all", "--json"]);
    let value = parse_json(&assert_success(&listing, "commands listing"));
    let commands = value["data"]["commands"].as_array().unwrap();
    assert!(commands.len() >= 60);

    for command in commands {
        let path = command["path"].as_str().unwrap();
        let status = command["status"].as_str().unwrap();
        let mut args: Vec<&str> = path.split(' ').collect();
        args.push("--help");
        let output = run_args(&args);
        let text = assert_success(&output, &format!("help for {path}"));
        assert!(stderr(&output).is_empty(), "help for {path} wrote stderr");
        assert!(
            text.contains("Usage: lugterm"),
            "help for {path} has no usage"
        );
        assert!(
            text.contains(&format!("Status: {status}")),
            "help for {path} missing status {status}"
        );
        if status == "planned" {
            assert!(
                text.contains("Not operational:"),
                "planned help for {path} missing banner"
            );
        }
    }
}

#[test]
fn help_for_aliases_matches_canonical_help() {
    let canonical = stdout(&run_args(&["session", "new", "--help"]));
    for alias_args in [
        vec!["s", "n", "--help"],
        vec!["new", "--help"],
        vec!["help", "session", "new"],
        vec!["help", "s", "n"],
        vec!["help", "new"],
    ] {
        let output = run_args(&alias_args);
        assert_eq!(output.status.code(), Some(0), "args: {alias_args:?}");
        assert_eq!(stdout(&output), canonical, "args: {alias_args:?}");
    }

    let domain = stdout(&run_args(&["session", "--help"]));
    assert_eq!(stdout(&run_args(&["s", "--help"])), domain);
    assert_eq!(stdout(&run_args(&["help", "s"])), domain);
    assert!(domain.contains("Aliases: s"));
}

#[test]
fn nested_group_help_lists_subcommands_and_aliases() {
    for (args, expected) in [
        (
            vec!["session", "--help"],
            vec!["new", "n", "list", "ls", "attach", "close"],
        ),
        (
            vec!["window", "--help"],
            vec!["new", "list", "select", "reorder", "move"],
        ),
        (
            vec!["pane", "--help"],
            vec!["split", "sp", "focus", "resize", "rs", "capture"],
        ),
        (
            vec!["config", "--help"],
            vec!["path", "show", "get", "validate"],
        ),
        (
            vec!["buffer", "--help"],
            vec!["list", "show", "paste", "delete"],
        ),
        (
            vec!["server", "--help"],
            vec!["start", "run", "stop", "restart", "reload", "status"],
        ),
        (
            vec!["hook", "--help"],
            vec!["list", "add", "remove", "test"],
        ),
    ] {
        let output = run_args(&args);
        let text = assert_success(&output, &format!("help {args:?}"));
        for item in expected {
            assert!(text.contains(item), "help {args:?} missing {item}");
        }
        assert!(text.contains("Status: planned"));
    }
}

#[test]
fn leaf_help_documents_options_defaults_and_examples() {
    let split = stdout(&run_args(&["pane", "split", "--help"]));
    for expected in [
        "-D, --direction <DIRECTION>",
        "[default: right]",
        "[possible values: right, down, left, up]",
        "-s, --size <SIZE>",
        "--cwd <PATH>",
        "--cmd <COMMAND>",
        "--no-focus",
        "EXAMPLES:",
        "lugterm split --direction left",
        "Aliases: p sp, p split, pane sp, split",
    ] {
        assert!(
            split.contains(expected),
            "pane split help missing {expected}"
        );
    }

    let resize = stdout(&run_args(&["pane", "resize", "--help"]));
    for expected in [
        "--grow <DIRECTION>",
        "--shrink <DIRECTION>",
        "--by <AMOUNT>",
        "EXAMPLES:",
        "lugterm pane resize --grow right --by 10%",
    ] {
        assert!(
            resize.contains(expected),
            "pane resize help missing {expected}"
        );
    }

    let validate = stdout(&run_args(&["config", "validate", "--help"]));
    assert!(validate.contains("FILE"));
    assert!(validate.contains("EXAMPLES:"));
    assert!(validate.contains("lugterm config validate"));

    let doctor = stdout(&run_args(&["doctor", "--help"]));
    assert!(doctor.contains("Status: implemented"));
    assert!(doctor.contains("Aliases: doc"));
    assert!(!doctor.contains("Not operational:"));
}

#[test]
fn help_for_unknown_topic_suggests_commands() {
    let output = run_args(&["help", "attch"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let text = stderr(&output);
    assert!(text.contains("unknown command 'attch'"));
    assert!(text.contains("Did you mean:"));
    assert!(text.contains("lugterm attach"));
    assert!(text.contains("lugterm session attach"));

    let nested = run_args(&["help", "pane", "splt"]);
    assert_eq!(nested.status.code(), Some(2));
    assert!(stderr(&nested).contains("lugterm pane split"));
}

#[test]
fn unknown_subcommand_produces_deterministic_suggestions() {
    let output = run_args(&["attch"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let text = stderr(&output);
    assert!(text.contains("unrecognized subcommand 'attch'"));
    assert!(text.contains("Did you mean:"));
    assert!(text.contains("lugterm attach"));
    assert!(text.contains("lugterm session attach"));

    let nested = run_args(&["pane", "splt"]);
    assert_eq!(nested.status.code(), Some(2));
    let nested_text = stderr(&nested);
    assert!(nested_text.contains("lugterm split"));
    assert!(nested_text.contains("lugterm pane split"));

    let unknown = run_args(&["teleport"]);
    assert_eq!(unknown.status.code(), Some(2));
}

#[test]
fn unknown_option_suggests_long_flag() {
    let output = run_args(&["doctor", "--colour"]);
    assert_eq!(output.status.code(), Some(2));
    let text = stderr(&output);
    assert!(text.contains("--colour"));
    assert!(text.contains("lugterm doctor --color"));
    assert!(text.contains("Run 'lugterm doctor --help'"));
}

#[test]
fn ambiguous_or_partial_commands_are_not_silently_inferred() {
    let output = run_args(&["sess"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let text = stderr(&output);
    assert!(text.contains("unrecognized subcommand 'sess'"));
    assert!(text.contains("lugterm session"));
}

#[test]
fn missing_required_argument_points_to_command_help() {
    let output = run_args(&["config", "get"]);
    assert_eq!(output.status.code(), Some(2));
    let text = stderr(&output);
    assert!(text.contains("<KEY>"));
    assert!(text.contains("Run 'lugterm config get --help'"));
}

#[test]
fn machine_output_is_rejected_for_human_only_commands() {
    for args in [
        vec!["--json"],
        vec!["--json", "completion", "bash"],
        vec!["--json", "help"],
        vec!["-o", "jsonl", "man"],
    ] {
        let output = run_args(&args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(stdout(&output).is_empty(), "args: {args:?}");
        let value = parse_json(&stderr(&output));
        assert_eq!(value["error"]["code"], "usage_error");
        let message = value["error"]["message"].as_str().unwrap();
        assert!(
            message.contains("not supported") || message.contains("requires a command"),
            "args: {args:?}, message: {message}"
        );
    }
}

#[test]
fn usage_errors_render_json_with_suggestions() {
    let output = run_args(&["attch", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let value = parse_json(&stderr(&output));
    assert_eq!(value["error"]["code"], "usage_error");
    assert_eq!(value["error"]["exit"], 2);
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("attch")
    );
    let suggestions = value["error"]["suggestions"].as_array().unwrap();
    assert!(suggestions.iter().any(|item| item == "lugterm attach"));
    assert!(
        suggestions
            .iter()
            .any(|item| item == "lugterm session attach")
    );
}

#[test]
fn usage_errors_stay_human_readable_without_json() {
    let output = run_args(&["completion", "tcsh"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let text = stderr(&output);
    assert!(text.contains("invalid value"));
    assert!(!text.starts_with('{'));
}

#[test]
fn completion_rejects_unknown_shell_with_usage_code() {
    let output = run_args(&["completion", "tcsh"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("invalid value"));
}

#[test]
fn doctor_json_reports_checks_in_isolated_environment() {
    let home = TempDir::new("doctor-json");
    let output = run_with_home(&["doctor", "--json"], home.path());
    let text = assert_success(&output, "doctor --json");
    assert!(stderr(&output).is_empty());

    let report = parse_json(&text);
    assert_eq!(
        sorted_keys(&report),
        vec![
            "checks".to_owned(),
            "status".to_owned(),
            "version".to_owned()
        ]
    );
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
    let status = report["status"].as_str().unwrap();
    assert!(matches!(status, "ok" | "warn"));

    let checks = report["checks"].as_array().unwrap();
    for check in checks {
        assert_eq!(
            sorted_keys(check),
            vec!["detail".to_owned(), "name".to_owned(), "status".to_owned()]
        );
    }
    let names: Vec<&str> = checks
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    for expected in [
        "version",
        "config_dir",
        "data_dir",
        "cache_dir",
        "state_dir",
        "socket",
        "terminal",
    ] {
        assert!(names.contains(&expected), "missing check {expected}");
    }
}

#[test]
fn doctor_human_output_is_readable() {
    let home = TempDir::new("doctor-human");
    let output = run_with_home(&["doctor"], home.path());
    let text = assert_success(&output, "doctor");
    assert!(text.contains("[ok] version:"));
    assert!(text.contains("config_dir"));
    assert!(text.contains("overall:"));
    assert!(!text.contains('\x1b'));
}

#[test]
fn doctor_creates_no_directories() {
    let home = TempDir::new("doctor-readonly");
    let output = run_with_home(&["doctor"], home.path());
    assert!(output.status.success());
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn doctor_json_fails_without_home() {
    let output = run_args(&["doctor", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let report = parse_json(&stdout(&output));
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
    let output = run_args(&["doctor"]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(text.contains("[fail] paths:"));
}

#[test]
fn doctor_supports_output_format_options() {
    let home = TempDir::new("doctor-formats");
    let json = run_with_home(&["doctor", "-o", "json"], home.path());
    let compact = run_with_home(&["doctor", "--json"], home.path());
    assert_eq!(
        parse_json(&assert_success(&json, "-o json")),
        parse_json(&stdout(&compact))
    );

    let human = run_with_home(&["doctor", "--output", "human"], home.path());
    assert!(assert_success(&human, "--output human").contains("[ok] version:"));

    let jsonl = run_with_home(&["doctor", "-o", "jsonl"], home.path());
    let text = assert_success(&jsonl, "-o jsonl");
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() >= 7);
    for line in lines {
        let value = parse_json(line);
        assert_eq!(value["schema_version"], 1);
        assert!(value["ok"].is_boolean());
        assert!(value["data"]["name"].is_string());
        assert!(value["data"]["status"].is_string());
        assert!(value["data"]["detail"].is_string());
    }
}

#[test]
fn doctor_applies_socket_and_config_overrides() {
    let home = TempDir::new("doctor-overrides");
    let config = home.path().join("config.kdl");
    fs::write(&config, b"// example").unwrap();
    let socket = home.path().join("custom.sock");

    let mut command = lugterm([
        "doctor",
        "--json",
        "--socket",
        socket.to_str().unwrap(),
        "--config",
        config.to_str().unwrap(),
    ]);
    command.env("HOME", home.path());
    let output = run(command);
    let report = parse_json(&assert_success(&output, "doctor overrides"));
    let checks = report["checks"].as_array().unwrap();
    let socket_check = checks.iter().find(|c| c["name"] == "socket").unwrap();
    assert!(
        socket_check["detail"]
            .as_str()
            .unwrap()
            .contains("custom.sock")
    );
    let config_check = checks.iter().find(|c| c["name"] == "config_file").unwrap();
    assert_eq!(config_check["status"], "ok");

    let mut command = lugterm([
        "doctor",
        "--json",
        "--config",
        home.path().join("missing.kdl").to_str().unwrap(),
    ]);
    command.env("HOME", home.path());
    let missing = run(command);
    let report = parse_json(&assert_success(&missing, "doctor missing config"));
    let config_check = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "config_file")
        .unwrap();
    assert_eq!(config_check["status"], "warn");
}

#[test]
fn doctor_alias_doc_works() {
    let home = TempDir::new("doctor-alias");
    let output = run_with_home(&["doc", "--json"], home.path());
    let report = parse_json(&assert_success(&output, "doc alias"));
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn global_options_are_accepted_before_and_after_subcommands() {
    let home = TempDir::new("global-options");
    let args = [
        "-q",
        "-vv",
        "--yes",
        "--force",
        "--dry-run",
        "--timeout",
        "5s",
        "-t",
        "dev",
        "--json",
        "doctor",
    ];
    let output = run_with_home(&args, home.path());
    let report = parse_json(&assert_success(&output, "global options before"));
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));

    let after = run_with_home(
        &[
            "doctor",
            "--quiet",
            "--verbose",
            "--timeout=500ms",
            "--target",
            "dev",
            "-o",
            "json",
        ],
        home.path(),
    );
    let report = parse_json(&assert_success(&after, "global options after"));
    assert_eq!(report["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn invalid_global_option_values_and_combinations_fail() {
    for args in [
        vec!["--timeout", "nope", "doctor"],
        vec!["--timeout", "0s", "doctor"],
        vec!["--color", "rainbow", "doctor"],
        vec!["--output", "xml", "doctor"],
        vec!["--json", "-o", "human", "doctor"],
        vec!["--json", "-o", "jsonl", "doctor"],
    ] {
        let output = run_args(&args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(stdout(&output).is_empty(), "args: {args:?}");
        assert!(!stderr(&output).is_empty(), "args: {args:?}");
    }
}

#[test]
fn double_dash_ends_option_parsing() {
    let completion = run_args(&["completion", "--", "bash"]);
    assert!(completion.status.success());
    assert!(stdout(&completion).contains("lugterm"));

    let planned = run_args(&["session", "new", "--", "--weird-name"]);
    assert_eq!(planned.status.code(), Some(9));
    assert!(stderr(&planned).contains("'session new' is planned"));
}

#[test]
fn color_controls_apply_to_human_output_only() {
    let home = TempDir::new("color-controls");
    let always = run_with_home(&["doctor", "--color", "always"], home.path());
    assert!(assert_success(&always, "doctor color always").contains('\x1b'));

    let never = run_with_home(&["doctor", "--color", "never"], home.path());
    assert!(!assert_success(&never, "doctor color never").contains('\x1b'));

    let default_pipe = run_with_home(&["doctor"], home.path());
    assert!(!assert_success(&default_pipe, "doctor piped").contains('\x1b'));

    let json = run_with_home(&["doctor", "--json", "--color", "always"], home.path());
    let text = assert_success(&json, "doctor json color always");
    assert!(!text.contains('\x1b'));
    parse_json(&text);

    let commands = run_with_home(&["commands", "--color", "always"], home.path());
    assert!(assert_success(&commands, "commands color always").contains('\x1b'));
    let commands_plain = run_with_home(&["commands", "--color", "never"], home.path());
    assert!(!assert_success(&commands_plain, "commands color never").contains('\x1b'));
}

#[test]
fn no_color_environment_disables_auto_color() {
    let home = TempDir::new("no-color");
    let mut command = lugterm(["doctor"]);
    command.env("HOME", home.path()).env("NO_COLOR", "1");
    let output = run(command);
    assert!(!assert_success(&output, "doctor NO_COLOR").contains('\x1b'));

    // An explicit --color always overrides NO_COLOR.
    let mut command = lugterm(["doctor", "--color", "always"]);
    command.env("HOME", home.path()).env("NO_COLOR", "1");
    let forced = run(command);
    assert!(assert_success(&forced, "doctor --color always NO_COLOR").contains('\x1b'));
}

#[test]
fn quiet_and_verbose_are_accepted_without_polluting_data() {
    let home = TempDir::new("quiet-verbose");
    let output = run_with_home(&["-q", "doctor", "--json"], home.path());
    let text = assert_success(&output, "-q doctor --json");
    assert!(stderr(&output).is_empty());
    parse_json(&text);

    let verbose = run_with_home(&["-v", "doctor", "--json"], home.path());
    let text = assert_success(&verbose, "-v doctor --json");
    parse_json(&text);
    let diagnostics = stderr(&verbose);
    assert!(
        diagnostics.contains("dispatching command"),
        "verbose stderr: {diagnostics}"
    );
    assert!(
        !diagnostics.contains("\"version\""),
        "logs must not duplicate data on stdout"
    );

    // Quiet takes precedence over verbose when LUGTERM_LOG is not set.
    let quiet_verbose = run_with_home(&["-q", "-v", "doctor", "--json"], home.path());
    assert_success(&quiet_verbose, "-q -v doctor --json");
    assert!(stderr(&quiet_verbose).is_empty());
}

#[test]
fn completion_generates_scripts_with_commands_aliases_and_options() {
    for shell in ["bash", "zsh", "fish", "nushell"] {
        let output = run_args(&["completion", shell]);
        let script = assert_success(&output, &format!("completion {shell}"));
        for expected in [
            "lugterm",
            "doctor",
            "session",
            "pane",
            "attach",
            "split",
            "completion",
            "output",
            "color",
        ] {
            assert!(
                script.contains(expected),
                "completion script for {shell} missing {expected}"
            );
        }
        match shell {
            "bash" => {
                assert!(
                    script.contains("lugterm,doc)"),
                    "bash completion missing doc alias"
                );
                assert!(
                    script.contains("lugterm,s)"),
                    "bash completion missing session alias"
                );
                assert!(
                    script.contains("--target"),
                    "bash completion missing --target"
                );
                assert!(
                    script.contains("--color"),
                    "bash completion missing --color"
                );
            }
            "zsh" => {
                assert!(script.contains("'doc:Diagnose environment and installation'"));
                assert!(script.contains("'s:Create, manage, and switch sessions'"));
                assert!(script.contains("--target"));
                assert!(script.contains("--color"));
            }
            "fish" => {
                assert!(script.contains("-a \"doc\""));
                assert!(
                    script.contains("-l target"),
                    "fish completion missing --target"
                );
                assert!(
                    script.contains("-l color"),
                    "fish completion missing --color"
                );
            }
            "nushell" => {
                assert!(script.contains("export extern \"lugterm doc\" ["));
                assert!(script.contains("export extern \"lugterm s n\" ["));
                assert!(script.contains("export extern \"lugterm new\" ["));
                assert!(script.contains("--target"));
                assert!(script.contains("--color"));
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn completion_alias_comp_works() {
    let output = run_args(&["comp", "bash"]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("lugterm"));
}

#[test]
fn planned_commands_fail_explicitly_with_exit_code_nine() {
    for (args, canonical) in [
        (vec!["session", "new", "dev"], "session new"),
        (vec!["new", "dev"], "session new"),
        (vec!["s", "n", "dev"], "session new"),
        (vec!["pane", "split", "--direction", "down"], "pane split"),
        (vec!["split", "--direction", "down"], "pane split"),
        (vec!["p", "sp", "--direction", "down"], "pane split"),
        (vec!["config", "validate"], "config validate"),
        (vec!["server", "restart"], "server restart"),
        (vec!["status"], "status"),
        (vec!["ls"], "session list"),
        (vec!["a", "dev"], "session attach"),
        (vec!["kill", "dev"], "session close"),
    ] {
        let output = run_args(&args);
        assert_eq!(output.status.code(), Some(9), "args: {args:?}");
        assert!(stdout(&output).is_empty(), "args: {args:?}");
        let text = stderr(&output);
        assert!(
            text.contains(&format!("'{canonical}' is planned")),
            "args {args:?} should report canonical '{canonical}': {text}"
        );
        assert!(
            text.contains("hint: run 'lugterm commands --all'"),
            "args: {args:?}"
        );
    }
}

#[test]
fn planned_commands_render_structured_json_errors() {
    let output = run_args(&["--json", "session", "new", "dev"]);
    assert_eq!(output.status.code(), Some(9));
    assert!(stdout(&output).is_empty());
    let value = parse_json(&stderr(&output));
    assert_eq!(value["error"]["code"], "not_implemented");
    assert_eq!(value["error"]["exit"], 9);
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("session new")
    );
    assert!(
        value["error"]["hint"]
            .as_str()
            .unwrap()
            .contains("commands --all")
    );
}

#[test]
fn planned_arguments_are_validated_before_reporting_not_implemented() {
    for args in [
        vec!["pane", "split", "--direction", "diagonal"],
        vec!["pane", "resize", "--by", "10%"],
        vec![
            "pane", "resize", "--grow", "right", "--shrink", "left", "--by", "5",
        ],
        vec!["pane", "split", "--size", "0"],
        vec!["pane", "split", "--size", "101%"],
        vec!["window", "reorder", "--index", "1", "--before", "dev:2"],
        vec![
            "pane", "move", "--to", "dev:3", "--index", "1", "--before", "dev:1",
        ],
        vec!["pane", "capture", "--to-buffer", "b", "--to", "f"],
        vec!["pane", "send"],
        vec!["pane", "zoom", "--on", "--off"],
        vec!["config", "get"],
        vec!["hook", "add", "event-only"],
    ] {
        let output = run_args(&args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(stdout(&output).is_empty(), "args: {args:?}");
        assert!(!stderr(&output).is_empty(), "args: {args:?}");
    }
}

#[test]
fn man_generates_roff_pages() {
    let root = run_args(&["man"]);
    let root_text = assert_success(&root, "man");
    assert!(root_text.contains(".TH LUGTERM 1"));
    assert!(root_text.contains("lugterm"));
    assert!(root_text.contains("session"));
    assert!(root_text.contains("doctor"));

    let split = run_args(&["man", "pane", "split"]);
    let split_text = assert_success(&split, "man pane split");
    assert!(split_text.contains(".TH LUGTERM-PANE-SPLIT 1"));
    assert!(split_text.contains("lugterm pane split"));
    assert!(split_text.contains("\\-\\-direction"));

    let canonical = stdout(&run_args(&["man", "session", "new"]));
    assert_eq!(stdout(&run_args(&["man", "s", "n"])), canonical);
    assert_eq!(stdout(&run_args(&["man", "new"])), canonical);

    let unknown = run_args(&["man", "attch"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(stderr(&unknown).contains("Did you mean:"));
    assert!(stderr(&unknown).contains("lugterm attach"));
}

#[test]
fn root_help_and_human_output_have_no_ansi_when_piped() {
    let home = TempDir::new("no-ansi");
    for args in [vec!["--help"], vec!["commands"], vec!["commands", "--all"]] {
        let output = run_with_home(&args, home.path());
        assert!(!assert_success(&output, &format!("{args:?}")).contains('\x1b'));
    }
}

#[test]
fn short_version_flag_matches_long_version() {
    let output = run_args(&["-V"]);
    assert!(output.status.success());
    assert_eq!(stdout(&output), stdout(&run_args(&["--version"])));
}

#[test]
fn help_flag_applies_to_the_command_active_at_that_point() {
    let root = stdout(&run_args(&[]));
    assert_eq!(stdout(&run_args(&["--help", "doctor"])), root);
    assert_eq!(stdout(&run_args(&["-h", "session", "new"])), root);

    let pane = stdout(&run_args(&["pane", "--help"]));
    assert_eq!(stdout(&run_args(&["pane", "--help", "split"])), pane);
    assert_eq!(stdout(&run_args(&["-h", "pane", "split"])), root);
}

#[test]
fn global_options_work_between_group_and_verb() {
    let planned = run_args(&["pane", "-t", "dev", "split", "--direction", "down"]);
    assert_eq!(planned.status.code(), Some(9));
    assert!(stderr(&planned).contains("'pane split' is planned"));

    let json = run_args(&["pane", "-o", "json", "split"]);
    assert_eq!(json.status.code(), Some(9));
    assert!(stdout(&json).is_empty());
    let value = parse_json(&stderr(&json));
    assert_eq!(value["error"]["code"], "not_implemented");
}

#[test]
fn json_mode_detection_handles_double_dash_and_short_clusters() {
    let dash = run_args(&["completion", "--", "--json"]);
    assert_eq!(dash.status.code(), Some(2));
    let dash_err = stderr(&dash);
    assert!(
        !dash_err.trim_start().starts_with('{'),
        "stderr: {dash_err}"
    );
    assert!(dash_err.contains("invalid value"));

    for args in [
        vec!["-qojson", "completion", "tcsh"],
        vec!["-qo", "json", "completion", "tcsh"],
        vec!["--json", "attch"],
    ] {
        let output = run_args(&args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(stdout(&output).is_empty(), "args: {args:?}");
        let value = parse_json(&stderr(&output));
        assert_eq!(value["error"]["code"], "usage_error", "args: {args:?}");
    }

    let value_required = run_args(&["-t", "--json", "bogus"]);
    assert_eq!(value_required.status.code(), Some(2));
    let text = stderr(&value_required);
    assert!(!text.trim_start().starts_with('{'), "stderr: {text}");
    assert!(text.contains("--target"));
}

#[test]
fn doctor_checks_explicit_overrides_even_without_home() {
    let output = run_args(&[
        "doctor",
        "--json",
        "--config",
        "/nonexistent/lugterm-config.kdl",
        "--socket",
        "/nonexistent/lugterm.sock",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let report = parse_json(&stdout(&output));
    let checks = report["checks"].as_array().unwrap();
    let names: Vec<&str> = checks
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    for expected in ["paths", "config_file", "socket"] {
        assert!(
            names.contains(&expected),
            "missing check {expected}: {names:?}"
        );
    }
    let socket = checks.iter().find(|c| c["name"] == "socket").unwrap();
    assert!(
        socket["detail"]
            .as_str()
            .unwrap()
            .contains("/nonexistent/lugterm.sock")
    );
    let config = checks.iter().find(|c| c["name"] == "config_file").unwrap();
    assert_eq!(config["status"], "warn");
}

#[test]
fn man_pages_render_for_every_registered_command_with_status() {
    let listing = run_args(&["commands", "--all", "--json"]);
    let value = parse_json(&assert_success(&listing, "commands listing"));
    let commands = value["data"]["commands"].as_array().unwrap();
    for command in commands {
        let path = command["path"].as_str().unwrap();
        let status = command["status"].as_str().unwrap();
        let mut args = vec!["man"];
        args.extend(path.split(' '));
        let output = run_args(&args);
        let page = assert_success(&output, &format!("man {path}"));
        assert!(page.contains(".TH LUGTERM-"), "man {path} missing .TH");
        assert!(
            page.contains("STATUS: Planned") || page.contains("STATUS: Implemented"),
            "man {path} missing status"
        );
        let expected = if status == "planned" {
            "STATUS: Planned"
        } else {
            "STATUS: Implemented"
        };
        assert!(page.contains(expected), "man {path} expected {expected}");
    }
}

#[test]
fn man_retains_examples_from_command_definition() {
    let split = stdout(&run_args(&["man", "pane", "split"]));
    assert!(split.contains("EXAMPLES:"));
    assert!(split.contains(r"lugterm pane split \-\-direction right"));
    let doctor = stdout(&run_args(&["man", "doctor"]));
    assert!(doctor.contains("EXAMPLES:"));
    assert!(doctor.contains("STATUS: Implemented"));
}

#[test]
fn broken_pipe_terminates_successfully() {
    let mut command = lugterm(["completion", "bash"]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let mut stdout_pipe = child.stdout.take().unwrap();
    let mut first = [0u8; 16];
    let _ = stdout_pipe.read(&mut first);
    drop(stdout_pipe);
    let status = child.wait().unwrap();
    assert!(status.success(), "broken pipe exit status: {status:?}");
}

#[test]
fn nushell_completion_covers_every_command_and_alias_inside_module() {
    let listing = run_args(&["commands", "--all", "--json"]);
    let value = parse_json(&assert_success(&listing, "commands listing"));
    let commands = value["data"]["commands"].as_array().unwrap();
    let script = stdout(&run_args(&["completion", "nushell"]));
    assert!(script.starts_with("module completions {"));
    assert!(script.contains("\n}\n\nexport use completions *"));
    assert!(script.trim_end().ends_with("export use completions *"));

    for command in commands {
        let path = command["path"].as_str().unwrap();
        assert!(
            script.contains(&format!("export extern \"lugterm {path}\" [")),
            "missing canonical extern for {path}"
        );
        for alias in command["aliases"].as_array().unwrap() {
            let alias = alias.as_str().unwrap();
            assert!(
                script.contains(&format!("export extern \"lugterm {alias}\" [")),
                "missing alias extern for {alias} (from {path})"
            );
        }
    }
}

#[test]
fn term_dumb_and_color_flags_are_consistent() {
    let home = TempDir::new("term-dumb");
    let mut command = lugterm(["doctor", "--color", "always"]);
    command
        .env("HOME", home.path())
        .env("TERM", "dumb")
        .env("NO_COLOR", "1");
    let forced = run(command);
    assert!(assert_success(&forced, "doctor --color always TERM=dumb").contains('\x1b'));

    let mut command = lugterm(["doctor"]);
    command.env("HOME", home.path()).env("TERM", "dumb");
    let auto = run(command);
    assert!(!assert_success(&auto, "doctor TERM=dumb").contains('\x1b'));
}
