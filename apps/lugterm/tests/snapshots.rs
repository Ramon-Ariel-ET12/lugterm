//! Deterministic plain-text snapshots for representative TUI states.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use lugterm::config::{
    BorderStyle, PaneUiConfig, StatusComponent, StatusConfig, ThemeConfig, ThemePreset, UiConfig,
};
use lugterm::layout::Rect;
use lugterm::protocol::{
    ActivityState, ManagerPane, ManagerSession, ManagerWindow, PaneView, ProcessActivity, Snapshot,
    WindowSummary,
};
use lugterm::tui::help::HelpOverlay;
use lugterm::tui::keymap::Keymap;
use lugterm::tui::manager::{InteractionMode, Manager, ManagerSection, NoticeKind};
use lugterm::tui::render::{
    effective_mode, render_plain, render_plain_with_help, render_plain_with_state,
};
use lugterm::tui::workspace::WorkspaceUi;

fn snapshot_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("snapshots")
        .join(format!("{name}.txt"))
}

fn assert_snapshot(name: &str, actual: &str) {
    let path = snapshot_path(name);
    if std::env::var("UPDATE_SNAPSHOTS").is_ok() {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("{actual}\n")).unwrap();
        return;
    }
    let expected = fs::read_to_string(&path)
        .unwrap_or_else(|err| {
            panic!(
                "missing snapshot {} ({err}); run UPDATE_SNAPSHOTS=1 cargo test --test snapshots",
                path.display()
            )
        })
        .replace("\r\n", "\n");
    assert_eq!(
        format!("{actual}\n"),
        expected,
        "snapshot mismatch for {name} ({})",
        path.display()
    );
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn activity(
    state: ActivityState,
    process: Option<&str>,
    foreground: Option<&str>,
    agent: Option<&str>,
) -> ProcessActivity {
    ProcessActivity {
        state,
        process: process.map(str::to_owned),
        foreground: foreground.map(str::to_owned),
        agent: agent.map(str::to_owned),
        exit_code: None,
    }
}

#[allow(clippy::too_many_arguments)]
fn pane(
    id: &str,
    index: u32,
    title: &str,
    active: bool,
    rect: Rect,
    content: Rect,
    lines: Vec<&str>,
    activity: ProcessActivity,
) -> PaneView {
    PaneView {
        id: id.to_owned(),
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        active,
        zoomed: false,
        lines: lines.into_iter().map(str::to_owned).collect(),
        cursor_x: 2,
        cursor_y: 1,
        cursor_visible: active,
        app_cursor: false,
        index,
        title: title.to_owned(),
        cwd: None,
        marked: false,
        activity,
        content_x: content.x,
        content_y: content.y,
        content_width: content.width,
        content_height: content.height,
        viewport_top_line: 0,
        revision: 0,
        scrollback_len: 0,
        total_lines: u64::from(content.height),
    }
}

fn workspace_snapshot(ui: UiConfig) -> Snapshot {
    workspace_snapshot_sized(ui, 80, 23)
}

fn workspace_snapshot_sized(ui: UiConfig, cols: u16, content_rows: u16) -> Snapshot {
    let left_width = cols / 2;
    let right_width = cols - left_width;
    let left = Rect::new(0, 0, left_width, content_rows);
    let left_content = Rect::new(
        2,
        1,
        left_width.saturating_sub(3).max(1),
        content_rows.saturating_sub(2).max(1),
    );
    let right = Rect::new(left_width, 0, right_width, content_rows);
    let right_content = Rect::new(
        left_width + 2,
        1,
        right_width.saturating_sub(3).max(1),
        content_rows.saturating_sub(2).max(1),
    );
    let panes = vec![
        pane(
            "p1",
            1,
            "editor",
            true,
            left,
            left_content,
            vec![
                "$ hx src/main.rs",
                "",
                "  fn main() {",
                "      println!(\"lugterm\");",
                "  }",
                "",
            ],
            activity(ActivityState::Running, Some("sh"), Some("hx"), None),
        ),
        pane(
            "p2",
            2,
            "tests",
            false,
            right,
            right_content,
            vec!["$ cargo test", "", "running 14 tests", "test result: ok."],
            activity(ActivityState::Idle, Some("sh"), None, None),
        ),
    ];
    Snapshot {
        session_id: "s1".to_owned(),
        session: "development".to_owned(),
        width: cols,
        height: content_rows,
        sessions: vec![
            lugterm::protocol::SessionInfo {
                id: "s1".to_owned(),
                name: "development".to_owned(),
                windows: 2,
                attached_clients: 1,
                active: true,
                group: Some("work".to_owned()),
                created_seq: 1,
            },
            lugterm::protocol::SessionInfo {
                id: "s2".to_owned(),
                name: "production".to_owned(),
                windows: 1,
                attached_clients: 0,
                active: false,
                group: None,
                created_seq: 2,
            },
        ],
        windows: vec![
            WindowSummary {
                id: "w1".to_owned(),
                index: 1,
                name: "editor".to_owned(),
                active: true,
                panes: 2,
                running: 1,
            },
            WindowSummary {
                id: "w2".to_owned(),
                index: 2,
                name: "logs".to_owned(),
                active: false,
                panes: 1,
                running: 0,
            },
        ],
        active_window: Some("editor".to_owned()),
        active_window_index: Some(1),
        panes,
        active_pane: Some("p1".to_owned()),
        leader: "M-space".to_owned(),
        marked: Vec::new(),
        ui: Box::new(ui),
    }
}

fn manager_pane(
    id: &str,
    index: u32,
    title: &str,
    active: bool,
    state: ActivityState,
    foreground: Option<&str>,
    agent: Option<&str>,
) -> ManagerPane {
    ManagerPane {
        id: id.to_owned(),
        index,
        title: title.to_owned(),
        active,
        zoomed: false,
        hidden: false,
        marked: false,
        command: None,
        cwd: None,
        pid: None,
        width: 40,
        height: 23,
        activity: activity(state, Some("sh"), foreground, agent),
    }
}

fn manager_state() -> Vec<ManagerSession> {
    vec![
        ManagerSession {
            id: "s1".to_owned(),
            name: "development".to_owned(),
            active: true,
            group: Some("work".to_owned()),
            attached_clients: 1,
            windows: vec![
                ManagerWindow {
                    id: "w1".to_owned(),
                    index: 1,
                    name: "editor".to_owned(),
                    active: true,
                    zoomed: false,
                    panes: vec![
                        manager_pane(
                            "p1",
                            1,
                            "editor",
                            true,
                            ActivityState::Running,
                            Some("hx"),
                            None,
                        ),
                        manager_pane("p2", 2, "tests", false, ActivityState::Idle, None, None),
                        manager_pane(
                            "p3",
                            3,
                            "claude",
                            false,
                            ActivityState::Running,
                            Some("claude"),
                            Some("Claude Code"),
                        ),
                    ],
                },
                ManagerWindow {
                    id: "w2".to_owned(),
                    index: 2,
                    name: "logs".to_owned(),
                    active: false,
                    zoomed: false,
                    panes: vec![manager_pane(
                        "p4",
                        1,
                        "logs",
                        true,
                        ActivityState::Idle,
                        None,
                        None,
                    )],
                },
                ManagerWindow {
                    id: "w3".to_owned(),
                    index: 3,
                    name: "deploy".to_owned(),
                    active: false,
                    zoomed: false,
                    panes: vec![manager_pane(
                        "p5",
                        1,
                        "deploy",
                        true,
                        ActivityState::Idle,
                        None,
                        None,
                    )],
                },
            ],
        },
        ManagerSession {
            id: "s2".to_owned(),
            name: "production".to_owned(),
            active: false,
            group: None,
            attached_clients: 0,
            windows: vec![ManagerWindow {
                id: "w4".to_owned(),
                index: 1,
                name: "shell".to_owned(),
                active: true,
                zoomed: false,
                panes: vec![manager_pane(
                    "p6",
                    1,
                    "shell",
                    true,
                    ActivityState::Idle,
                    None,
                    None,
                )],
            }],
        },
        ManagerSession {
            id: "s3".to_owned(),
            name: "testing".to_owned(),
            active: false,
            group: Some("work".to_owned()),
            attached_clients: 0,
            windows: vec![ManagerWindow {
                id: "w5".to_owned(),
                index: 1,
                name: "runner".to_owned(),
                active: true,
                zoomed: false,
                panes: vec![manager_pane(
                    "p7",
                    1,
                    "runner",
                    true,
                    ActivityState::Idle,
                    None,
                    None,
                )],
            }],
        },
    ]
}

fn open_manager() -> Manager {
    let mut manager = Manager::new();
    manager.set_context(Some("s1".to_owned()), Some("p1".to_owned()));
    manager.set_state(manager_state());
    manager.open();
    manager
}

#[test]
fn normal_workspace_snapshot() {
    let snapshot = workspace_snapshot(UiConfig::default());
    let manager = Manager::new();
    assert_snapshot(
        "normal_workspace",
        &render_plain(&snapshot, &manager, 80, 24, true),
    );
}

#[test]
fn minimal_status_bar_snapshot() {
    let ui = UiConfig {
        theme: ThemeConfig::from_preset(ThemePreset::Minimal),
        pane: PaneUiConfig {
            border: BorderStyle::Minimal,
            ..PaneUiConfig::default()
        },
        status: StatusConfig {
            left: vec![StatusComponent::Mode, StatusComponent::Session],
            center: Vec::new(),
            right: vec![StatusComponent::PaneCount, StatusComponent::Connection],
            ..StatusConfig::default()
        },
        ..UiConfig::default()
    };
    let mut snapshot = workspace_snapshot(ui);
    for pane in &mut snapshot.panes {
        pane.content_x = pane.x + 1;
        pane.content_y = pane.y + 1;
        pane.content_width = pane.width - 2;
        pane.content_height = pane.height - 1;
    }
    let manager = Manager::new();
    assert_snapshot(
        "minimal_status_bar",
        &render_plain(&snapshot, &manager, 80, 24, true),
    );
}

#[test]
fn focused_pane_snapshot() {
    let ui = UiConfig::default();
    let mut snapshot = workspace_snapshot(ui);
    snapshot.panes.truncate(1);
    snapshot.panes[0].width = 80;
    snapshot.panes[0].height = 23;
    snapshot.panes[0].content_x = 2;
    snapshot.panes[0].content_y = 1;
    snapshot.panes[0].content_width = 77;
    snapshot.panes[0].content_height = 21;
    snapshot.panes[0].x = 0;
    snapshot.panes[0].y = 0;
    let manager = Manager::new();
    assert_snapshot(
        "focused_pane",
        &render_plain(&snapshot, &manager, 80, 24, true),
    );
}

#[test]
fn manager_sessions_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let manager = open_manager();
    assert_snapshot(
        "manager_sessions",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn manager_search_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let mut manager = open_manager();
    manager.handle_key(&key(KeyCode::Char('/')));
    for ch in "prod".chars() {
        manager.handle_key(&key(KeyCode::Char(ch)));
    }
    assert_snapshot(
        "manager_search",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn manager_windows_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let mut manager = open_manager();
    manager.handle_key(&key(KeyCode::Tab));
    assert_eq!(manager.section(), ManagerSection::Windows);
    assert_snapshot(
        "manager_windows",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn manager_panes_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let mut manager = open_manager();
    manager.handle_key(&key(KeyCode::Tab));
    manager.handle_key(&key(KeyCode::Tab));
    assert_eq!(manager.section(), ManagerSection::Panes);
    assert_snapshot(
        "manager_panes",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn manager_actions_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 29);
    let mut manager = open_manager();
    manager.handle_key(&key(KeyCode::Tab));
    manager.handle_key(&key(KeyCode::Tab));
    manager.handle_key(&key(KeyCode::Tab));
    assert_eq!(manager.section(), ManagerSection::Actions);
    assert_snapshot(
        "manager_actions",
        &render_plain(&snapshot, &manager, 90, 30, true),
    );
}

#[test]
fn manager_prompt_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let mut manager = open_manager();
    manager.handle_key(&key(KeyCode::Char('r')));
    for ch in "-team".chars() {
        manager.handle_key(&key(KeyCode::Char(ch)));
    }
    assert_snapshot(
        "manager_prompt",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn manager_confirm_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let mut manager = open_manager();
    manager.handle_key(&key(KeyCode::Char('x')));
    assert_snapshot(
        "manager_confirm",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn empty_state_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 80, 23);
    let mut manager = Manager::new();
    manager.set_context(None, None);
    manager.set_state(Vec::new());
    manager.open();
    assert_snapshot(
        "empty_state",
        &render_plain(&snapshot, &manager, 80, 24, false),
    );
}

#[test]
fn compact_terminal_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 36, 11);
    let manager = open_manager();
    assert_snapshot(
        "compact_terminal",
        &render_plain(&snapshot, &manager, 36, 12, true),
    );
}

#[test]
fn error_state_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let mut manager = open_manager();
    manager.handle_key(&key(KeyCode::Char('/')));
    for ch in "zzz".chars() {
        manager.handle_key(&key(KeyCode::Char(ch)));
    }
    manager.handle_key(&key(KeyCode::Esc));
    manager.set_notice(NoticeKind::Error, "session 'bad name' contains whitespace");
    assert_snapshot(
        "error_state",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn help_overlay_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let manager = Manager::new();
    let mut help = HelpOverlay::new();
    help.open();
    assert_snapshot(
        "help_overlay",
        &render_plain_with_help(&snapshot, &manager, &help, 90, 28, true),
    );
}

#[test]
fn help_overlay_compact_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 36, 11);
    let manager = Manager::new();
    let mut help = HelpOverlay::new();
    help.open();
    assert_snapshot(
        "help_overlay_compact",
        &render_plain_with_help(&snapshot, &manager, &help, 36, 12, true),
    );
}

fn leader_key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn workspace_with_leader(snapshot: &Snapshot, key: KeyCode) -> (WorkspaceUi, std::time::Instant) {
    let now = std::time::Instant::now();
    let keymap = Keymap::default();
    let mut workspace = WorkspaceUi::new();
    workspace.begin_leader(now);
    let _ = workspace.handle_leader_key(&leader_key(key), Some(snapshot), &keymap, now);
    (workspace, now)
}

fn apply_snapshot_history(workspace: &mut WorkspaceUi, snapshot: &Snapshot, lines: &[&str]) {
    let pane = snapshot.panes.first().expect("pane");
    let cols = pane.content_width.max(1);
    let rows = pane.content_height.max(1);
    let mut all: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    while all.len() < usize::from(rows) {
        all.push(String::new());
    }
    let scrollback_len = all.len().saturating_sub(usize::from(rows));
    let history = lugterm::protocol::PaneHistory {
        pane_id: pane.id.clone(),
        cols,
        rows,
        scrollback_len,
        viewport_top_line: scrollback_len as u64,
        base_line: 0,
        revision: pane.revision,
        cursor_x: pane.cursor_x,
        cursor_y: pane.cursor_y,
        lines: all
            .into_iter()
            .map(|text| lugterm::protocol::HistoryLine {
                ansi: text.clone(),
                text,
                wrapped: false,
            })
            .collect(),
    };
    assert!(workspace.apply_history(history));
}

#[test]
fn window_status_overflow_snapshot() {
    let mut snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    snapshot.windows = (1..=6)
        .map(|index| WindowSummary {
            id: format!("w{index}"),
            index,
            name: format!("win{index}"),
            active: index == 4,
            panes: 1,
            running: usize::from(index == 2 || index == 4),
        })
        .collect();
    snapshot.ui.status.max_windows = 3;
    let manager = Manager::new();
    assert_snapshot(
        "window_status_overflow",
        &render_plain(&snapshot, &manager, 90, 28, true),
    );
}

#[test]
fn visual_mode_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let (mut workspace, now) = workspace_with_leader(&snapshot, KeyCode::Char('v'));
    apply_snapshot_history(
        &mut workspace,
        &snapshot,
        &[
            "$ hx src/main.rs",
            "",
            "  fn main() {",
            "      println!(\"lugterm\");",
            "  }",
        ],
    );
    workspace.handle_modal_key(&leader_key(KeyCode::Char(' ')), Some(&snapshot), now, 12);
    for _ in 0..4 {
        workspace.handle_modal_key(&leader_key(KeyCode::Char('l')), Some(&snapshot), now, 12);
    }
    let manager = Manager::new();
    let help = HelpOverlay::new();
    let mode = effective_mode(&help, &manager, &workspace);
    assert_snapshot(
        "visual_mode",
        &render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true),
    );
}

#[test]
fn leader_mode_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let now = std::time::Instant::now();
    let mut workspace = WorkspaceUi::new();
    workspace.begin_leader(now);
    let manager = Manager::new();
    let help = HelpOverlay::new();
    let mode = effective_mode(&help, &manager, &workspace);
    assert_eq!(mode, InteractionMode::Leader);
    assert_snapshot(
        "leader_mode",
        &render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true),
    );
}

#[test]
fn session_selector_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let (workspace, _) = workspace_with_leader(&snapshot, KeyCode::Char('s'));
    let manager = Manager::new();
    let help = HelpOverlay::new();
    let mode = effective_mode(&help, &manager, &workspace);
    assert_snapshot(
        "session_selector",
        &render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true),
    );
}

#[test]
fn window_selector_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let (workspace, _) = workspace_with_leader(&snapshot, KeyCode::Char('w'));
    let manager = Manager::new();
    let help = HelpOverlay::new();
    let mode = effective_mode(&help, &manager, &workspace);
    assert_snapshot(
        "window_selector",
        &render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true),
    );
}

#[test]
fn command_mode_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let (mut workspace, now) = workspace_with_leader(&snapshot, KeyCode::Char(':'));
    for ch in "split down".chars() {
        workspace.handle_modal_key(&leader_key(KeyCode::Char(ch)), Some(&snapshot), now, 20);
    }
    let manager = Manager::new();
    let help = HelpOverlay::new();
    let mode = effective_mode(&help, &manager, &workspace);
    assert_snapshot(
        "command_mode",
        &render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true),
    );
}

#[test]
fn scroll_mode_snapshot() {
    let snapshot = workspace_snapshot_sized(UiConfig::default(), 90, 27);
    let (mut workspace, now) = workspace_with_leader(&snapshot, KeyCode::Char('['));
    let mut lines: Vec<String> = (1..=30)
        .map(|index| format!("history line {index:02}"))
        .collect();
    lines[24] = "alpha".to_owned();
    lines[25] = "beta".to_owned();
    lines[26] = "gamma".to_owned();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    apply_snapshot_history(&mut workspace, &snapshot, &refs);
    workspace.handle_modal_key(&leader_key(KeyCode::Char('k')), Some(&snapshot), now, 12);
    workspace.handle_modal_key(&leader_key(KeyCode::Char('k')), Some(&snapshot), now, 12);
    let manager = Manager::new();
    let help = HelpOverlay::new();
    let mode = effective_mode(&help, &manager, &workspace);
    assert_snapshot(
        "scroll_mode",
        &render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true),
    );
}
