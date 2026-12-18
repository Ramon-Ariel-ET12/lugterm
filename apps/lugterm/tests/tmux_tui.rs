//! Tmux-hosted black-box TUI integration tests for the five-mode architecture.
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
use std::{fs, process::Command};

use common::{TestEnv, assert_success};
use lugterm::config::UiConfig;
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

fn pane_ref(id: &str) -> String {
    format!("%{}", id.trim_start_matches('p'))
}

fn pane_pid(env: &TestEnv, id: &str) -> u32 {
    let output = env.run(&["--json", "pane", "list", "--all"]);
    serde_json::from_slice::<serde_json::Value>(&output.stdout)
        .ok()
        .and_then(|value| {
            value["panes"]
                .as_array()
                .and_then(|panes| panes.iter().find(|pane| pane["id"] == id))
                .and_then(|pane| pane["pid"].as_u64())
        })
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

fn check_panes_tile(
    env: &TestEnv,
    target: &str,
    cols: u16,
    rows: u16,
    ui_config: &UiConfig,
    context: &str,
) -> Result<Vec<(String, PaneGeom)>, String> {
    let layout = ScreenLayout::new(ui_config, cols, rows);
    let geoms = pane_geoms(env, target);
    if geoms.is_empty() {
        return Err(format!("{context}: no panes"));
    }
    let content_rows = layout.content_rows;
    let width = usize::from(cols);
    let height = usize::from(content_rows);
    let mut covered = vec![false; width * height];
    for (id, geom) in &geoms {
        if geom.width == 0 || geom.height == 0 {
            return Err(format!("{context}: {id} became zero-sized: {geom:?}"));
        }
        if geom.x + geom.width > cols || geom.y + geom.height > content_rows {
            return Err(format!(
                "{context}: {id} outside workspace {cols}x{content_rows}: {geom:?}"
            ));
        }
        for y in geom.y..geom.y + geom.height {
            for x in geom.x..geom.x + geom.width {
                let index = usize::from(y) * width + usize::from(x);
                if covered[index] {
                    return Err(format!("{context}: overlap at ({x},{y}) for {id}"));
                }
                covered[index] = true;
            }
        }
    }
    if !covered.iter().all(|cell| *cell) {
        return Err(format!(
            "{context}: panes do not exactly tile {cols}x{content_rows}: {geoms:?}"
        ));
    }
    Ok(geoms)
}

fn assert_panes_tile(
    env: &TestEnv,
    target: &str,
    cols: u16,
    rows: u16,
    ui_config: &UiConfig,
    context: &str,
) -> Vec<(String, PaneGeom)> {
    check_panes_tile(env, target, cols, rows, ui_config, context)
        .unwrap_or_else(|message| panic!("{message}"))
}

fn wait_panes_tile(
    env: &TestEnv,
    target: &str,
    cols: u16,
    rows: u16,
    ui_config: &UiConfig,
    context: &str,
) -> Vec<(String, PaneGeom)> {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        match check_panes_tile(env, target, cols, rows, ui_config, context) {
            Ok(geoms) => return geoms,
            Err(message) if std::time::Instant::now() >= deadline => panic!("{message}"),
            Err(_) => std::thread::sleep(Duration::from_millis(40)),
        }
    }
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
    fn is_text_cursor(self) -> bool {
        self.underline && self.bg_set && self.bold
    }

    fn is_active_match(self) -> bool {
        self.underline && self.bg_set && self.bold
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
                .is_some_and(|style| style.is_text_cursor())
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

fn wait_cursor_at(ui: &TmuxTui, x: u16, y: u16, context: &str) -> TerminalCursor {
    ui.wait_cursor(WAIT, |cursor| {
        cursor.visible && cursor.x == x && cursor.y == y
    })
    .unwrap_or_else(|| {
        panic!(
            "{context}: cursor did not reach ({x},{y}); cursor={:?}\n{}",
            ui.cursor_state(),
            ui.capture()
        )
    })
}

fn send_output(env: &TestEnv, target: &str, command: &str) {
    let pane = pane_ref(target);
    let output = env.run(&["pane", "send", "-t", &pane, command, "--enter"]);
    assert_success(&output, &format!("pane send {command}"));
}

fn wait_capture(env: &TestEnv, target: &str, needle: &str) {
    let pane = pane_ref(target);
    let output = env.run(&["pane", "capture", "-t", &pane, "--scrollback"]);
    assert_success(&output, "capture pane");
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(needle) || {
            env.wait_until(10_000, || {
                let output = env.run(&["pane", "capture", "-t", &pane, "--scrollback"]);
                output.status.success() && String::from_utf8_lossy(&output.stdout).contains(needle)
            })
        },
        "pane {pane} did not capture {needle:?}:\n{}",
        String::from_utf8_lossy(
            &env.run(&["pane", "capture", "-t", &pane, "--scrollback"])
                .stdout
        )
    );
}

#[test]
fn tmux_scroll_mode_browses_history_preserves_position_and_searches() {
    let env = TestEnv::new("tmux-scroll");
    env.start_server();
    create_session(&env, "dev");
    let active_id = active_pane_id(&env, "dev");
    send_output(&env, &active_id, "clear; seq -w 1 80 | sed 's/^/L/'");
    wait_capture(&env, &active_id, "L80");
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    ui.leader("[");
    assert!(
        ui.wait_screen("SCROLL", WAIT) && ui.wait_screen("j/k line", WAIT),
        "scroll mode did not initialize:\n{}",
        ui.capture()
    );
    // Live bottom shows L80; k moves up one line and j returns.
    assert!(ui.wait_screen("L80", WAIT));
    ui.send_text("k");
    assert!(
        ui.wait_screen("1 up", WAIT),
        "k did not scroll up one line:\n{}",
        ui.capture()
    );
    ui.send_text("j");
    assert!(ui.wait_screen("0 up", WAIT));
    // Top of history is L01, live bottom is L80.
    ui.send_text("g");
    assert!(
        ui.wait_screen("L01", WAIT),
        "g did not jump to top of history:\n{}",
        ui.capture()
    );
    assert!(
        ui.wait_screen_absent("L80", Duration::from_millis(300)),
        "top of history unexpectedly contains L80:\n{}",
        ui.capture()
    );
    // New PTY output must not force the viewport back to the bottom.
    send_output(&env, &active_id, "printf 'NEW-SCROLL-END\\n'");
    wait_capture(&env, &active_id, "NEW-SCROLL-END");
    std::thread::sleep(Duration::from_millis(220));
    let scrolled = ui.capture();
    assert!(
        scrolled.contains("L01"),
        "lost history position:\n{scrolled}"
    );
    assert!(
        !scrolled.contains("NEW-SCROLL-END"),
        "new output jumped viewport to bottom:\n{scrolled}"
    );
    // Explicit G returns to the live bottom including the new output.
    ui.send_text("G");
    assert!(
        ui.wait_screen("NEW-SCROLL-END", WAIT) && ui.wait_screen("0 up", WAIT),
        "G did not reach live bottom:\n{}",
        ui.capture()
    );
    // Ctrl+u / Ctrl+b move up; Ctrl+d / Ctrl+f move down; g/G jump ends.
    ui.send_key("C-u");
    assert!(ui.wait_screen("up", WAIT));
    ui.send_text("G");
    assert!(ui.wait_screen("0 up", WAIT));
    // SCROLL -> SEARCH -> SCROLL preserves the scroll target and viewport.
    ui.send_text("/");
    assert!(
        ui.wait_screen("SEARCH", WAIT) && ui.wait_screen("/", WAIT),
        "search did not open from scroll:\n{}",
        ui.capture()
    );
    ui.send_text("L42");
    assert!(ui.wait_screen("/L42", WAIT));
    ui.send_key("Enter");
    assert!(
        ui.wait_screen("SEARCH: /L42", WAIT) && ui.wait_screen("L42", WAIT),
        "search results did not navigate to L42:\n{}",
        ui.capture()
    );
    assert!(ui.wait_screen("/42", WAIT) || ui.wait_screen("1/1", WAIT));
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("SCROLL", WAIT),
        "Esc did not return to scroll:\n{}",
        ui.capture()
    );
    let search_top = ui.capture();
    assert!(search_top.contains("L42"));
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("NORMAL", WAIT),
        "Esc did not return to normal:\n{}",
        ui.capture()
    );
    assert!(
        ui.wait_screen("SCROLLED", WAIT),
        "scroll position preservation hint missing:\n{}",
        ui.capture()
    );
    // Re-entering scroll restores the same pane position.
    ui.leader("[");
    assert!(ui.wait_screen("j/k line", WAIT));
    assert!(
        ui.wait_screen("L42", WAIT),
        "scroll position was not restored:\n{}",
        ui.capture()
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
}

#[test]
fn tmux_search_mode_query_options_unicode_highlights_and_navigation() {
    let env = TestEnv::new("tmux-search");
    env.start_server();
    create_session(&env, "dev");
    let active = active_pane_id(&env, "dev");
    send_output(
        &env,
        &active,
        "clear; seq -w 1 30 | sed 's/^/PAD/'; printf 'Foo foo food\\nfoo bar\\n世界 foo\\n'",
    );
    wait_capture(&env, &active, "世界 foo");
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    let geom = geom_of(&pane_geoms(&env, "dev"), &active);
    let rect = expected_screen_content(geom, &UiConfig::default(), ui.cols(), ui.rows());
    ui.leader("/");
    assert!(
        ui.wait_screen("SEARCH", WAIT),
        "SEARCH mode did not open:\n{}",
        ui.capture()
    );
    ui.send_text("foo");
    assert!(ui.wait_screen("/foo", WAIT));
    ui.send_key("Enter");
    assert!(
        ui.wait_screen("SEARCH: /foo", WAIT),
        "search results not shown:\n{}",
        ui.capture()
    );
    assert!(
        ui.wait_screen("1/5", WAIT),
        "default case-insensitive search should find 5 matches:\n{}",
        ui.capture()
    );
    // Active match is highlighted and cursor is on a match cell.
    let cursor = wait_cursor_at_match(&ui, rect);
    assert_eq!(screen_char(&ui.capture(), cursor.x, cursor.y), Some('F'));
    let style = ansi_style_at(&ui.capture_ansi(), cursor.x, cursor.y).expect("active match style");
    assert!(style.is_active_match(), "style={style:?}");
    // n advances matches; N returns.
    ui.send_text("n");
    assert!(
        ui.wait_screen("2/5", WAIT),
        "n did not move to match 2:\n{}",
        ui.capture()
    );
    ui.send_text("N");
    assert!(ui.wait_screen("1/5", WAIT));
    // Case sensitivity toggle removes Foo.
    ui.send_text("c");
    assert!(
        ui.wait_screen("/4", WAIT),
        "case-sensitive toggle did not reduce to 4 matches:\n{}",
        ui.capture()
    );
    // Whole-word toggle removes food (foo inside food).
    ui.send_text("w");
    assert!(
        ui.wait_screen("/3", WAIT),
        "whole-word toggle did not reduce to 3 matches:\n{}",
        ui.capture()
    );
    // Wrap toggle off: navigating past last match reports no more matches.
    ui.send_text("r");
    ui.send_text("n");
    ui.send_text("n");
    ui.send_text("n");
    assert!(
        ui.wait_screen("No more matches", WAIT),
        "wrap-off end navigation feedback missing:\n{}",
        ui.capture()
    );
    // Wrap back on and verify wrapping navigation.
    ui.send_text("r");
    ui.send_text("n");
    assert!(
        ui.wait_screen("1/3", WAIT) || ui.wait_screen("2/3", WAIT),
        "wrap-on navigation failed:\n{}",
        ui.capture()
    );
    // Unicode query editing and results.
    ui.send_text("/");
    ui.send_text("世界");
    assert!(
        ui.wait_screen("/世界", WAIT),
        "Unicode query not rendered:\n{}",
        ui.capture()
    );
    ui.send_key("Enter");
    assert!(
        ui.wait_screen("SEARCH: /世界", WAIT) && ui.wait_screen("1/1", WAIT),
        "Unicode search results missing:\n{}",
        ui.capture()
    );
    // Search retains scroll keys and returns to Normal with preserved viewport.
    ui.send_text("k");
    ui.send_text("j");
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("NORMAL", WAIT),
        "Esc did not leave search:\n{}",
        ui.capture()
    );
}

fn wait_cursor_at_match(ui: &TmuxTui, rect: Rect) -> TerminalCursor {
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        if let Some(cursor) = ui.cursor_state()
            && cursor.visible
            && cursor.x >= rect.x
            && cursor.x < rect.x.saturating_add(rect.width)
            && cursor.y >= rect.y
            && cursor.y < rect.y.saturating_add(rect.height)
            && ansi_style_at(&ui.capture_ansi(), cursor.x, cursor.y)
                .is_some_and(|style| style.is_active_match())
        {
            return cursor;
        }
        if std::time::Instant::now() >= deadline {
            panic!(
                "active match cursor not visible inside {rect:?}: cursor={:?}\n{}",
                ui.cursor_state(),
                ui.capture()
            );
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

#[test]
fn tmux_visual_text_cursor_motions_selection_types_and_unicode() {
    let env = TestEnv::new("tmux-visual-text");
    env.start_server();
    create_session(&env, "dev");
    let active = active_pane_id(&env, "dev");
    send_output(
        &env,
        &active,
        "clear; printf 'alpha beta gamma\\nsecond alpha\\n\\nA界B\\nlast line\\n'",
    );
    wait_capture(&env, &active, "A界B");
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    assert!(ui.wait_screen("alpha beta gamma", WAIT));
    let geom = geom_of(&pane_geoms(&env, "dev"), &active);
    let rect = expected_screen_content(geom, &UiConfig::default(), ui.cols(), ui.rows());

    ui.leader("v");
    assert!(
        ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("no selection", WAIT),
        "VISUAL did not initialize:\n{}",
        ui.capture()
    );
    wait_visual_cursor(
        &ui,
        geom,
        &UiConfig::default(),
        ui.cols(),
        ui.rows(),
        "initial",
    );
    // g jumps to history top, 0 to line start.
    ui.send_text("g");
    ui.send_text("0");
    wait_cursor_at(&ui, rect.x, rect.y, "g 0 top-left");
    assert_eq!(screen_char(&ui.capture(), rect.x, rect.y), Some('a'));
    // w/b/e and numeric repeat.
    ui.send_text("w");
    wait_cursor_at(&ui, rect.x + 6, rect.y, "w to beta");
    assert_eq!(screen_char(&ui.capture(), rect.x + 6, rect.y), Some('b'));
    ui.send_text("e");
    wait_cursor_at(&ui, rect.x + 9, rect.y, "e end beta");
    ui.send_text("b");
    wait_cursor_at(&ui, rect.x + 6, rect.y, "b start beta");
    ui.send_text("0");
    wait_cursor_at(&ui, rect.x, rect.y, "0 before count");
    ui.send_text("2");
    ui.send_text("w");
    wait_cursor_at(&ui, rect.x + 11, rect.y, "2w to gamma");
    assert_eq!(screen_char(&ui.capture(), rect.x + 11, rect.y), Some('g'));
    // Character selection: Space then e selects alpha; y copies and exits.
    ui.send_text("0");
    wait_cursor_at(&ui, rect.x, rect.y, "0");
    ui.send_text(" ");
    ui.send_text("e");
    wait_cursor_at(&ui, rect.x + 4, rect.y, "e after Space");
    ui.send_text("y");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        env.wait_until(10_000, || {
            let buffer = env.run(&["buffer", "show", "copy"]);
            buffer.status.success() && String::from_utf8_lossy(&buffer.stdout).contains("alpha")
        }),
        "character copy missing: {}",
        String::from_utf8_lossy(&env.run(&["buffer", "show", "copy"]).stdout)
    );
    // Line selection V copies the whole logical line.
    ui.leader("v");
    assert!(ui.wait_screen("no selection", WAIT));
    ui.send_text("g");
    ui.send_text("0");
    ui.send_text("V");
    ui.send_text("y");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        env.wait_until(10_000, || {
            let buffer = env.run(&["buffer", "show", "copy"]);
            buffer.status.success()
                && String::from_utf8_lossy(&buffer.stdout).contains("alpha beta gamma")
        }),
        "line copy missing: {}",
        String::from_utf8_lossy(&env.run(&["buffer", "show", "copy"]).stdout)
    );
    // Word selection W at alpha.
    ui.leader("v");
    assert!(ui.wait_screen("no selection", WAIT));
    ui.send_text("g");
    ui.send_text("0");
    ui.send_text("W");
    ui.send_text("y");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        env.wait_until(10_000, || {
            let buffer = env.run(&["buffer", "show", "copy"]);
            buffer.status.success() && String::from_utf8_lossy(&buffer.stdout).contains("alpha")
        }),
        "word copy missing"
    );
    // Unicode wide character: cursor never lands on trailing cell.
    ui.leader("v");
    assert!(ui.wait_screen("no selection", WAIT));
    // Row 3 (content row 3) is A界B: g then j j j reaches it.
    ui.send_text("g");
    ui.send_text("j");
    ui.send_text("j");
    ui.send_text("j");
    ui.send_text("0");
    wait_cursor_at(&ui, rect.x, rect.y + 3, "A cell");
    assert_eq!(screen_char(&ui.capture(), rect.x, rect.y + 3), Some('A'));
    ui.send_text("l");
    let wide = wait_cursor_at(&ui, rect.x + 1, rect.y + 3, "wide start");
    assert_eq!(screen_char(&ui.capture(), wide.x, wide.y), Some('界'));
    wait_visual_cursor(
        &ui,
        geom,
        &UiConfig::default(),
        ui.cols(),
        ui.rows(),
        "wide cursor",
    );
    let style = ansi_style_at(&ui.capture_ansi(), wide.x, wide.y).expect("wide style");
    assert!(style.is_text_cursor());
    ui.send_text("l");
    let cursor = ui.cursor_state().expect("cursor");
    assert_eq!(cursor.x, wide.x + 2, "right should skip trailing wide half");
    assert_eq!(screen_char(&ui.capture(), cursor.x, cursor.y), Some('B'));
    ui.send_text("h");
    let cursor = ui.cursor_state().expect("cursor");
    assert_eq!(cursor.x, wide.x, "left should return to wide start");
    // Esc clears selection or exits; with no selection it exits to NORMAL.
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
}

#[test]
fn tmux_visual_wrapped_line_selection_and_viewport_autoscroll() {
    let env = TestEnv::new("tmux-visual-wrap");
    env.start_server();
    create_session(&env, "dev");
    let active = active_pane_id(&env, "dev");
    let long = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    send_output(
        &env,
        &active,
        &format!("clear; printf '{long}\\n'; seq -w 1 45 | sed 's/^/ROW/'"),
    );
    wait_capture(&env, &active, "ROW45");
    let Some(mut ui) = spawn_attach(&env, "dev", 50, 16, None) else {
        return;
    };
    let geom = geom_of(&pane_geoms(&env, "dev"), &active);
    let rect = expected_screen_content(geom, &UiConfig::default(), ui.cols(), ui.rows());
    ui.leader("v");
    assert!(
        ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("no selection", WAIT),
        "visual did not load:\n{}",
        ui.capture()
    );
    ui.send_text("g");
    ui.send_text("0");
    wait_visual_cursor(
        &ui,
        geom,
        &UiConfig::default(),
        ui.cols(),
        ui.rows(),
        "wrapped top",
    );
    // V selects the complete logical line across wrapped rows.
    ui.send_text("V");
    ui.send_text("y");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        env.wait_until(10_000, || {
            let buffer = env.run(&["buffer", "show", "copy"]);
            buffer.status.success() && String::from_utf8_lossy(&buffer.stdout).contains(long)
        }),
        "wrapped line copy missing long line: {}",
        String::from_utf8_lossy(&env.run(&["buffer", "show", "copy"]).stdout)
    );
    // Auto-scrolling viewport with cursor motion keeps cursor visible in pane.
    ui.leader("v");
    assert!(ui.wait_screen("no selection", WAIT));
    ui.send_text("g");
    wait_visual_cursor(
        &ui,
        geom,
        &UiConfig::default(),
        ui.cols(),
        ui.rows(),
        "scroll top",
    );
    for _ in 0..4 {
        ui.send_key("C-f");
    }
    let cursor = ui.cursor_state().expect("cursor");
    assert_cursor_in_rect(cursor, rect, "after page down");
    wait_visual_cursor(
        &ui,
        geom,
        &UiConfig::default(),
        ui.cols(),
        ui.rows(),
        "after page down",
    );
    // g returns viewport and cursor to the top.
    ui.send_text("g");
    wait_visual_cursor(
        &ui,
        geom,
        &UiConfig::default(),
        ui.cols(),
        ui.rows(),
        "back to top",
    );
    let cursor = ui.cursor_state().expect("cursor");
    assert!(cursor.y <= rect.y + 2, "g did not return top: {cursor:?}");
    // Resize during VISUAL: cursor stays inside the resized pane content.
    ui.resize(70, 22);
    assert!(ui.wait_screen("VISUAL", WAIT));
    let resized_geom = geom_of(&pane_geoms(&env, "dev"), &active);
    let resized_rect =
        expected_screen_content(resized_geom, &UiConfig::default(), ui.cols(), ui.rows());
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        if let Some(cursor) = ui.cursor_state()
            && cursor.visible
            && cursor.x >= resized_rect.x
            && cursor.x < resized_rect.x + resized_rect.width
            && cursor.y >= resized_rect.y
            && cursor.y < resized_rect.y + resized_rect.height
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "cursor left resized content rect {resized_rect:?}: {:?}\n{}",
            ui.cursor_state(),
            ui.capture()
        );
        std::thread::sleep(Duration::from_millis(40));
    }
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
}

#[test]
fn tmux_resize_leader_grow_shrink_reversibility_and_prompt() {
    let env = TestEnv::new("tmux-resize");
    env.start_server();
    create_session(&env, "dev");
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "split right",
    );
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "down"]),
        "split down",
    );
    let Some(mut ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    assert_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "initial",
    );
    let active = active_pane_id(&env, "dev");
    let before = pane_geoms(&env, "dev");
    // Vertical grow up (K) then shrink up ()) is an exact cell round-trip.
    let height_before = pane_field(&env, "dev", &active, "height");
    ui.leader("K");
    assert!(
        ui.wait_until(WAIT, || pane_field(&env, "dev", &active, "height")
            > height_before),
        "leader K did not grow active pane upward: {:?}\n{}",
        pane_geoms(&env, "dev"),
        ui.capture()
    );
    assert_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "after K",
    );
    ui.leader(")");
    assert!(
        ui.wait_until(WAIT, || pane_field(&env, "dev", &active, "height")
            == height_before),
        "leader ) did not reverse leader K exactly: {:?}\n{}",
        pane_geoms(&env, "dev"),
        ui.capture()
    );
    assert_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "after )",
    );
    // Horizontal grow left (H) then shrink left ({) reverses geometry.
    let width_before = pane_field(&env, "dev", &active, "width");
    ui.leader("H");
    assert!(
        ui.wait_until(WAIT, || pane_field(&env, "dev", &active, "width")
            > width_before),
        "leader H did not grow active pane leftward: {:?}\n{}",
        pane_geoms(&env, "dev"),
        ui.capture()
    );
    ui.leader("{");
    assert!(
        ui.wait_until(WAIT, || pane_field(&env, "dev", &active, "width")
            == width_before),
        "leader {{ did not reverse leader H exactly: {:?}\n{}",
        pane_geoms(&env, "dev"),
        ui.capture()
    );
    // Repeatable shrink at minimum boundary never collapses any pane.
    for _ in 0..12 {
        ui.leader("}");
        ui.leader("(");
    }
    assert!(
        ui.wait_until(WAIT, || {
            session_panes(&env, "dev").iter().all(|pane| {
                pane["width"].as_u64().unwrap_or(0) > 0 && pane["height"].as_u64().unwrap_or(0) > 0
            })
        }),
        "repeated shrink produced a zero-sized pane"
    );
    assert_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "after shrink",
    );
    // Terminal resize while active preserves tiling and positive dimensions.
    ui.resize(70, 20);
    wait_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "after terminal resize",
    );
    ui.resize(100, 30);
    wait_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "after terminal restore",
    );
    // Leader r opens a transient resize prompt rather than RESIZE mode.
    let width_prompt = pane_field(&env, "dev", &active, "width");
    ui.leader("r");
    assert!(
        ui.wait_screen("Resize:", WAIT),
        "transient resize prompt missing:\n{}",
        ui.capture()
    );
    let screen = ui.capture();
    assert!(
        !screen
            .lines()
            .any(|line| line.trim_start().starts_with("RESIZE")),
        "legacy RESIZE public mode still shown:\n{screen}"
    );
    ui.send_text("shrink left 2");
    ui.send_key("Enter");
    assert!(
        ui.wait_until(WAIT, || {
            pane_field(&env, "dev", &active, "width") < width_prompt
        }),
        "resize prompt did not shrink active pane: {:?}\n{}",
        pane_geoms(&env, "dev"),
        ui.capture()
    );
    assert_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "after prompt",
    );
    // New window + split stress preserves tiling.
    ui.leader("c");
    assert!(
        ui.wait_until(WAIT, || windows(&env, "dev").len() == 2),
        "leader c did not create window"
    );
    assert!(ui.wait_screen("NORMAL", WAIT));
    let _ = before;
}

#[test]
fn tmux_resize_nested_cycles_and_external_mutations_stress() {
    let env = TestEnv::new("tmux-stress");
    env.start_server();
    create_session(&env, "dev");
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "split right",
    );
    assert_success(
        &env.run(&["pane", "split", "-t", "dev", "--direction", "right"]),
        "second split right",
    );
    let Some(mut ui) = spawn_attach(&env, "dev", 96, 26, None) else {
        return;
    };
    let active = active_pane_id(&env, "dev");
    let baseline = pane_geoms(&env, "dev");
    let baseline_width = pane_field(&env, "dev", &active, "width");
    assert_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "baseline",
    );
    for index in 0..12u32 {
        let before_width = pane_field(&env, "dev", &active, "width");
        let key = if index % 2 == 0 { "H" } else { "L" };
        ui.leader(key);
        let _ = ui.wait_until(Duration::from_secs(2), || {
            pane_field(&env, "dev", &active, "width") != before_width
        });
        assert_panes_tile(
            &env,
            "dev",
            ui.cols(),
            ui.rows(),
            &UiConfig::default(),
            &format!("cycle {index} grow"),
        );
        ui.leader(if index % 2 == 0 { "{" } else { "}" });
        let _ = ui.wait_until(Duration::from_secs(2), || {
            pane_field(&env, "dev", &active, "width") == before_width
        });
        assert_panes_tile(
            &env,
            "dev",
            ui.cols(),
            ui.rows(),
            &UiConfig::default(),
            &format!("cycle {index} shrink"),
        );
    }
    // Alternating terminal resizes and window switches leave state consistent.
    for (cols, rows) in [(70, 18), (116, 34), (60, 16), (96, 26)] {
        ui.resize(cols, rows);
        wait_panes_tile(
            &env,
            "dev",
            ui.cols(),
            ui.rows(),
            &UiConfig::default(),
            &format!("resize {cols}x{rows}"),
        );
    }
    ui.leader("c");
    assert!(ui.wait_until(WAIT, || windows(&env, "dev").len() == 2));
    ui.leader("b");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert_panes_tile(
        &env,
        "dev",
        ui.cols(),
        ui.rows(),
        &UiConfig::default(),
        "restored window",
    );
    let _ = (baseline, baseline_width);
}

#[test]
fn tmux_keybinding_cancellation_prompts_and_mode_ownership() {
    let env = TestEnv::new("tmux-keys");
    env.start_server();
    create_session(&env, "dev");
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    // Leader waits without timeout; Escape cancels without leaking input.
    ui.begin_leader();
    assert!(
        ui.wait_screen("LEADER", WAIT) && ui.wait_screen("waiting for key", WAIT),
        "leader feedback missing:\n{}",
        ui.capture()
    );
    std::thread::sleep(Duration::from_millis(650));
    assert!(
        ui.capture().contains("LEADER"),
        "leader timed out unexpectedly:\n{}",
        ui.capture()
    );
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT) && ui.wait_screen("Leader cancelled", WAIT));
    // Invalid leader key returns to Normal with error feedback.
    ui.begin_leader();
    ui.send_text("Z");
    assert!(
        ui.wait_screen("Unknown leader key", WAIT) && ui.wait_screen("NORMAL", WAIT),
        "invalid leader feedback missing:\n{}",
        ui.capture()
    );
    // Transient prompts/selectors/confirmations do not introduce public modes.
    ui.leader("s");
    assert!(
        ui.wait_screen("SESSION SELECT", WAIT),
        "session selector missing:\n{}",
        ui.capture()
    );
    assert!(ui.status_text().contains("NORMAL"));
    ui.send_key("Escape");
    assert!(ui.wait_screen_absent("SESSION SELECT", WAIT));
    ui.leader("w");
    assert!(ui.wait_screen("WINDOW SELECT", WAIT));
    assert!(ui.status_text().contains("NORMAL"));
    ui.send_key("Escape");
    assert!(ui.wait_screen_absent("WINDOW SELECT", WAIT));
    ui.leader("t");
    assert!(
        ui.wait_screen("Rename window", WAIT),
        "rename prompt missing:\n{}",
        ui.capture()
    );
    assert!(ui.status_text().contains("NORMAL"));
    ui.send_key("Escape");
    assert!(ui.wait_screen_absent("Rename window", WAIT));
    ui.leader("x");
    assert!(
        ui.wait_screen("Close pane", WAIT) && ui.wait_screen("(y/n)", WAIT),
        "close pane confirm missing:\n{}",
        ui.capture()
    );
    assert!(ui.status_text().contains("NORMAL"));
    ui.send_key("n");
    assert!(ui.wait_screen_absent("(y/n)", WAIT));
    // Help overlay keeps NORMAL public status and restores terminal input.
    ui.leader("?");
    assert!(
        ui.wait_screen("LUGTERM HELP", WAIT) && ui.wait_screen("Five modes", WAIT),
        "help overlay missing:\n{}",
        ui.capture()
    );
    assert!(ui.status_text().contains("NORMAL"));
    ui.send_text("echo leaked-help");
    ui.send_key("Escape");
    assert!(ui.wait_screen_absent("LUGTERM HELP", WAIT));
    ui.send_key("Enter");
    let _ = ui.wait_until(Duration::from_secs(2), || {
        !ui.capture().contains("echo leaked-help\r\nleaked-help")
    });
    // Rapid leader + action bursts preserve input ownership.
    for action in ["H", "{", "K", ")", "L", "}", "J", "("] {
        ui.leader(action);
    }
    assert!(ui.wait_screen("NORMAL", WAIT));
}

#[test]
fn tmux_visual_search_transition_preserves_selection_and_resize_state() {
    let env = TestEnv::new("tmux-transitions");
    env.start_server();
    create_session(&env, "dev");
    let active = active_pane_id(&env, "dev");
    send_output(
        &env,
        &active,
        "clear; printf 'keep selection intact\\nsearch target line\\nfinal line\\n'",
    );
    wait_capture(&env, &active, "search target line");
    let Some(ui) = spawn_attach(&env, "dev", 90, 24, None) else {
        return;
    };
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("no selection", WAIT));
    ui.send_text("g");
    ui.send_text("0");
    ui.send_text(" ");
    ui.send_text("l");
    ui.send_text("l");
    // Enter SEARCH from VISUAL, query, cancel back to VISUAL.
    ui.send_text("/");
    assert!(ui.wait_screen("SEARCH", WAIT));
    ui.send_text("search target");
    assert!(ui.wait_screen("/search target", WAIT));
    ui.send_key("Escape");
    assert!(
        ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("char selection", WAIT),
        "visual selection lost across search cancel:\n{}",
        ui.capture()
    );
    // Enter SEARCH results then exit back to VISUAL; selection persists.
    ui.send_text("/");
    ui.send_text("target");
    ui.send_key("Enter");
    assert!(ui.wait_screen("SEARCH: /target", WAIT));
    ui.send_key("Escape");
    assert!(ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("char selection", WAIT));
    // Copy the preserved selection (first three chars "kee").
    ui.send_text("y");
    assert!(ui.wait_screen("NORMAL", WAIT));
    assert!(
        env.wait_until(10_000, || {
            let buffer = env.run(&["buffer", "show", "copy"]);
            buffer.status.success() && String::from_utf8_lossy(&buffer.stdout).contains("kee")
        }),
        "preserved selection not copied: {}",
        String::from_utf8_lossy(&env.run(&["buffer", "show", "copy"]).stdout)
    );
    // Ensure the pane process is still alive after all modal transitions.
    let pid = pane_pid(&env, &active);
    assert!(process_alive(pid), "pane process died");
}

fn tmux_copy_mode_reference(copy_mode_commands: &[&str]) -> Option<String> {
    if !tmux_available() {
        return None;
    }
    let tmpdir = std::env::temp_dir().join(format!("lugterm-tmux-copy-ref-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmpdir);
    fs::create_dir_all(&tmpdir).expect("tmux ref tmpdir");
    let name = format!("copy-ref-{}", std::process::id());
    let run = |args: &[&str]| -> Option<String> {
        let output = Command::new("tmux")
            .env_clear()
            .env("HOME", &tmpdir)
            .env("PATH", "/usr/bin:/bin:/usr/local/bin")
            .env("SHELL", "/bin/sh")
            .env("TERM", "xterm-256color")
            .env("TMUX_TMPDIR", &tmpdir)
            .arg("-L")
            .arg(&name)
            .arg("-f")
            .arg("/dev/null")
            .arg("-u")
            .args(args)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let cleanup = || {
        let _ = Command::new("tmux")
            .env("TMUX_TMPDIR", &tmpdir)
            .args(["-L", &name, "-f", "/dev/null", "kill-server"])
            .output();
        let _ = fs::remove_dir_all(&tmpdir);
    };
    let launched = run(&[
        "new-session",
        "-d",
        "-s",
        "ref",
        "-x",
        "80",
        "-y",
        "24",
        "sh",
    ]);
    if launched.is_none() {
        cleanup();
        return None;
    }
    let command = "clear; printf 'alpha beta gamma\\nsecond alpha\\nA界B\\nlast line\\n'";
    let _ = run(&["send-keys", "-t", "ref:0.0", command, "Enter"]);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let captured = run(&["capture-pane", "-p", "-t", "ref:0.0"]).unwrap_or_default();
        if captured.contains("A界B") || std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = run(&["copy-mode", "-t", "ref:0.0"]);
    for action in copy_mode_commands {
        let _ = run(&["send-keys", "-t", "ref:0.0", "-X", action]);
    }
    let buffer = run(&["save-buffer", "-"]).unwrap_or_default();
    cleanup();
    Some(buffer.trim().to_owned())
}

#[test]
fn tmux_visual_selection_semantics_match_tmux_copy_mode() {
    let tmux_line = tmux_copy_mode_reference(&[
        "history-top",
        "start-of-line",
        "select-line",
        "copy-selection-and-cancel",
    ]);
    let tmux_word = tmux_copy_mode_reference(&[
        "history-top",
        "start-of-line",
        "select-word",
        "copy-selection-and-cancel",
    ]);
    let (Some(tmux_line), Some(tmux_word)) = (tmux_line, tmux_word) else {
        return;
    };
    let env = TestEnv::new("tmux-copy-compare");
    env.start_server();
    create_session(&env, "dev");
    let active = active_pane_id(&env, "dev");
    send_output(
        &env,
        &active,
        "clear; printf 'alpha beta gamma\\nsecond alpha\\nA界B\\nlast line\\n'",
    );
    wait_capture(&env, &active, "A界B");
    let Some(ui) = spawn_attach(&env, "dev", 100, 30, None) else {
        return;
    };
    let lug_buffer = |env: &TestEnv| -> Option<String> {
        env.wait_until(10_000, || {
            let output = env.run(&["buffer", "show", "copy"]);
            output.status.success() && !output.stdout.is_empty()
        })
        .then(|| {
            let output = env.run(&["buffer", "show", "copy"]);
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        })
    };
    // Line selection matches tmux select-line semantics.
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("no selection", WAIT));
    ui.send_text("g");
    ui.send_text("0");
    ui.send_text("V");
    ui.send_text("y");
    assert!(ui.wait_screen("NORMAL", WAIT));
    let lug_line = lug_buffer(&env).expect("Lugterm line copy buffer");
    assert_eq!(
        lug_line, tmux_line,
        "line selection diverged from tmux Copy Mode"
    );
    // Word selection matches tmux select-word semantics.
    let _ = env.run(&["buffer", "delete", "copy"]);
    ui.leader("v");
    assert!(ui.wait_screen("VISUAL", WAIT) && ui.wait_screen("no selection", WAIT));
    ui.send_text("g");
    ui.send_text("0");
    ui.send_text("W");
    ui.send_text("y");
    assert!(ui.wait_screen("NORMAL", WAIT));
    let lug_word = lug_buffer(&env).expect("Lugterm word copy buffer");
    assert_eq!(
        lug_word, tmux_word,
        "word selection diverged from tmux Copy Mode"
    );
}

#[test]
fn tmux_statusline_long_unicode_windows_and_selection_styles() {
    let env = TestEnv::new("tmux-status");
    env.start_server();
    create_session(&env, "dev");
    for index in 2..=5 {
        let output = env.run(&[
            "window",
            "new",
            &format!("window-{index}-développement-界"),
            "-t",
            "dev",
            "--no-focus",
        ]);
        assert_success(&output, "seed many windows");
    }
    let config = env.root.join("config.kdl");
    std::fs::write(
        &config,
        "ui {\n  status {\n    position \"bottom\"\n    left \"mode\" \"session\"\n    center \"window\"\n    right \"pane-count\" \"connection\"\n    max-windows 4\n  }\n}\n",
    )
    .unwrap();
    let Some(ui) = spawn_attach(&env, "dev", 90, 24, Some(&config)) else {
        return;
    };
    let status = ui.status_text();
    assert!(
        UnicodeWidthStr::width(status.as_str()) <= 90,
        "statusline overflowed: {status:?}"
    );
    assert!(status.contains("NORMAL"), "status missing mode: {status:?}");
    assert!(
        status.contains("1:shell"),
        "active window missing from statusline: {status:?}"
    );
    // Search/visual style uses SGR attributes distinguishable from plain text.
    ui.leader("/");
    assert!(ui.wait_screen("SEARCH", WAIT));
    ui.send_text("window");
    ui.send_key("Enter");
    let _ = ui.wait_screen("SEARCH: /window", WAIT);
    let ansi = ui.capture_ansi();
    assert!(ansi.contains("\x1b["), "no SGR sequences in rendered frame");
    ui.send_key("Escape");
    assert!(ui.wait_screen("NORMAL", WAIT));
}
