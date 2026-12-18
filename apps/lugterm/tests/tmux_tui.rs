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
use lugterm::config::{StatusPosition, UiConfig};
use lugterm::layout::Rect;
use lugterm::tui::geometry::{ScreenLayout, clip_pane_content};
use nix::sys::signal::kill;
use nix::unistd::Pid;
use tmux_harness::{TerminalCursor, TmuxTui, tmux_available};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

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

fn spawn_attach_unlabelled(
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
        ui.wait_screen("sh-5.3$", WAIT),
        "attach did not render initial pane content; screen:\n{}",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaneGeom {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    content: Rect,
}

fn geom_from_json(pane: &serde_json::Value) -> Option<PaneGeom> {
    let u16_field = |field: &str| -> Option<u16> {
        pane.get(field)
            .and_then(|value| value.as_u64())
            .and_then(|value| u16::try_from(value).ok())
    };
    Some(PaneGeom {
        x: u16_field("x")?,
        y: u16_field("y")?,
        width: u16_field("width")?,
        height: u16_field("height")?,
        content: Rect::new(
            u16_field("content_x")?,
            u16_field("content_y")?,
            u16_field("content_width")?,
            u16_field("content_height")?,
        ),
    })
}

fn pane_geom(env: &TestEnv, target: &str, id: &str) -> Option<PaneGeom> {
    let panes = session_panes(env, target);
    let pane = panes.iter().find(|pane| pane["id"] == id)?;
    geom_from_json(pane)
}

fn pane_geoms(env: &TestEnv, target: &str) -> Vec<(String, PaneGeom)> {
    session_panes(env, target)
        .iter()
        .filter_map(|pane| {
            let id = pane["id"].as_str()?.to_owned();
            let geom = geom_from_json(pane)?;
            Some((id, geom))
        })
        .collect()
}

fn geom_of(geoms: &[(String, PaneGeom)], id: &str) -> PaneGeom {
    geoms
        .iter()
        .find(|(pane_id, _)| pane_id == id)
        .map(|(_, geom)| *geom)
        .unwrap_or_else(|| panic!("missing pane {id} in {geoms:?}"))
}

/// Verifies every visible pane has a non-zero rectangle, all panes are inside
/// the workspace, and together they exactly tile it without overlap.
fn assert_panes_tile(
    env: &TestEnv,
    target: &str,
    cols: u16,
    rows: u16,
    ui_config: &UiConfig,
    context: &str,
) -> Vec<(String, PaneGeom)> {
    let layout = ScreenLayout::new(ui_config, cols, rows);
    let geoms = pane_geoms(env, target);
    assert!(!geoms.is_empty(), "{context}: no panes");
    let content_rows = layout.content_rows;
    let width = usize::from(cols);
    let height = usize::from(content_rows);
    let mut covered = vec![false; width * height];
    for (id, geom) in &geoms {
        assert!(
            geom.width > 0 && geom.height > 0,
            "{context}: {id} became zero-sized: {geom:?}"
        );
        assert!(
            geom.x + geom.width <= cols && geom.y + geom.height <= content_rows,
            "{context}: {id} outside workspace {cols}x{content_rows}: {geom:?}"
        );
        for y in geom.y..geom.y + geom.height {
            for x in geom.x..geom.x + geom.width {
                let index = usize::from(y) * width + usize::from(x);
                assert!(!covered[index], "{context}: overlap at ({x},{y}) for {id}");
                covered[index] = true;
            }
        }
    }
    assert!(
        covered.iter().all(|cell| *cell),
        "{context}: panes do not exactly tile {cols}x{content_rows}: {geoms:?}"
    );
    geoms
}

fn expected_screen_content(geom: PaneGeom, ui: &UiConfig, cols: u16, rows: u16) -> Rect {
    let layout = ScreenLayout::new(ui, cols, rows);
    clip_pane_content(
        Rect::new(geom.x, geom.y, geom.width, geom.height),
        geom.content,
        layout,
    )
    .expect("pane content viewport must be visible")
}

fn assert_cursor_in_rect(cursor: TerminalCursor, rect: Rect, context: &str) {
    assert!(cursor.visible, "{context}: cursor hidden");
    assert!(
        cursor.x >= rect.x
            && cursor.x < rect.x.saturating_add(rect.width)
            && cursor.y >= rect.y
            && cursor.y < rect.y.saturating_add(rect.height),
        "{context}: cursor ({}, {}) outside content rect {rect:?}",
        cursor.x,
        cursor.y
    );
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AnsiCellStyle {
    bold: bool,
    underline: bool,
    reverse: bool,
    fg_set: bool,
    bg_set: bool,
}

impl AnsiCellStyle {
    fn is_visual_marker(self) -> bool {
        self.underline && self.fg_set && self.bg_set && (self.bold || self.reverse)
    }
}

fn apply_sgr(style: &mut AnsiCellStyle, sequence: &str) {
    let codes: Vec<u16> = if sequence.is_empty() {
        vec![0]
    } else {
        sequence
            .split(';')
            .map(|part| part.parse::<u16>().unwrap_or(0))
            .collect()
    };
    let mut index = 0usize;
    while index < codes.len() {
        let code = codes[index];
        index += 1;
        match code {
            0 => *style = AnsiCellStyle::default(),
            1 => style.bold = true,
            22 => style.bold = false,
            4 => style.underline = true,
            24 => style.underline = false,
            7 => style.reverse = true,
            27 => style.reverse = false,
            30..=37 | 90..=97 => style.fg_set = true,
            39 => style.fg_set = false,
            40..=47 | 100..=107 => style.bg_set = true,
            49 => style.bg_set = false,
            38 | 48 => {
                let foreground = code == 38;
                match codes.get(index).copied() {
                    Some(5) => {
                        index = (index + 2).min(codes.len());
                        if foreground {
                            style.fg_set = true;
                        } else {
                            style.bg_set = true;
                        }
                    }
                    Some(2) => {
                        index = (index + 4).min(codes.len());
                        if foreground {
                            style.fg_set = true;
                        } else {
                            style.bg_set = true;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// Parses tmux `capture-pane -e` output and returns the style at a screen cell.
fn ansi_style_at(ansi: &str, target_x: u16, target_y: u16) -> Option<AnsiCellStyle> {
    let mut style = AnsiCellStyle::default();
    let mut x = 0u16;
    let mut y = 0u16;
    let mut chars = ansi.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    let _ = chars.next();
                    let mut sequence = String::new();
                    let mut final_char = None;
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            final_char = Some(next);
                            break;
                        }
                        sequence.push(next);
                    }
                    if final_char == Some('m') {
                        apply_sgr(&mut style, &sequence);
                    }
                }
                Some('(') | Some(')') => {
                    let _ = chars.next();
                    let _ = chars.next();
                }
                Some(_) => {
                    let _ = chars.next();
                }
                None => {}
            }
            continue;
        }
        if ch == '\r' {
            x = 0;
            continue;
        }
        if ch == '\n' {
            y = y.saturating_add(1);
            x = 0;
            continue;
        }
        if ch.is_control() {
            continue;
        }
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            continue;
        }
        let width_u16 = u16::try_from(width).unwrap_or(1);
        if y == target_y && x == target_x {
            return Some(style);
        }
        if y == target_y && x > target_x {
            return None;
        }
        x = x.saturating_add(width_u16);
    }
    None
}

fn screen_char(screen: &str, x: u16, y: u16) -> Option<char> {
    let line = screen.lines().nth(usize::from(y))?;
    let mut column = 0u16;
    for ch in line.chars() {
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            continue;
        }
        if column == x {
            return Some(ch);
        }
        column = column.saturating_add(u16::try_from(width).unwrap_or(1));
        if column > x {
            return Some('\0');
        }
    }
    None
}

fn visual_ui(status: StatusPosition) -> UiConfig {
    let mut ui = UiConfig::default();
    ui.status.position = status;
    ui
}

fn wait_visual_cursor(
    ui: &TmuxTui,
    geom: PaneGeom,
    ui_config: &UiConfig,
    cols: u16,
    rows: u16,
    context: &str,
) -> (TerminalCursor, Rect) {
    let rect = expected_screen_content(geom, ui_config, cols, rows);
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        if let Some(cursor) = ui.cursor_state()
            && cursor.visible
            && cursor.x >= rect.x
            && cursor.x < rect.x.saturating_add(rect.width)
            && cursor.y >= rect.y
            && cursor.y < rect.y.saturating_add(rect.height)
            && ansi_style_at(&ui.capture_ansi(), cursor.x, cursor.y)
                .is_some_and(|style| style.is_visual_marker())
        {
            assert_cursor_in_rect(cursor, rect, context);
            return (cursor, rect);
        }
        if std::time::Instant::now() >= deadline {
            let style = ui
                .cursor_state()
                .and_then(|cursor| ansi_style_at(&ui.capture_ansi(), cursor.x, cursor.y));
            panic!(
                "{context}: visual cursor marker not visible inside {rect:?}: cursor={:?} style={style:?}\n{}",
                ui.cursor_state(),
                ui.capture()
            );
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// Waits until a pane's rendered boundary reflects the authoritative engine
/// dimensions. Only used for rounded border layouts.
fn wait_rendered_horizontal_boundary(ui: &TmuxTui, left: PaneGeom, right: PaneGeom) -> bool {
    assert_eq!(left.x.saturating_add(left.width), right.x);
    let boundary_x = left.x.saturating_add(left.width);
    let shared_top = left.y.max(right.y);
    let shared_bottom = left
        .y
        .saturating_add(left.height)
        .min(right.y.saturating_add(right.height));
    if shared_bottom <= shared_top.saturating_add(1) {
        return false;
    }
    ui.wait_until(WAIT, || {
        let screen = ui.capture();
        ((shared_top.saturating_add(1))..shared_bottom.saturating_sub(1)).all(|y| {
            screen_char(&screen, boundary_x.saturating_sub(1), y) == Some('│')
                && screen_char(&screen, boundary_x, y) == Some('│')
        })
    })
}

fn wait_rendered_vertical_boundary(ui: &TmuxTui, top: PaneGeom, bottom: PaneGeom) -> bool {
    assert_eq!(top.y.saturating_add(top.height), bottom.y);
    let boundary_top = top.y.saturating_add(top.height).saturating_sub(1);
    let boundary_bottom = bottom.y;
    let probe_x = top.x.saturating_add(1);
    ui.wait_until(WAIT, || {
        let screen = ui.capture();
        screen_char(&screen, probe_x, boundary_top) == Some('─')
            && screen_char(&screen, probe_x, boundary_bottom) == Some('─')
    })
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
    ui.send_key("Tab");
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
    ui.send_key("Tab");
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
    ui.send_key("Tab");
    assert!(ui.wait_screen("VISUAL: 1:shell ↔ 2:sh", WAIT));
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
    assert!(
        ui.wait_screen("RESIZE", WAIT),
        "resize mode lost during repeated adjustments:\n{}",
        ui.capture()
    );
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
        "last-window did not return to window 3; active={:?}\n{}",
        active_window(&env, "dev"),
        ui.capture()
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

fn wait_normal_cursor(ui: &TmuxTui, rect: Rect, context: &str) -> TerminalCursor {
    let cursor = ui
        .wait_cursor(WAIT, |cursor| {
            if !cursor.visible {
                return false;
            }
            if cursor.x < rect.x
                || cursor.x >= rect.x.saturating_add(rect.width)
                || cursor.y < rect.y
                || cursor.y >= rect.y.saturating_add(rect.height)
            {
                return false;
            }
            // A blank cell may be omitted from `capture-pane -e`; only a
            // residual visual-marker style is a failure.
            ansi_style_at(&ui.capture_ansi(), cursor.x, cursor.y)
                .is_none_or(|style| !style.is_visual_marker())
        })
        .unwrap_or_else(|| {
            panic!(
                "{context}: normal cursor did not restore cleanly; cursor={:?}\n{}",
                ui.cursor_state(),
                ui.capture()
            )
        });
    assert_cursor_in_rect(cursor, rect, context);
    cursor
}

#[test]
fn tmux_visual_cursor_visible_navigation_and_pane_transitions() {
    let env = TestEnv::new("tmux-visual-cursor");
    env.start_server();
    create_session(&env, "dev");
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    let ui_config = visual_ui(StatusPosition::Bottom);
    let p1 = pane_geom(&env, "dev", "p1").expect("p1 geometry");
    let rect1 = expected_screen_content(p1, &ui_config, 100, 30);

    // Single pane: enter visual mode and verify a visible marker inside the
    // pane content viewport (never on borders/header/status), then drive the
    // cursor into every edge.
    ui.leader("v");
    assert!(
        ui.wait_screen("VISUAL:", WAIT),
        "visual mode hint missing:\n{}",
        ui.capture()
    );
    let (start, _) = wait_visual_cursor(&ui, p1, &ui_config, 100, 30, "single pane visual");
    assert_cursor_in_rect(start, rect1, "single pane initial cursor");
    ui.send_text(&"h".repeat(120));
    let left = ui
        .wait_cursor(WAIT, |cursor| cursor.visible && cursor.x == rect1.x)
        .unwrap_or_else(|| panic!("cursor did not reach left edge:\n{}", ui.capture()));
    assert_cursor_in_rect(left, rect1, "left edge");
    ui.send_text(&"k".repeat(60));
    let top_left = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == rect1.x && cursor.y == rect1.y
        })
        .unwrap_or_else(|| panic!("cursor did not reach top-left:\n{}", ui.capture()));
    assert_cursor_in_rect(top_left, rect1, "top-left edge");
    ui.send_text(&"j".repeat(80));
    ui.send_text(&"l".repeat(160));
    let bottom_right = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x == rect1.x.saturating_add(rect1.width).saturating_sub(1)
                && cursor.y == rect1.y.saturating_add(rect1.height).saturating_sub(1)
        })
        .unwrap_or_else(|| panic!("cursor did not reach bottom-right:\n{}", ui.capture()));
    assert_cursor_in_rect(bottom_right, rect1, "bottom-right edge");
    let marker = ansi_style_at(&ui.capture_ansi(), bottom_right.x, bottom_right.y)
        .expect("marker cell style");
    assert!(
        marker.is_visual_marker(),
        "marker style missing: {marker:?}"
    );
    // Escape restores the normal PTY cursor and hides visual feedback.
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(ui.wait_screen_absent("VISUAL:", WAIT));
    wait_normal_cursor(&ui, rect1, "single pane after escape");

    // Two horizontal panes: directional navigation stays inside the selected
    // pane content area and crosses into the adjacent pane only at boundaries.
    let split = env.run(&["pane", "split", "-t", "dev", "--direction", "right"]);
    assert_success(&split, "split right for visual cursor test");
    assert!(
        env.wait_until(10_000, || session_panes(&env, "dev").len() == 2),
        "split did not create second pane"
    );
    assert!(
        ui.wait_screen("2 · shell", WAIT),
        "second pane not rendered:\n{}",
        ui.capture()
    );
    let p1 = pane_geom(&env, "dev", "p1").expect("p1 geometry");
    let p2 = pane_geom(&env, "dev", "p2").expect("p2 geometry");
    let rect1 = expected_screen_content(p1, &ui_config, 100, 30);
    let rect2 = expected_screen_content(p2, &ui_config, 100, 30);
    assert_eq!(active_pane_id(&env, "dev"), "p2");

    ui.leader("v");
    assert!(ui.wait_screen("VISUAL:", WAIT));
    let (start, _) = wait_visual_cursor(&ui, p2, &ui_config, 100, 30, "two-pane p2 start");
    assert_cursor_in_rect(start, rect2, "p2 initial cursor");
    let local_column = start.x.saturating_sub(rect2.x);
    ui.send_text(&"h".repeat(usize::from(local_column).saturating_add(1)));
    let entered_left = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x == rect1.x.saturating_add(rect1.width).saturating_sub(1)
                && cursor.y >= rect1.y
                && cursor.y < rect1.y.saturating_add(rect1.height)
        })
        .unwrap_or_else(|| panic!("cursor did not transition into p1:\n{}", ui.capture()));
    assert_cursor_in_rect(entered_left, rect1, "entered p1 from right edge");
    assert!(
        ui.wait_screen("VISUAL: 2:shell ↔ 1:sh", WAIT),
        "visual selection feedback did not match p1:\n{}",
        ui.capture()
    );
    let marker =
        ansi_style_at(&ui.capture_ansi(), entered_left.x, entered_left.y).expect("p1 marker style");
    assert!(marker.is_visual_marker(), "p1 marker style missing");

    // Moving right at p1's right edge re-enters p2 at its left content edge.
    ui.send_text("l");
    let returned_right = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x == rect2.x
                && cursor.y >= rect2.y
                && cursor.y < rect2.y.saturating_add(rect2.height)
        })
        .unwrap_or_else(|| panic!("cursor did not re-enter p2:\n{}", ui.capture()));
    assert_cursor_in_rect(returned_right, rect2, "re-entered p2");

    // Arrow keys work identically to h/j/k/l and stay inside p2.
    let before = returned_right;
    ui.send_key("Down");
    let moved_down = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == before.x && cursor.y == before.y + 1
        })
        .unwrap_or_else(|| panic!("Down arrow did not move cursor:\n{}", ui.capture()));
    assert_cursor_in_rect(moved_down, rect2, "after Down");
    ui.send_key("Up");
    let moved_up = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == before.x && cursor.y == before.y
        })
        .unwrap_or_else(|| panic!("Up arrow did not restore row:\n{}", ui.capture()));
    assert_cursor_in_rect(moved_up, rect2, "after Up");
    ui.send_key("Right");
    let moved_right = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == before.x + 1 && cursor.y == before.y
        })
        .unwrap_or_else(|| panic!("Right arrow did not move cursor:\n{}", ui.capture()));
    assert_cursor_in_rect(moved_right, rect2, "after Right");
    ui.send_key("Left");
    let moved_left = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == before.x && cursor.y == before.y
        })
        .unwrap_or_else(|| panic!("Left arrow did not restore column:\n{}", ui.capture()));
    assert_cursor_in_rect(moved_left, rect2, "after Left");

    // Repeated movement against the top edge stays clamped in the content area.
    ui.send_text(&"k".repeat(80));
    let top = ui
        .wait_cursor(WAIT, |cursor| cursor.visible && cursor.y == rect2.y)
        .unwrap_or_else(|| panic!("cursor did not clamp at top edge:\n{}", ui.capture()));
    assert_cursor_in_rect(top, rect2, "top clamp");
    let marker = ansi_style_at(&ui.capture_ansi(), top.x, top.y).expect("top marker style");
    assert!(
        marker.is_visual_marker(),
        "cursor marker disappeared at top"
    );

    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
    wait_normal_cursor(&ui, rect2, "two-pane after escape");
    assert_eq!(active_pane_id(&env, "dev"), "p2");

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_visual_cursor_nested_layout_and_zoom_boundaries() {
    let env = TestEnv::new("tmux-visual-nested");
    env.start_server();
    create_session(&env, "dev");
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "split root right",
    );
    assert_success(
        &env.run(&["pane", "split", "-t", "dev:1.2", "--direction", "down"]),
        "split right subtree down",
    );
    // p1 left full-height; p2 right-top; p3 right-bottom.
    assert_success(
        &env.run(&["pane", "focus", "left", "-t", "dev:1.2"]),
        "focus left full-height pane",
    );
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    assert_eq!(active_pane_id(&env, "dev"), "p1");
    let ui_config = visual_ui(StatusPosition::Bottom);
    let p1 = pane_geom(&env, "dev", "p1").expect("p1 geometry");
    let p2 = pane_geom(&env, "dev", "p2").expect("p2 geometry");
    let p3 = pane_geom(&env, "dev", "p3").expect("p3 geometry");
    let rect1 = expected_screen_content(p1, &ui_config, 100, 30);
    let rect2 = expected_screen_content(p2, &ui_config, 100, 30);
    let rect3 = expected_screen_content(p3, &ui_config, 100, 30);

    ui.leader("v");
    assert!(ui.wait_screen("VISUAL:", WAIT));
    wait_visual_cursor(&ui, p1, &ui_config, 100, 30, "nested p1 start");
    // Move to the bottom-left of the full-height left pane, then to its right
    // edge, then cross right. The cursor must enter p3 (covering that row),
    // not p2 at the top.
    ui.send_text(&"h".repeat(120));
    ui.send_text(&"j".repeat(80));
    let bottom_left = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x == rect1.x
                && cursor.y == rect1.y.saturating_add(rect1.height).saturating_sub(1)
        })
        .unwrap_or_else(|| panic!("cursor did not reach p1 bottom-left:\n{}", ui.capture()));
    assert_cursor_in_rect(bottom_left, rect1, "p1 bottom-left");
    ui.send_text(&"l".repeat(usize::from(rect1.width.saturating_sub(1))));
    let bottom_right = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x == rect1.x.saturating_add(rect1.width).saturating_sub(1)
                && cursor.y == rect1.y.saturating_add(rect1.height).saturating_sub(1)
        })
        .unwrap_or_else(|| panic!("cursor did not reach p1 bottom-right:\n{}", ui.capture()));
    assert_cursor_in_rect(bottom_right, rect1, "p1 bottom-right");
    ui.send_text("l");
    let crossed = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == rect3.x && cursor.y == bottom_right.y
        })
        .unwrap_or_else(|| panic!("cursor did not enter bottom-right pane:\n{}", ui.capture()));
    assert_cursor_in_rect(crossed, rect3, "crossed into p3");
    assert!(
        crossed.y >= rect3.y
            && crossed.y < rect3.y.saturating_add(rect3.height)
            && (crossed.y < rect2.y || crossed.y >= rect2.y.saturating_add(rect2.height)),
        "cursor entered wrong pane: cursor={crossed:?} p2={rect2:?} p3={rect3:?}"
    );
    assert!(
        ui.wait_screen("↔ 3:", WAIT),
        "selected pane feedback did not show p3:\n{}",
        ui.capture()
    );

    // Tab/Shift-Tab cycle panes and reset to a valid cursor in each content box.
    ui.send_key("Tab");
    let tabbed = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x >= rect1.x
                && cursor.y >= rect1.y
                && cursor.x < rect1.x + rect1.width
                && cursor.y < rect1.y + rect1.height
        })
        .unwrap_or_else(|| {
            panic!(
                "Tab did not select a pane with visible cursor:\n{}",
                ui.capture()
            )
        });
    assert_cursor_in_rect(tabbed, rect1, "tabbed pane");
    ui.send_text("\x1b[Z");
    let back = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x >= rect3.x
                && cursor.y >= rect3.y
                && cursor.x < rect3.x + rect3.width
                && cursor.y < rect3.y + rect3.height
        })
        .unwrap_or_else(|| panic!("BackTab did not return to p3:\n{}", ui.capture()));
    assert_cursor_in_rect(back, rect3, "backtab pane");
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Zoom: visual cursor must use the full-window content bounds of the
    // zoomed pane and remain valid when zoom is removed externally.
    assert_success(&env.run(&["pane", "zoom", "-t", "dev:1.1"]), "zoom p1");
    assert!(
        env.wait_until(10_000, || {
            session_panes(&env, "dev")
                .iter()
                .any(|pane| pane["id"] == "p1" && pane["zoomed"] == true)
        }),
        "zoom did not apply"
    );
    assert!(
        ui.wait_screen_absent("2 · shell", WAIT),
        "zoomed layout did not hide other panes in the client snapshot:\n{}",
        ui.capture()
    );
    let zoomed = pane_geom(&env, "dev", "p1").expect("zoomed geometry");
    let zoomed_rect = expected_screen_content(zoomed, &ui_config, 100, 30);
    assert_eq!(zoomed.width, 100);
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL:", WAIT));
    let (zoom_start, _) = wait_visual_cursor(&ui, zoomed, &ui_config, 100, 30, "zoomed visual");
    let zoom_steps = zoomed_rect
        .width
        .saturating_sub(1)
        .saturating_sub(zoom_start.x.saturating_sub(zoomed_rect.x));
    ui.send_text(&"l".repeat(usize::from(zoom_steps)));
    let zoom_right = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x
                    == zoomed_rect
                        .x
                        .saturating_add(zoomed_rect.width)
                        .saturating_sub(1)
        })
        .unwrap_or_else(|| panic!("zoomed cursor did not reach right edge:\n{}", ui.capture()));
    assert_cursor_in_rect(zoom_right, zoomed_rect, "zoomed right edge");
    // Restore zoom while visual mode is active; snapshot sync must keep the
    // cursor inside p1's new narrow content rectangle without exiting visual.
    assert_success(&env.run(&["pane", "zoom", "-t", "dev:1.1"]), "unzoom p1");
    assert!(
        env.wait_until(10_000, || {
            session_panes(&env, "dev")
                .iter()
                .all(|pane| pane["zoomed"] == false)
        }),
        "unzoom did not apply"
    );
    assert!(
        ui.wait_screen("2 · shell", WAIT),
        "unzoomed layout did not render:\n{}",
        ui.capture()
    );
    let p1_restored = pane_geom(&env, "dev", "p1").expect("restored p1 geometry");
    let (restored, _) =
        wait_visual_cursor(&ui, p1_restored, &ui_config, 100, 30, "post-unzoom clamp");
    assert_cursor_in_rect(restored, rect1, "post-unzoom clamp");
    assert!(
        ui.capture()
            .lines()
            .last()
            .is_some_and(|line| line.contains("VISUAL")),
        "visual mode did not persist across unzoom:\n{}",
        ui.capture()
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_visual_cursor_respects_status_borders_headers_and_terminal_resize() {
    let scenarios = [
        (
            "top-rounded",
            StatusPosition::Top,
            "rounded",
            true,
            "rounded",
        ),
        (
            "bottom-rounded",
            StatusPosition::Bottom,
            "rounded",
            true,
            "rounded",
        ),
        ("top-hidden", StatusPosition::Top, "hidden", false, "hidden"),
        (
            "bottom-minimal",
            StatusPosition::Bottom,
            "minimal",
            true,
            "minimal",
        ),
        (
            "hidden-rounded",
            StatusPosition::Hidden,
            "rounded",
            false,
            "rounded",
        ),
        (
            "hidden-hidden",
            StatusPosition::Hidden,
            "hidden",
            false,
            "hidden",
        ),
    ];
    for (label, status, border, header, expected_border) in scenarios {
        let env = TestEnv::new(&format!("tmux-visual-{label}"));
        let config = env.root.join("visual.kdl");
        std::fs::write(
            &config,
            format!(
                "leader \"M-space\"\nui {{\n  border \"{border}\"\n  header {}\n  status {{\n    position \"{}\"\n  }}\n}}\n",
                if header { "#true" } else { "#false" },
                status.as_str()
            ),
        )
        .expect("write visual config");
        assert_success(
            &env.run_with_config(Some(&config), &["server", "start"]),
            "start server with visual config",
        );
        create_session(&env, "dev");
        let Some(mut ui) = spawn_attach_unlabelled(&env, "dev", 80, 24, Some(&config)) else {
            return;
        };
        let ui_config = {
            let mut ui = UiConfig::default();
            ui.status.position = status;
            ui.pane.border = match expected_border {
                "rounded" => lugterm::config::BorderStyle::Rounded,
                "minimal" => lugterm::config::BorderStyle::Minimal,
                _ => lugterm::config::BorderStyle::Hidden,
            };
            ui.pane.header = header;
            ui
        };
        let p1 = pane_geom(&env, "dev", "p1").expect("p1 geometry");
        let rect = expected_screen_content(p1, &ui_config, 80, 24);
        let layout = ScreenLayout::new(&ui_config, 80, 24);
        // Enter visual and verify marker + mode feedback before moving.
        ui.leader("v");
        assert!(
            ui.wait_screen("VISUAL:", WAIT),
            "{label}: visual hint missing:\n{}",
            ui.capture()
        );
        wait_visual_cursor(&ui, p1, &ui_config, 80, 24, label);
        let capture = ui.capture();
        if status == StatusPosition::Top {
            assert!(
                capture
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .contains("VISUAL"),
                "{label}: status not on top:\n{capture}"
            );
        } else if status == StatusPosition::Bottom {
            assert!(
                capture
                    .lines()
                    .last()
                    .unwrap_or_default()
                    .contains("VISUAL"),
                "{label}: status not on bottom:\n{capture}"
            );
        } else {
            assert!(
                !capture.contains("● connected"),
                "{label}: hidden status still rendered:\n{capture}"
            );
        }
        // Drive to the top-left corner of the pane content viewport. Pane
        // chrome and status rows must be excluded from the reachable area.
        ui.send_text(&"h".repeat(120));
        ui.send_text(&"k".repeat(60));
        let corner = ui
            .wait_cursor(WAIT, |cursor| {
                cursor.visible && cursor.x == rect.x && cursor.y == rect.y
            })
            .unwrap_or_else(|| {
                panic!(
                    "{label}: cursor did not clamp to content top-left {rect:?}: {:?}\n{}",
                    ui.cursor_state(),
                    ui.capture()
                )
            });
        assert_cursor_in_rect(corner, rect, label);
        assert!(
            layout.status_row != Some(corner.y),
            "{label}: cursor overlapped status row {:?}: {corner:?}",
            layout.status_row
        );
        if expected_border != "hidden" {
            assert!(
                corner.x > p1.x && corner.y > p1.y,
                "{label}: cursor entered pane chrome: corner={corner:?} pane={p1:?}"
            );
        } else {
            assert_eq!(corner.x, p1.x);
            assert_eq!(corner.y.saturating_sub(layout.content_offset_y), p1.y);
        }
        let marker = ansi_style_at(&ui.capture_ansi(), corner.x, corner.y)
            .unwrap_or_else(|| panic!("{label}: no marker style"));
        assert!(marker.is_visual_marker(), "{label}: marker style missing");

        // Resize the terminal while Visual Mode is active in the rounded
        // bottom-status scenario (covers status visible -> hidden -> visible
        // and very narrow/short geometry).
        if label == "bottom-rounded" {
            ui.resize(50, 15);
            assert!(
                env.wait_until(10_000, || {
                    pane_geom(&env, "dev", "p1")
                        .is_some_and(|geom| geom.width == 50 && geom.height == 14)
                }),
                "{label}: pane geometry did not update for 50x15: {:?}",
                pane_geom(&env, "dev", "p1")
            );
            let resized = pane_geom(&env, "dev", "p1").expect("resized geometry");
            wait_visual_cursor(&ui, resized, &ui_config, 50, 15, "resized 50x15");

            ui.resize(14, 4);
            assert!(
                env.wait_until(10_000, || {
                    pane_geom(&env, "dev", "p1")
                        .is_some_and(|geom| geom.width == 14 && geom.height == 4)
                }),
                "pane geometry did not update for 14x4: {:?}",
                pane_geom(&env, "dev", "p1")
            );
            let narrow = pane_geom(&env, "dev", "p1").expect("narrow geometry");
            let narrow_layout = ScreenLayout::new(&ui_config, 14, 4);
            assert!(!narrow_layout.status_visible);
            let narrow_rect = expected_screen_content(narrow, &ui_config, 14, 4);
            let narrow_cursor = ui
                .wait_cursor(WAIT, |cursor| {
                    cursor.visible
                        && cursor.x >= narrow_rect.x
                        && cursor.x < narrow_rect.x + narrow_rect.width
                        && cursor.y >= narrow_rect.y
                        && cursor.y < narrow_rect.y + narrow_rect.height
                })
                .unwrap_or_else(|| panic!("narrow cursor hidden:\n{}", ui.capture()));
            assert_cursor_in_rect(narrow_cursor, narrow_rect, "narrow 14x4");
            assert!(
                !ui.capture().contains("● connected"),
                "narrow status should auto-hide:\n{}",
                ui.capture()
            );

            ui.resize(7, 3);
            assert!(
                env.wait_until(10_000, || {
                    pane_geom(&env, "dev", "p1")
                        .is_some_and(|geom| geom.width == 7 && geom.height == 3)
                }),
                "pane geometry did not update for 7x3: {:?}",
                pane_geom(&env, "dev", "p1")
            );
            let tiny = pane_geom(&env, "dev", "p1").expect("tiny geometry");
            let tiny_rect = expected_screen_content(tiny, &ui_config, 7, 3);
            let tiny_cursor = ui
                .wait_cursor(WAIT, |cursor| {
                    cursor.visible
                        && cursor.x >= tiny_rect.x
                        && cursor.x < tiny_rect.x + tiny_rect.width
                        && cursor.y >= tiny_rect.y
                        && cursor.y < tiny_rect.y + tiny_rect.height
                })
                .unwrap_or_else(|| panic!("tiny cursor hidden:\n{}", ui.capture()));
            assert_cursor_in_rect(tiny_cursor, tiny_rect, "tiny 7x3");

            ui.resize(80, 24);
            assert!(
                env.wait_until(10_000, || {
                    pane_geom(&env, "dev", "p1")
                        .is_some_and(|geom| geom.width == 80 && geom.height == 23)
                }),
                "pane geometry did not restore for 80x24: {:?}",
                pane_geom(&env, "dev", "p1")
            );
            let restored = pane_geom(&env, "dev", "p1").expect("restored geometry");
            wait_visual_cursor(&ui, restored, &ui_config, 80, 24, "restored 80x24");
            assert!(
                ui.capture()
                    .lines()
                    .last()
                    .is_some_and(|line| line.contains("VISUAL")),
                "status did not return after resize:\n{}",
                ui.capture()
            );
        }
        ui.send_key("Escape");
        if status != StatusPosition::Hidden {
            assert!(ui.wait_screen("NORMAL", WAIT));
        }
        wait_normal_cursor(
            &ui,
            expected_screen_content(
                pane_geom(&env, "dev", "p1").expect("final geometry"),
                &ui_config,
                80,
                24,
            ),
            label,
        );
        ui.leader("d");
        assert!(
            ui.wait_screen("[lugterm exited 0]", WAIT),
            "{label}: detach failed:\n{}",
            ui.capture()
        );
    }
}

#[test]
fn tmux_visual_cursor_unicode_wide_char_cells() {
    let env = TestEnv::new("tmux-visual-unicode");
    env.start_server();
    create_session(&env, "dev");
    let Some(ui) = spawn_attach(&env, "dev", 80, 22, None) else {
        return;
    };
    let send = env.run(&[
        "pane",
        "send",
        "-t",
        "dev:1.1",
        "printf '\\033[2J\\033[1;1HA界BC\\033[2;1H'",
        "--enter",
    ]);
    assert_success(&send, "write wide characters");
    assert!(
        ui.wait_screen("A界BC", WAIT),
        "wide-character row not rendered:\n{}",
        ui.capture()
    );
    let ui_config = visual_ui(StatusPosition::Bottom);
    let p1 = pane_geom(&env, "dev", "p1").expect("p1 geometry");
    let rect = expected_screen_content(p1, &ui_config, 80, 22);
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL:", WAIT));
    wait_visual_cursor(&ui, p1, &ui_config, 80, 22, "unicode start");
    // Move to the top row (row 0) and its left edge.
    ui.send_text(&"k".repeat(40));
    ui.send_text(&"h".repeat(120));
    let at_a = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == rect.x && cursor.y == rect.y
        })
        .unwrap_or_else(|| panic!("cursor did not reach A cell:\n{}", ui.capture()));
    assert_eq!(
        screen_char(&ui.capture(), at_a.x, at_a.y),
        Some('A'),
        "cursor should be on A"
    );
    // A(width1) -> 界(width2) at content column 1.
    ui.send_text("l");
    let wide = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == rect.x + 1 && cursor.y == rect.y
        })
        .unwrap_or_else(|| panic!("cursor did not advance onto wide char:\n{}", ui.capture()));
    assert_eq!(
        screen_char(&ui.capture(), wide.x, wide.y),
        Some('界'),
        "cursor should be on wide character start"
    );
    let marker = ansi_style_at(&ui.capture_ansi(), wide.x, wide.y).expect("wide marker style");
    assert!(marker.is_visual_marker(), "wide marker style missing");
    // 界(width2) -> B at content column 3: column 2 is the trailing half-cell
    // and must be skipped.
    ui.send_text("l");
    let at_b = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == rect.x + 3 && cursor.y == rect.y
        })
        .unwrap_or_else(|| panic!("cursor did not skip trailing wide cell:\n{}", ui.capture()));
    assert_eq!(screen_char(&ui.capture(), at_b.x, at_b.y), Some('B'));
    // Left from B lands on the wide char start, never on the trailing cell.
    ui.send_text("h");
    let back_wide = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.x == rect.x + 1 && cursor.y == rect.y
        })
        .unwrap_or_else(|| panic!("left did not return to wide char start:\n{}", ui.capture()));
    assert_ne!(
        back_wide.x,
        rect.x + 2,
        "cursor must never land on a trailing wide half-cell"
    );
    let corner = ui.wait_cursor(WAIT, |cursor| cursor.visible).unwrap();
    assert_cursor_in_rect(corner, rect, "unicode cursor after moves");
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
    wait_normal_cursor(&ui, rect, "unicode normal restore");

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_visual_cursor_scrollback_and_viewport_updates() {
    let env = TestEnv::new("tmux-visual-scroll");
    env.start_server();
    create_session(&env, "dev");
    let Some(ui) = spawn_attach(&env, "dev", 80, 14, None) else {
        return;
    };
    let ui_config = visual_ui(StatusPosition::Bottom);
    let p1 = pane_geom(&env, "dev", "p1").expect("p1 geometry");
    let rect = expected_screen_content(p1, &ui_config, 80, 14);
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL:", WAIT));
    wait_visual_cursor(&ui, p1, &ui_config, 80, 14, "scroll start");
    // Move the cursor to the bottom visible row (not a scrollback index).
    ui.send_text(&"j".repeat(40));
    let bottom = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.y == rect.y.saturating_add(rect.height).saturating_sub(1)
        })
        .unwrap_or_else(|| panic!("cursor did not reach visible bottom row:\n{}", ui.capture()));
    assert_cursor_in_rect(bottom, rect, "pre-scroll bottom row");

    // External PTY output scrolls the active pane while Visual Mode stays open.
    let send = env.run(&["pane", "send", "-t", "dev:1.1", "seq 1 160", "--enter"]);
    assert_success(&send, "emit scrollback output");
    assert!(
        env.wait_until(10_000, || { env.capture("dev").contains("160") }),
        "pane did not scroll to latest output:\n{}",
        ui.capture()
    );
    // The cursor follows the anchored terminal line upward and remains inside
    // the visible content viewport; it never escapes into scrollback rows.
    let scrolled = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible
                && cursor.x >= rect.x
                && cursor.x < rect.x + rect.width
                && cursor.y >= rect.y
                && cursor.y < rect.y + rect.height
                && cursor.y <= bottom.y
                && ansi_style_at(&ui.capture_ansi(), cursor.x, cursor.y)
                    .is_some_and(|style| style.is_visual_marker())
        })
        .unwrap_or_else(|| panic!("cursor escaped viewport during scroll:\n{}", ui.capture()));
    assert_cursor_in_rect(scrolled, rect, "post-scroll viewport");
    assert!(
        ui.capture().contains("VISUAL"),
        "visual mode lost after scroll:\n{}",
        ui.capture()
    );
    // Scrollback remains accessible through copy/capture APIs and is separate
    // from the viewport-local visual cursor.
    let captured = env.run(&["pane", "capture", "-t", "dev:1.1", "--scrollback"]);
    assert_success(&captured, "capture scrollback");
    let text = String::from_utf8_lossy(&captured.stdout);
    assert!(
        text.contains("\n1\n") || text.lines().any(|line| line.trim() == "1"),
        "scrollback capture lost early lines:\n{text}"
    );
    // Move against the top and bottom edges after the scroll; still clamped.
    ui.send_text(&"k".repeat(80));
    let top = ui
        .wait_cursor(WAIT, |cursor| cursor.visible && cursor.y == rect.y)
        .unwrap_or_else(|| panic!("post-scroll top clamp failed:\n{}", ui.capture()));
    assert_cursor_in_rect(top, rect, "post-scroll top clamp");
    ui.send_text(&"j".repeat(80));
    let bottom_again = ui
        .wait_cursor(WAIT, |cursor| {
            cursor.visible && cursor.y == rect.y + rect.height - 1
        })
        .unwrap_or_else(|| panic!("post-scroll bottom clamp failed:\n{}", ui.capture()));
    assert_cursor_in_rect(bottom_again, rect, "post-scroll bottom clamp");
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_resize_bidirectional_direct_shift_and_rendered_geometry() {
    let env = TestEnv::new("tmux-resize-basic");
    env.start_server();
    create_session(&env, "dev");
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "seed horizontal split",
    );
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    let ui_config = visual_ui(StatusPosition::Bottom);
    assert!(
        env.wait_until(10_000, || {
            pane_geoms(&env, "dev").len() == 2
                && pane_geom(&env, "dev", "p1").is_some_and(|geom| geom.width == 50 && geom.x == 0)
                && pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.width == 50 && geom.x == 50)
        }),
        "initial split geometry not synchronized: {:?}",
        pane_geoms(&env, "dev")
    );
    let baseline = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "baseline");
    let p1_base = geom_of(&baseline, "p1");
    let p2_base = geom_of(&baseline, "p2");
    assert_eq!(active_pane_id(&env, "dev"), "p2");

    // Resize mode: p2 is the right pane, so Left is its active boundary.
    ui.leader("r");
    assert!(
        ui.wait_screen("RESIZE:", WAIT),
        "resize mode did not open:\n{}",
        ui.capture()
    );
    ui.send_text("h"); // grow p2 leftwards
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.width > p2_base.width)
        }),
        "grow left did not increase p2 width"
    );
    let grown = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "p2 grow left");
    let p1_grown = geom_of(&grown, "p1");
    let p2_grown = geom_of(&grown, "p2");
    let p2_delta = p2_grown.width - p2_base.width;
    assert_eq!(p1_base.width - p1_grown.width, p2_delta);
    assert_eq!(p2_grown.x, p1_grown.width);
    assert!(
        wait_rendered_horizontal_boundary(&ui, p1_grown, p2_grown),
        "rendered boundary did not reflect grown geometry:\n{}",
        ui.capture()
    );

    ui.send_text("H"); // shrink p2 from the left (uppercase literal)
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "uppercase H did not reverse grow left: {:?}",
        pane_geoms(&env, "dev")
    );
    let restored = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "p2 shrink H");
    assert!(wait_rendered_horizontal_boundary(
        &ui,
        geom_of(&restored, "p1"),
        geom_of(&restored, "p2")
    ));

    // Physical Shift+Left arrow shrinks p2 from the left; grow back via h.
    ui.send_key("S-Left");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.width < p2_base.width)
        }),
        "Shift+Left did not shrink p2"
    );
    let shrunk = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "p2 shift-left shrink");
    assert_eq!(
        p2_base.width - geom_of(&shrunk, "p2").width,
        geom_of(&shrunk, "p1").width - p1_base.width
    );
    ui.send_text("h"); // grow back from shrink
    assert!(env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline));

    // Physical Shift+H letter shrinks after an h growth; it must decode as
    // the same shrink operation as uppercase/literal H.
    ui.send_text("h");
    assert!(env.wait_until(10_000, || {
        pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.width > p2_base.width)
    }));
    ui.send_key("S-H");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "Shift+H did not shrink p2 back to baseline: {:?}",
        pane_geoms(&env, "dev")
    );

    // Boundary without a neighbor reports feedback without corrupting geometry.
    ui.send_text("l");
    assert!(
        ui.wait_screen("cannot be resized further toward 'right'", WAIT),
        "missing boundary feedback:\n{}\nserver log:\n{}",
        ui.capture(),
        std::fs::read_to_string(env.root.join("state/lugterm/server.log")).unwrap_or_default()
    );
    assert_eq!(pane_geoms(&env, "dev"), baseline);
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Focus p1 (left pane); its active boundary is Right.
    ui.leader("h");
    assert!(wait_active_pane(&env, "dev", "p1"));
    // Direct prefix grow binding L grows p1 rightwards.
    ui.leader("L");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p1").is_some_and(|geom| geom.width > p1_base.width)
        }),
        "direct grow-right did not increase p1"
    );
    let direct = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "p1 direct grow");
    assert_eq!(
        geom_of(&direct, "p1").width - p1_base.width,
        p2_base.width - geom_of(&direct, "p2").width
    );
    assert!(wait_rendered_horizontal_boundary(
        &ui,
        geom_of(&direct, "p1"),
        geom_of(&direct, "p2")
    ));
    // Resize mode Shift+Right shrinks p1 from the right back to baseline.
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_key("S-Right");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "Shift+Right did not shrink p1 back to baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    assert_panes_tile(&env, "dev", 100, 30, &ui_config, "p1 shift-right shrink");
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Direct grow again, then uppercase L in resize mode reverses it.
    ui.leader("L");
    assert!(env.wait_until(10_000, || {
        pane_geom(&env, "dev", "p1").is_some_and(|geom| geom.width > p1_base.width)
    }));
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_text("L");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "uppercase L did not shrink p1 back to baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_resize_nested_adjacent_exchange_and_vertical_reversibility() {
    let env = TestEnv::new("tmux-resize-nested");
    env.start_server();
    create_session(&env, "dev");
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "split root right",
    );
    assert_success(
        &env.run(&["pane", "split", "-t", "dev:1.2", "--direction", "down"]),
        "split right-subtree down",
    );
    assert_success(
        &env.run(&["pane", "split", "-t", "dev:1.2", "--direction", "right"]),
        "split top-right subtree right",
    );
    let Some(ui) = spawn_attach(&env, "dev", 100, 40, None) else {
        return;
    };
    let ui_config = visual_ui(StatusPosition::Bottom);
    assert!(
        env.wait_until(10_000, || {
            pane_geoms(&env, "dev").len() == 4
                && pane_geom(&env, "dev", "p1").is_some_and(|geom| geom.x == 0 && geom.width == 50)
        }),
        "nested initial geometry not settled: {:?}",
        pane_geoms(&env, "dev")
    );
    let baseline = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "nested baseline");
    let p1_base = geom_of(&baseline, "p1");
    let p2_base = geom_of(&baseline, "p2");
    let p3_base = geom_of(&baseline, "p3");
    let p4_base = geom_of(&baseline, "p4");

    // Focus p2: the left pane of the nested horizontal split.
    assert_success(
        &env.run(&["pane", "focus", "left", "-t", "dev:1.3"]),
        "focus p2 from p4",
    );
    assert!(wait_active_pane(&env, "dev", "p2"));
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));

    // Same-orientation nested resize: growing p2 right must exchange width
    // only with its adjacent sibling p4; p1 and p3 must stay exact.
    ui.send_text("l");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.width > p2_base.width)
        }),
        "nested p2 grow right failed"
    );
    let grown = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "nested p2 grow right");
    let p1_g = geom_of(&grown, "p1");
    let p2_g = geom_of(&grown, "p2");
    let p3_g = geom_of(&grown, "p3");
    let p4_g = geom_of(&grown, "p4");
    assert_eq!(p1_g, p1_base, "p1 should not move when resizing p2/p4");
    assert_eq!(p3_g, p3_base, "p3 should not move when resizing p2/p4");
    assert_eq!(
        p2_g.width - p2_base.width,
        p4_base.width - p4_g.width,
        "p2 and adjacent p4 must exchange exact cells"
    );
    assert_eq!(p4_g.x, p2_g.x + p2_g.width);
    assert!(
        wait_rendered_horizontal_boundary(&ui, p2_g, p4_g),
        "nested p2/p4 boundary not rendered:\n{}",
        ui.capture()
    );
    ui.send_text("L");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "nested p2 shrink right did not restore baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    assert!(wait_rendered_horizontal_boundary(
        &ui,
        geom_of(&baseline, "p2"),
        geom_of(&baseline, "p4")
    ));

    // Different-orientation nested resize: growing p2 left moves the root
    // boundary; shrinking left restores every pane exactly.
    ui.send_text("h");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.width > p2_base.width)
        }),
        "nested p2 grow left failed"
    );
    let mixed = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "nested p2 grow left");
    assert!(geom_of(&mixed, "p1").width < p1_base.width);
    assert!(geom_of(&mixed, "p3").width > p3_base.width);
    assert!(
        wait_rendered_horizontal_boundary(&ui, geom_of(&mixed, "p1"), geom_of(&mixed, "p2")),
        "mixed p1 boundary not rendered: mixed={mixed:?}\n{}",
        ui.capture()
    );
    ui.send_text("H");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "nested p2 shrink left did not restore baseline: {:?}",
        pane_geoms(&env, "dev")
    );

    // Vertical boundary in the nested right subtree: grow down then shrink.
    ui.send_text("j");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.height > p2_base.height)
        }),
        "nested p2 grow down failed"
    );
    let vert = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "nested p2 grow down");
    assert_eq!(geom_of(&vert, "p1"), p1_base);
    assert!(geom_of(&vert, "p3").height < p3_base.height);
    assert!(wait_rendered_vertical_boundary(
        &ui,
        geom_of(&vert, "p2"),
        geom_of(&vert, "p3")
    ));
    ui.send_text("J");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "nested p2 shrink down did not restore baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Focus p3 (bottom-right): Up is its active vertical boundary.
    assert_success(
        &env.run(&["pane", "focus", "down", "-t", "dev:1.2"]),
        "focus p3 below p2",
    );
    assert!(wait_active_pane(&env, "dev", "p3"));
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_text("k");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p3").is_some_and(|geom| geom.height > p3_base.height)
        }),
        "p3 grow up failed"
    );
    let p3_grown = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "p3 grow up");
    assert_eq!(geom_of(&p3_grown, "p1"), p1_base);
    assert!(geom_of(&p3_grown, "p2").height < p2_base.height);
    ui.send_text("K");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "p3 shrink up did not restore baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Focus p4 (top-right): Left is its active horizontal boundary.
    assert_success(
        &env.run(&["pane", "focus", "right", "-t", "dev:1.2"]),
        "focus p4 right of p2",
    );
    assert!(wait_active_pane(&env, "dev", "p4"));
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_text("h");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p4").is_some_and(|geom| geom.width > p4_base.width)
        }),
        "p4 grow left failed"
    );
    let p4_grown = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "p4 grow left");
    assert_eq!(geom_of(&p4_grown, "p1"), p1_base);
    assert_eq!(geom_of(&p4_grown, "p3"), p3_base);
    assert_eq!(
        p2_base.width - geom_of(&p4_grown, "p2").width,
        geom_of(&p4_grown, "p4").width - p4_base.width
    );
    ui.send_text("H");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "p4 shrink left did not restore baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Focus p1 (full-height left pane): Right is its active horizontal edge.
    assert_success(
        &env.run(&["pane", "focus", "left", "-t", "dev:1.3"]),
        "focus p2 from p4",
    );
    assert!(wait_active_pane(&env, "dev", "p2"));
    assert_success(
        &env.run(&["pane", "focus", "left", "-t", "dev:1.2"]),
        "focus p1 left of p2",
    );
    assert!(wait_active_pane(&env, "dev", "p1"));
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_text("l");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p1").is_some_and(|geom| geom.width > p1_base.width)
        }),
        "p1 grow right failed"
    );
    let p1_grown = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "p1 grow right");
    assert_eq!(geom_of(&p1_grown, "p1").height, p1_base.height);
    assert!(geom_of(&p1_grown, "p3").width < p3_base.width);
    ui.send_text("L");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "p1 shrink right did not restore baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    // Direct grow-down binding J works on p2; shrink via physical Shift+Down.
    assert_success(
        &env.run(&["pane", "focus", "left", "-t", "dev:1.3"]),
        "focus p2 for direct down",
    );
    assert!(wait_active_pane(&env, "dev", "p2"));
    ui.leader("J");
    assert!(
        env.wait_until(10_000, || {
            pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.height > p2_base.height)
        }),
        "direct grow-down did not increase p2 height: {:?}",
        pane_geoms(&env, "dev")
    );
    let direct_down = assert_panes_tile(&env, "dev", 100, 40, &ui_config, "p2 direct grow down");
    assert!(geom_of(&direct_down, "p3").height < p3_base.height);
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_key("S-Down");
    assert!(
        env.wait_until(10_000, || pane_geoms(&env, "dev") == baseline),
        "Shift+Down did not shrink p2 back to baseline: {:?}",
        pane_geoms(&env, "dev")
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));

    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
}

#[test]
fn tmux_resize_minimum_dimensions_repeated_and_stress_invariants() {
    let env = TestEnv::new("tmux-resize-stress");
    env.start_server();
    create_session(&env, "dev");
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "seed horizontal split",
    );
    let Some(mut ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    let ui_config = visual_ui(StatusPosition::Bottom);
    assert!(env.wait_until(10_000, || {
        pane_geom(&env, "dev", "p1").is_some_and(|geom| geom.width == 50)
    }));
    let baseline = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "stress baseline");
    let p2_base = geom_of(&baseline, "p2");
    let stress_wait = Duration::from_secs(30);
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));

    // Rapid alternating grow/shrink sequence must settle back to the exact
    // baseline without drift, lost panes, or overlap. Escape + a shell marker
    // provides an ordered fence proving every queued resize was processed.
    ui.send_text(&"hH".repeat(30));
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("NORMAL", stress_wait),
        "resize cycle Escape not handled:\n{}",
        ui.capture()
    );
    ui.send_text("echo __RESIZE_CYCLES_DONE__");
    ui.send_key("Enter");
    assert!(
        ui.wait_screen("__RESIZE_CYCLES_DONE__", stress_wait),
        "resize cycle fence not observed:\n{}",
        ui.capture()
    );
    let after_cycles =
        assert_panes_tile(&env, "dev", 100, 30, &ui_config, "after alternating cycles");
    assert_eq!(after_cycles, baseline);

    // Shrink p2 repeatedly to its minimum width; no pane may collapse to zero.
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_text(&"H".repeat(40));
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("NORMAL", stress_wait),
        "Escape after min-shrink not handled; cursor={:?}\n{}",
        ui.cursor_state(),
        ui.capture()
    );
    // The shrunk pane is one column wide; focus the large pane for the fence.
    ui.leader("h");
    assert!(wait_active_pane(&env, "dev", "p1"));
    ui.send_text("echo __RESIZE_MIN_DONE__");
    ui.send_key("Enter");
    assert!(ui.wait_screen("__RESIZE_MIN_DONE__", stress_wait));
    assert!(
        pane_geom(&env, "dev", "p2").is_some_and(|geom| geom.width == 1),
        "p2 did not clamp at width 1: {:?}",
        pane_geoms(&env, "dev")
    );
    let min_state = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "p2 min width");
    assert_eq!(geom_of(&min_state, "p2").width, 1);
    assert_eq!(geom_of(&min_state, "p2").height, 29);
    assert_eq!(geom_of(&min_state, "p1").width, 99);
    assert_eq!(pane_geoms(&env, "dev").len(), 2);
    // Grow p2 back across its original boundary; p1 clamps at width 1 only
    // when p2 reaches 99, never disappearing on the way.
    ui.leader("l");
    assert!(wait_active_pane(&env, "dev", "p2"));
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_text(&"h".repeat(40));
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("NORMAL", stress_wait),
        "Escape after grow not handled; cursor={:?}\n{}",
        ui.cursor_state(),
        ui.capture()
    );
    ui.send_text("echo __RESIZE_GROW_DONE__");
    ui.send_key("Enter");
    assert!(ui.wait_screen("__RESIZE_GROW_DONE__", stress_wait));
    let grown = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "p2 grow from min");
    assert_eq!(
        geom_of(&grown, "p1").width + geom_of(&grown, "p2").width,
        100
    );
    assert!(geom_of(&grown, "p2").width > p2_base.width);
    assert!(geom_of(&grown, "p1").width >= 1);

    // Alternate shrink/grow at the opposite extreme and verify invariants.
    ui.leader("r");
    assert!(ui.wait_screen("RESIZE:", WAIT));
    ui.send_text(&"H".repeat(40));
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("NORMAL", stress_wait),
        "Escape after extreme not handled; cursor={:?}\n{}",
        ui.cursor_state(),
        ui.capture()
    );
    ui.leader("h");
    assert!(wait_active_pane(&env, "dev", "p1"));
    ui.send_text("echo __RESIZE_EXTREME_DONE__");
    ui.send_key("Enter");
    assert!(ui.wait_screen("__RESIZE_EXTREME_DONE__", stress_wait));
    let extreme = assert_panes_tile(&env, "dev", 100, 30, &ui_config, "extreme min state");
    assert!(geom_of(&extreme, "p1").width >= 1);
    assert!(geom_of(&extreme, "p2").width >= 1);

    // Terminal resize during normal mode keeps panes tiled and non-empty.
    ui.resize(70, 20);
    assert!(
        env.wait_until(10_000, || {
            pane_geoms(&env, "dev")
                .iter()
                .all(|(_, geom)| geom.height == 19)
                && pane_geoms(&env, "dev")
                    .iter()
                    .map(|(_, geom)| geom.width)
                    .sum::<u16>()
                    == 70
        }),
        "panes did not retile for 70x20: {:?}",
        pane_geoms(&env, "dev")
    );
    assert_panes_tile(&env, "dev", 70, 20, &ui_config, "70x20 terminal resize");
    ui.resize(120, 36);
    assert!(
        env.wait_until(10_000, || {
            pane_geoms(&env, "dev")
                .iter()
                .all(|(_, geom)| geom.height == 35)
                && pane_geoms(&env, "dev")
                    .iter()
                    .map(|(_, geom)| geom.width)
                    .sum::<u16>()
                    == 120
        }),
        "panes did not retile for 120x36: {:?}",
        pane_geoms(&env, "dev")
    );
    let big = assert_panes_tile(&env, "dev", 120, 36, &ui_config, "120x36 terminal resize");
    assert!(geom_of(&big, "p1").width > 0 && geom_of(&big, "p2").width > 0);

    // Nested layout minimum stress: resize every pane in every valid direction
    // repeatedly and verify all 4 panes remain positive and tiled.
    let nested = TestEnv::new("tmux-resize-stress-nested");
    nested.start_server();
    create_session(&nested, "dev");
    assert_success(
        &nested.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "split root",
    );
    assert_success(
        &nested.run(&["pane", "split", "-t", "dev:1.2", "--direction", "down"]),
        "split right down",
    );
    assert_success(
        &nested.run(&["pane", "split", "-t", "dev:1.2", "--direction", "right"]),
        "split top right",
    );
    let Some(nui) = spawn_attach(&nested, "dev", 90, 32, None) else {
        return;
    };
    let nui_config = visual_ui(StatusPosition::Bottom);
    assert!(
        nested.wait_until(10_000, || pane_geoms(&nested, "dev").len() == 4),
        "nested panes missing"
    );
    let nbase = assert_panes_tile(&nested, "dev", 90, 32, &nui_config, "nested stress base");
    nui.leader("r");
    assert!(nui.wait_screen("RESIZE:", WAIT));
    // p2 is active after the last split? Focus it deterministically.
    assert_success(
        &nested.run(&["pane", "focus", "left", "-t", "dev:1.3"]),
        "focus nested p2",
    );
    assert!(wait_active_pane(&nested, "dev", "p2"));
    nui.send_text(&"lLhHjJkK".repeat(12));
    nui.send_key("Escape");
    assert!(
        nui.wait_screen("NORMAL", Duration::from_secs(30)),
        "nested stress Escape not handled:\n{}",
        nui.capture()
    );
    nui.send_text("echo NSDONE");
    nui.send_key("Enter");
    assert!(
        nui.wait_screen("NSDONE", Duration::from_secs(30)),
        "nested resize fence not observed:\n{}",
        nui.capture()
    );
    let nstress = assert_panes_tile(
        &nested,
        "dev",
        90,
        32,
        &nui_config,
        "nested stress after 96 resizes",
    );
    assert_eq!(nstress.len(), 4);
    assert!(!nui.capture().contains("panicked"));
    nui.leader("d");
    assert!(nui.wait_screen("[lugterm exited 0]", WAIT));
    // Keep the original stress session cleanly detached.
    ui.leader("d");
    assert!(ui.wait_screen("[lugterm exited 0]", WAIT));
    assert_eq!(geom_of(&nbase, "p1").x, 0);
}
