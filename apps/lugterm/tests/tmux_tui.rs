//! Tmux-hosted black-box TUI integration tests.
//!
//! These tests launch the real Lugterm binary inside an isolated detached tmux
//! session, drive it with `tmux send-keys`, inspect rendered output with
//! `tmux capture-pane`, resize it with `tmux resize-window`, and combine TUI
//! observations with authoritative CLI state. tmux is purely an external test
//! terminal harness; Lugterm itself is an independent Rust implementation.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;
mod tmux_harness;

use std::time::Duration;

use common::{TestEnv, assert_success};
use nix::sys::signal::kill;
use nix::unistd::Pid;
use tmux_harness::{TmuxTui, tmux_available};
use unicode_width::UnicodeWidthStr;

const WAIT: Duration = Duration::from_secs(10);

fn spawn_attach(
    env: &TestEnv,
    session: &str,
    cols: u16,
    rows: u16,
    config: Option<&std::path::Path>,
) -> Option<TmuxTui> {
    if !tmux_available() {
        return None;
    }
    let ui = TmuxTui::spawn(env, session, cols, rows, config)?;
    assert!(
        ui.wait_screen("NORMAL", WAIT) && ui.wait_screen(session, WAIT),
        "attach did not render initial workspace snapshot; screen:\n{}",
        ui.capture()
    );
    Some(ui)
}

fn create_session(env: &TestEnv, name: &str) {
    let output = env.run(&["session", "new", name, "-d", "--cmd", "sh"]);
    assert_success(&output, &format!("create session {name}"));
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

fn all_panes(env: &TestEnv) -> Vec<serde_json::Value> {
    let output = env.run(&["--json", "pane", "list", "--all"]);
    if !output.status.success() {
        return Vec::new();
    }
    serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .ok()
        .and_then(|value| value["panes"].as_array().cloned())
        .unwrap_or_default()
}

fn windows(env: &TestEnv, session: &str) -> Vec<serde_json::Value> {
    let output = env.run(&["--json", "window", "list", "-t", session]);
    if !output.status.success() {
        return Vec::new();
    }
    serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .ok()
        .and_then(|value| value["windows"].as_array().cloned())
        .unwrap_or_default()
}

fn active_window(env: &TestEnv, session: &str) -> Option<serde_json::Value> {
    windows(env, session)
        .into_iter()
        .find(|window| window["active"] == true)
}

fn active_pane_id(env: &TestEnv, target: &str) -> String {
    session_panes(env, target)
        .iter()
        .find(|pane| pane["active"] == true)
        .and_then(|pane| pane["id"].as_str())
        .unwrap_or_default()
        .to_owned()
}

fn pane_field(env: &TestEnv, target: &str, id: &str, field: &str) -> u64 {
    session_panes(env, target)
        .iter()
        .find(|pane| pane["id"] == id)
        .and_then(|pane| pane[field].as_u64())
        .unwrap_or(0)
}

fn wait_active_pane(env: &TestEnv, target: &str, expected: &str) -> bool {
    env.wait_until(10_000, || active_pane_id(env, target) == expected)
}

fn pane_pid(env: &TestEnv, id: &str) -> u32 {
    all_panes(env)
        .iter()
        .find(|pane| pane["id"] == id)
        .and_then(|pane| pane["pid"].as_u64())
        .map_or(0, |pid| pid as u32)
}

fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    match kill(Pid::from_raw(pid as i32), None) {
        Ok(()) => true,
        Err(nix::errno::Errno::EPERM) => true,
        Err(_) => false,
    }
}

fn status_line(ui: &TmuxTui) -> String {
    ui.status_text()
}

#[test]
fn tmux_pane_lifecycle_navigation_zoom_and_confirmed_close() {
    let env = TestEnv::new("tmux-pane-life");
    env.start_server();
    create_session(&env, "dev");
    let Some(ui) = spawn_attach(&env, "dev", 120, 35, None) else {
        return;
    };
    let p1 = active_pane_id(&env, "dev");
    assert_eq!(p1, "p1");

    // Horizontal then nested vertical splits.
    ui.leader("%");
    assert!(
        env.wait_until(10_000, || session_panes(&env, "dev").len() == 2),
        "split right failed; screen:\n{}",
        ui.capture()
    );
    ui.leader("\"");
    assert!(
        env.wait_until(10_000, || session_panes(&env, "dev").len() == 3),
        "split down failed; screen:\n{}",
        ui.capture()
    );
    let p3 = active_pane_id(&env, "dev");
    assert_eq!(p3, "p3");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        ui.wait_screen("3 · shell", WAIT),
        "third pane not rendered:\n{}",
        ui.capture()
    );
    let screen = ui.capture();
    for header in ["1 · sh", "2 · shell", "3 · shell"] {
        assert!(
            screen.contains(header),
            "missing pane header {header}:\n{screen}"
        );
    }

    // Directional focus: left to p1, right from p1 to top-right p2, down to p3.
    ui.leader("h");
    assert!(
        wait_active_pane(&env, "dev", "p1"),
        "leader h did not focus left"
    );
    ui.leader("l");
    assert!(
        env.wait_until(10_000, || active_pane_id(&env, "dev") == "p2"),
        "leader l did not focus right; active={} screen:\n{}",
        active_pane_id(&env, "dev"),
        ui.capture()
    );
    ui.leader("j");
    assert!(
        wait_active_pane(&env, "dev", "p3"),
        "leader j did not focus down"
    );
    ui.leader("k");
    assert!(
        wait_active_pane(&env, "dev", "p2"),
        "leader k did not focus up"
    );

    // Cycle next/previous and return to last focused pane.
    ui.leader("o");
    assert!(wait_active_pane(&env, "dev", "p3"), "next pane failed");
    ui.leader("o");
    assert!(wait_active_pane(&env, "dev", "p1"), "next pane wrap failed");
    ui.leader("O");
    assert!(wait_active_pane(&env, "dev", "p3"), "previous pane failed");
    ui.leader(";");
    assert!(wait_active_pane(&env, "dev", "p1"), "last pane failed");

    // Zoom toggles use the authoritative engine state.
    ui.leader("z");
    assert!(
        env.wait_until(10_000, || {
            session_panes(&env, "dev")
                .iter()
                .any(|pane| pane["id"] == "p1" && pane["zoomed"] == true)
        }),
        "zoom did not activate: panes={:?} screen:\n{}",
        session_panes(&env, "dev"),
        ui.capture()
    );
    ui.leader("z");
    assert!(
        env.wait_until(10_000, || {
            session_panes(&env, "dev")
                .iter()
                .all(|pane| pane["zoomed"] == false)
        }),
        "zoom did not restore"
    );

    // Close pane asks for confirmation; n/Esc cancels, y confirms.
    ui.leader("x");
    assert!(
        ui.wait_screen("CONFIRM", WAIT) && ui.wait_screen("Close pane 1", WAIT),
        "close-pane confirm missing:\n{}",
        ui.capture()
    );
    ui.send_key("n");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert_eq!(session_panes(&env, "dev").len(), 3);
    assert_eq!(active_pane_id(&env, "dev"), "p1");

    ui.leader("x");
    assert!(ui.wait_screen("CONFIRM", WAIT));
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert_eq!(session_panes(&env, "dev").len(), 3);

    ui.leader("x");
    assert!(ui.wait_screen("CONFIRM", WAIT));
    ui.send_key("y");
    assert!(
        env.wait_until(10_000, || session_panes(&env, "dev").len() == 2),
        "confirmed pane close failed: {:?}",
        session_panes(&env, "dev")
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(!active_pane_id(&env, "dev").is_empty());
    let active = active_pane_id(&env, "dev");
    ui.leader("x");
    assert!(ui.wait_screen("CONFIRM", WAIT));
    ui.send_key("y");
    assert!(
        env.wait_until(10_000, || session_panes(&env, "dev").len() == 1),
        "close to single pane failed"
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(ui.capture().contains("NORMAL"));
    let last = session_panes(&env, "dev");
    assert_eq!(last.len(), 1);
    assert_ne!(last[0]["id"], active);
    assert_eq!(last[0]["active"], true);

    // Detach cleanly so the isolated attach process exits.
    ui.leader("d");
    assert!(
        ui.wait_screen("[lugterm exited 0]", WAIT),
        "detach did not exit cleanly:\n{}",
        ui.capture()
    );
}

#[test]
fn tmux_visual_swap_move_cancel_and_process_liveness() {
    let env = TestEnv::new("tmux-visual");
    env.start_server();
    create_session(&env, "dev");
    // Keep a foreground job running in p1 so visual operations are checked
    // against live processes and authoritative activity state.
    let send = env.run(&["pane", "send", "-t", "dev:1.1", "sleep 30", "--enter"]);
    assert_success(&send, "start foreground job");
    env.wait_capture("dev:1.1", "sleep 30");
    let p1_pid = pane_pid(&env, "p1");
    assert!(process_alive(p1_pid), "p1 shell should be alive");
    let split = env.run(&["pane", "split", "-t", "dev", "--direction", "right"]);
    assert_success(&split, "split for visual test");
    let p2_pid = pane_pid(&env, "p2");
    assert!(process_alive(p2_pid));

    let Some(ui) = spawn_attach(&env, "dev", 120, 35, None) else {
        return;
    };
    assert_eq!(active_pane_id(&env, "dev"), "p2");

    // Enter visual mode, verify clear feedback, select p1 and swap.
    ui.leader("v");
    assert!(
        ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("VISUAL: 2:sh", WAIT),
        "visual hint missing:\n{}",
        ui.capture()
    );
    ui.send_text("h");
    assert!(
        ui.wait_screen("VISUAL: 2:shell ↔ 1:sh", WAIT),
        "visual selection feedback did not show swap target:\n{}",
        ui.capture()
    );
    ui.send_text("s");
    assert!(
        env.wait_until(10_000, || {
            let panes = session_panes(&env, "dev");
            panes.len() == 2 && panes[0]["id"] == "p2" && panes[1]["id"] == "p1"
        }),
        "visual swap did not swap layout positions: {:?}\n{}",
        session_panes(&env, "dev"),
        ui.capture()
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    // Wait for the rendered workspace to reflect the authoritative layout
    // before driving the next visual selection.
    assert!(
        ui.wait_screen("╭─ ● 1 · shell", WAIT),
        "swap did not update visible layout:\n{}",
        ui.capture()
    );
    assert!(process_alive(p1_pid), "p1 process died during visual swap");
    assert!(process_alive(p2_pid), "p2 process died during visual swap");
    assert_eq!(pane_pid(&env, "p1"), p1_pid);
    if cfg!(target_os = "linux") {
        let panes = session_panes(&env, "dev");
        let p1 = panes.iter().find(|pane| pane["id"] == "p1").unwrap();
        assert_eq!(p1["activity"]["state"], "running");
        assert_eq!(p1["activity"]["foreground"], "sleep");
    }

    // Cancel with Escape keeps layout and focus exactly as they were.
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL", WAIT));
    ui.send_text("l");
    assert!(ui.wait_screen("VISUAL: 1:shell ↔ 2:sh", WAIT));
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT) && ui.wait_screen_absent("VISUAL:", WAIT));
    let panes = session_panes(&env, "dev");
    assert_eq!(panes[0]["id"], "p2");
    assert_eq!(panes[1]["id"], "p1");
    assert_eq!(active_pane_id(&env, "dev"), "p2");

    // Visual selection can move the selected pane into another window while
    // preserving its process and terminal state.
    let extra = env.run(&["window", "new", "target", "-t", "dev", "--no-focus"]);
    assert_success(&extra, "create target window");
    assert_eq!(active_window(&env, "dev").unwrap()["index"], 1);
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL", WAIT));
    ui.send_text("l");
    assert!(ui.wait_screen("1:shell", WAIT));
    ui.send_text("m");
    assert!(
        ui.wait_screen("PROMPT", WAIT) && ui.wait_screen("Move pane 'sh' to window", WAIT),
        "visual move prompt missing:\n{}",
        ui.capture()
    );
    ui.send_text("2");
    ui.send_key("Enter");
    assert!(
        env.wait_until(10_000, || {
            all_panes(&env)
                .iter()
                .any(|pane| pane["id"] == "p1" && pane["window_index"] == 2)
        }),
        "visual move did not move pane p1 to window 2: {:?}",
        all_panes(&env)
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(process_alive(p1_pid), "p1 process died during visual move");
    assert_eq!(pane_pid(&env, "p1"), p1_pid);
    assert_eq!(session_panes(&env, "dev").len(), 1);
    assert_eq!(session_panes(&env, "dev")[0]["id"], "p2");

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_resize_all_directions_nested_and_terminal_resize() {
    let env = TestEnv::new("tmux-resize");
    env.start_server();
    create_session(&env, "dev");
    let split_right = env.run(&["pane", "split", "-t", "dev", "--direction", "right"]);
    assert_success(&split_right, "split right");
    let split_down = env.run(&["pane", "split", "-t", "dev:1.2", "--direction", "down"]);
    assert_success(&split_down, "split down");
    let Some(mut ui) = spawn_attach(&env, "dev", 120, 36, None) else {
        return;
    };
    assert_eq!(active_pane_id(&env, "dev"), "p3");

    let width_before = pane_field(&env, "dev", "p3", "width");
    let height_before = pane_field(&env, "dev", "p3", "height");
    // Direct grow bindings avoid entering a mode for repeated adjustments.
    ui.leader("K"); // grow up inside the vertical split of the right subtree
    assert!(
        env.wait_until(10_000, || pane_field(&env, "dev", "p3", "height")
            > height_before),
        "leader K did not grow pane upward: before={height_before} after={}",
        pane_field(&env, "dev", "p3", "height")
    );
    ui.leader("H"); // grow left across the root horizontal boundary
    assert!(
        env.wait_until(10_000, || pane_field(&env, "dev", "p3", "width")
            > width_before),
        "leader H did not grow pane leftward: before={width_before} after={}",
        pane_field(&env, "dev", "p3", "width")
    );
    assert_eq!(session_panes(&env, "dev").len(), 3);

    // Resize mode repeats in all directions and reports impossible boundaries
    // without corrupting state or getting stuck.
    let height_before_mode = pane_field(&env, "dev", "p3", "height");
    let width_before_mode = pane_field(&env, "dev", "p3", "width");
    ui.leader("r");
    assert!(
        ui.wait_screen("RESIZE", WAIT) && ui.wait_screen("RESIZE:", WAIT),
        "resize mode hint missing:\n{}",
        ui.capture()
    );
    ui.send_text("k");
    assert!(
        env.wait_until(10_000, || pane_field(&env, "dev", "p3", "height")
            > height_before_mode)
    );
    ui.send_text("h");
    assert!(
        env.wait_until(10_000, || pane_field(&env, "dev", "p3", "width")
            > width_before_mode)
    );
    let height_grown = pane_field(&env, "dev", "p3", "height");
    let width_grown = pane_field(&env, "dev", "p3", "width");
    ui.send_text("K");
    assert!(
        env.wait_until(10_000, || pane_field(&env, "dev", "p3", "height")
            < height_grown),
        "resize shrink vertical failed"
    );
    ui.send_text("H");
    assert!(
        env.wait_until(10_000, || pane_field(&env, "dev", "p3", "width")
            < width_grown),
        "resize shrink horizontal failed"
    );
    ui.send_text("l");
    assert!(
        ui.wait_screen("cannot be resized further toward 'right'", WAIT),
        "missing boundary error feedback:\n{}",
        ui.capture()
    );
    assert!(ui.wait_screen("RESIZE", WAIT));
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Repeated adjustments near minimum dimensions keep all panes alive.
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE", WAIT));
    ui.send_text("kkkkkkkkkkkkkkk");
    ui.send_text("KKKKKKKKKKKKKKK");
    ui.send_text("lllllllllllllll");
    ui.send_text("LLLLLLLLLLLLLLL");
    thread_sleep(120);
    let panes = session_panes(&env, "dev");
    assert_eq!(panes.len(), 3, "panes disappeared during resize stress");
    assert!(panes.iter().all(|pane| {
        pane["width"].as_u64().is_some_and(|w| w > 0)
            && pane["height"].as_u64().is_some_and(|h| h > 0)
    }));
    assert!(ui.wait_screen("RESIZE", WAIT));
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Terminal resize changes the real PTY window size; all panes stay present.
    ui.resize(80, 24);
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        env.wait_until(10_000, || {
            let panes = session_panes(&env, "dev");
            panes.len() == 3
                && panes.iter().all(|pane| {
                    pane["width"].as_u64().is_some_and(|w| w > 0)
                        && pane["height"].as_u64().is_some_and(|h| h > 0)
                })
        }),
        "panes invalid after shrinking terminal: {:?}",
        session_panes(&env, "dev")
    );
    ui.resize(150, 45);
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert_eq!(session_panes(&env, "dev").len(), 3);
    assert!(!ui.capture().contains("panicked"));
    assert!(ui.wait_screen("1 · sh", WAIT) && ui.wait_screen("3 · shell", WAIT));

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_window_management_direct_navigation_reorder_rename_close_and_selector() {
    let env = TestEnv::new("tmux-windows");
    env.start_server();
    create_session(&env, "dev");
    let Some(ui) = spawn_attach(&env, "dev", 130, 35, None) else {
        return;
    };

    ui.leader("c");
    assert!(env.wait_until(10_000, || windows(&env, "dev").len() == 2));
    assert_eq!(active_window(&env, "dev").unwrap()["index"], 2);
    ui.leader("c");
    assert!(env.wait_until(10_000, || windows(&env, "dev").len() == 3));
    assert_eq!(active_window(&env, "dev").unwrap()["index"], 3);

    // Wrapping next/previous and direct numbered selection.
    ui.leader("n");
    assert!(
        env.wait_until(10_000, || {
            active_window(&env, "dev").is_some_and(|w| w["index"] == 1)
        }),
        "next window wrap failed; active={:?}",
        active_window(&env, "dev")
    );
    ui.leader("b");
    assert!(
        env.wait_until(10_000, || {
            active_window(&env, "dev").is_some_and(|w| w["index"] == 3)
        }),
        "last-window did not return to window 3"
    );
    ui.leader("p");
    assert!(
        env.wait_until(10_000, || {
            active_window(&env, "dev").is_some_and(|w| w["index"] == 2)
        }),
        "previous window failed"
    );
    ui.leader("1");
    assert!(
        env.wait_until(10_000, || {
            active_window(&env, "dev").is_some_and(|w| w["index"] == 1)
        }),
        "direct window 1 selection failed"
    );
    ui.leader("b");
    assert!(
        env.wait_until(10_000, || {
            active_window(&env, "dev").is_some_and(|w| w["index"] == 2)
        }),
        "last-window after numbered selection failed"
    );

    // Direct rename prompt.
    ui.leader("t");
    assert!(
        ui.wait_screen("PROMPT", WAIT) && ui.wait_screen("Rename window", WAIT),
        "rename window prompt missing:\n{}",
        ui.capture()
    );
    ui.send_key("C-u");
    ui.send_text("logs");
    ui.send_key("Enter");
    assert!(
        env.wait_until(10_000, || {
            windows(&env, "dev")
                .iter()
                .any(|window| window["name"] == "logs" && window["active"] == true)
        }),
        "rename window failed: {:?}",
        windows(&env, "dev")
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        ui.wait_screen("2:logs", WAIT),
        "renamed window missing from status:\n{}",
        ui.capture()
    );

    // Reorder active window 2 left and right with direct bindings.
    ui.leader("<");
    assert!(
        env.wait_until(10_000, || {
            let list = windows(&env, "dev");
            list.len() == 3
                && list[0]["name"] == "logs"
                && list[0]["index"] == 1
                && list[0]["active"] == true
                && list[1]["index"] == 2
                && list[2]["index"] == 3
        }),
        "move window left failed: {:?}",
        windows(&env, "dev")
    );
    assert!(ui.wait_screen("1:logs", WAIT));
    // Moving the already-first window left shows feedback instead of failing.
    ui.leader("<");
    assert!(ui.wait_screen("already first", WAIT));
    assert!(ui.wait_screen("NORMAL", WAIT));

    ui.leader(">");
    assert!(
        env.wait_until(10_000, || {
            let list = windows(&env, "dev");
            list.len() == 3
                && list[0]["index"] == 1
                && list[1]["name"] == "logs"
                && list[1]["index"] == 2
                && list[1]["active"] == true
                && list[2]["index"] == 3
        }),
        "move window right failed: {:?}",
        windows(&env, "dev")
    );
    assert!(ui.wait_screen("2:logs", WAIT));

    // Window close requires confirmation; cancellation preserves everything.
    ui.leader("&");
    assert!(
        ui.wait_screen("CONFIRM", WAIT) && ui.wait_screen("Close window 2", WAIT),
        "close window confirm missing:\n{}",
        ui.capture()
    );
    ui.send_key("n");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert_eq!(windows(&env, "dev").len(), 3);

    ui.leader("&");
    assert!(ui.wait_screen("CONFIRM", WAIT));
    ui.send_key("y");
    assert!(
        env.wait_until(10_000, || {
            let list = windows(&env, "dev");
            list.len() == 2
                && list.iter().filter(|w| w["active"] == true).count() == 1
                && list[0]["index"] == 1
                && list[1]["index"] == 2
        }),
        "close window failed or left non-contiguous indices: {:?}",
        windows(&env, "dev")
    );
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Interactive window selector navigates and switches windows.
    ui.leader("w");
    assert!(
        ui.wait_screen("WINDOW SELECT", WAIT),
        "window selector missing:\n{}",
        ui.capture()
    );
    let before = active_window(&env, "dev").unwrap()["index"]
        .as_u64()
        .unwrap();
    if before == 1 {
        ui.send_key("End");
    } else {
        ui.send_key("Home");
    }
    ui.send_key("Enter");
    assert!(
        env.wait_until(10_000, || {
            active_window(&env, "dev")
                .and_then(|window| window["index"].as_u64())
                .is_some_and(|index| index != before)
        }),
        "window selector did not switch windows"
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        ui.wait_screen(
            &format!("[{}:", active_window(&env, "dev").unwrap()["index"]),
            WAIT
        ),
        "status line did not reflect selected window:\n{}",
        ui.capture()
    );

    // Move the active pane into the other window via leader M.
    let split = env.run(&["pane", "split", "-t", "dev", "--direction", "right"]);
    assert_success(&split, "split for move-pane");
    let moved_id = active_pane_id(&env, "dev");
    assert_eq!(session_panes(&env, "dev").len(), 2);
    let source_window = active_window(&env, "dev").unwrap()["index"]
        .as_u64()
        .unwrap();
    let target_index = if source_window == 1 { 2 } else { 1 };
    ui.leader("M");
    assert!(
        ui.wait_screen("PROMPT", WAIT)
            && ui.wait_screen("Move pane", WAIT)
            && ui.wait_screen("to window (target)", WAIT),
        "move pane prompt missing:\n{}",
        ui.capture()
    );
    ui.send_text(&target_index.to_string());
    ui.send_key("Enter");
    assert!(
        env.wait_until(10_000, || {
            all_panes(&env)
                .iter()
                .any(|pane| pane["id"] == moved_id.as_str() && pane["window_index"] == target_index)
        }),
        "move pane did not reach window {target_index}: {:?} screen:\n{}",
        all_panes(&env),
        ui.capture()
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    let _ = source_window;

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_keybinding_cancellation_no_timeout_and_rapid_presses() {
    let env = TestEnv::new("tmux-keys");
    let config = env.root.join("legacy-timeout.kdl");
    std::fs::write(
        &config,
        "ui {\n  keybindings {\n    timeout-ms 100\n  }\n}\n",
    )
    .unwrap();
    assert_success(
        &env.run_with_config(Some(&config), &["server", "start"]),
        "start server with legacy timeout config",
    );
    create_session(&env, "dev");
    let extra = env.run(&["window", "new", "extra", "-t", "dev", "--no-focus"]);
    assert_success(&extra, "create extra window");
    let Some(ui) = spawn_attach(&env, "dev", 110, 32, Some(&config)) else {
        return;
    };

    // Leader state must not expire on the legacy timeout. Escape cancels it.
    ui.begin_leader();
    assert!(ui.wait_screen("LEADER", WAIT) && ui.wait_screen("waiting for key", WAIT));
    thread_sleep(500);
    let pending = ui.capture();
    assert!(pending.contains("LEADER"), "leader expired:\n{pending}");
    assert!(
        pending.contains("waiting for key"),
        "leader hint expired:\n{pending}"
    );
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("Leader cancelled", WAIT) && ui.wait_screen("NORMAL", WAIT),
        "Escape did not cancel leader:\n{}",
        ui.capture()
    );

    // Invalid key cancels safely and never leaks to the shell.
    ui.leader("Z");
    assert!(ui.wait_screen("Unknown leader key", WAIT));
    assert!(ui.wait_screen("NORMAL", WAIT));
    let shell_output = env.capture("dev");
    assert!(
        !shell_output.contains('Z'),
        "invalid leader leaked into pane"
    );
    // Pressing the leader again cancels pending state.
    ui.begin_leader();
    assert!(ui.wait_screen("LEADER", WAIT));
    ui.begin_leader();
    assert!(ui.wait_screen("Leader cancelled", WAIT) && ui.wait_screen("NORMAL", WAIT));

    // Escape cancels every modal mode without forwarding input to the pane.
    for (action, expected) in [
        ("v", "VISUAL"),
        ("r", "RESIZE"),
        ("[", "COPY"),
        (":", "COMMAND"),
        ("s", "SESSION SELECT"),
        ("w", "WINDOW SELECT"),
        ("t", "PROMPT"),
        ("x", "CONFIRM"),
        ("m", "LUGTERM MANAGER"),
        ("?", "LUGTERM HELP"),
    ] {
        ui.leader(action);
        assert!(
            ui.wait_screen(expected, WAIT),
            "mode {expected} did not open for leader {action}:\n{}",
            ui.capture()
        );
        ui.send_key("Escape");
        assert!(
            ui.wait_screen_absent(expected, WAIT) && ui.wait_screen("NORMAL", WAIT),
            "Escape did not cancel {expected}:\n{}",
            ui.capture()
        );
    }
    // Help toggle via leader+? still closes with another leader+?.
    ui.leader("?");
    assert!(ui.wait_screen("LUGTERM HELP", WAIT));
    ui.leader("?");
    assert!(ui.wait_screen("NORMAL", WAIT) && ui.wait_screen_absent("LUGTERM HELP", WAIT));

    // Normal typing still reaches the shell; rapid leader presses never get
    // stuck and never corrupt window state.
    ui.send_text("echo TMUX_NORMAL_OK");
    ui.send_key("Enter");
    assert!(
        ui.wait_screen("TMUX_NORMAL_OK", WAIT),
        "normal pane input did not reach shell:\n{}",
        ui.capture()
    );
    let keys = "\x1b p".repeat(12);
    ui.send_text(&keys);
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert_eq!(windows(&env, "dev").len(), 2);
    assert!(ui.wait_screen_absent("LEADER:", WAIT));
    ui.send_text("echo RAPID_OK");
    ui.send_key("Enter");
    assert!(ui.wait_screen("RAPID_OK", WAIT));
    assert!(!ui.capture().contains("panicked"));
}

#[test]
fn tmux_statusline_widths_long_unicode_names_and_many_windows() {
    let env = TestEnv::new("tmux-status");
    env.start_server();
    create_session(&env, "dev");
    let rename = env.run(&["window", "rename", "editor", "-t", "dev:1"]);
    assert_success(&rename, "rename initial window");
    let long_name = "logs-build-and-deploy-very-long-name";
    let unicode_name = "日本語-界";
    for name in [long_name, unicode_name, "short"] {
        let output = env.run(&["window", "new", name, "-t", "dev", "--no-focus"]);
        assert_success(&output, &format!("window new {name}"));
    }
    let select_first = env.run(&["window", "select", "-t", "dev", "1"]);
    assert_success(&select_first, "select first window");
    let Some(mut ui) = spawn_attach(&env, "dev", 120, 30, None) else {
        return;
    };
    // Wide status: all short names and the long name fit without truncation.
    assert!(
        ui.wait_screen("[1:editor]", WAIT),
        "initial window list not rendered:\n{}",
        ui.capture()
    );
    let wide_status = status_line(&ui);
    assert!(wide_status.contains("NORMAL"), "{wide_status}");
    assert!(wide_status.contains("dev"), "{wide_status}");
    assert!(wide_status.contains("[1:editor]"), "{wide_status}");
    assert!(
        wide_status.contains(&format!("2:{long_name}")),
        "{wide_status}"
    );
    assert!(
        wide_status.contains(&format!("3:{unicode_name}")),
        "{wide_status}"
    );
    assert!(wide_status.contains("4:short"), "{wide_status}");
    assert!(UnicodeWidthStr::width(wide_status.as_str()) <= 120);

    // Medium status: truncate long names only when needed, keep active full.
    ui.resize(80, 24);
    assert!(ui.wait_screen("NORMAL", WAIT));
    let medium_status = wait_status(&ui, |line| {
        line.contains("NORMAL") && line.contains("editor")
    });
    assert!(medium_status.contains("[1:editor]"), "{medium_status}");
    assert!(UnicodeWidthStr::width(medium_status.as_str()) <= 80);
    assert!(!medium_status.contains("panicked"));

    // Narrow status: active window remains visible with useful name; bar does
    // not overflow and does not blindly drop the window list first.
    ui.resize(56, 20);
    assert!(ui.wait_screen("NORMAL", WAIT));
    let narrow = wait_status(&ui, |line| line.contains("NORMAL"));
    assert!(
        narrow.contains("editor"),
        "active tab lost at width 56: {narrow}"
    );
    assert!(UnicodeWidthStr::width(narrow.as_str()) <= 56, "{narrow}");
    assert!(ui.wait_screen("NORMAL", WAIT));

    ui.resize(36, 14);
    assert!(ui.wait_screen("NORMAL", WAIT));
    let tighter = wait_status(&ui, |line| line.contains("NORMAL"));
    assert!(
        tighter.contains("editor") || tighter.contains("1:"),
        "active window not represented at width 36: {tighter}"
    );
    assert!(UnicodeWidthStr::width(tighter.as_str()) <= 36, "{tighter}");

    ui.resize(24, 10);
    assert!(ui.wait_screen("NORMAL", WAIT));
    let tiny = wait_status(&ui, |line| line.contains("NORMAL"));
    assert!(UnicodeWidthStr::width(tiny.as_str()) <= 24, "{tiny}");
    assert!(tiny.contains("NORMAL"), "{tiny}");
    assert!(
        tiny.contains("editor") || tiny.contains("1:") || tiny.contains("[1"),
        "active tab completely lost at width 24: {tiny}"
    );

    // Active window priority: make the long-named window active and narrow the
    // terminal; its name still leads the tab list while inactive tabs shrink.
    let select_long = env.run(&["window", "select", "-t", "dev", "2"]);
    assert_success(&select_long, "select long window");
    assert!(
        ui.wait_screen("[2:logs", WAIT),
        "active long tab missing:\n{}",
        ui.capture()
    );
    ui.resize(64, 20);
    assert!(ui.wait_screen("NORMAL", WAIT));
    let active_status = wait_status(&ui, |line| line.contains("NORMAL"));
    assert!(active_status.contains("[2:logs"), "{active_status}");
    assert!(UnicodeWidthStr::width(active_status.as_str()) <= 64);
    assert!(ui.capture().contains("[2:logs"));

    // Many windows overflow intelligently; active remains visible and hidden
    // counts account for omitted tabs.
    for index in 5..=11 {
        let name = format!("w{index}");
        let output = env.run(&["window", "new", &name, "-t", "dev", "--no-focus"]);
        assert_success(&output, "window new");
    }
    let select_many = env.run(&["window", "select", "-t", "dev", "11"]);
    assert_success(&select_many, "select last window");
    ui.resize(150, 35);
    assert!(ui.wait_screen("NORMAL", WAIT));
    let many = wait_status(&ui, |line| line.contains("[11:w11]"));
    assert!(many.contains("[11:w11]"), "{many}");
    assert!(many.contains('+'), "expected overflow count in {many}");
    assert!(UnicodeWidthStr::width(many.as_str()) <= 150, "{many}");
    assert!(ui.wait_screen("[11:w11]", WAIT));

    // Unicode session/window names render without breaking the bar.
    let unicode_session = "développement-界";
    create_session(&env, unicode_session);
    let renamed = env.run(&["window", "rename", "日本語ウィンドウ", "-t", "dev:1"]);
    assert_success(&renamed, "rename unicode window");
    assert!(ui.wait_screen("[11:w11]", WAIT));
    assert!(!ui.capture().contains("panicked"));

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

fn thread_sleep(millis: u64) {
    std::thread::sleep(Duration::from_millis(millis));
}

fn wait_status(ui: &TmuxTui, mut predicate: impl FnMut(&str) -> bool) -> String {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let line = status_line(ui);
        if predicate(&line) || std::time::Instant::now() >= deadline {
            return line;
        }
        thread_sleep(40);
    }
}

#[test]
fn tmux_stress_mixed_keyboard_modes_resizes_and_external_mutations() {
    let env = TestEnv::new("tmux-stress");
    env.start_server();
    create_session(&env, "dev");
    for name in ["two", "three"] {
        let output = env.run(&["window", "new", name, "-t", "dev", "--no-focus"]);
        assert_success(&output, "seed windows");
    }
    let Some(mut ui) = spawn_attach(&env, "dev", 110, 32, None) else {
        return;
    };

    let mut seed = 0x5eed_1234_9abc_def0u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        seed
    };
    for iteration in 0..18u32 {
        match next() % 8 {
            0 => {
                ui.leader("n");
            }
            1 => {
                ui.leader("p");
            }
            2 => {
                ui.leader("1");
            }
            3 => {
                ui.leader("v");
                let _ = ui.wait_screen("VISUAL", Duration::from_secs(3));
                ui.send_text(if next() % 2 == 0 { "l" } else { "h" });
                ui.send_key("Escape");
            }
            4 => {
                ui.leader("r");
                let _ = ui.wait_screen("RESIZE", Duration::from_secs(3));
                let keys = match next() % 4 {
                    0 => "h",
                    1 => "j",
                    2 => "k",
                    _ => "l",
                };
                ui.send_text(keys);
                ui.send_key("Escape");
            }
            5 => {
                let split = env.run(&["pane", "split", "-t", "dev", "--direction", "right"]);
                let _ = split;
                let close = env.run(&["--json", "pane", "list", "-t", "dev"]);
                if close.status.success()
                    && let Ok(value) = serde_json::from_slice::<serde_json::Value>(&close.stdout)
                    && value["panes"]
                        .as_array()
                        .is_some_and(|panes| panes.len() > 3)
                {
                    let target = value["panes"]
                        .as_array()
                        .and_then(|panes| panes.last())
                        .and_then(|pane| pane["id"].as_str())
                        .unwrap_or("dev")
                        .to_owned();
                    let target = format!("%{}", target.trim_start_matches('p'));
                    let close = env.run(&["pane", "close", "-t", &target]);
                    let _ = close;
                }
            }
            6 => {
                let name = format!("stress{iteration}");
                let _ = env.run(&["window", "new", &name, "-t", "dev", "--no-focus"]);
                if windows(&env, "dev").len() > 5 {
                    let close = env.run(&["window", "close", "-t", "dev:5", "--yes"]);
                    let _ = close;
                }
            }
            _ => {
                ui.begin_leader();
                let _ = ui.wait_screen("LEADER", Duration::from_secs(3));
                ui.send_key("Escape");
            }
        }
        if iteration % 5 == 0 {
            let (cols, rows) = if iteration % 10 == 0 {
                (90, 26)
            } else {
                (120, 34)
            };
            ui.resize(cols, rows);
        }
        assert!(
            ui.wait_screen("NORMAL", WAIT),
            "iteration {iteration} stuck in a modal state:\n{}",
            ui.capture()
        );
    }
    assert!(ui.wait_screen_absent("LEADER:", WAIT));
    assert!(!all_panes(&env).is_empty());
    assert!(!windows(&env, "dev").is_empty());
    assert!(env.session_exists("dev"));
    assert!(!ui.capture().contains("panicked"));
    assert!(!ui.capture().contains("[lugterm exited"));

    ui.leader("d");
    assert!(
        ui.wait_screen("[lugterm exited 0]", WAIT),
        "attach failed to detach cleanly:\n{}",
        ui.capture()
    );
}
