//! Process and agent activity inspection.
//!
//! Detection reads operating-system process state (Linux `/proc` today) and
//! configured agent process rules. Visual rendering only consumes the
//! serializable [`ProcessActivity`] value, so activity heuristics never live in
//! the renderer.

use std::path::Path;

use lugterm_config::ActivityConfig;
pub use lugterm_protocol::{ActivityState, ProcessActivity};

/// Inspects a pane process using OS process state and configured rules.
pub fn inspect_pane(
    pid: Option<u32>,
    root_command: Option<&str>,
    exited: bool,
    exit_code: Option<i32>,
    config: &ActivityConfig,
) -> ProcessActivity {
    if !config.enabled {
        return ProcessActivity::default();
    }
    if exited {
        return exited_activity(exit_code);
    }
    let Some(pid) = pid else {
        return ProcessActivity::default();
    };
    inspect_live_pid(pid, root_command, config)
}

fn exited_activity(exit_code: Option<i32>) -> ProcessActivity {
    let state = match exit_code {
        Some(0) => ActivityState::Exited,
        Some(_) => ActivityState::Error,
        None => ActivityState::Exited,
    };
    ProcessActivity {
        state,
        process: None,
        foreground: None,
        agent: None,
        exit_code,
    }
}

#[cfg(target_os = "linux")]
fn inspect_live_pid(
    pid: u32,
    root_command: Option<&str>,
    config: &ActivityConfig,
) -> ProcessActivity {
    let Some(root) = read_proc_stat(pid) else {
        return ProcessActivity {
            state: ActivityState::Unknown,
            process: None,
            foreground: None,
            agent: None,
            exit_code: None,
        };
    };
    let root_name = proc_name(pid).unwrap_or_else(|| root.comm.clone());
    let process = Some(root_name.clone());
    if matches!(root.state, 'Z' | 'X' | 'x') {
        return ProcessActivity {
            state: ActivityState::Exited,
            process,
            foreground: None,
            agent: None,
            exit_code: None,
        };
    }

    let root_is_shell =
        name_is_shell(&root_name) || root_command.is_some_and(command_starts_with_shell);
    let mut foreground_pid: Option<u32> = None;
    let mut foreground_name: Option<String> = None;
    let mut extra_candidates: Vec<String> = Vec::new();
    if root.tpgid > 0
        && root.tpgid != root.pgrp
        && let Some(foreground) = find_process_in_group(root.tpgid, root.session)
    {
        foreground_pid = Some(foreground.0);
        foreground_name = Some(foreground.1);
    }

    if foreground_pid.is_none() && root_is_shell {
        // Non-interactive shells (for example `dash -lc "cmd"`) do not create
        // a separate job-control process group, so the foreground command can
        // share the shell's group. Inspect descendants in the group and pick a
        // non-shell process before deciding the pane is idle at a prompt.
        let descendants = find_descendants_in_group(pid, root.pgrp);
        extra_candidates = descendants.iter().map(|(_, name)| name.clone()).collect();
        if let Some((descendant_pid, descendant_name)) =
            descendants.iter().find(|(_, name)| !name_is_shell(name))
        {
            foreground_pid = Some(*descendant_pid);
            foreground_name = Some(descendant_name.clone());
        } else {
            return ProcessActivity {
                state: ActivityState::Idle,
                process,
                foreground: None,
                agent: None,
                exit_code: None,
            };
        }
    }

    if foreground_pid.is_none() {
        if root_is_shell {
            return ProcessActivity {
                state: ActivityState::Idle,
                process,
                foreground: None,
                agent: None,
                exit_code: None,
            };
        }
        foreground_pid = Some(pid);
        foreground_name = Some(root_name.clone());
    }

    let name = foreground_name.unwrap_or_else(|| root_name.clone());
    // A shell spawned as the foreground command (for example `sh -lc sh` or a
    // nested interactive shell) is sitting at a prompt, not running a program.
    if root_is_shell && name_is_shell(&name) {
        return ProcessActivity {
            state: ActivityState::Idle,
            process,
            foreground: None,
            agent: None,
            exit_code: None,
        };
    }
    let mut candidates = vec![name.clone(), root.comm.clone()];
    candidates.extend(extra_candidates);
    if let Some(fg_pid) = foreground_pid
        && let Some(argv0) = argv0_name(fg_pid)
    {
        candidates.push(argv0);
    }
    let agent = match_agent(&candidates, config);
    ProcessActivity {
        state: ActivityState::Running,
        process,
        foreground: Some(name),
        agent,
        exit_code: None,
    }
}

#[cfg(not(target_os = "linux"))]
fn inspect_live_pid(
    pid: u32,
    root_command: Option<&str>,
    config: &ActivityConfig,
) -> ProcessActivity {
    let _ = pid;
    let Some(command) = root_command else {
        return ProcessActivity::default();
    };
    let name = Path::new(command.split_whitespace().next().unwrap_or(command))
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(command)
        .to_owned();
    if command_starts_with_shell(command) {
        return ProcessActivity {
            state: ActivityState::Idle,
            process: Some(name),
            foreground: None,
            agent: None,
            exit_code: None,
        };
    }
    let agent = match_agent(std::slice::from_ref(&name), config);
    ProcessActivity {
        state: ActivityState::Running,
        process: Some(name.clone()),
        foreground: Some(name),
        agent,
        exit_code: None,
    }
}

fn command_starts_with_shell(command: &str) -> bool {
    let first = command.split_whitespace().next().unwrap_or_default();
    let name = Path::new(first)
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(first);
    name_is_shell(name)
}

/// Returns whether a process basename is a common interactive shell.
pub fn name_is_shell(name: &str) -> bool {
    let base = Path::new(name.trim())
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or(name.trim());
    let lower = base.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "sh" | "bash"
            | "zsh"
            | "fish"
            | "dash"
            | "ksh"
            | "ksh93"
            | "mksh"
            | "tcsh"
            | "csh"
            | "nu"
            | "nushell"
            | "ash"
            | "busybox"
    )
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq, Eq)]
struct ProcStat {
    comm: String,
    state: char,
    session: i32,
    pgrp: i32,
    tpgid: i32,
}

#[cfg(target_os = "linux")]
fn read_proc_stat(pid: u32) -> Option<ProcStat> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_proc_stat(&text)
}

/// Parses fields needed from `/proc/<pid>/stat`.
#[cfg(target_os = "linux")]
fn parse_proc_stat(text: &str) -> Option<ProcStat> {
    let open = text.find('(')?;
    let close = text.rfind(')')?;
    if close <= open {
        return None;
    }
    let comm = text[open + 1..close].to_owned();
    let rest = text[close + 1..].trim_start();
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // After comm, fields are: state(3), ppid(4), pgrp(5), session(6), tty_nr(7), tpgid(8).
    let state = fields.first()?.chars().next()?;
    let session: i32 = fields.get(3)?.parse().ok()?;
    let pgrp: i32 = fields.get(2)?.parse().ok()?;
    let tpgid: i32 = fields.get(5)?.parse().ok()?;
    Some(ProcStat {
        comm,
        state,
        session,
        pgrp,
        tpgid,
    })
}

#[cfg(target_os = "linux")]
fn proc_name(pid: u32) -> Option<String> {
    argv0_name(pid).or_else(|| read_proc_stat(pid).map(|stat| stat.comm))
}

#[cfg(target_os = "linux")]
fn argv0_name(pid: u32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let first = raw.split(|byte| *byte == 0).next()?;
    if first.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(first);
    let name = Path::new(text.as_ref())
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())?;
    Some(name.to_owned())
}

#[cfg(target_os = "linux")]
fn find_process_in_group(pgid: i32, session: i32) -> Option<(u32, String)> {
    let entries = std::fs::read_dir("/proc").ok()?;
    let mut fallback: Option<(u32, String)> = None;
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let Some(stat) = read_proc_stat(pid) else {
            continue;
        };
        if stat.pgrp != pgid
            || (session > 0 && stat.session != session)
            || matches!(stat.state, 'Z' | 'X' | 'x')
        {
            continue;
        }
        let process_name = proc_name(pid).unwrap_or_else(|| stat.comm.clone());
        if pid as i32 == pgid {
            return Some((pid, process_name));
        }
        if fallback.is_none() {
            fallback = Some((pid, process_name));
        }
    }
    fallback
}

/// Reads direct child process ids from `/proc/<pid>/task/<pid>/children`.
#[cfg(target_os = "linux")]
fn read_child_pids(pid: u32) -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).ok()?;
    Some(
        text.split_whitespace()
            .filter_map(|raw| raw.parse::<u32>().ok())
            .collect(),
    )
}

/// Finds live descendants of `root_pid` in `pgid` (the shell's process group).
///
/// Uses the kernel's children list when available (cheap, no full `/proc`
/// scan) and falls back to scanning `/proc` on kernels without it.
#[cfg(target_os = "linux")]
fn find_descendants_in_group(root_pid: u32, pgid: i32) -> Vec<(u32, String)> {
    let mut descendants = Vec::new();
    if read_child_pids(root_pid).is_some() {
        let mut queue = std::collections::VecDeque::from([root_pid]);
        let mut seen = std::collections::HashSet::from([root_pid]);
        while let Some(parent) = queue.pop_front() {
            let Some(children) = read_child_pids(parent) else {
                continue;
            };
            for child in children {
                if !seen.insert(child) {
                    continue;
                }
                queue.push_back(child);
                let Some(stat) = read_proc_stat(child) else {
                    continue;
                };
                if pgid <= 0 || stat.pgrp != pgid || matches!(stat.state, 'Z' | 'X' | 'x') {
                    continue;
                }
                let process_name = proc_name(child).unwrap_or_else(|| stat.comm.clone());
                descendants.push((child, process_name));
            }
        }
    } else {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return descendants;
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Ok(pid) = name.parse::<u32>() else {
                continue;
            };
            if pid == root_pid {
                continue;
            }
            let Some(stat) = read_proc_stat(pid) else {
                continue;
            };
            if pgid <= 0 || stat.pgrp != pgid || matches!(stat.state, 'Z' | 'X' | 'x') {
                continue;
            }
            let process_name = proc_name(pid).unwrap_or_else(|| stat.comm.clone());
            descendants.push((pid, process_name));
        }
    }
    descendants.sort_by_key(|(pid, _)| *pid);
    descendants
}

/// Matches candidate process names against configured agent rules.
pub fn match_agent(candidates: &[String], config: &ActivityConfig) -> Option<String> {
    for candidate in candidates {
        let lower = candidate.trim().to_ascii_lowercase();
        if lower.is_empty() {
            continue;
        }
        for rule in &config.agents {
            if rule
                .matches
                .iter()
                .any(|pattern| pattern.trim().to_ascii_lowercase() == lower)
            {
                return Some(rule.name.clone());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use lugterm_config::AgentRule;

    fn config() -> ActivityConfig {
        ActivityConfig {
            enabled: true,
            agents: vec![AgentRule {
                name: "Claude Code".to_owned(),
                matches: vec!["claude".to_owned(), "claude-code".to_owned()],
            }],
        }
    }

    #[test]
    fn disabled_activity_returns_unknown() {
        let mut cfg = config();
        cfg.enabled = false;
        let activity = inspect_pane(Some(1), None, false, None, &cfg);
        assert_eq!(activity.state, ActivityState::Unknown);
        assert_eq!(activity.process, None);
    }

    #[test]
    fn exited_status_maps_to_exited_or_error() {
        let activity = inspect_pane(None, None, true, Some(0), &config());
        assert_eq!(activity.state, ActivityState::Exited);
        assert_eq!(activity.exit_code, Some(0));
        let failed = inspect_pane(None, None, true, Some(7), &config());
        assert_eq!(failed.state, ActivityState::Error);
        assert_eq!(failed.exit_code, Some(7));
        let unknown_exit = inspect_pane(None, None, true, None, &config());
        assert_eq!(unknown_exit.state, ActivityState::Exited);
    }

    #[test]
    fn agent_matching_is_exact_and_case_insensitive() {
        let matched = match_agent(&["/usr/bin/CLAUDE".to_owned()], &config());
        // Full path is not a process basename; callers pass basenames.
        assert_eq!(matched, None);
        assert_eq!(
            match_agent(&["claude".to_owned()], &config()),
            Some("Claude Code".to_owned())
        );
        assert_eq!(match_agent(&["claude-extra".to_owned()], &config()), None);
    }

    #[test]
    fn shell_names_are_detected() {
        assert!(name_is_shell("bash"));
        assert!(name_is_shell("/usr/bin/zsh"));
        assert!(!name_is_shell("cargo"));
        assert!(!name_is_shell("claude"));
        assert!(command_starts_with_shell("bash -lc echo"));
        assert!(!command_starts_with_shell("cargo test"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn proc_stat_parser_handles_comm_with_spaces_and_parens() {
        let line = "1234 (my (odd) proc) S 1 1234 1234 34816 4321 4194304 100 0 0 0";
        let stat = parse_proc_stat(line).expect("stat");
        assert_eq!(stat.comm, "my (odd) proc");
        assert_eq!(stat.state, 'S');
        assert_eq!(stat.pgrp, 1234);
        assert_eq!(stat.tpgid, 4321);
        assert!(parse_proc_stat("garbage").is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn current_test_process_is_live() {
        let activity = inspect_pane(Some(std::process::id()), None, false, None, &config());
        assert_ne!(activity.state, ActivityState::Unknown);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn shell_descendant_sharing_process_group_reports_running() {
        use std::process::{Command, Stdio};

        // `setsid` gives the shell a fresh session and process group without a
        // controlling terminal, mirroring a real PTY pane and isolating the
        // test from the surrounding runner session.
        let mut command = Command::new("setsid");
        command
            .args(["/bin/sh", "-lc", "sleep 0.4"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = command.spawn().expect("spawn shell in a new session");
        let mut activity = ProcessActivity::default();
        for _ in 0..50 {
            activity = inspect_pane(Some(child.id()), Some("sleep 0.4"), false, None, &config());
            if activity.state == ActivityState::Running
                && activity.foreground.as_deref() == Some("sleep")
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(activity.state, ActivityState::Running, "{activity:?}");
        assert_eq!(activity.foreground.as_deref(), Some("sleep"));
        assert_eq!(activity.agent, None);
    }
}
