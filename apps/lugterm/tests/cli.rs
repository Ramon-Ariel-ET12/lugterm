//! CLI-level tests: help, aliases, errors, doctor, config, completions.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{BIN, TestEnv, assert_success, stderr, stdout};
use std::process::Command;

#[test]
fn no_arguments_prints_root_help_and_succeeds() {
    let output = Command::new(BIN)
        .env_clear()
        .env("HOME", "/tmp")
        .output()
        .expect("spawn lugterm");
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(text.contains("Usage: lugterm"));
    assert!(text.contains("Commands:"));
    assert!(text.contains("session"));
    assert!(text.contains("Options:"));
    assert!(text.contains("--socket"));
    assert!(text.contains("--config"));
    assert!(text.contains("--json"));
    assert!(text.contains("-v, --verbose"));
}

#[test]
fn help_flags_match_and_show_nested_help() {
    let root = Command::new(BIN)
        .env_clear()
        .env("HOME", "/tmp")
        .arg("--help")
        .output()
        .unwrap();
    assert!(root.status.success());
    let root_text = stdout(&root);
    assert!(root_text.contains("A modern, keyboard-first terminal multiplexer"));
    assert!(root_text.contains("session"));
    assert!(root_text.contains("pane"));
    assert!(root_text.contains("completion"));

    let short = Command::new(BIN)
        .env_clear()
        .env("HOME", "/tmp")
        .arg("-h")
        .output()
        .unwrap();
    assert_eq!(stdout(&short), root_text);

    let session = Command::new(BIN)
        .args(["session", "--help"])
        .output()
        .unwrap();
    let session_text = stdout(&session);
    for expected in [
        "new", "list", "attach", "rename", "close", "export", "import", "group",
    ] {
        assert!(
            session_text.contains(expected),
            "missing {expected}: {session_text}"
        );
    }

    let split = Command::new(BIN)
        .args(["pane", "split", "--help"])
        .output()
        .unwrap();
    let split_text = stdout(&split);
    for expected in [
        "--direction",
        "[default: right]",
        "[possible values: right, down, left, up]",
        "--size",
        "--cwd",
        "--cmd",
        "--no-focus",
    ] {
        assert!(
            split_text.contains(expected),
            "missing {expected}: {split_text}"
        );
    }

    let new = Command::new(BIN)
        .args(["session", "new", "--help"])
        .output()
        .unwrap();
    assert!(stdout(&new).contains("--detach"));
    assert!(stdout(&new).contains("--cwd"));
}

#[test]
fn aliases_work_for_parsing_and_help() {
    let session_help = Command::new(BIN)
        .args(["session", "--help"])
        .output()
        .unwrap();
    let alias_help = Command::new(BIN).args(["s", "--help"]).output().unwrap();
    assert!(alias_help.status.success());
    assert_eq!(stdout(&alias_help), stdout(&session_help));

    let pane_help = Command::new(BIN).args(["pane", "--help"]).output().unwrap();
    let p_help = Command::new(BIN).args(["p", "--help"]).output().unwrap();
    assert_eq!(stdout(&p_help), stdout(&pane_help));

    let window_help = Command::new(BIN)
        .args(["window", "--help"])
        .output()
        .unwrap();
    let w_help = Command::new(BIN).args(["w", "--help"]).output().unwrap();
    assert_eq!(stdout(&w_help), stdout(&window_help));

    let new_split = Command::new(BIN).args(["new", "--help"]).output().unwrap();
    assert!(new_split.status.success());
    assert!(stdout(&new_split).contains("--detach"));

    let attach_help = Command::new(BIN).args(["a", "--help"]).output().unwrap();
    assert!(attach_help.status.success());
    assert!(stdout(&attach_help).contains("SESSION"));
}

#[test]
fn unknown_commands_and_options_use_usage_errors() {
    let output = Command::new(BIN).args(["attch"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
    let text = stderr(&output);
    assert!(text.contains("unrecognized subcommand"));
    // clap's built-in suggestions point at the closest command.
    assert!(text.contains("attach"), "stderr: {text}");

    let json = Command::new(BIN)
        .args(["--json", "attch"])
        .output()
        .unwrap();
    assert_eq!(json.status.code(), Some(2));
    assert!(json.stdout.is_empty());
    let value: serde_json::Value = serde_json::from_slice(&json.stderr).unwrap();
    assert_eq!(value["error"]["code"], "usage_error");

    let invalid = Command::new(BIN)
        .args(["pane", "split", "--direction", "sideways"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(stderr(&invalid).contains("invalid value"));
}

#[cfg(unix)]
#[test]
fn global_options_are_accepted_before_and_after_subcommands() {
    let env = TestEnv::new("global-opts");
    assert_success(&env.start_server(), "start server");
    let output = env.run(&["--json", "session", "list"]);
    assert_success(&output, "session list json before");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["type"], "sessions");

    let after = env.run(&["session", "list", "--json"]);
    assert_success(&after, "session list json after");
    let value: serde_json::Value = serde_json::from_slice(&after.stdout).unwrap();
    assert_eq!(value["type"], "sessions");

    let verbose = env.run(&["-v", "--json", "status"]);
    assert_success(&verbose, "verbose status");
    let value: serde_json::Value = serde_json::from_slice(&verbose.stdout).unwrap();
    assert_eq!(value["type"], "status");
}

#[test]
fn doctor_reports_checks_and_json() {
    let env = TestEnv::new("doctor");
    let output = env.run(&["doctor"]);
    assert_success(&output, "doctor");
    let text = stdout(&output);
    assert!(text.contains("[ok] version:"));
    assert!(text.contains("config_dir"));
    assert!(text.contains("overall:"));

    let json = env.run(&["--json", "doctor"]);
    assert_success(&json, "doctor json");
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
    assert!(
        value["checks"]
            .as_array()
            .is_some_and(|checks| checks.len() >= 6)
    );

    let alias = env.run(&["doc", "--json"]);
    assert_success(&alias, "doctor alias");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&alias.stdout).unwrap()["version"],
        env!("CARGO_PKG_VERSION")
    );
}

#[test]
fn config_commands_validate_and_inspect_kdl() {
    let env = TestEnv::new("config");
    let config = env.root.join("custom.kdl");
    std::fs::write(
        &config,
        "leader \"C-a\"\nshell \"/bin/sh\"\nscrollback 500\nhooks {\n  event \"session-created\" { run \"echo hi\" }\n}\n",
    )
    .unwrap();

    let path = env.run_with_config(Some(&config), &["config", "path"]);
    assert_success(&path, "config path");
    assert_eq!(stdout(&path).trim(), config.display().to_string());

    let show = env.run_with_config(Some(&config), &["config", "show"]);
    assert_success(&show, "config show");
    assert!(stdout(&show).contains("leader \"C-a\""));
    assert!(stdout(&show).contains("scrollback 500"));
    assert!(stdout(&show).contains("echo hi"));

    let get = env.run_with_config(Some(&config), &["config", "get", "leader"]);
    assert_success(&get, "config get");
    assert_eq!(stdout(&get).trim(), "C-a");

    let get_json = env.run_with_config(Some(&config), &["--json", "config", "get", "scrollback"]);
    assert_success(&get_json, "config get json");
    assert_eq!(stdout(&get_json).trim(), "\"500\"");

    let validate = env.run_with_config(Some(&config), &["config", "validate"]);
    assert_success(&validate, "config validate");
    assert!(stdout(&validate).contains("configuration valid"));

    let bad = env.root.join("bad.kdl");
    std::fs::write(&bad, "leader \"C-a\"\nbogus 1\n").unwrap();
    let invalid = env.run(&["config", "validate", bad.to_str().unwrap()]);
    assert_eq!(invalid.status.code(), Some(8));
    assert!(stderr(&invalid).contains("bad.kdl:2:1"));
    assert!(stderr(&invalid).contains("unknown configuration node"));

    let syntax = env.root.join("syntax.kdl");
    std::fs::write(&syntax, "leader \"C-a\"\n{ nope").unwrap();
    let invalid_syntax = env.run(&["config", "validate", syntax.to_str().unwrap()]);
    assert_eq!(invalid_syntax.status.code(), Some(8));
    assert!(stderr(&invalid_syntax).contains("syntax.kdl"));
}

#[test]
fn connect_help_aliases_and_completions() {
    let root = Command::new(BIN)
        .env_clear()
        .env("HOME", "/tmp")
        .arg("--help")
        .output()
        .unwrap();
    assert!(root.status.success());
    let root_text = stdout(&root);
    assert!(root_text.contains("connect"), "{root_text}");
    assert!(root_text.contains("lugterm connect dev"), "{root_text}");

    let help = Command::new(BIN)
        .args(["connect", "--help"])
        .output()
        .unwrap();
    assert_success(&help, "connect help");
    let text = stdout(&help);
    assert!(text.contains("Connect to a session"), "{text}");
    assert!(text.contains("--cwd"), "{text}");
    assert!(text.contains("--cmd"), "{text}");
    assert!(text.contains("[SESSION]"), "{text}");

    let alias = Command::new(BIN).args(["c", "--help"]).output().unwrap();
    assert_success(&alias, "connect alias help");
    assert!(stdout(&alias).contains("Connect to a session"));

    for shell in ["bash", "zsh", "fish", "nushell"] {
        let output = Command::new(BIN)
            .args(["completion", shell])
            .output()
            .unwrap();
        assert_success(&output, &format!("completion {shell}"));
        let script = stdout(&output);
        assert!(
            script.contains("connect"),
            "missing connect in {shell} completions"
        );
    }
}

#[cfg(unix)]
#[test]
fn connect_creates_reuses_and_validates_sessions_non_interactively() {
    let env = TestEnv::new("connect");
    let json = env.run(&["--json", "connect", "work"]);
    assert_success(&json, "connect --json first");
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(value["type"], "connect");
    assert_eq!(value["session"], "work");
    assert_eq!(value["created"], true);
    assert_eq!(value["info"]["name"], "work");
    assert!(env.session_exists("work"));

    let again = env.run(&["connect", "work"]);
    assert_success(&again, "connect existing");
    let text = stdout(&again);
    assert!(text.contains("session work ready"), "{text}");
    assert!(text.contains("attach skipped"), "{text}");
    let sessions = env.json_output(&["session", "list"]);
    assert_eq!(sessions["sessions"].as_array().unwrap().len(), 1);

    let alias = env.run(&["c", "alias-sess"]);
    assert_success(&alias, "connect alias");
    assert!(stdout(&alias).contains("created session alias-sess"));
    assert!(env.session_exists("alias-sess"));

    // With no name, connect reuses the active/latest existing session.
    let default = env.run(&["connect"]);
    assert_success(&default, "connect default existing");
    let text = stdout(&default);
    assert!(text.contains("session alias-sess ready"), "{text}");
    assert_eq!(
        env.json_output(&["session", "list"])["sessions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Invalid session names are reported clearly and create nothing.
    let invalid = env.run(&["connect", "bad name"]);
    assert_eq!(invalid.status.code(), Some(1));
    let err = stderr(&invalid);
    assert!(
        err.contains("session name cannot contain whitespace"),
        "{err}"
    );
    assert_eq!(
        env.json_output(&["session", "list"])["sessions"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // With no sessions at all, connect creates a generated default session.
    let empty = TestEnv::new("connect-empty");
    let created = empty.run(&["connect"]);
    assert_success(&created, "connect empty default");
    let text = stdout(&created);
    assert!(text.contains("created session main"), "{text}");
    assert!(empty.session_exists("main"));
}

#[test]
fn connect_reports_server_start_failure_clearly() {
    let env = TestEnv::new("connect-fail");
    let blocker = env.root.join("blocker");
    std::fs::write(&blocker, "not a directory").unwrap();
    let socket = blocker.join("sock");
    let output = Command::new(BIN)
        .env_clear()
        .env("HOME", &env.root)
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm-256color")
        .env("PATH", "/usr/bin:/bin:/usr/local/bin")
        .env("XDG_CONFIG_HOME", env.root.join("config"))
        .env("XDG_DATA_HOME", env.root.join("data"))
        .env("XDG_STATE_HOME", env.root.join("state"))
        .env("XDG_CACHE_HOME", env.root.join("cache"))
        .env("XDG_RUNTIME_DIR", env.root.join("run"))
        .arg("--socket")
        .arg(&socket)
        .args(["connect", "work"])
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(0));
    let err = stderr(&output);
    assert!(err.contains("error:"), "{err}");
    assert!(
        err.contains("server") || err.contains("I/O") || err.contains("No such file"),
        "{err}"
    );
    assert!(!err.contains("panicked"), "{err}");
}

#[test]
fn config_commands_validate_and_inspect_ui_settings() {
    let env = TestEnv::new("config-ui");
    let config = env.root.join("ui.kdl");
    std::fs::write(
        &config,
        r##"
        ui {
            border "minimal"
            header #true
            header-fields "index" "title" "state"
            status {
                position "top"
                left "mode" "session"
                right "pane-count" "connection"
                separator "|"
                labels {
                    connected "online"
                }
            }
            manager {
                width 80
                height 70
                backdrop #false
            }
            theme {
                preset "light"
                primary "#123456"
            }
        }
        "##,
    )
    .unwrap();
    let show = env.run_with_config(Some(&config), &["config", "show"]);
    assert_success(&show, "config show ui");
    let text = stdout(&show);
    assert!(text.contains("ui {"), "{text}");
    assert!(text.contains("border \"minimal\""), "{text}");
    assert!(text.contains("preset \"light\""), "{text}");
    assert!(text.contains("#true"), "{text}");

    for (key, expected) in [
        ("ui.status.position", "top"),
        ("ui.theme.preset", "light"),
        ("ui.theme.primary", "#123456"),
        ("ui.manager.width", "80"),
        ("ui.activity.enabled", "true"),
        ("ui.status.labels.connected", "online"),
        ("ui.status.max-windows", "8"),
        ("ui.status.compact", "false"),
        ("ui.status.labels.window-running", "*"),
        ("ui.modes.help", "HELP"),
        ("ui.modes.visual", "VISUAL"),
        ("ui.keybindings.manager", "m"),
        ("ui.keybindings.last-window", "b"),
        ("ui.keybindings.move-window-left", "<"),
        ("ui.keybindings.grow-right", "L"),
        ("ui.theme.background", "#f6f8fa"),
        ("ui.pane.header-fields", "index title state"),
    ] {
        let output = env.run_with_config(Some(&config), &["config", "get", key]);
        assert_success(&output, &format!("config get {key}"));
        assert_eq!(stdout(&output).trim(), expected, "key {key}");
    }

    let validate = env.run_with_config(Some(&config), &["config", "validate"]);
    assert_success(&validate, "config validate ui");

    let bad = env.root.join("bad-ui.kdl");
    std::fs::write(&bad, "ui {\n  theme {\n    primary \"nope\"\n  }\n}\n").unwrap();
    let invalid = env.run(&["config", "validate", bad.to_str().unwrap()]);
    assert_eq!(invalid.status.code(), Some(8));
    assert!(
        stderr(&invalid).contains("bad-ui.kdl:3:5"),
        "{}",
        stderr(&invalid)
    );
    assert!(
        stderr(&invalid).contains("invalid color"),
        "{}",
        stderr(&invalid)
    );
}

#[test]
fn completions_are_generated_for_all_shells() {
    for shell in ["bash", "zsh", "fish", "nushell"] {
        let output = Command::new(BIN)
            .args(["completion", shell])
            .output()
            .unwrap();
        assert_success(&output, &format!("completion {shell}"));
        let script = stdout(&output);
        assert!(script.contains("lugterm"));
        assert!(script.contains("session"));
        assert!(script.contains("pane"));
        assert!(script.contains("doctor"));
        if shell == "fish" {
            assert!(script.contains("-l socket"));
        } else {
            assert!(script.contains("--socket"));
        }
    }
    let alias = Command::new(BIN).args(["comp", "bash"]).output().unwrap();
    assert_success(&alias, "completion alias");
    assert!(stdout(&alias).contains("lugterm"));
}
