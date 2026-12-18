//! Renderer for pane cards, status bar, and the floating manager overlay.

use unicode_width::UnicodeWidthChar;

use lugterm_config::{BorderStyle, HeaderField, StatusComponent, StatusPosition, UiConfig};
use lugterm_layout::Rect;
#[cfg(test)]
use lugterm_protocol::ProcessActivity;
use lugterm_protocol::{ActivityState, PaneView, Snapshot, WindowSummary};

use crate::ansi::parse_ansi_line;
use crate::canvas::{Canvas, center_offset, fit_text, text_width};
pub use crate::geometry::status_visible;
use crate::geometry::{ScreenLayout, pane_card_rect, pane_content_rect};
use crate::help::{HelpEntry, HelpOverlay, format_leader, help_entries};
use crate::keymap::Keymap;
use crate::manager::{InteractionMode, Manager, ManagerSection, NoticeKind};
use crate::text::{PaneDocument, RowSpan, SelectionType};
use crate::theme::{ATTR_BOLD, ATTR_REVERSE, ATTR_UNDERLINE, ColorMode, Style, Theme, UiColor};
use crate::workspace::{FlashMessage, SearchPhase, SelectorKind, WorkspaceMode, WorkspaceUi};

/// A fully composed frame ready to render.
#[derive(Debug, Clone)]
pub struct RenderedFrame {
    /// Off-screen cell buffer.
    pub canvas: Canvas,
    /// Optional cursor position (column, row).
    pub cursor: Option<(u16, u16)>,
    /// Whether a status bar was rendered.
    pub status_visible: bool,
}

impl RenderedFrame {
    /// Converts the frame into an ANSI update string.
    pub fn to_ansi(&self, color_mode: ColorMode) -> String {
        self.canvas.to_ansi(color_mode, self.cursor)
    }
}

/// Layout rectangle for the floating manager panel.
pub fn manager_panel(cols: u16, rows: u16, ui: &UiConfig) -> (Rect, bool) {
    let compact = cols < 48 || rows < 14;
    if compact {
        return (Rect::new(0, 0, cols.max(1), rows.max(1)), true);
    }
    let max_w = cols.saturating_sub(4).max(1);
    let max_h = rows.saturating_sub(2).max(1);
    let desired_w = u32::from(cols) * u32::from(ui.manager.width) / 100;
    let desired_h = u32::from(rows) * u32::from(ui.manager.height) / 100;
    let desired_w = u16::try_from(desired_w).unwrap_or(cols);
    let desired_h = u16::try_from(desired_h).unwrap_or(rows);
    let width = desired_w.clamp(46.min(max_w), max_w);
    let height = desired_h.clamp(14.min(max_h), max_h);
    let x = cols.saturating_sub(width) / 2;
    let y = rows.saturating_sub(height) / 2;
    (Rect::new(x, y, width, height), false)
}

/// Maps workspace state to the five public status-bar interaction modes.
/// Overlays (Manager/Help/prompts/selectors) do not introduce public modes.
pub fn effective_mode(
    _help: &HelpOverlay,
    _manager: &Manager,
    workspace: &WorkspaceUi,
) -> InteractionMode {
    match workspace.mode() {
        WorkspaceMode::Normal => InteractionMode::Normal,
        WorkspaceMode::Leader => InteractionMode::Leader,
        WorkspaceMode::Scroll => InteractionMode::Scroll,
        WorkspaceMode::Visual => InteractionMode::Visual,
        WorkspaceMode::Search => InteractionMode::Search,
    }
}

/// Builds a rendered frame from a snapshot and manager state.
pub fn build_frame(
    snapshot: &Snapshot,
    manager: &Manager,
    cols: u16,
    rows: u16,
    connected: bool,
    color_mode: ColorMode,
) -> RenderedFrame {
    let help = HelpOverlay::new();
    let workspace = WorkspaceUi::new();
    let mode = effective_mode(&help, manager, &workspace);
    build_frame_with_state(
        snapshot, manager, &help, &workspace, mode, cols, rows, connected, color_mode,
    )
}

/// Builds a rendered frame including an optional help overlay.
#[allow(clippy::too_many_arguments)]
pub fn build_frame_with_help(
    snapshot: &Snapshot,
    manager: &Manager,
    help: &HelpOverlay,
    cols: u16,
    rows: u16,
    connected: bool,
    color_mode: ColorMode,
) -> RenderedFrame {
    let workspace = WorkspaceUi::new();
    let mode = effective_mode(help, manager, &workspace);
    build_frame_with_state(
        snapshot, manager, help, &workspace, mode, cols, rows, connected, color_mode,
    )
}

/// Builds a rendered frame including workspace/help/manager overlays and mode.
#[allow(clippy::too_many_arguments)]
pub fn build_frame_with_state(
    snapshot: &Snapshot,
    manager: &Manager,
    help: &HelpOverlay,
    workspace: &WorkspaceUi,
    mode: InteractionMode,
    cols: u16,
    rows: u16,
    connected: bool,
    color_mode: ColorMode,
) -> RenderedFrame {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let ui = &snapshot.ui;
    let theme = Theme::with_color_mode(ui, color_mode);
    let mut canvas = Canvas::new(cols, rows, theme.base());
    let layout = ScreenLayout::new(ui, cols, rows);
    let show_status = layout.status_visible;
    let content_offset_y = layout.content_offset_y;
    let content_rows = layout.content_rows;
    let _ = (help, manager);

    draw_workspace(&mut canvas, snapshot, workspace, ui, &theme, layout);

    let mut cursor = None;
    let mut input_bar_visible = false;
    if help.is_open() {
        draw_help(&mut canvas, snapshot, help, ui, &theme, cols, rows);
    } else if manager.is_open() {
        draw_manager(
            &mut canvas,
            manager,
            ui,
            &theme,
            cols,
            rows,
            content_rows,
            content_offset_y,
            &mut cursor,
        );
    } else {
        if let Some(selector) = workspace.selector() {
            draw_selector_overlay(
                &mut canvas,
                snapshot,
                selector.kind,
                selector.selected,
                ui,
                &theme,
                cols,
                rows,
                content_rows,
                content_offset_y,
            );
        }
        let search_query = workspace
            .search()
            .is_some_and(|search| search.phase == SearchPhase::Query);
        if workspace.prompt().is_some()
            || workspace.confirm().is_some()
            || workspace.command().is_some()
            || search_query
        {
            input_bar_visible = draw_input_bar(
                &mut canvas,
                workspace,
                ui,
                &theme,
                cols,
                content_rows,
                content_offset_y,
                &mut cursor,
            );
        }
        if !workspace.has_modal()
            && mode == InteractionMode::Normal
            && let Some(active) = snapshot.panes.iter().find(|pane| pane.active)
            && active.cursor_visible
            && workspace.scrolled_top(&active.id).is_none()
        {
            cursor = pane_cursor(active, content_offset_y, cols, content_rows);
        }
        if let Some(flash) = workspace.flash() {
            draw_flash(
                &mut canvas,
                flash,
                ui,
                &theme,
                cols,
                content_rows,
                content_offset_y,
                input_bar_visible,
            );
        } else if let Some(text) = persistent_mode_hint(snapshot, workspace) {
            let hint = FlashMessage {
                kind: NoticeKind::Info,
                text,
                expires_at: None,
            };
            draw_flash(
                &mut canvas,
                &hint,
                ui,
                &theme,
                cols,
                content_rows,
                content_offset_y,
                input_bar_visible,
            );
        }
        if !help.is_open()
            && !manager.is_open()
            && let Some(position) = active_text_cursor(workspace, snapshot, layout)
        {
            cursor = Some(position);
            if let Some((pane_id, text_pos)) = active_text_position(workspace)
                && let Some(doc) = workspace.document(pane_id)
            {
                let ch = doc.cell_at(text_pos).map_or(' ', |cell| cell.ch);
                canvas.set_cell(position.0, position.1, ch, text_cursor_style(&theme));
            }
        }
    }

    if show_status && let Some(status_row) = layout.status_row {
        draw_status_bar(
            &mut canvas,
            snapshot,
            ui,
            &theme,
            mode,
            connected,
            status_row,
        );
    }

    RenderedFrame {
        canvas,
        cursor,
        status_visible: show_status,
    }
}

fn pane_display(snapshot: &Snapshot, id: &str) -> String {
    snapshot
        .panes
        .iter()
        .find(|pane| pane.id == id)
        .map(|pane| format!("{}:{}", pane.index, pane.title))
        .unwrap_or_else(|| id.to_owned())
}

fn selection_label(kind: SelectionType) -> &'static str {
    match kind {
        SelectionType::Character => "char",
        SelectionType::Word => "word",
        SelectionType::Line => "line",
    }
}

fn persistent_mode_hint(snapshot: &Snapshot, workspace: &WorkspaceUi) -> Option<String> {
    if let Some(search) = workspace.search() {
        if search.phase == SearchPhase::Query {
            return None;
        }
        let query = search.input.value();
        let count = search.matches.len();
        let active = search
            .active_match
            .map_or_else(|| "0".to_owned(), |idx| (idx + 1).to_string());
        let mut flags = String::new();
        if search.options.case_sensitive {
            flags.push('c');
        }
        if search.options.whole_word {
            flags.push('w');
        }
        if search.options.wrap {
            flags.push('r');
        }
        let flags = if flags.is_empty() {
            "-".to_owned()
        } else {
            flags
        };
        return Some(format!(
            "SEARCH: /{query} [{flags}] · {active}/{count} · n/N match · c case · w word · r wrap · j/k scroll · / new · Esc"
        ));
    }
    if let Some(visual) = workspace.visual() {
        let title = pane_display(snapshot, &visual.target);
        if visual.loading {
            return Some(format!(
                "VISUAL: {title} · loading scrollback… · Esc cancel"
            ));
        }
        let selection = visual.selection.map_or_else(
            || "no selection".to_owned(),
            |selection| format!("{} selection", selection_label(selection.kind)),
        );
        return Some(format!(
            "VISUAL: {title} · L{} C{} · {selection} · v/Space select · V line · W word · y copy · / search · Esc",
            visual.cursor.line, visual.cursor.column
        ));
    }
    if let Some(scroll) = workspace.scroll() {
        let title = pane_display(snapshot, &scroll.target);
        if scroll.loading {
            return Some(format!(
                "SCROLL: {title} · loading scrollback… · Esc cancel"
            ));
        }
        return Some(format!(
            "SCROLL: {title} · {} up · j/k line · Ctrl+d/u half · Ctrl+f/b page · g/G ends · / search · v visual · Esc",
            scroll.offset_from_bottom
        ));
    }
    if let Some(active) = snapshot.panes.iter().find(|pane| pane.active)
        && let Some(top) = workspace.scrolled_top(&active.id)
        && let Some(doc) = workspace.document(&active.id)
    {
        let height = active.content_height.max(1);
        let max = doc.max_top_line(height);
        if top < max {
            return Some(format!(
                "SCROLLED: {} · {} lines up · Leader [ re-enter · Esc in Scroll preserves position",
                pane_display(snapshot, &active.id),
                max.saturating_sub(top)
            ));
        }
    }
    None
}

/// Builds plain text for a frame without ANSI styling.
pub fn render_plain(
    snapshot: &Snapshot,
    manager: &Manager,
    cols: u16,
    rows: u16,
    connected: bool,
) -> String {
    build_frame(snapshot, manager, cols, rows, connected, ColorMode::Mono)
        .canvas
        .to_plain_trimmed()
}

/// Builds plain text including workspace/help/manager states.
#[allow(clippy::too_many_arguments)]
pub fn render_plain_with_state(
    snapshot: &Snapshot,
    manager: &Manager,
    help: &HelpOverlay,
    workspace: &WorkspaceUi,
    mode: InteractionMode,
    cols: u16,
    rows: u16,
    connected: bool,
) -> String {
    build_frame_with_state(
        snapshot,
        manager,
        help,
        workspace,
        mode,
        cols,
        rows,
        connected,
        ColorMode::Mono,
    )
    .canvas
    .to_plain_trimmed()
}

/// Builds plain text including the help overlay without ANSI styling.
pub fn render_plain_with_help(
    snapshot: &Snapshot,
    manager: &Manager,
    help: &HelpOverlay,
    cols: u16,
    rows: u16,
    connected: bool,
) -> String {
    build_frame_with_help(
        snapshot,
        manager,
        help,
        cols,
        rows,
        connected,
        ColorMode::Mono,
    )
    .canvas
    .to_plain_trimmed()
}

/// Number of help content rows visible at the given terminal dimensions.
pub fn help_visible_rows(cols: u16, rows: u16, ui: &UiConfig) -> usize {
    usize::from(overlay_metrics(cols, rows, ui).content_rows)
}

/// Number of copy-mode content rows visible at the given dimensions.
pub fn copy_visible_rows(cols: u16, rows: u16, ui: &UiConfig) -> usize {
    usize::from(overlay_metrics(cols, rows, ui).content_rows)
}

struct HelpMetrics {
    panel: Rect,
    inner_x: u16,
    inner_y: u16,
    inner_w: u16,
    inner_h: u16,
    show_subtitle: bool,
    show_footer: bool,
    content_rows: u16,
}

fn overlay_metrics(cols: u16, rows: u16, ui: &UiConfig) -> HelpMetrics {
    let cols = cols.max(1);
    let rows = rows.max(1);
    let show_status = status_visible(ui, cols, rows);
    let status_height = if show_status { 1 } else { 0 };
    let content_offset_y = if show_status && ui.status.position == StatusPosition::Top {
        1
    } else {
        0
    };
    let content_height = rows.saturating_sub(status_height);
    let (mut panel, compact) = manager_panel(cols, rows, ui);
    if compact {
        panel = Rect::new(0, content_offset_y, cols, content_height.max(1));
    }
    let border = ui.manager.border;
    let bordered = match border {
        BorderStyle::Hidden => false,
        BorderStyle::Minimal => panel.width > 0 && panel.height > 0 && panel.height >= 3,
        BorderStyle::Rounded | BorderStyle::Square => panel.width >= 2 && panel.height >= 2,
    };
    let (inner_x, inner_y, inner_w, inner_h) = if bordered {
        (
            panel.x.saturating_add(1),
            panel.y.saturating_add(1),
            panel.width.saturating_sub(2),
            panel.height.saturating_sub(2),
        )
    } else if panel.width > 2 && panel.height > 1 {
        (
            panel.x.saturating_add(1),
            panel.y,
            panel.width.saturating_sub(2),
            panel.height,
        )
    } else {
        (panel.x, panel.y, panel.width, panel.height)
    };
    let show_subtitle = inner_h >= 4;
    let show_footer = inner_h >= 3;
    let reserved = 1u16 + u16::from(show_subtitle) + u16::from(show_footer);
    let content_rows = inner_h.saturating_sub(reserved);
    HelpMetrics {
        panel,
        inner_x,
        inner_y,
        inner_w,
        inner_h,
        show_subtitle,
        show_footer,
        content_rows,
    }
}

fn draw_help(
    canvas: &mut Canvas,
    snapshot: &Snapshot,
    help: &HelpOverlay,
    ui: &UiConfig,
    theme: &Theme,
    cols: u16,
    rows: u16,
) {
    let metrics = overlay_metrics(cols, rows, ui);
    let panel = metrics.panel;
    if panel.width == 0 || panel.height == 0 {
        return;
    }
    if ui.manager.backdrop {
        canvas.dim_outside(panel.x, panel.y, panel.width, panel.height);
    }
    let panel_style = Style::new(theme.panel_fg, theme.panel_bg);
    canvas.fill_rect(panel.x, panel.y, panel.width, panel.height, panel_style);
    let _ = draw_manager_border(canvas, panel, ui.manager.border, theme);
    if metrics.inner_w == 0 || metrics.inner_h == 0 {
        return;
    }
    let x = metrics.inner_x;
    let width = metrics.inner_w;
    let right = x.saturating_add(width);
    let mut row = metrics.inner_y;
    let title_style = Style::new(theme.panel_fg, theme.panel_bg).bold();
    let used = canvas.draw_fitted(x, row, width, "LUGTERM HELP", title_style);
    let esc = "ESC";
    let esc_w = text_width(esc) as u16;
    if width > used + esc_w + 1 {
        canvas.draw_fitted(
            x.saturating_add(width.saturating_sub(esc_w)),
            row,
            esc_w,
            esc,
            Style::new(theme.muted, theme.panel_bg),
        );
    }
    row = row.saturating_add(1);
    if metrics.show_subtitle {
        let subtitle = format!(
            "Prefix: {}  ·  Esc to close",
            format_leader(&snapshot.leader)
        );
        canvas.draw_fitted(
            x,
            row,
            width,
            &subtitle,
            Style::new(theme.muted, theme.panel_bg),
        );
        row = row.saturating_add(1);
    }
    let keymap = Keymap::from_ui(ui);
    let entries = help_entries(&snapshot.leader, &keymap);
    let visible = usize::from(metrics.content_rows);
    if visible > 0 {
        let total = entries.len();
        let max_scroll = total.saturating_sub(visible);
        let scroll = help.scroll().min(max_scroll);
        let max_key_width = entries
            .iter()
            .filter_map(|entry| match entry {
                HelpEntry::Shortcut { keys, .. } => Some(text_width(keys)),
                HelpEntry::Section(_) => None,
            })
            .max()
            .unwrap_or(0);
        let width_usize = usize::from(width);
        let key_col = if width_usize < 44 {
            max_key_width.min(width_usize.saturating_sub(10)).max(4)
        } else {
            max_key_width.min(28)
        };
        let key_style = Style::new(theme.primary, theme.panel_bg).bold();
        let desc_style = Style::new(theme.panel_fg, theme.panel_bg);
        let section_style = Style::new(theme.secondary, theme.panel_bg).bold();
        for offset in 0..visible {
            let Some(entry) = entries.get(scroll + offset) else {
                break;
            };
            let line_row = row.saturating_add(u16::try_from(offset).unwrap_or(u16::MAX));
            if line_row >= metrics.inner_y.saturating_add(metrics.inner_h) {
                break;
            }
            canvas.fill_rect(x, line_row, width, 1, panel_style);
            match entry {
                HelpEntry::Section(title) => {
                    canvas.draw_fitted(x, line_row, width, title, section_style);
                }
                HelpEntry::Shortcut { keys, description } => {
                    let key_width = u16::try_from(key_col).unwrap_or(width).min(width);
                    canvas.draw_fitted(x, line_row, key_width, keys, key_style);
                    let gap = if width > key_width + 2 { 2u16 } else { 0 };
                    let desc_x = x.saturating_add(key_width).saturating_add(gap);
                    let desc_width = right.saturating_sub(desc_x);
                    if desc_width > 0 && gap > 0 {
                        canvas.draw_fitted(desc_x, line_row, desc_width, description, desc_style);
                    }
                }
            }
        }
    }
    if metrics.show_footer {
        let footer_row = metrics
            .inner_y
            .saturating_add(metrics.inner_h.saturating_sub(1));
        let hint = if metrics.inner_w < 40 {
            "↑↓ Scroll  Esc Close"
        } else {
            "↑↓ Scroll  PgUp/PgDn  Home/End  Esc Close"
        };
        let hint_style = Style::new(theme.muted, theme.panel_bg);
        let total = entries.len();
        let visible = usize::from(metrics.content_rows).max(1);
        let max_scroll = total.saturating_sub(visible);
        if max_scroll > 0 {
            let scroll = help.scroll().min(max_scroll);
            let end = (scroll + visible).min(total);
            let counter = format!("{}-{}/{}", scroll + 1, end, total);
            let counter_width = text_width(&counter) as u16;
            if metrics.inner_w > counter_width + 2 {
                canvas.draw_fitted(
                    x.saturating_add(metrics.inner_w.saturating_sub(counter_width)),
                    footer_row,
                    counter_width,
                    &counter,
                    hint_style,
                );
                let hint_width = metrics.inner_w.saturating_sub(counter_width + 2);
                canvas.draw_fitted(x, footer_row, hint_width, hint, hint_style);
            } else {
                canvas.draw_fitted(x, footer_row, metrics.inner_w, &counter, hint_style);
            }
        } else {
            canvas.draw_fitted(x, footer_row, metrics.inner_w, hint, hint_style);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_selector_overlay(
    canvas: &mut Canvas,
    snapshot: &Snapshot,
    kind: SelectorKind,
    selected: usize,
    ui: &UiConfig,
    theme: &Theme,
    cols: u16,
    rows: u16,
    _content_rows: u16,
    _content_offset_y: u16,
) {
    let metrics = overlay_metrics(cols, rows, ui);
    let panel = metrics.panel;
    if panel.width == 0 || panel.height == 0 {
        return;
    }
    if ui.manager.backdrop {
        canvas.dim_outside(panel.x, panel.y, panel.width, panel.height);
    }
    let panel_style = Style::new(theme.panel_fg, theme.panel_bg);
    canvas.fill_rect(panel.x, panel.y, panel.width, panel.height, panel_style);
    let _ = draw_manager_border(canvas, panel, ui.manager.border, theme);
    if metrics.inner_w == 0 || metrics.inner_h == 0 {
        return;
    }
    let x = metrics.inner_x;
    let width = metrics.inner_w;
    let title = match kind {
        SelectorKind::Sessions => ui.modes.session_select.clone(),
        SelectorKind::Windows => ui.modes.window_select.clone(),
    };
    let title_style = Style::new(theme.panel_fg, theme.panel_bg).bold();
    let used = canvas.draw_fitted(x, metrics.inner_y, width, &title, title_style);
    let esc = "ESC";
    let esc_w = text_width(esc) as u16;
    if width > used + esc_w + 1 {
        canvas.draw_fitted(
            x.saturating_add(width.saturating_sub(esc_w)),
            metrics.inner_y,
            esc_w,
            esc,
            Style::new(theme.muted, theme.panel_bg),
        );
    }
    let mut row = metrics.inner_y.saturating_add(1);
    if metrics.show_subtitle {
        let subtitle = match kind {
            SelectorKind::Sessions => "Select a session to switch to".to_owned(),
            SelectorKind::Windows => {
                format!("Select a window in {}", snapshot.session)
            }
        };
        canvas.draw_fitted(
            x,
            row,
            width,
            &subtitle,
            Style::new(theme.muted, theme.panel_bg),
        );
        row = row.saturating_add(1);
    }
    let visible = usize::from(metrics.content_rows);
    let count = match kind {
        SelectorKind::Sessions => snapshot.sessions.len(),
        SelectorKind::Windows => snapshot.windows.len(),
    };
    if visible > 0 {
        if count == 0 {
            let message = match kind {
                SelectorKind::Sessions => "No sessions available",
                SelectorKind::Windows => "No windows in this session",
            };
            canvas.draw_fitted(
                x,
                row,
                width,
                message,
                Style::new(theme.muted, theme.panel_bg),
            );
        } else {
            let selected = selected.min(count - 1);
            let top = if selected < visible {
                0
            } else {
                (selected + 1 - visible).min(count.saturating_sub(visible))
            };
            let selected_style = Style::new(theme.selection_fg, theme.selection_bg);
            let normal_style = Style::new(theme.panel_fg, theme.panel_bg);
            let muted_style = Style::new(theme.muted, theme.panel_bg);
            let marker = ui.symbols.selected.as_str();
            let item_style_selected = selected_style;
            for offset in 0..visible {
                let item_index = top + offset;
                if item_index >= count {
                    break;
                }
                let line_row = row.saturating_add(u16::try_from(offset).unwrap_or(u16::MAX));
                if line_row >= metrics.inner_y.saturating_add(metrics.inner_h) {
                    break;
                }
                let is_selected = item_index == selected;
                let base = if is_selected {
                    selected_style
                } else {
                    normal_style
                };
                canvas.fill_rect(x, line_row, width, 1, base);
                let marker_text = if is_selected {
                    format!("{marker} ")
                } else {
                    "  ".to_owned()
                };
                let marker_style = if is_selected {
                    selected_style
                } else {
                    muted_style
                };
                let used = canvas.draw_text(x, line_row, width, &marker_text, marker_style);
                let mut cx = x.saturating_add(used);
                let limit = x.saturating_add(width);
                let mut draw = |text: &str, style: Style, cx: &mut u16| {
                    if *cx >= limit {
                        return;
                    }
                    let drew =
                        canvas.draw_text(*cx, line_row, limit.saturating_sub(*cx), text, style);
                    *cx = cx.saturating_add(drew);
                };
                match kind {
                    SelectorKind::Sessions => {
                        let Some(session) = snapshot.sessions.get(item_index) else {
                            continue;
                        };
                        let current = session.id == snapshot.session_id;
                        let symbol = if current {
                            ui.symbols.active.as_str()
                        } else {
                            ui.symbols.inactive.as_str()
                        };
                        let style = if is_selected {
                            item_style_selected
                        } else if current {
                            Style::new(theme.primary, theme.panel_bg).bold()
                        } else {
                            normal_style
                        };
                        draw(&format!("{symbol} {}", session.name), style, &mut cx);
                        let details_style = if is_selected {
                            selected_style
                        } else {
                            muted_style
                        };
                        let pane_text = if session.windows == 1 {
                            "window"
                        } else {
                            "windows"
                        };
                        let mut details = format!("  {} {pane_text}", session.windows);
                        if session.attached_clients > 0 {
                            details.push_str(&format!(" · {} attached", session.attached_clients));
                        }
                        if let Some(group) = &session.group {
                            details.push_str(&format!(" · {group}"));
                        }
                        draw(&details, details_style, &mut cx);
                    }
                    SelectorKind::Windows => {
                        let Some(window) = snapshot.windows.get(item_index) else {
                            continue;
                        };
                        let symbol = if window.active {
                            ui.symbols.active.as_str()
                        } else {
                            ui.symbols.inactive.as_str()
                        };
                        let style = if is_selected {
                            item_style_selected
                        } else if window.active {
                            Style::new(theme.primary, theme.panel_bg).bold()
                        } else {
                            normal_style
                        };
                        draw(
                            &format!("{symbol} {}: {}", window.index, window.name),
                            style,
                            &mut cx,
                        );
                        let details_style = if is_selected {
                            selected_style
                        } else {
                            muted_style
                        };
                        let pane_label = if window.panes == 1 { "pane" } else { "panes" };
                        let mut details = format!("  {} {pane_label}", window.panes);
                        if window.running > 0 {
                            details.push_str(&format!(" · {} running", window.running));
                        }
                        draw(&details, details_style, &mut cx);
                    }
                }
            }
        }
    }
    if metrics.show_footer {
        let footer_row = metrics
            .inner_y
            .saturating_add(metrics.inner_h.saturating_sub(1));
        let compact = metrics.inner_w < 56;
        let hint = match (kind, compact) {
            (SelectorKind::Sessions, true) => "↑↓ n New r Rename x Close Esc",
            (SelectorKind::Sessions, false) => {
                "↑↓ Select  Enter Switch  n New  r Rename  x Close  Esc Cancel"
            }
            (SelectorKind::Windows, true) => "↑↓ n r x [ ] m Esc",
            (SelectorKind::Windows, false) => {
                "↑↓ Select  Enter Switch  n/r/x  [ ] Reorder  m Move  Esc"
            }
        };
        canvas.draw_fitted(
            x,
            footer_row,
            metrics.inner_w,
            hint,
            Style::new(theme.muted, theme.panel_bg),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_input_bar(
    canvas: &mut Canvas,
    workspace: &WorkspaceUi,
    ui: &UiConfig,
    theme: &Theme,
    cols: u16,
    content_rows: u16,
    content_offset_y: u16,
    cursor: &mut Option<(u16, u16)>,
) -> bool {
    if content_rows == 0 || cols == 0 {
        return false;
    }
    let row = content_offset_y.saturating_add(content_rows.saturating_sub(1));
    let bar_style = Style::new(theme.panel_fg, theme.panel_bg);
    canvas.fill_rect(0, row, cols, 1, bar_style);
    if let Some(prompt) = workspace.prompt() {
        let label = format!("{}: ", prompt.label);
        let label_style = Style::new(theme.mode_prompt, theme.panel_bg).bold();
        let used = canvas.draw_fitted(0, row, cols, &label, label_style);
        let input_x = used.min(cols.saturating_sub(1));
        let available = cols.saturating_sub(input_x);
        let value = prompt.input.value();
        let fitted = fit_text(&value, usize::from(available));
        canvas.draw_text(input_x, row, available, &fitted, bar_style);
        let cursor_col = prompt.input.cursor_column();
        let x = input_x
            .saturating_add(u16::try_from(cursor_col).unwrap_or(u16::MAX))
            .min(cols.saturating_sub(1));
        *cursor = Some((x, row));
        return true;
    }
    if let Some(command) = workspace.command() {
        let label = ":";
        let label_style = Style::new(theme.mode_prompt, theme.panel_bg).bold();
        let used = canvas.draw_fitted(0, row, cols, label, label_style);
        let input_x = used.min(cols.saturating_sub(1));
        let available = cols.saturating_sub(input_x);
        let value = command.input.value();
        let fitted = fit_text(&value, usize::from(available));
        canvas.draw_text(input_x, row, available, &fitted, bar_style);
        if let Some(error) = &command.error {
            let error_x = input_x
                .saturating_add(u16::try_from(text_width(&fitted) + 2).unwrap_or(u16::MAX))
                .min(cols);
            if error_x < cols {
                canvas.draw_fitted(
                    error_x,
                    row,
                    cols.saturating_sub(error_x),
                    error,
                    Style::new(theme.error, theme.panel_bg).bold(),
                );
            }
        }
        let cursor_col = command.input.cursor_column();
        let x = input_x
            .saturating_add(u16::try_from(cursor_col).unwrap_or(u16::MAX))
            .min(cols.saturating_sub(1));
        *cursor = Some((x, row));
        return true;
    }
    if let Some(search) = workspace.search()
        && search.phase == SearchPhase::Query
    {
        let label = match search.direction {
            crate::workspace::SearchDirection::Forward => "/",
            crate::workspace::SearchDirection::Backward => "?",
        };
        let label_style = Style::new(theme.mode_search, theme.panel_bg).bold();
        let used = canvas.draw_fitted(0, row, cols, label, label_style);
        let input_x = used.min(cols.saturating_sub(1));
        let available = cols.saturating_sub(input_x);
        let value = search.input.value();
        let fitted = fit_text(&value, usize::from(available));
        canvas.draw_text(input_x, row, available, &fitted, bar_style);
        let cursor_col = search.input.cursor_column();
        let x = input_x
            .saturating_add(u16::try_from(cursor_col).unwrap_or(u16::MAX))
            .min(cols.saturating_sub(1));
        *cursor = Some((x, row));
        let mut suffix = String::new();
        if search.options.case_sensitive {
            suffix.push_str(" [case]");
        }
        if search.options.whole_word {
            suffix.push_str(" [word]");
        }
        if search.options.wrap {
            suffix.push_str(" [wrap]");
        }
        if let Some(message) = &search.message {
            suffix.push_str(" · ");
            suffix.push_str(message);
        }
        if !suffix.is_empty() {
            let used_width = u16::try_from(text_width(&fitted)).unwrap_or(0);
            let suffix_x = input_x.saturating_add(used_width).saturating_add(3);
            if suffix_x < cols {
                canvas.draw_fitted(
                    suffix_x,
                    row,
                    cols.saturating_sub(suffix_x),
                    &suffix,
                    Style::new(theme.muted, theme.panel_bg),
                );
            }
        }
        return true;
    }
    if let Some(confirm) = workspace.confirm() {
        let text = format!("{}  (y/n)", confirm.message);
        let style = Style::new(theme.mode_confirm, theme.panel_bg).bold();
        canvas.draw_fitted(0, row, cols, &text, style);
        return true;
    }
    let _ = ui;
    false
}

#[allow(clippy::too_many_arguments)]
fn draw_flash(
    canvas: &mut Canvas,
    flash: &FlashMessage,
    ui: &UiConfig,
    theme: &Theme,
    cols: u16,
    content_rows: u16,
    content_offset_y: u16,
    input_bar_visible: bool,
) {
    if content_rows == 0 || cols == 0 || (input_bar_visible && content_rows < 2) {
        return;
    }
    let row = if input_bar_visible || content_rows < 2 {
        content_offset_y.saturating_add(content_rows.saturating_sub(1))
    } else {
        content_offset_y.saturating_add(content_rows.saturating_sub(2))
    };
    let text = format!(" {} ", flash.text);
    let fitted = fit_text(&text, usize::from(cols.saturating_sub(2).max(1)));
    let width = u16::try_from(text_width(&fitted)).unwrap_or(cols);
    let width = width.min(cols);
    let x = cols.saturating_sub(width.saturating_add(1));
    let bg = theme.panel_bg;
    let (fg, attrs) = match flash.kind {
        NoticeKind::Error => (theme.error, ATTR_BOLD),
        NoticeKind::Info => (theme.primary, ATTR_BOLD),
    };
    let style = Style { fg, bg, attrs };
    canvas.fill_rect(x, row, width, 1, Style::new(theme.panel_fg, bg));
    canvas.draw_fitted(x, row, width, &fitted, style);
    let _ = ui;
}

#[allow(clippy::too_many_arguments)]
fn draw_workspace(
    canvas: &mut Canvas,
    snapshot: &Snapshot,
    workspace: &WorkspaceUi,
    ui: &UiConfig,
    theme: &Theme,
    layout: ScreenLayout,
) {
    for pane in &snapshot.panes {
        draw_pane(canvas, pane, workspace, ui, theme, layout);
    }
}

fn draw_pane(
    canvas: &mut Canvas,
    pane: &PaneView,
    workspace: &WorkspaceUi,
    ui: &UiConfig,
    theme: &Theme,
    layout: ScreenLayout,
) {
    let Some(card) = pane_card_rect(pane, layout) else {
        return;
    };
    let base_bg = theme.background;
    canvas.fill_rect(
        card.x,
        card.y,
        card.width,
        card.height,
        Style::new(theme.foreground, base_bg),
    );
    let compact = pane.content_x == pane.x
        && pane.content_y == pane.y
        && pane.content_width == pane.width
        && pane.content_height == pane.height;
    let border_style = ui.pane.border;
    let has_chrome = !compact && border_style != BorderStyle::Hidden;

    if has_chrome {
        draw_pane_chrome(
            canvas,
            pane,
            ui,
            theme,
            card.x,
            card.y,
            card.width,
            card.height,
            border_style,
        );
    }

    if let Some(content) = pane_content_rect(pane, layout) {
        if let Some(doc) = workspace.document(&pane.id)
            && let Some(top) = workspace.scrolled_top(&pane.id)
        {
            draw_document_content(canvas, doc, top, pane, workspace, theme, content);
        } else {
            draw_pane_content(
                canvas,
                pane,
                theme,
                content.x,
                content.y,
                content.width,
                content.height,
            );
        }
    }
}

fn apply_selection_style(base: Style, theme: &Theme) -> Style {
    if theme.color_mode == ColorMode::Mono {
        Style {
            fg: base.fg,
            bg: base.bg,
            attrs: base.attrs | ATTR_REVERSE,
        }
    } else {
        Style {
            fg: theme.selection_fg,
            bg: theme.selection_bg,
            attrs: base.attrs,
        }
    }
}

fn search_match_style(base: Style, theme: &Theme, active: bool) -> Style {
    if theme.color_mode == ColorMode::Mono {
        return Style {
            fg: base.fg,
            bg: base.bg,
            attrs: base.attrs | ATTR_UNDERLINE | if active { ATTR_BOLD | ATTR_REVERSE } else { 0 },
        };
    }
    if active {
        Style {
            fg: base.fg,
            bg: theme.primary,
            attrs: base.attrs | ATTR_BOLD | ATTR_UNDERLINE,
        }
    } else {
        Style {
            fg: base.fg,
            bg: theme.warning,
            attrs: base.attrs | ATTR_UNDERLINE,
        }
    }
}

fn text_cursor_style(theme: &Theme) -> Style {
    if theme.color_mode == ColorMode::Mono {
        return Style {
            fg: UiColor::Default,
            bg: UiColor::Default,
            attrs: ATTR_BOLD | ATTR_UNDERLINE | ATTR_REVERSE,
        };
    }
    Style {
        fg: theme.background,
        bg: theme.primary,
        attrs: ATTR_BOLD | ATTR_UNDERLINE,
    }
}

fn span_contains(span: &RowSpan, line: u64, column: u16, width: u16) -> bool {
    span.line == line && column < span.end && column.saturating_add(width) > span.start
}

#[allow(clippy::too_many_arguments)]
fn draw_document_content(
    canvas: &mut Canvas,
    doc: &PaneDocument,
    top_line: u64,
    pane: &PaneView,
    workspace: &WorkspaceUi,
    theme: &Theme,
    content: Rect,
) {
    canvas.fill_rect(
        content.x,
        content.y,
        content.width,
        content.height,
        Style::new(theme.foreground, theme.background),
    );
    let top_line = doc.clamp_top(top_line, content.height);
    let visual = workspace
        .visual()
        .filter(|state| state.target == pane.id && !state.loading);
    let selection_spans: Vec<RowSpan> = visual
        .and_then(|state| state.selection.as_ref())
        .map(|selection| doc.selection_spans(selection))
        .unwrap_or_default();
    let visual_cursor = visual.map(|state| state.cursor.pos());
    let search = workspace
        .search()
        .filter(|state| state.target == pane.id && !state.loading);
    let mut search_spans: Vec<(RowSpan, bool)> = Vec::new();
    if let Some(search) = search {
        for (index, item) in search.matches.iter().enumerate() {
            let active = search.active_match == Some(index);
            for span in doc.match_spans(item) {
                search_spans.push((span, active));
            }
        }
    }
    let search_cursor = if search.is_some_and(|state| state.phase == SearchPhase::Results) {
        search
            .and_then(|state| state.active_match.and_then(|idx| state.matches.get(idx)))
            .map(|item| item.start)
    } else {
        None
    };
    let x_end = content.x.saturating_add(content.width).min(canvas.width());
    let y_end = content
        .y
        .saturating_add(content.height)
        .min(canvas.height());
    for row_offset in 0..content.height {
        let absolute = top_line.saturating_add(u64::from(row_offset));
        let Some(line) = doc.line(absolute) else {
            break;
        };
        let screen_y = content.y.saturating_add(row_offset);
        if screen_y >= y_end {
            break;
        }
        let mut column = 0u16;
        for parsed in parse_ansi_line(&line.ansi) {
            if content.x.saturating_add(column) >= x_end {
                break;
            }
            let ch = if parsed.ch.is_control() {
                ' '
            } else {
                parsed.ch
            };
            let cell_width = UnicodeWidthChar::width(ch).unwrap_or(0);
            if cell_width == 0 {
                continue;
            }
            let width = u16::try_from(cell_width).unwrap_or(1);
            if column.saturating_add(width) > content.width {
                break;
            }
            let mut style = parsed.style.resolve(theme);
            if selection_spans
                .iter()
                .any(|span| span_contains(span, absolute, column, width))
            {
                style = apply_selection_style(style, theme);
            }
            if let Some(active) = search_spans
                .iter()
                .find(|(span, _)| span_contains(span, absolute, column, width))
                .map(|(_, active)| *active)
            {
                style = search_match_style(style, theme, active);
            }
            let is_visual_cursor =
                visual_cursor.is_some_and(|pos| pos.line == absolute && pos.column == column);
            let is_search_cursor =
                search_cursor.is_some_and(|pos| pos.line == absolute && pos.column == column);
            if is_visual_cursor || is_search_cursor {
                style = text_cursor_style(theme);
            }
            let screen_x = content.x.saturating_add(column);
            canvas.set_cell(screen_x, screen_y, ch, style);
            column = column.saturating_add(width);
        }
        let blank_cursor = [visual_cursor, search_cursor]
            .into_iter()
            .flatten()
            .find(|pos| pos.line == absolute && pos.column >= column);
        if let Some(pos) = blank_cursor
            && pos.column < content.width
        {
            canvas.set_cell(
                content.x.saturating_add(pos.column),
                screen_y,
                ' ',
                text_cursor_style(theme),
            );
        }
    }
}

fn active_text_position(workspace: &WorkspaceUi) -> Option<(&str, crate::text::TextPos)> {
    if let Some(search) = workspace.search() {
        if search.phase != SearchPhase::Results || search.loading {
            return None;
        }
        let item = search.matches.get(search.active_match?)?;
        Some((&search.target, item.start))
    } else if let Some(visual) = workspace.visual() {
        if visual.loading {
            return None;
        }
        Some((&visual.target, visual.cursor.pos()))
    } else {
        None
    }
}

fn active_text_cursor(
    workspace: &WorkspaceUi,
    snapshot: &Snapshot,
    layout: ScreenLayout,
) -> Option<(u16, u16)> {
    let (pane_id, pos) = active_text_position(workspace)?;
    let pane = snapshot.panes.iter().find(|pane| pane.id == pane_id)?;
    let content = pane_content_rect(pane, layout)?;
    let doc = workspace.document(pane_id)?;
    let top = workspace.scrolled_top(pane_id)?;
    let top = doc.clamp_top(top, content.height);
    let row = pos.line.checked_sub(top)?;
    let row_u16 = u16::try_from(row).ok()?;
    if row_u16 >= content.height || pos.column >= content.width {
        return None;
    }
    Some((
        content.x.saturating_add(pos.column),
        content.y.saturating_add(row_u16),
    ))
}

#[allow(clippy::too_many_arguments)]
fn draw_pane_chrome(
    canvas: &mut Canvas,
    pane: &PaneView,
    ui: &UiConfig,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    border_style: BorderStyle,
) {
    let focused = pane.active;
    let border_color = if focused {
        theme.border_focused
    } else {
        theme.border_unfocused
    };
    let mut border_style_ui = Style {
        fg: border_color,
        bg: theme.background,
        attrs: 0,
    };
    if focused {
        border_style_ui = border_style_ui.bold();
    }
    let header_text = if ui.pane.header && border_style != BorderStyle::Hidden {
        pane_header_text(pane, ui, width.saturating_sub(4) as usize)
    } else {
        String::new()
    };
    let header_style = Style {
        fg: if focused { theme.primary } else { theme.muted },
        bg: theme.background,
        attrs: if focused { ATTR_BOLD } else { 0 },
    };

    match border_style {
        BorderStyle::Minimal => {
            if width >= 2 && height >= 1 {
                for dx in 0..width {
                    canvas.set_cell(x.saturating_add(dx), y, '─', border_style_ui.dim());
                }
                if !header_text.is_empty() && width > 4 {
                    let text = format!(" {header_text} ");
                    let max_width = width.saturating_sub(2);
                    canvas.draw_fitted(x.saturating_add(1), y, max_width, &text, header_style);
                }
            }
        }
        BorderStyle::Rounded | BorderStyle::Square => {
            if width < 2 || height < 2 {
                return;
            }
            let (tl, tr, bl, br, horizontal, vertical) = if border_style == BorderStyle::Rounded {
                ('╭', '╮', '╰', '╯', '─', '│')
            } else {
                ('┌', '┐', '└', '┘', '─', '│')
            };
            canvas.set_cell(x, y, tl, border_style_ui);
            canvas.set_cell(x.saturating_add(width - 1), y, tr, border_style_ui);
            canvas.set_cell(x, y.saturating_add(height - 1), bl, border_style_ui);
            canvas.set_cell(
                x.saturating_add(width - 1),
                y.saturating_add(height - 1),
                br,
                border_style_ui,
            );
            for dx in 1..width.saturating_sub(1) {
                canvas.set_cell(x.saturating_add(dx), y, horizontal, border_style_ui);
                canvas.set_cell(
                    x.saturating_add(dx),
                    y.saturating_add(height - 1),
                    horizontal,
                    border_style_ui,
                );
            }
            for dy in 1..height.saturating_sub(1) {
                canvas.set_cell(x, y.saturating_add(dy), vertical, border_style_ui);
                canvas.set_cell(
                    x.saturating_add(width - 1),
                    y.saturating_add(dy),
                    vertical,
                    border_style_ui,
                );
            }
            if !header_text.is_empty() && width > 6 {
                let max_width = width.saturating_sub(4);
                let text = format!(" {header_text} ");
                canvas.draw_fitted(x.saturating_add(2), y, max_width, &text, header_style);
            }
        }
        BorderStyle::Hidden => {}
    }
}

fn draw_pane_content(
    canvas: &mut Canvas,
    pane: &PaneView,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
) {
    canvas.fill_rect(
        x,
        y,
        width,
        height,
        Style::new(theme.foreground, theme.background),
    );
    let x_end = x.saturating_add(width).min(canvas.width());
    let y_end = y.saturating_add(height).min(canvas.height());
    for (row_index, line) in pane.lines.iter().enumerate() {
        let row = y.saturating_add(u16::try_from(row_index).unwrap_or(u16::MAX));
        if row >= y_end {
            break;
        }
        let cells = parse_ansi_line(line);
        let mut cursor_x = x;
        for parsed in cells {
            if cursor_x >= x_end {
                break;
            }
            let ch = if parsed.ch.is_control() {
                ' '
            } else {
                parsed.ch
            };
            let cell_width = UnicodeWidthChar::width(ch).unwrap_or(0);
            if cell_width == 0 {
                continue;
            }
            let cell_width_u16 = u16::try_from(cell_width).unwrap_or(1);
            if cursor_x.saturating_add(cell_width_u16) > x_end {
                break;
            }
            canvas.set_cell(cursor_x, row, ch, parsed.style.resolve(theme));
            cursor_x = cursor_x.saturating_add(cell_width_u16);
        }
    }
}

fn pane_cursor(pane: &PaneView, offset_y: u16, cols: u16, content_rows: u16) -> Option<(u16, u16)> {
    if pane.content_width == 0 || pane.content_height == 0 {
        return None;
    }
    let max_x = pane
        .content_x
        .saturating_add(pane.content_width.saturating_sub(1));
    let max_y = pane
        .content_y
        .saturating_add(pane.content_height.saturating_sub(1));
    let x = pane.content_x.saturating_add(pane.cursor_x).min(max_x);
    let y = pane
        .content_y
        .saturating_add(pane.cursor_y)
        .min(max_y)
        .saturating_add(offset_y);
    if x >= cols || y >= content_rows {
        return None;
    }
    Some((x, y))
}

/// Composes the pane header with responsive field priority, clipped to width.
pub fn pane_header_text(pane: &PaneView, ui: &UiConfig, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let symbols = &ui.symbols;
    let focus_symbol = if pane.active {
        &symbols.focused
    } else {
        &symbols.unfocused
    };
    if width <= text_width(focus_symbol) {
        return fit_text(focus_symbol, width);
    }
    let separator = symbols.header_separator.as_str();

    let field_value = |field: HeaderField| -> Option<String> {
        match field {
            HeaderField::Index => Some(pane.index.to_string()),
            HeaderField::Title => Some(if pane.title.trim().is_empty() {
                "shell".to_owned()
            } else {
                pane.title.clone()
            }),
            HeaderField::Process => {
                if !ui.activity.enabled {
                    return None;
                }
                pane.activity.foreground.clone().or_else(|| {
                    if pane.activity.state == ActivityState::Idle {
                        None
                    } else {
                        pane.activity.process.clone()
                    }
                })
            }
            HeaderField::State => {
                if !ui.activity.enabled {
                    return None;
                }
                Some(pane.activity.state.label().to_owned())
            }
            HeaderField::Agent => {
                if !ui.activity.enabled {
                    return None;
                }
                pane.activity.agent.clone()
            }
            HeaderField::Cwd => pane.cwd.clone(),
            HeaderField::Marked => pane.marked.then(|| symbols.marked.clone()),
        }
    };

    let fields = &ui.pane.header_fields;
    let compose = |order: &[HeaderField], allow_process_fit: bool| -> String {
        let mut out = focus_symbol.clone();
        for field in order {
            if *field == HeaderField::Marked && pane.marked {
                // Marked badge is appended below unless already a field.
            }
            let Some(value) = field_value(*field) else {
                continue;
            };
            if value.is_empty() {
                continue;
            }
            let joiner = if out == *focus_symbol { " " } else { separator };
            let remaining = width.saturating_sub(text_width(&out));
            let joiner_width = text_width(joiner);
            let value_width = text_width(&value);
            if joiner_width + value_width <= remaining {
                out.push_str(joiner);
                out.push_str(&value);
            } else if allow_process_fit
                && matches!(
                    field,
                    HeaderField::Title | HeaderField::Process | HeaderField::Cwd
                )
            {
                let min_width = if *field == HeaderField::Title { 1 } else { 3 };
                if remaining > joiner_width + min_width {
                    let budget = remaining.saturating_sub(joiner_width);
                    let fitted = fit_text(&value, budget);
                    if !fitted.is_empty() {
                        out.push_str(joiner);
                        out.push_str(&fitted);
                    }
                }
            }
        }
        out
    };

    let values: Vec<String> = fields
        .iter()
        .filter_map(|field| field_value(*field))
        .filter(|value| !value.is_empty())
        .collect();
    let desired = if values.is_empty() {
        focus_symbol.clone()
    } else {
        format!("{focus_symbol} {}", values.join(separator))
    };
    let mut out = if text_width(&desired) <= width {
        desired
    } else if fields.contains(&HeaderField::Title) {
        let mut priority = vec![HeaderField::Title];
        for field in fields {
            if *field != HeaderField::Title {
                priority.push(*field);
            }
        }
        compose(&priority, true)
    } else {
        compose(fields, true)
    };
    if text_width(&out) > width {
        out = fit_text(&out, width);
    }

    if pane.marked && !out.contains(&symbols.marked) {
        let badge = symbols.marked.as_str();
        let joiner = if out == *focus_symbol { " " } else { separator };
        let needed = text_width(joiner) + text_width(badge);
        if text_width(&out) + needed <= width {
            out.push_str(joiner);
            out.push_str(badge);
        }
    }
    if pane.zoomed && !out.contains(&symbols.zoomed) {
        let badge = symbols.zoomed.as_str();
        let joiner = if out == *focus_symbol { " " } else { separator };
        let needed = text_width(joiner) + text_width(badge);
        if text_width(&out) + needed <= width {
            out.push_str(joiner);
            out.push_str(badge);
        }
    }
    fit_text(&out, width)
}

#[derive(Debug, Clone)]
struct Span {
    text: String,
    style: Style,
}

fn span(text: impl Into<String>, style: Style) -> Span {
    Span {
        text: text.into(),
        style,
    }
}

fn spans_width(spans: &[Span]) -> usize {
    spans.iter().map(|item| text_width(&item.text)).sum()
}

#[derive(Clone)]
struct StatusGroup {
    component: StatusComponent,
    spans: Vec<Span>,
    flexible: bool,
}

fn status_separator(separator: &str) -> String {
    let trimmed = separator.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!(" {trimmed} ")
    }
}

fn section_width(groups: &[StatusGroup], flex_width: usize, sep_width: usize) -> usize {
    if groups.is_empty() {
        return 0;
    }
    let content: usize = groups
        .iter()
        .map(|group| {
            if group.flexible {
                flex_width
            } else {
                spans_width(&group.spans)
            }
        })
        .sum();
    content + sep_width * groups.len().saturating_sub(1)
}

fn line_width(
    left: &[StatusGroup],
    center: &[StatusGroup],
    right: &[StatusGroup],
    flex_width: usize,
    sep_width: usize,
) -> usize {
    let left_w = section_width(left, flex_width, sep_width);
    let center_w = section_width(center, flex_width, sep_width);
    let right_w = section_width(right, flex_width, sep_width);
    let mut total = left_w.saturating_add(right_w);
    if left_w > 0 && right_w > 0 {
        total = total.saturating_add(1);
    }
    if center_w > 0 {
        total = total.saturating_add(center_w);
        if left_w > 0 {
            total = total.saturating_add(1);
        }
        if right_w > 0 {
            total = total.saturating_add(1);
        }
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn build_status_groups(
    components: &[StatusComponent],
    snapshot: &Snapshot,
    ui: &UiConfig,
    theme: &Theme,
    mode: InteractionMode,
    connected: bool,
    bg: UiColor,
) -> Vec<StatusGroup> {
    let fg = Style::new(theme.status_fg, bg);
    let muted = Style::new(theme.muted, bg);
    let mut groups = Vec::new();
    for &component in components {
        if component == StatusComponent::WindowList {
            let full = window_list_spans(snapshot, ui, theme, bg, fg, muted, usize::MAX);
            if !full.is_empty() {
                groups.push(StatusGroup {
                    component,
                    spans: full,
                    flexible: true,
                });
            }
        } else {
            let spans = build_status_component(component, snapshot, ui, theme, mode, connected, bg);
            if !spans.is_empty() {
                groups.push(StatusGroup {
                    component,
                    spans,
                    flexible: false,
                });
            }
        }
    }
    groups
}

#[allow(clippy::too_many_arguments)]
fn render_status_section(
    groups: &[StatusGroup],
    flex_width: usize,
    snapshot: &Snapshot,
    ui: &UiConfig,
    theme: &Theme,
    bg: UiColor,
    separator: &str,
    separator_style: Style,
) -> Vec<Span> {
    let fg = Style::new(theme.status_fg, bg);
    let muted = Style::new(theme.muted, bg);
    let mut out: Vec<Span> = Vec::new();
    for group in groups {
        let spans = if group.flexible {
            window_list_spans(snapshot, ui, theme, bg, fg, muted, flex_width)
        } else {
            group.spans.clone()
        };
        if spans.is_empty() {
            continue;
        }
        if !out.is_empty() && !separator.is_empty() {
            out.push(span(separator.to_owned(), separator_style));
        }
        out.extend(spans);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_status_bar(
    canvas: &mut Canvas,
    snapshot: &Snapshot,
    ui: &UiConfig,
    theme: &Theme,
    mode: InteractionMode,
    connected: bool,
    row: u16,
) {
    let width = canvas.width();
    if row >= canvas.height() || width == 0 {
        return;
    }
    let base_bg = theme.status_bg;
    let base_fg = theme.status_fg;
    canvas.fill_rect(0, row, width, 1, Style::new(base_fg, base_bg));
    let separator_style = Style::new(theme.muted, base_bg);
    let status = &ui.status;
    let mut left = build_status_groups(&status.left, snapshot, ui, theme, mode, connected, base_bg);
    let mut center = build_status_groups(
        &status.center,
        snapshot,
        ui,
        theme,
        mode,
        connected,
        base_bg,
    );
    let mut right =
        build_status_groups(&status.right, snapshot, ui, theme, mode, connected, base_bg);
    let separator = status_separator(&status.separator);
    let sep_width = text_width(&separator);
    let flex_count = left
        .iter()
        .chain(center.iter())
        .chain(right.iter())
        .filter(|group| group.flexible)
        .count();
    let full_flex_width = left
        .iter()
        .chain(center.iter())
        .chain(right.iter())
        .filter(|group| group.flexible)
        .map(|group| spans_width(&group.spans))
        .max()
        .unwrap_or(0);
    // Reserve a fair share of the bar for window tabs (up to half the width
    // plus their full natural size when everything fits). This makes lower
    // priority right-hand badges disappear before tab names become useless.
    let fair_flex_width = (usize::from(width) / 2).max(3).min(full_flex_width);
    loop {
        if line_width(&left, &center, &right, fair_flex_width, sep_width) <= usize::from(width) {
            break;
        }
        if let Some(index) = right.iter().rposition(|group| !group.flexible) {
            right.remove(index);
            continue;
        }
        if let Some(index) = center.iter().rposition(|group| !group.flexible) {
            center.remove(index);
            continue;
        }
        if let Some(index) = left
            .iter()
            .rposition(|group| !group.flexible && group.component != StatusComponent::Mode)
        {
            left.remove(index);
            continue;
        }
        break;
    }
    let fixed_required = line_width(&left, &center, &right, 0, sep_width);
    let available = usize::from(width).saturating_sub(fixed_required);
    let flex_width = available
        .checked_div(flex_count)
        .map_or(0, |budget| budget.min(full_flex_width));
    let left_spans = render_status_section(
        &left,
        flex_width,
        snapshot,
        ui,
        theme,
        base_bg,
        &separator,
        separator_style,
    );
    let right_spans = render_status_section(
        &right,
        flex_width,
        snapshot,
        ui,
        theme,
        base_bg,
        &separator,
        separator_style,
    );
    let center_spans = render_status_section(
        &center,
        flex_width,
        snapshot,
        ui,
        theme,
        base_bg,
        &separator,
        separator_style,
    );
    let left_w = spans_width(&left_spans);
    let right_w = spans_width(&right_spans);
    let center_w = spans_width(&center_spans);
    let left_clipped: Vec<Span> = if left_w > usize::from(width) {
        truncate_spans(&left_spans, usize::from(width))
    } else {
        left_spans
    };

    let x = draw_spans(canvas, 0, row, width, &left_clipped);
    let right_x = width.saturating_sub(u16::try_from(right_w).unwrap_or(u16::MAX));
    if !right_spans.is_empty() && right_x >= x {
        draw_spans(canvas, right_x, row, width, &right_spans);
    }
    if !center_spans.is_empty() {
        let gap_start = if left_clipped.is_empty() {
            0u16
        } else {
            x.saturating_add(1)
        };
        let gap_end = if right_spans.is_empty() {
            width
        } else {
            right_x.saturating_sub(1)
        };
        if gap_end > gap_start
            && center_w <= usize::from(gap_end.saturating_sub(gap_start))
            && let Ok(center_x) = u16::try_from(
                usize::from(gap_start)
                    + center_offset(usize::from(gap_end.saturating_sub(gap_start)), center_w),
            )
        {
            draw_spans(canvas, center_x, row, width, &center_spans);
        }
    }
}

fn truncate_spans(spans: &[Span], max_width: usize) -> Vec<Span> {
    if spans.is_empty() || max_width == 0 {
        return Vec::new();
    }
    let text: String = spans.iter().map(|item| item.text.as_str()).collect();
    if text_width(&text) <= max_width {
        return spans.to_vec();
    }
    let style = spans[0].style;
    vec![span(fit_text(&text, max_width), style)]
}

fn draw_spans(canvas: &mut Canvas, mut x: u16, y: u16, clip_width: u16, spans: &[Span]) -> u16 {
    let limit = clip_width.min(canvas.width());
    for item in spans {
        if x >= limit {
            break;
        }
        let used = canvas.draw_text(x, y, limit.saturating_sub(x), &item.text, item.style);
        x = x.saturating_add(used);
    }
    x
}

#[allow(clippy::too_many_arguments)]
fn build_status_component(
    component: StatusComponent,
    snapshot: &Snapshot,
    ui: &UiConfig,
    theme: &Theme,
    mode: InteractionMode,
    connected: bool,
    bg: UiColor,
) -> Vec<Span> {
    let fg = Style::new(theme.status_fg, bg);
    match component {
        StatusComponent::Mode => {
            let (label, color) = mode_label(ui, theme, mode);
            vec![style_span(label, Style::new(color, bg).bold())]
        }
        StatusComponent::Session => vec![span(snapshot.session.clone(), fg.bold())],
        StatusComponent::Window => {
            if let Some(name) = &snapshot.active_window {
                let index = snapshot.active_window_index.unwrap_or(1);
                vec![span(format!("{index}:{name}"), fg)]
            } else {
                Vec::new()
            }
        }
        // Window lists are built by the status layout solver, which treats
        // them as flexible groups with a width budget.
        StatusComponent::WindowList => Vec::new(),
        StatusComponent::Pane => {
            let active = snapshot
                .active_pane
                .as_deref()
                .and_then(|id| snapshot.panes.iter().find(|pane| pane.id == id))
                .or_else(|| snapshot.panes.iter().find(|pane| pane.active));
            active
                .map(|pane| vec![span(format!("{}:{}", pane.index, pane.title), fg)])
                .unwrap_or_default()
        }
        StatusComponent::PaneCount => {
            let count = snapshot.panes.len();
            let label = if count == 1 {
                &ui.status.labels.pane
            } else {
                &ui.status.labels.panes
            };
            vec![span(format!("{count} {label}"), fg)]
        }
        StatusComponent::Activity => {
            let running = snapshot
                .panes
                .iter()
                .filter(|pane| pane.activity.state == ActivityState::Running)
                .count();
            let errors = snapshot
                .panes
                .iter()
                .filter(|pane| pane.activity.state == ActivityState::Error)
                .count();
            let waiting = snapshot
                .panes
                .iter()
                .filter(|pane| pane.activity.state == ActivityState::Waiting)
                .count();
            if running > 0 {
                vec![span(
                    format!("{running} {}", ui.status.labels.running),
                    Style::new(theme.running, bg).bold(),
                )]
            } else if errors > 0 {
                vec![span(
                    format!("{errors} {}", ui.status.labels.error),
                    Style::new(theme.error, bg).bold(),
                )]
            } else if waiting > 0 {
                vec![span(
                    format!("{waiting} {}", ui.status.labels.waiting),
                    Style::new(theme.waiting, bg).bold(),
                )]
            } else {
                Vec::new()
            }
        }
        StatusComponent::Connection => {
            if connected {
                vec![span(
                    ui.status.labels.connected.clone(),
                    Style::new(theme.running, bg),
                )]
            } else {
                vec![span(
                    ui.status.labels.disconnected.clone(),
                    Style::new(theme.error, bg),
                )]
            }
        }
        StatusComponent::Leader => {
            vec![span(format!("leader {}", snapshot.leader), fg)]
        }
    }
}

fn window_label(
    window: &WindowSummary,
    ui: &UiConfig,
    compact: bool,
    inactive_cap: Option<usize>,
    active_budget: Option<usize>,
    active: bool,
) -> String {
    let marker = if window.running > 0 {
        ui.status.labels.window_running.as_str()
    } else {
        ""
    };
    let base = if compact {
        window.index.to_string()
    } else {
        format!("{}:{}", window.index, window.name)
    };
    if active {
        let inner = format!("{base}{marker}");
        let full = format!("[{inner}]");
        let budget = active_budget.unwrap_or(usize::MAX);
        if text_width(&full) <= budget {
            return full;
        }
        // If the running marker is the only thing that does not fit, keep the
        // complete active window name rather than truncating it.
        let without_marker = format!("[{base}]");
        if !compact && text_width(&without_marker) <= budget {
            return without_marker;
        }
        if compact || budget < 3 {
            return fit_text(&base, budget);
        }
        return format!("[{}]", fit_text(&base, budget - 2));
    }
    let inner = format!("{base}{marker}");
    match inactive_cap {
        Some(cap) => {
            let marker_w = text_width(marker);
            if marker_w == 0 || cap <= marker_w {
                fit_text(&inner, cap)
            } else {
                format!("{}{marker}", fit_text(&base, cap - marker_w))
            }
        }
        None => inner,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_window_list_subset(
    snapshot: &Snapshot,
    start: usize,
    end: usize,
    active_pos: usize,
    compact: bool,
    inactive_cap: Option<usize>,
    active_budget: Option<usize>,
    active_style: Style,
    fg: Style,
    muted: Style,
    running_style: Style,
) -> Vec<Span> {
    let windows = &snapshot.windows;
    let hidden_before = start;
    let hidden_after = windows.len().saturating_sub(end);
    let mut spans = Vec::new();
    if hidden_before > 0 {
        spans.push(span(format!("+{hidden_before}"), muted));
    }
    for index in start..end {
        let Some(window) = windows.get(index) else {
            continue;
        };
        if !spans.is_empty() {
            spans.push(span(" ", fg));
        }
        let active = index == active_pos;
        let label = window_label(
            window,
            snapshot.ui.as_ref(),
            compact,
            inactive_cap,
            if active { active_budget } else { None },
            active,
        );
        if active {
            spans.push(span(label, active_style));
        } else {
            let marker = if window.running > 0 {
                snapshot.ui.status.labels.window_running.as_str()
            } else {
                ""
            };
            if !marker.is_empty()
                && let Some(base) = label.strip_suffix(marker)
            {
                if !base.is_empty() {
                    spans.push(span(base.to_owned(), fg));
                }
                spans.push(span(marker.to_owned(), running_style));
            } else {
                spans.push(span(label, fg));
            }
        }
    }
    if hidden_after > 0 {
        spans.push(span(" ", fg));
        spans.push(span(format!("+{hidden_after}"), muted));
    }
    spans
}

#[allow(clippy::too_many_arguments)]
fn window_list_spans(
    snapshot: &Snapshot,
    ui: &UiConfig,
    theme: &Theme,
    bg: UiColor,
    fg: Style,
    muted: Style,
    max_width: usize,
) -> Vec<Span> {
    let windows = &snapshot.windows;
    if windows.is_empty() || max_width == 0 {
        return Vec::new();
    }
    let limit = ui.status.max_windows.max(1).min(windows.len());
    let active_pos = windows.iter().position(|window| window.active).unwrap_or(0);
    let (mut start, mut end) = if windows.len() <= limit || active_pos < limit {
        (0, limit.min(windows.len()))
    } else if active_pos + limit / 2 >= windows.len() {
        (windows.len() - limit, windows.len())
    } else {
        (active_pos - limit / 2, active_pos - limit / 2 + limit)
    };
    let compact = ui.status.compact;
    let active_style = Style::new(theme.primary, bg).bold();
    let running_style = Style::new(theme.running, bg).bold();
    let render =
        |start: usize, end: usize, inactive_cap: Option<usize>, active_budget: Option<usize>| {
            build_window_list_subset(
                snapshot,
                start,
                end,
                active_pos,
                compact,
                inactive_cap,
                active_budget,
                active_style,
                fg,
                muted,
                running_style,
            )
        };
    loop {
        let spans = render(start, end, None, None);
        if spans_width(&spans) <= max_width {
            return spans;
        }
        if !compact {
            for cap in [12, 8, 6, 4] {
                let spans = render(start, end, Some(cap), None);
                if spans_width(&spans) <= max_width {
                    return spans;
                }
            }
        }
        if end.saturating_sub(start) <= 1 {
            break;
        }
        let left_count = active_pos.saturating_sub(start);
        let right_count = (end.saturating_sub(1)).saturating_sub(active_pos);
        if left_count >= right_count && left_count > 0 {
            start = start.saturating_add(1);
        } else if right_count > 0 {
            end = end.saturating_sub(1);
        } else {
            break;
        }
    }
    // Only the active tab remains; truncate its name to the available budget.
    let spans = render(active_pos, active_pos + 1, None, Some(max_width));
    if spans_width(&spans) <= max_width {
        return spans;
    }
    // Even hidden-count markers do not fit; keep the active tab alone.
    let active = &windows[active_pos];
    let label = window_label(active, ui, compact, None, Some(max_width), true);
    if label.is_empty() {
        Vec::new()
    } else {
        vec![span(label, active_style)]
    }
}

fn style_span(text: impl Into<String>, style: Style) -> Span {
    span(text, style)
}

fn mode_label(ui: &UiConfig, theme: &Theme, mode: InteractionMode) -> (String, UiColor) {
    match mode {
        InteractionMode::Normal => (ui.modes.normal.clone(), theme.mode_normal),
        InteractionMode::Leader => (ui.modes.leader.clone(), theme.warning),
        InteractionMode::Scroll => (ui.modes.scroll.clone(), theme.primary),
        InteractionMode::Visual => (ui.modes.visual.clone(), theme.secondary),
        InteractionMode::Search => (ui.modes.search.clone(), theme.mode_search),
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_manager(
    canvas: &mut Canvas,
    manager: &Manager,
    ui: &UiConfig,
    theme: &Theme,
    cols: u16,
    rows: u16,
    content_rows: u16,
    content_offset_y: u16,
    cursor: &mut Option<(u16, u16)>,
) {
    let (mut panel, compact) = manager_panel(cols, rows, ui);
    if compact {
        panel = Rect::new(0, content_offset_y, cols.max(1), content_rows.max(1));
    }
    if panel.width == 0 || panel.height == 0 {
        return;
    }
    if ui.manager.backdrop {
        canvas.dim_outside(panel.x, panel.y, panel.width, panel.height);
    }
    let panel_style = Style::new(theme.panel_fg, theme.panel_bg);
    canvas.fill_rect(panel.x, panel.y, panel.width, panel.height, panel_style);
    let border_style = ui.manager.border;
    let bordered = draw_manager_border(canvas, panel, border_style, theme);
    let (inner_x, inner_y, inner_w, inner_h) = if bordered {
        (
            panel.x.saturating_add(1),
            panel.y.saturating_add(1),
            panel.width.saturating_sub(2),
            panel.height.saturating_sub(2),
        )
    } else if panel.width > 2 && panel.height > 1 {
        (
            panel.x.saturating_add(1),
            panel.y,
            panel.width.saturating_sub(2),
            panel.height,
        )
    } else {
        (panel.x, panel.y, panel.width, panel.height)
    };
    if inner_w == 0 || inner_h == 0 {
        return;
    }

    if inner_h < 2 || inner_w < 12 {
        draw_manager_fallback(
            canvas, manager, ui, theme, inner_x, inner_y, inner_w, inner_h, cursor,
        );
        return;
    }

    let compact = compact || inner_w < 44 || inner_h < 12;
    let mut show_subtitle = !compact && inner_h >= 14;
    let mut show_footer = inner_h >= 5;
    let mut show_notice = manager.notice().is_some() && inner_h >= 7;
    let tabs_present = inner_h >= 3;
    let input_present = inner_h >= 4;

    let mut lead_rows =
        usize::from(show_subtitle) + 1 + usize::from(tabs_present) + usize::from(input_present);
    let mut bottom_rows = usize::from(show_footer) + usize::from(show_notice);
    while inner_h as usize <= lead_rows + bottom_rows && inner_h as usize > 1 {
        if show_notice {
            show_notice = false;
        } else if show_footer {
            show_footer = false;
        } else if show_subtitle {
            show_subtitle = false;
        } else {
            break;
        }
        lead_rows =
            usize::from(show_subtitle) + 1 + usize::from(tabs_present) + usize::from(input_present);
        bottom_rows = usize::from(show_footer) + usize::from(show_notice);
    }

    let mut row = inner_y;
    let right_edge = inner_x.saturating_add(inner_w);

    // Header row.
    draw_manager_header(canvas, manager, ui, theme, inner_x, row, inner_w, compact);
    row = row.saturating_add(1);

    if show_subtitle {
        canvas.draw_fitted(
            inner_x,
            row,
            inner_w,
            "Manage your workspace",
            Style::new(theme.muted, theme.panel_bg),
        );
        row = row.saturating_add(1);
    }

    if tabs_present {
        draw_manager_tabs(canvas, manager, ui, theme, inner_x, row, inner_w, compact);
        row = row.saturating_add(1);
    }

    if input_present {
        draw_manager_input_row(canvas, manager, ui, theme, inner_x, row, inner_w, cursor);
        row = row.saturating_add(1);
    }

    let list_top = row;
    let list_height =
        inner_h.saturating_sub(u16::try_from(lead_rows + bottom_rows).unwrap_or(u16::MAX));
    if list_height > 0 {
        draw_manager_list(
            canvas,
            manager,
            ui,
            theme,
            inner_x,
            list_top,
            inner_w,
            list_height,
            compact,
        );
    }

    let mut bottom_y = list_top.saturating_add(list_height);
    if show_notice && let Some(notice) = manager.notice() {
        let style = match notice.kind {
            NoticeKind::Error => Style::new(theme.error, theme.panel_bg).bold(),
            NoticeKind::Info => Style::new(theme.primary, theme.panel_bg),
        };
        let prefix = match notice.kind {
            NoticeKind::Error => "Error: ",
            NoticeKind::Info => "",
        };
        canvas.draw_fitted(
            inner_x,
            bottom_y,
            inner_w,
            &format!("{prefix}{}", notice.text),
            style,
        );
        bottom_y = bottom_y.saturating_add(1);
    }
    if show_footer {
        let hint = footer_hint(manager, compact);
        canvas.draw_fitted(
            inner_x,
            bottom_y,
            inner_w,
            &hint,
            Style::new(theme.muted, theme.panel_bg),
        );
    }
    let _ = right_edge;
}

fn draw_manager_border(
    canvas: &mut Canvas,
    panel: Rect,
    border: BorderStyle,
    theme: &Theme,
) -> bool {
    let style = Style::new(theme.panel_border, theme.panel_bg);
    if panel.width == 0 || panel.height == 0 {
        return false;
    }
    match border {
        BorderStyle::Hidden => false,
        BorderStyle::Minimal => {
            for dx in 0..panel.width {
                canvas.set_cell(panel.x.saturating_add(dx), panel.y, '─', style);
            }
            panel.height >= 3
        }
        BorderStyle::Rounded | BorderStyle::Square => {
            if panel.width < 2 || panel.height < 2 {
                return false;
            }
            let (tl, tr, bl, br, h, v) = if border == BorderStyle::Rounded {
                ('╭', '╮', '╰', '╯', '─', '│')
            } else {
                ('┌', '┐', '└', '┘', '─', '│')
            };
            canvas.set_cell(panel.x, panel.y, tl, style);
            canvas.set_cell(panel.x.saturating_add(panel.width - 1), panel.y, tr, style);
            canvas.set_cell(panel.x, panel.y.saturating_add(panel.height - 1), bl, style);
            canvas.set_cell(
                panel.x.saturating_add(panel.width - 1),
                panel.y.saturating_add(panel.height - 1),
                br,
                style,
            );
            for dx in 1..panel.width.saturating_sub(1) {
                canvas.set_cell(panel.x.saturating_add(dx), panel.y, h, style);
                canvas.set_cell(
                    panel.x.saturating_add(dx),
                    panel.y.saturating_add(panel.height - 1),
                    h,
                    style,
                );
            }
            for dy in 1..panel.height.saturating_sub(1) {
                canvas.set_cell(panel.x, panel.y.saturating_add(dy), v, style);
                canvas.set_cell(
                    panel.x.saturating_add(panel.width - 1),
                    panel.y.saturating_add(dy),
                    v,
                    style,
                );
            }
            true
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_manager_header(
    canvas: &mut Canvas,
    manager: &Manager,
    ui: &UiConfig,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    compact: bool,
) {
    let _ = (manager, compact);
    let title = "LUGTERM MANAGER";
    let title_style = Style::new(theme.panel_fg, theme.panel_bg).bold();
    let used = canvas.draw_fitted(x, y, width, title, title_style);
    let esc = "ESC";
    let esc_w = text_width(esc) as u16;
    if width > used + esc_w + 1 {
        canvas.draw_fitted(
            x.saturating_add(width.saturating_sub(esc_w)),
            y,
            esc_w,
            esc,
            Style::new(theme.muted, theme.panel_bg),
        );
    }
    let _ = ui;
}

#[allow(clippy::too_many_arguments)]
fn draw_manager_tabs(
    canvas: &mut Canvas,
    manager: &Manager,
    _ui: &UiConfig,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    compact: bool,
) {
    let active_style = Style::new(theme.primary, theme.panel_bg).bold();
    let inactive_style = Style::new(theme.muted, theme.panel_bg);
    let gap = if compact { " " } else { "  " };
    let mut cursor_x = x;
    for (index, section) in ManagerSection::ALL.iter().enumerate() {
        if cursor_x >= x.saturating_add(width) {
            break;
        }
        let active = manager.section() == *section;
        let label = if active {
            format!("[{}]", section.title())
        } else {
            section.title().to_owned()
        };
        let style = if active { active_style } else { inactive_style };
        let used = canvas.draw_text(
            cursor_x,
            y,
            x.saturating_add(width).saturating_sub(cursor_x),
            &label,
            style,
        );
        cursor_x = cursor_x.saturating_add(used);
        if index + 1 < ManagerSection::ALL.len() && cursor_x < x.saturating_add(width) {
            let extra = canvas.draw_text(
                cursor_x,
                y,
                x.saturating_add(width).saturating_sub(cursor_x),
                gap,
                style,
            );
            cursor_x = cursor_x.saturating_add(extra);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_manager_input_row(
    canvas: &mut Canvas,
    manager: &Manager,
    ui: &UiConfig,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    cursor: &mut Option<(u16, u16)>,
) {
    let right = x.saturating_add(width);
    if let Some(prompt) = manager.prompt() {
        let label_style = Style::new(theme.mode_prompt, theme.panel_bg).bold();
        let label = format!("{}: ", prompt.label);
        let used = canvas.draw_fitted(x, y, width, &label, label_style);
        let input_x = x.saturating_add(used);
        let available = right.saturating_sub(input_x);
        if available > 0 {
            let value = prompt.input.value();
            let fitted = fit_text(&value, usize::from(available));
            canvas.draw_text(
                input_x,
                y,
                available,
                &fitted,
                Style::new(theme.panel_fg, theme.panel_bg),
            );
            let col = prompt.input.cursor_column();
            let max_col = usize::from(available.saturating_sub(1));
            let cx = usize::from(input_x) + col.min(max_col);
            if let Ok(cx) = u16::try_from(cx) {
                *cursor = Some((cx.min(right.saturating_sub(1)), y));
            }
        }
        return;
    }
    if manager.confirm().is_some() {
        if let Some(confirm) = manager.confirm() {
            let style = Style::new(theme.mode_confirm, theme.panel_bg).bold();
            canvas.draw_fitted(x, y, width, &confirm.message, style);
        }
        return;
    }
    if manager.search_active() {
        let label_style = Style::new(theme.mode_search, theme.panel_bg).bold();
        let label = "Search: ";
        let used = canvas.draw_fitted(x, y, width, label, label_style);
        let input_x = x.saturating_add(used);
        let available = right.saturating_sub(input_x);
        if available > 0 {
            let query = manager.query();
            let fitted = fit_text(query, usize::from(available));
            canvas.draw_text(
                input_x,
                y,
                available,
                &fitted,
                Style::new(theme.panel_fg, theme.panel_bg),
            );
            let col = text_width(query);
            let max_col = usize::from(available.saturating_sub(1));
            let cx = usize::from(input_x) + col.min(max_col);
            if let Ok(cx) = u16::try_from(cx) {
                *cursor = Some((cx.min(right.saturating_sub(1)), y));
            }
        }
    } else if !manager.query().is_empty() {
        let text = format!("Search: {}  (Esc clear)", manager.query());
        canvas.draw_fitted(
            x,
            y,
            width,
            &text,
            Style::new(theme.panel_fg, theme.panel_bg),
        );
    } else {
        canvas.draw_fitted(
            x,
            y,
            width,
            "Search… (/ to filter)",
            Style::new(theme.muted, theme.panel_bg).dim(),
        );
    }
    let _ = ui;
}

#[allow(clippy::too_many_arguments)]
fn draw_manager_list(
    canvas: &mut Canvas,
    manager: &Manager,
    ui: &UiConfig,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    compact: bool,
) {
    let section = manager.section();
    let count = manager.filtered_count(section);
    if count == 0 {
        let message = empty_message(manager, section);
        let style = Style::new(theme.muted, theme.panel_bg).dim();
        canvas.draw_fitted(x, y, width, &message, style);
        return;
    }
    let selected = manager.selected_index(section).min(count - 1);
    let height_usize = usize::from(height);
    let start = if selected >= height_usize {
        selected + 1 - height_usize
    } else {
        0
    };
    let selected_style = Style::new(theme.selection_fg, theme.selection_bg);
    let normal_style = Style::new(theme.panel_fg, theme.panel_bg);
    let muted_style = Style::new(theme.muted, theme.panel_bg);
    let marker = ui.symbols.selected.as_str();
    let row_full_width = width;
    let scroll_gutter = if count > height_usize { 2 } else { 0 };
    let content_width = width.saturating_sub(scroll_gutter);

    for visible_index in 0..height_usize {
        let item_index = start + visible_index;
        if item_index >= count {
            break;
        }
        let row = y.saturating_add(u16::try_from(visible_index).unwrap_or(u16::MAX));
        let is_selected = item_index == selected;
        if is_selected {
            canvas.fill_rect(x, row, row_full_width, 1, selected_style);
        } else {
            canvas.fill_rect(x, row, row_full_width, 1, normal_style);
        }
        let base_style = if is_selected {
            selected_style
        } else {
            normal_style
        };
        let marker_style = if is_selected {
            selected_style
        } else {
            muted_style
        };
        let marker_text = if is_selected {
            format!("{marker} ")
        } else {
            "  ".to_owned()
        };
        let used = canvas.draw_text(x, row, content_width, &marker_text, marker_style);
        let content_x = x.saturating_add(used);
        let available = content_width.saturating_sub(used);
        let spans = list_row_spans(
            manager,
            section,
            item_index,
            theme,
            ui,
            base_style,
            muted_style,
            compact,
        );
        let mut cx = content_x;
        for item in spans {
            if cx >= x.saturating_add(content_width) {
                break;
            }
            let item_style = if is_selected {
                selected_style
            } else {
                item.style
            };
            let drawn = canvas.draw_text(
                cx,
                row,
                x.saturating_add(content_width).saturating_sub(cx),
                &item.text,
                item_style,
            );
            cx = cx.saturating_add(drawn);
        }
        let _ = available;
        if scroll_gutter > 0 {
            if visible_index == 0 && start > 0 {
                canvas.draw_text(
                    x.saturating_add(width.saturating_sub(1)),
                    row,
                    width.saturating_sub(width.saturating_sub(1)),
                    "↑",
                    muted_style,
                );
            } else if visible_index + 1 == height_usize && start + height_usize < count {
                canvas.draw_text(
                    x.saturating_add(width.saturating_sub(1)),
                    row,
                    width.saturating_sub(width.saturating_sub(1)),
                    "↓",
                    muted_style,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn list_row_spans(
    manager: &Manager,
    section: ManagerSection,
    index: usize,
    theme: &Theme,
    ui: &UiConfig,
    base_style: Style,
    muted_style: Style,
    compact: bool,
) -> Vec<Span> {
    let panel_bg = theme.panel_bg;
    let active_marker = theme.primary;
    let active_symbol = ui.symbols.active.as_str();
    let inactive_symbol = ui.symbols.inactive.as_str();
    match section {
        ManagerSection::Sessions => {
            let sessions = manager.filtered_sessions();
            let Some(session) = sessions.get(index).copied() else {
                return Vec::new();
            };
            let current = manager.current_session_id() == Some(session.id.as_str());
            let marker = if current {
                active_symbol
            } else {
                inactive_symbol
            };
            let marker_style = if base_style.bg == theme.selection_bg {
                base_style
            } else if current {
                Style::new(active_marker, panel_bg).bold()
            } else {
                muted_style
            };
            let mut spans = vec![span(format!("{marker} {}", session.name), marker_style)];
            if !compact {
                let panes: usize = session.windows.iter().map(|w| w.panes.len()).sum();
                let mut details = format!(
                    "  {} {} · {panes} {}",
                    session.windows.len(),
                    if session.windows.len() == 1 {
                        "window"
                    } else {
                        "windows"
                    },
                    if panes == 1 { "pane" } else { "panes" }
                );
                let running = session
                    .windows
                    .iter()
                    .flat_map(|window| window.panes.iter())
                    .filter(|pane| pane.activity.state == ActivityState::Running)
                    .count();
                if running > 0 {
                    details.push_str(&format!(" · {running} {}", ui.status.labels.running));
                }
                if session.attached_clients > 0 {
                    details.push_str(&format!(" · {} attached", session.attached_clients));
                }
                if let Some(group) = &session.group {
                    details.push_str(&format!(" · {group}"));
                }
                spans.push(span(details, muted_style));
            }
            spans
        }
        ManagerSection::Windows => {
            let windows = manager.filtered_windows();
            let Some(window) = windows.get(index).copied() else {
                return Vec::new();
            };
            let marker = if window.active {
                active_symbol
            } else {
                inactive_symbol
            };
            let marker_style = if base_style.bg == theme.selection_bg {
                base_style
            } else if window.active {
                Style::new(active_marker, panel_bg).bold()
            } else {
                muted_style
            };
            let mut spans = vec![span(
                format!("{marker} {}: {}", window.index, window.name),
                marker_style,
            )];
            if !compact {
                let pane_label = if window.panes.len() == 1 {
                    "pane"
                } else {
                    "panes"
                };
                let mut details = format!("  {} {pane_label}", window.panes.len());
                if window.zoomed {
                    details.push_str(" · zoom");
                }
                spans.push(span(details, muted_style));
            }
            spans
        }
        ManagerSection::Panes => {
            let panes = manager.filtered_panes();
            let Some(pane) = panes.get(index).copied() else {
                return Vec::new();
            };
            let marker = if pane.active {
                active_symbol
            } else {
                inactive_symbol
            };
            let marker_style = if base_style.bg == theme.selection_bg {
                base_style
            } else if pane.active {
                Style::new(active_marker, panel_bg).bold()
            } else {
                muted_style
            };
            let mut spans = vec![span(
                format!("{marker} {} · {}", pane.index, pane.title),
                marker_style,
            )];
            if !compact {
                let state_color = state_color(theme, pane.activity.state);
                let state_style = if base_style.bg == theme.selection_bg {
                    base_style
                } else {
                    Style::new(state_color, panel_bg)
                };
                spans.push(span(
                    format!("  {}", pane.activity.state.label()),
                    state_style,
                ));
                if let Some(agent) = &pane.activity.agent {
                    spans.push(span(format!(" · {agent}"), muted_style));
                } else if let Some(process) = pane
                    .activity
                    .foreground
                    .as_ref()
                    .or(pane.activity.process.as_ref())
                {
                    spans.push(span(format!(" · {process}"), muted_style));
                }
                let mut details = format!(" · {}x{}", pane.width, pane.height);
                if pane.marked {
                    details.push_str(" · marked");
                }
                if pane.zoomed {
                    details.push_str(" · zoom");
                }
                if pane.hidden {
                    details.push_str(" · hidden");
                }
                spans.push(span(details, muted_style));
            }
            spans
        }
        ManagerSection::Actions => {
            let actions = manager.filtered_actions();
            let Some(action) = actions.get(index).copied() else {
                return Vec::new();
            };
            let label_style = Style::new(theme.panel_fg, panel_bg).bold();
            let mut spans = vec![span(action.label.to_owned(), label_style)];
            if !compact {
                spans.push(span(format!("  {}", action.description), muted_style));
            }
            spans
        }
    }
}

fn state_color(theme: &Theme, state: ActivityState) -> UiColor {
    match state {
        ActivityState::Running => theme.running,
        ActivityState::Idle => theme.idle,
        ActivityState::Waiting => theme.waiting,
        ActivityState::Busy => theme.primary,
        ActivityState::Error => theme.error,
        ActivityState::Exited | ActivityState::Unknown => theme.muted,
    }
}

fn empty_message(manager: &Manager, section: ManagerSection) -> String {
    let query = manager.query().trim();
    if !query.is_empty() {
        return match section {
            ManagerSection::Sessions => format!("No sessions match \"{query}\""),
            ManagerSection::Windows => format!("No windows match \"{query}\""),
            ManagerSection::Panes => format!("No panes match \"{query}\""),
            ManagerSection::Actions => format!("No actions match \"{query}\""),
        };
    }
    match section {
        ManagerSection::Sessions => "No sessions yet — press n to create one".to_owned(),
        ManagerSection::Windows => "No windows in the selected session".to_owned(),
        ManagerSection::Panes => "No panes in the selected window".to_owned(),
        ManagerSection::Actions => "No actions match".to_owned(),
    }
}

fn footer_hint(manager: &Manager, compact: bool) -> String {
    if manager.prompt().is_some() {
        return "Enter Submit  Esc Cancel  Ctrl-U Clear".to_owned();
    }
    if manager.confirm().is_some() {
        return "y/Enter Confirm  n/Esc Cancel".to_owned();
    }
    if manager.search_active() {
        return if compact {
            "Type filter  ↑↓  Enter  Esc  Tab".to_owned()
        } else {
            "Type filter  ↑↓ Move  Enter Apply  Esc Clear  Tab Tabs".to_owned()
        };
    }
    if compact {
        match manager.section() {
            ManagerSection::Sessions => "↑↓ Enter n r x / Tab Esc".to_owned(),
            ManagerSection::Windows => "↑↓ Enter n r x [ ] / Esc".to_owned(),
            ManagerSection::Panes => "↑↓ Enter s d x z +- / Esc".to_owned(),
            ManagerSection::Actions => "↑↓ Enter / Tab Esc".to_owned(),
        }
    } else {
        match manager.section() {
            ManagerSection::Sessions => {
                "↑↓ Move  Enter Switch  n/r/x  / Search  Tab  Esc Close".to_owned()
            }
            ManagerSection::Windows => {
                "↑↓ Move  Enter Select  n/r/x  [ ]  / Search  Tab  Esc Close".to_owned()
            }
            ManagerSection::Panes => {
                "↑↓ Move  Enter Focus  s/d Split  z/x  +/- Size  / Search  Esc".to_owned()
            }
            ManagerSection::Actions => "↑↓ Move  Enter Run  / Search  Tab  Esc Close".to_owned(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_manager_fallback(
    canvas: &mut Canvas,
    manager: &Manager,
    ui: &UiConfig,
    theme: &Theme,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
    cursor: &mut Option<(u16, u16)>,
) {
    let title = format!("{}  Esc", ui.modes.manager);
    canvas.draw_fitted(
        x,
        y,
        width,
        &title,
        Style::new(theme.primary, theme.panel_bg).bold(),
    );
    if height >= 2 {
        if let Some(prompt) = manager.prompt() {
            let text = format!("{}: {}", prompt.label, prompt.input.value());
            canvas.draw_fitted(
                x,
                y.saturating_add(1),
                width,
                &text,
                Style::new(theme.panel_fg, theme.panel_bg),
            );
            let cx = x.saturating_add(u16::try_from(text_width(&text)).unwrap_or(width));
            if width > 0 {
                *cursor = Some((
                    cx.min(x.saturating_add(width.saturating_sub(1))),
                    y.saturating_add(1),
                ));
            }
        } else if manager.search_active() {
            let text = format!("Search: {}", manager.query());
            canvas.draw_fitted(
                x,
                y.saturating_add(1),
                width,
                &text,
                Style::new(theme.panel_fg, theme.panel_bg),
            );
            let cx = x.saturating_add(u16::try_from(text_width(&text)).unwrap_or(width));
            if width > 0 {
                *cursor = Some((
                    cx.min(x.saturating_add(width.saturating_sub(1))),
                    y.saturating_add(1),
                ));
            }
        } else {
            let selected = selected_label(manager);
            canvas.draw_fitted(
                x,
                y.saturating_add(1),
                width,
                &selected,
                Style::new(theme.panel_fg, theme.panel_bg),
            );
        }
    }
}

fn selected_label(manager: &Manager) -> String {
    match manager.section() {
        ManagerSection::Sessions => manager
            .filtered_sessions()
            .get(manager.selected_index(ManagerSection::Sessions))
            .map(|session| session.name.clone())
            .unwrap_or_else(|| "No sessions".to_owned()),
        ManagerSection::Windows => manager
            .filtered_windows()
            .get(manager.selected_index(ManagerSection::Windows))
            .map(|window| format!("{}: {}", window.index, window.name))
            .unwrap_or_else(|| "No windows".to_owned()),
        ManagerSection::Panes => manager
            .filtered_panes()
            .get(manager.selected_index(ManagerSection::Panes))
            .map(|pane| format!("{}: {}", pane.index, pane.title))
            .unwrap_or_else(|| "No panes".to_owned()),
        ManagerSection::Actions => manager
            .filtered_actions()
            .get(manager.selected_index(ManagerSection::Actions))
            .map(|action| action.label.to_owned())
            .unwrap_or_else(|| "No actions".to_owned()),
    }
}

/// Creates a small deterministic snapshot for tests and snapshots.
#[cfg(test)]
pub(crate) fn test_snapshot(panes: Vec<PaneView>) -> Snapshot {
    let ui = UiConfig::default();
    let windows = vec![
        lugterm_protocol::WindowSummary {
            id: "w1".to_owned(),
            index: 1,
            name: "editor".to_owned(),
            active: true,
            panes: panes.len(),
            running: 1,
        },
        lugterm_protocol::WindowSummary {
            id: "w2".to_owned(),
            index: 2,
            name: "logs".to_owned(),
            active: false,
            panes: 1,
            running: 0,
        },
    ];
    let sessions = vec![
        lugterm_protocol::SessionInfo {
            id: "s1".to_owned(),
            name: "development".to_owned(),
            windows: 2,
            attached_clients: 1,
            active: true,
            group: None,
            created_seq: 1,
        },
        lugterm_protocol::SessionInfo {
            id: "s2".to_owned(),
            name: "production".to_owned(),
            windows: 1,
            attached_clients: 0,
            active: false,
            group: None,
            created_seq: 2,
        },
    ];
    Snapshot {
        session_id: "s1".to_owned(),
        session: "development".to_owned(),
        width: 80,
        height: 23,
        sessions,
        windows,
        active_window: Some("editor".to_owned()),
        active_window_index: Some(1),
        panes,
        active_pane: Some("p1".to_owned()),
        leader: "M-space".to_owned(),
        marked: Vec::new(),
        ui: Box::new(ui),
    }
}

/// Creates a deterministic pane view for renderer tests.
#[cfg(test)]
pub(crate) fn test_pane(
    id: &str,
    index: u32,
    title: &str,
    active: bool,
    rect: Rect,
    content: Rect,
    lines: Vec<&str>,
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
        cursor_x: 0,
        cursor_y: 0,
        cursor_visible: active,
        app_cursor: false,
        index,
        title: title.to_owned(),
        cwd: None,
        marked: false,
        activity: ProcessActivity {
            state: if active {
                ActivityState::Running
            } else {
                ActivityState::Idle
            },
            process: Some("sh".to_owned()),
            foreground: active.then(|| "hx".to_owned()),
            agent: None,
            exit_code: None,
        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::{ACTIONS, Manager};
    use crate::text::TextPos;
    use crate::workspace::WorkspaceOutcome;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use lugterm_config::{ColorSpec, HeaderField, ThemeConfig, ThemePreset};
    use lugterm_layout::Rect;
    use lugterm_protocol::WindowSummary;

    fn sample_snapshot() -> Snapshot {
        let left = Rect::new(0, 0, 40, 23);
        let left_content = Rect::new(2, 1, 37, 21);
        let right = Rect::new(40, 0, 40, 23);
        let right_content = Rect::new(42, 1, 37, 21);
        let panes = vec![
            test_pane(
                "p1",
                1,
                "editor",
                true,
                left,
                left_content,
                vec!["$ hx src/main.rs"],
            ),
            test_pane(
                "p2",
                2,
                "tests",
                false,
                right,
                right_content,
                vec!["$ cargo test"],
            ),
        ];
        test_snapshot(panes)
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn status_bar_visibility_and_positions() {
        let ui = UiConfig::default();
        assert!(status_visible(&ui, 80, 24));
        assert!(!status_visible(&ui, 80, 2));
        assert!(!status_visible(&ui, 10, 24));
        let mut hidden = ui.clone();
        hidden.status.position = StatusPosition::Hidden;
        assert!(!status_visible(&hidden, 80, 24));
    }

    #[test]
    fn pane_header_is_responsive_and_preserves_title_and_focus() {
        let ui = UiConfig::default();
        let snapshot = sample_snapshot();
        let pane = &snapshot.panes[0];
        let full = pane_header_text(pane, &ui, 50);
        assert!(full.starts_with('●'));
        assert!(full.contains("editor"));
        assert!(full.contains("hx"));
        assert!(full.contains("RUNNING"));
        let narrow = pane_header_text(pane, &ui, 12);
        assert!(narrow.starts_with('●'));
        assert!(narrow.contains("editor"));
        assert!(!narrow.contains("RUNNING"));
        let tiny = pane_header_text(pane, &ui, 4);
        assert!(tiny.starts_with('●'));
        assert!(text_width(&tiny) <= 4);
        assert_eq!(pane_header_text(pane, &ui, 0), "");
    }

    #[test]
    fn header_fields_are_configurable_and_process_truncates() {
        let mut ui = UiConfig::default();
        ui.pane.header_fields = vec![HeaderField::Title, HeaderField::Process];
        let mut snapshot = sample_snapshot();
        snapshot.panes[0].activity.foreground = Some("very-long-process-name".to_owned());
        let text = pane_header_text(&snapshot.panes[0], &ui, 22);
        assert!(text.contains("editor"));
        assert!(text.contains("very"));
        assert!(text_width(&text) <= 22);
    }

    #[test]
    fn default_workspace_plain_render_has_cards_and_minimal_status() {
        let snapshot = sample_snapshot();
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(frame.status_visible);
        assert!(
            plain.contains("╭─ ● 1 · editor · hx · RUNNING"),
            "plain:\n{plain}"
        );
        assert!(plain.contains("╰"));
        assert!(plain.contains("NORMAL"));
        assert!(plain.contains("development"));
        assert!(plain.contains("[1:editor*]"), "{plain}");
        assert!(plain.contains("2:logs"), "{plain}");
        assert!(plain.contains("2 panes"));
        assert!(plain.contains("connected"));
        assert_eq!(frame.cursor, Some((2, 1)));
    }

    #[test]
    fn focused_and_unfocused_panes_use_distinct_styles() {
        let snapshot = sample_snapshot();
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::TrueColor);
        let focused = frame.canvas.cell(0, 0).expect("focused border");
        let unfocused = frame.canvas.cell(40, 0).expect("unfocused border");
        let theme = Theme::with_color_mode(&snapshot.ui, ColorMode::TrueColor);
        assert_eq!(focused.style.fg, theme.border_focused);
        assert_eq!(unfocused.style.fg, theme.border_unfocused);
        assert!(focused.style.attrs & ATTR_BOLD != 0);
    }

    #[test]
    fn status_bar_top_and_hidden_work() {
        let mut snapshot = sample_snapshot();
        snapshot.ui.status.position = StatusPosition::Top;
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.lines().next().unwrap_or_default().contains("NORMAL"));
        assert!(plain.contains("╭─ ● 1 · editor"), "plain:\n{plain}");
        let mut hidden = snapshot.clone();
        hidden.ui.status.position = StatusPosition::Hidden;
        let frame = build_frame(&hidden, &manager, 80, 24, true, ColorMode::Mono);
        assert!(!frame.status_visible);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(!plain.contains("NORMAL"));
        assert!(plain.contains("╭─ ● 1 · editor"), "plain:\n{plain}");
    }

    #[test]
    fn status_bar_custom_components_and_labels() {
        let mut snapshot = sample_snapshot();
        snapshot.ui.status.left = vec![StatusComponent::Leader, StatusComponent::Session];
        snapshot.ui.status.center = vec![StatusComponent::WindowList];
        snapshot.ui.status.right = vec![StatusComponent::PaneCount, StatusComponent::Connection];
        snapshot.ui.status.separator = "|".to_owned();
        snapshot.ui.status.labels.connected = "online".to_owned();
        snapshot.ui.status.labels.panes = "split panes".to_owned();
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        let status_line = plain.lines().last().unwrap_or_default();
        assert!(status_line.contains("leader M-space"));
        assert!(status_line.contains("|"));
        assert!(status_line.contains("[1:editor*] 2:logs"), "{status_line}");
        assert!(status_line.contains("2 split panes"));
        assert!(status_line.contains("online"));
    }

    #[test]
    fn status_bar_narrow_terminal_does_not_overflow_and_keeps_mode() {
        let snapshot = sample_snapshot();
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 24, 10, false, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("NORMAL"));
        for line in plain.lines() {
            assert!(text_width(line) <= 24);
        }
    }

    #[test]
    fn default_theme_does_not_paint_terminal_background() {
        let mut snapshot = sample_snapshot();
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::TrueColor);
        for y in 0..24 {
            for x in 0..80 {
                let cell = frame.canvas.cell(x, y).expect("cell");
                assert_eq!(
                    cell.style.bg,
                    UiColor::Default,
                    "non-default background at {x},{y}"
                );
            }
        }
        let ansi = frame.to_ansi(ColorMode::TrueColor);
        assert!(!ansi.contains(";48;2;"));
        assert!(!ansi.contains(";40") && !ansi.contains(";41"));
        let theme = Theme::with_color_mode(&snapshot.ui, ColorMode::TrueColor);
        assert_eq!(theme.background, UiColor::Default);
        assert_eq!(theme.foreground, UiColor::Default);
        assert_eq!(theme.status_bg, UiColor::Default);
        assert_eq!(theme.panel_bg, UiColor::Default);
        // Manager panel also clears with terminal-default background (selected row
        // may explicitly use the selection background).
        let mut manager = Manager::new();
        manager.set_context(Some("s1".to_owned()), Some("p1".to_owned()));
        manager.set_state(manager_state());
        manager.open();
        let manager_frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::TrueColor);
        let panel_cell = manager_frame.canvas.cell(20, 10).expect("panel cell");
        assert!(
            panel_cell.style.bg == UiColor::Default || panel_cell.style.bg == theme.selection_bg
        );
        // Explicit configured backgrounds still work.
        snapshot.ui.theme.background = Some(ColorSpec::Rgb(1, 2, 3));
        let explicit = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::TrueColor);
        let corner = explicit.canvas.cell(79, 0).expect("corner");
        assert_eq!(corner.style.bg, UiColor::Rgb(1, 2, 3));
    }

    #[test]
    fn colors_fall_back_in_ansi16_and_mono_modes() {
        let mut snapshot = sample_snapshot();
        snapshot.ui.theme = ThemeConfig::from_preset(ThemePreset::Dark);
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::TrueColor);
        let truecolor = frame.to_ansi(ColorMode::TrueColor);
        assert!(truecolor.contains("38;2;"));
        let mono = frame.to_ansi(ColorMode::Mono);
        assert!(!mono.contains("38;2;"));
        let ansi16 = frame.to_ansi(ColorMode::Ansi16);
        assert!(!ansi16.contains("38;2;"));
    }

    #[test]
    fn manager_opens_centered_and_renders_sections() {
        let snapshot = sample_snapshot();
        let mut manager = Manager::new();
        manager.set_context(Some("s1".to_owned()), Some("p1".to_owned()));
        manager.set_state(manager_state());
        manager.open();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("LUGTERM MANAGER"));
        assert!(plain.contains("[Sessions]"));
        assert!(plain.contains("development"));
        assert!(plain.contains("Manage your workspace"));
        let (panel, compact) = manager_panel(80, 24, &snapshot.ui);
        assert!(!compact);
        assert!(panel.x > 0 && panel.y > 0);
        assert!((panel.width as u32) < 80 && (panel.height as u32) < 24);
        assert!(plain.contains("NORMAL") || plain.contains("MANAGER"));
    }

    #[test]
    fn manager_search_prompt_confirm_and_error_render() {
        let snapshot = sample_snapshot();
        let mut manager = Manager::new();
        manager.set_context(Some("s1".to_owned()), Some("p1".to_owned()));
        manager.set_state(manager_state());
        manager.open();
        manager.handle_key(&key(KeyCode::Char('/')));
        manager.handle_key(&key(KeyCode::Char('d')));
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("Search: d"));
        assert!(frame.cursor.is_some());

        manager.handle_key(&key(KeyCode::Esc));
        manager.handle_key(&key(KeyCode::Char('n')));
        manager.handle_key(&key(KeyCode::Enter));
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("New session name"));
        assert!(frame.cursor.is_some());

        manager.handle_key(&key(KeyCode::Esc));
        manager.handle_key(&key(KeyCode::Char('x')));
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("Close session"));

        manager.handle_key(&key(KeyCode::Char('n')));
        manager.set_notice(NoticeKind::Error, "session 'bad' already exists");
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("Error:"));
        assert!(plain.contains("already exists"));
    }

    #[test]
    fn manager_sections_render_windows_panes_actions() {
        let snapshot = sample_snapshot();
        let mut manager = Manager::new();
        manager.set_context(Some("s1".to_owned()), Some("p1".to_owned()));
        manager.set_state(manager_state());
        manager.open();
        manager.handle_key(&key(KeyCode::Tab));
        let windows = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono)
            .canvas
            .to_plain_trimmed();
        assert!(windows.contains("1: editor"));
        assert!(windows.contains("2: logs"));
        manager.handle_key(&key(KeyCode::Tab));
        let panes = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono)
            .canvas
            .to_plain_trimmed();
        assert!(panes.contains("1 · editor"));
        assert!(panes.contains("RUNNING"));
        assert!(panes.contains("hx"));
        manager.handle_key(&key(KeyCode::Tab));
        for action in ACTIONS {
            let actions = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono)
                .canvas
                .to_plain_trimmed();
            assert!(actions.contains(action.label), "missing {}", action.label);
            manager.handle_key(&key(KeyCode::Down));
        }
    }

    #[test]
    fn help_overlay_renders_shortcuts_modes_and_scrolls() {
        let snapshot = sample_snapshot();
        let manager = Manager::new();
        let mut help = HelpOverlay::new();
        help.open();
        let frame =
            build_frame_with_help(&snapshot, &manager, &help, 90, 28, true, ColorMode::Mono);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("LUGTERM HELP"), "{plain}");
        assert!(plain.contains("Prefix: Alt+Space"), "{plain}");
        assert!(plain.contains("Five modes"), "{plain}");
        assert!(plain.contains("Show this help"), "{plain}");
        assert!(plain.contains("Open the Lugterm Manager"), "{plain}");
        assert!(plain.contains("HELP"), "{plain}");
        assert_eq!(frame.cursor, None);
        let visible = help_visible_rows(90, 28, &snapshot.ui);
        assert!(visible > 0);
        let total = help_entries(&snapshot.leader, &Keymap::default()).len();
        assert!(visible < total, "help should require scrolling at 90x28");
        help.handle_key(&key(KeyCode::End), visible, total);
        let scrolled =
            build_frame_with_help(&snapshot, &manager, &help, 90, 28, true, ColorMode::Mono)
                .canvas
                .to_plain_trimmed();
        assert!(
            scrolled.contains("Clear prompt or search input"),
            "{scrolled}"
        );
        help.handle_key(&key(KeyCode::Home), visible, total);
        assert_eq!(help.scroll(), 0);
        for (cols, rows) in [(36, 12), (20, 6), (5, 3), (1, 1)] {
            let frame = build_frame_with_help(
                &snapshot,
                &manager,
                &help,
                cols,
                rows,
                true,
                ColorMode::Mono,
            );
            let plain = frame.canvas.to_plain_trimmed();
            for line in plain.lines() {
                assert!(
                    text_width(line) <= usize::from(cols),
                    "help overflow at {cols}x{rows}: '{line}'"
                );
            }
            assert!(plain.lines().count() <= usize::from(rows).max(1));
        }
    }

    #[test]
    fn status_window_list_handles_overflow_active_and_compact() {
        let mut snapshot = sample_snapshot();
        snapshot.windows = (1..=6)
            .map(|index| WindowSummary {
                id: format!("w{index}"),
                index,
                name: format!("win{index}"),
                active: index == 4,
                panes: 1,
                running: usize::from(index == 4 || index == 2),
            })
            .collect();
        snapshot.ui.status.left = vec![StatusComponent::WindowList];
        snapshot.ui.status.center = Vec::new();
        snapshot.ui.status.right = Vec::new();
        snapshot.ui.status.max_windows = 3;
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono);
        let status = frame
            .canvas
            .to_plain_trimmed()
            .lines()
            .last()
            .unwrap_or_default()
            .to_owned();
        assert!(status.contains("+2"), "{status}");
        assert!(status.contains("+1"), "{status}");
        assert!(status.contains("[4:win4*]"), "{status}");
        assert!(!status.contains("win6"), "{status}");
        snapshot.ui.status.max_windows = 6;
        let full = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono)
            .canvas
            .to_plain_trimmed();
        let full_status = full.lines().last().unwrap_or_default();
        assert!(full_status.contains("2:win2*"), "{full_status}");
        assert!(full_status.contains("6:win6"), "{full_status}");
        assert!(!full_status.contains('+'), "{full_status}");

        snapshot.ui.status.compact = true;
        snapshot.ui.status.max_windows = 3;
        let compact = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::Mono)
            .canvas
            .to_plain_trimmed();
        let compact_status = compact.lines().last().unwrap_or_default();
        assert!(compact_status.contains("[4*]"), "{compact_status}");
        assert!(!compact_status.contains("win4"), "{compact_status}");
    }

    fn status_line_for(snapshot: &Snapshot, cols: u16) -> String {
        let manager = Manager::new();
        build_frame(snapshot, &manager, cols, 24, true, ColorMode::Mono)
            .canvas
            .to_plain_trimmed()
            .lines()
            .last()
            .unwrap_or_default()
            .trim_end()
            .to_owned()
    }

    #[test]
    fn status_bar_width_allocation_prioritizes_tabs_and_active_window() {
        let mut snapshot = sample_snapshot();
        let names = [
            "editor",
            "logs-build-and-deploy-very-long-name",
            "日本語-界",
            "short",
        ];
        snapshot.windows = names
            .iter()
            .enumerate()
            .map(|(position, name)| WindowSummary {
                id: format!("w{}", position + 1),
                index: position as u32 + 1,
                name: (*name).to_owned(),
                active: position == 0,
                panes: 1,
                running: 0,
            })
            .collect();
        snapshot.ui.status.max_windows = 8;

        let wide = status_line_for(&snapshot, 140);
        assert!(wide.contains("NORMAL"), "{wide}");
        assert!(wide.contains("[1:editor]"), "{wide}");
        assert!(
            wide.contains("2:logs-build-and-deploy-very-long-name"),
            "{wide}"
        );
        assert!(wide.contains("3:日本語-界"), "{wide}");
        assert!(wide.contains("4:short"), "{wide}");
        assert!(text_width(&wide) <= 140);

        // As space shrinks, right-hand badges disappear before the active tab,
        // inactive names truncate with ellipses, and no line overflows.
        for cols in [100u16, 80, 60, 40, 36, 30, 24, 20] {
            let line = status_line_for(&snapshot, cols);
            assert!(
                text_width(&line) <= usize::from(cols),
                "status overflow at {cols}: {line:?}"
            );
            assert!(line.contains("NORMAL"), "mode lost at {cols}: {line:?}");
            assert!(
                line.contains("editor"),
                "active tab lost at {cols}: {line:?}"
            );
            if cols >= 30 {
                assert!(
                    line.contains("[1:editor]"),
                    "active tab was unnecessarily truncated at {cols}: {line:?}"
                );
            }
        }
        let narrow = status_line_for(&snapshot, 36);
        assert!(
            narrow.contains("…"),
            "inactive long names should truncate with ellipsis before overflowing: {narrow}"
        );

        // Active window priority: make a long Unicode-named window active and
        // verify its name/tab stays visible even at narrow widths.
        for window in &mut snapshot.windows {
            window.active = window.index == 2;
        }
        let active = status_line_for(&snapshot, 64);
        assert!(active.contains("[2:logs"), "{active}");
        assert!(active.contains("[2:logs-build"), "{active}");
        assert!(text_width(&active) <= 64, "{active}");
        let tight = status_line_for(&snapshot, 36);
        assert!(tight.contains("[2:logs"), "active long tab lost: {tight}");
        assert!(text_width(&tight) <= 36, "{tight}");

        // Many windows: default limit keeps active visible and summarizes the
        // overflow with +N counts instead of silently dropping tabs.
        snapshot.windows = (1..=12)
            .map(|index| WindowSummary {
                id: format!("w{index}"),
                index,
                name: format!("project-{index}"),
                active: index == 10,
                panes: 1,
                running: usize::from(index == 10),
            })
            .collect();
        let many_wide = status_line_for(&snapshot, 180);
        assert!(many_wide.contains("[10:project-10*]"), "{many_wide}");
        assert!(many_wide.contains('+'), "{many_wide}");
        assert!(text_width(&many_wide) <= 180, "{many_wide}");
        for cols in [100u16, 60, 36, 24] {
            let line = status_line_for(&snapshot, cols);
            assert!(text_width(&line) <= usize::from(cols), "{cols}: {line:?}");
            assert!(
                line.contains("project-10"),
                "active hidden at {cols}: {line:?}"
            );
        }
    }

    #[test]
    fn visual_selection_renders_document_cursor_and_selection_styles() {
        let snapshot = sample_snapshot();
        let manager = Manager::new();
        let help = HelpOverlay::new();
        let now = std::time::Instant::now();
        let mut workspace = visual_workspace(&snapshot);
        workspace.handle_modal_key(&key(KeyCode::Char(' ')), Some(&snapshot), now, 10);
        for _ in 0..4 {
            workspace.handle_modal_key(&key(KeyCode::Char('l')), Some(&snapshot), now, 10);
        }
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Visual);
        let frame = build_frame_with_state(
            &snapshot,
            &manager,
            &help,
            &workspace,
            mode,
            80,
            24,
            true,
            ColorMode::TrueColor,
        );
        let theme = Theme::with_color_mode(&snapshot.ui, ColorMode::TrueColor);
        assert_eq!(frame.cursor, Some((6, 1)));
        let marker = frame.canvas.cell(6, 1).expect("visual marker");
        assert_eq!(marker.style.bg, theme.primary);
        assert!(marker.style.attrs & ATTR_UNDERLINE != 0);
        let selected = frame.canvas.cell(3, 1).expect("selected cell");
        assert_eq!(selected.style.bg, theme.selection_bg);
        let ansi = frame.to_ansi(ColorMode::TrueColor);
        assert!(ansi.ends_with("\x1b[2;7H\x1b[?25h"), "{ansi:?}");
        let status = frame.canvas.to_plain_trimmed();
        assert!(status.contains("VISUAL"), "{status}");
        assert!(status.contains("char selection"), "{status}");
        assert!(status.contains("V line"), "{status}");
    }

    #[test]
    fn workspace_overlays_render_transient_contexts_and_five_modes() {
        let snapshot = sample_snapshot();
        let manager = Manager::new();
        let help = HelpOverlay::new();
        let now = std::time::Instant::now();
        let keymap = Keymap::default();

        // Session selector is a transient overlay: status mode stays NORMAL.
        let mut workspace = WorkspaceUi::new();
        workspace.open_session_selector(Some(&snapshot));
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Normal);
        let plain =
            render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true);
        assert!(plain.contains("SESSION SELECT"), "{plain}");
        assert!(plain.contains("Select a session"), "{plain}");
        assert!(plain.contains("development"), "{plain}");
        assert!(plain.contains("production"), "{plain}");

        // Prompt bar with cursor; NORMAL remains the public mode.
        workspace.handle_modal_key(&key(KeyCode::Char('n')), Some(&snapshot), now, 10);
        for ch in "fresh".chars() {
            workspace.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Normal);
        let frame = build_frame_with_state(
            &snapshot,
            &manager,
            &help,
            &workspace,
            mode,
            90,
            28,
            true,
            ColorMode::Mono,
        );
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("NORMAL"), "{plain}");
        assert!(plain.contains("New session name: fresh"), "{plain}");
        assert!(frame.cursor.is_some());

        // Confirmation bar.
        let mut workspace = WorkspaceUi::new();
        workspace.open_session_selector(Some(&snapshot));
        workspace.handle_modal_key(&key(KeyCode::Char('x')), Some(&snapshot), now, 10);
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Normal);
        let plain =
            render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true);
        assert!(plain.contains("Close session 'development'"), "{plain}");
        assert!(plain.contains("(y/n)"), "{plain}");

        // Command bar and error feedback.
        let mut workspace = WorkspaceUi::new();
        workspace.begin_leader(now);
        workspace.handle_leader_key(&key(KeyCode::Char(':')), Some(&snapshot), &keymap, now);
        for ch in "bogus".chars() {
            workspace.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        workspace.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Normal);
        let frame = build_frame_with_state(
            &snapshot,
            &manager,
            &help,
            &workspace,
            mode,
            90,
            28,
            true,
            ColorMode::Mono,
        );
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains(":bogus"), "{plain}");
        assert!(plain.contains("unknown command"), "{plain}");
        assert!(frame.cursor.is_some());

        // SCROLL renders the scrolled document viewport with SCROLL hint.
        let mut workspace = WorkspaceUi::new();
        workspace.begin_leader(now);
        let outcome =
            workspace.handle_leader_key(&key(KeyCode::Char('[')), Some(&snapshot), &keymap, now);
        assert!(matches!(outcome, WorkspaceOutcome::LoadHistory { .. }));
        let history = lugterm_protocol::PaneHistory {
            pane_id: "p1".to_owned(),
            cols: 8,
            rows: 3,
            scrollback_len: 3,
            viewport_top_line: 3,
            base_line: 0,
            revision: 0,
            cursor_x: 0,
            cursor_y: 0,
            lines: ["one", "two", "three", "alpha", "beta", "gamma"]
                .into_iter()
                .map(|text| lugterm_protocol::HistoryLine {
                    text: text.to_owned(),
                    ansi: text.to_owned(),
                    wrapped: false,
                })
                .collect(),
        };
        assert!(workspace.apply_history(history));
        for _ in 0..2 {
            workspace.handle_modal_key(&key(KeyCode::Char('k')), Some(&snapshot), now, 3);
        }
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Scroll);
        let plain =
            render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 90, 28, true);
        assert!(plain.contains("SCROLL"), "{plain}");
        assert!(plain.contains("alpha"), "{plain}");
        assert!(plain.contains("two"), "{plain}");
        assert!(plain.contains("3 up"), "{plain}");

        // SEARCH query bar and results highlight.
        let mut workspace = WorkspaceUi::new();
        workspace.begin_leader(now);
        let _ =
            workspace.handle_leader_key(&key(KeyCode::Char('/')), Some(&snapshot), &keymap, now);
        apply_test_history(&mut workspace, &snapshot, &["alpha beta", "gamma"]);
        for ch in "alpha".chars() {
            workspace.handle_modal_key(&key(KeyCode::Char(ch)), Some(&snapshot), now, 10);
        }
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Search);
        let frame = build_frame_with_state(
            &snapshot,
            &manager,
            &help,
            &workspace,
            mode,
            90,
            28,
            true,
            ColorMode::TrueColor,
        );
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("SEARCH"), "{plain}");
        assert!(plain.contains("/alpha"), "{plain}");
        assert!(frame.cursor.is_some());
        workspace.handle_modal_key(&key(KeyCode::Enter), Some(&snapshot), now, 10);
        let mode = effective_mode(&help, &manager, &workspace);
        let frame = build_frame_with_state(
            &snapshot,
            &manager,
            &help,
            &workspace,
            mode,
            90,
            28,
            true,
            ColorMode::TrueColor,
        );
        let theme = Theme::with_color_mode(&snapshot.ui, ColorMode::TrueColor);
        let highlight = frame.canvas.cell(2, 1).expect("search highlight");
        assert_eq!(highlight.style.bg, theme.primary);
        let plain = frame.canvas.to_plain_trimmed();
        assert!(plain.contains("1/1"), "{plain}");

        // Flash toast and leader mode.
        let mut workspace = WorkspaceUi::new();
        workspace.begin_leader(now);
        let mode = effective_mode(&help, &manager, &workspace);
        assert_eq!(mode, InteractionMode::Leader);
        let plain =
            render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 80, 24, true);
        assert!(plain.contains("LEADER"), "{plain}");
        assert!(plain.contains("waiting for key"), "{plain}");
        workspace.show_flash(NoticeKind::Error, "bad leader key", now);
        let mode = effective_mode(&help, &manager, &workspace);
        let plain =
            render_plain_with_state(&snapshot, &manager, &help, &workspace, mode, 80, 24, true);
        assert!(plain.contains("bad leader key"), "{plain}");
    }

    #[test]
    fn all_mode_labels_are_mapped() {
        let ui = UiConfig::default();
        let theme = Theme::with_color_mode(&ui, ColorMode::Mono);
        for (mode, expected) in [
            (InteractionMode::Normal, "NORMAL"),
            (InteractionMode::Leader, "LEADER"),
            (InteractionMode::Scroll, "SCROLL"),
            (InteractionMode::Visual, "VISUAL"),
            (InteractionMode::Search, "SEARCH"),
        ] {
            assert_eq!(mode_label(&ui, &theme, mode).0, expected);
        }
    }

    #[test]
    fn manager_compact_modes_fit_tiny_terminals() {
        let snapshot = sample_snapshot();
        let mut manager = Manager::new();
        manager.set_context(Some("s1".to_owned()), Some("p1".to_owned()));
        manager.set_state(manager_state());
        manager.open();
        for (cols, rows) in [(80, 24), (40, 10), (20, 6), (12, 4), (5, 3), (1, 1)] {
            let frame = build_frame(&snapshot, &manager, cols, rows, true, ColorMode::Mono);
            let plain = frame.canvas.to_plain_trimmed();
            for line in plain.lines() {
                assert!(
                    text_width(line) <= usize::from(cols),
                    "overflow at {cols}x{rows}: '{line}'"
                );
            }
            assert!(plain.lines().count() <= usize::from(rows).max(1));
        }
    }

    #[test]
    fn planner_panel_fits_all_normal_sizes_without_overflow() {
        let ui = UiConfig::default();
        for cols in [48u16, 60, 80, 120, 200] {
            for rows in [14u16, 20, 24, 40, 60] {
                let (panel, compact) = manager_panel(cols, rows, &ui);
                assert!(!compact);
                assert!(panel.x + panel.width <= cols);
                assert!(panel.y + panel.height <= rows);
                assert!(panel.width > 0 && panel.height > 0);
            }
        }
    }

    fn manager_state() -> Vec<lugterm_protocol::ManagerSession> {
        use lugterm_protocol::{ManagerPane, ManagerSession, ManagerWindow};
        vec![ManagerSession {
            id: "s1".to_owned(),
            name: "development".to_owned(),
            active: true,
            group: None,
            attached_clients: 1,
            windows: vec![
                ManagerWindow {
                    id: "w1".to_owned(),
                    index: 1,
                    name: "editor".to_owned(),
                    active: true,
                    zoomed: false,
                    panes: vec![ManagerPane {
                        id: "p1".to_owned(),
                        index: 1,
                        title: "editor".to_owned(),
                        active: true,
                        zoomed: false,
                        hidden: false,
                        marked: false,
                        command: None,
                        cwd: None,
                        pid: Some(100),
                        width: 40,
                        height: 23,
                        activity: ProcessActivity {
                            state: ActivityState::Running,
                            process: Some("sh".to_owned()),
                            foreground: Some("hx".to_owned()),
                            agent: None,
                            exit_code: None,
                        },
                    }],
                },
                ManagerWindow {
                    id: "w2".to_owned(),
                    index: 2,
                    name: "logs".to_owned(),
                    active: false,
                    zoomed: false,
                    panes: Vec::new(),
                },
            ],
        }]
    }

    fn test_content_rect(ui: &UiConfig, outer: Rect) -> Rect {
        match ui.pane.border {
            BorderStyle::Hidden => outer,
            BorderStyle::Minimal => {
                if outer.height < 3 || outer.width < 4 {
                    outer
                } else {
                    Rect::new(
                        outer.x.saturating_add(1),
                        outer.y.saturating_add(1),
                        outer.width.saturating_sub(2),
                        outer.height.saturating_sub(1),
                    )
                }
            }
            BorderStyle::Rounded | BorderStyle::Square => {
                if outer.width < 8 || outer.height < 4 {
                    outer
                } else {
                    Rect::new(
                        outer.x.saturating_add(2),
                        outer.y.saturating_add(1),
                        outer.width.saturating_sub(3),
                        outer.height.saturating_sub(2),
                    )
                }
            }
        }
    }

    fn apply_test_history(workspace: &mut WorkspaceUi, snapshot: &Snapshot, lines: &[&str]) {
        let pane = &snapshot.panes[0];
        let cols = pane.content_width.max(1);
        let rows = pane.content_height.max(1);
        let mut all: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
        while all.len() < usize::from(rows) {
            all.push(String::new());
        }
        let scrollback_len = all.len().saturating_sub(usize::from(rows));
        let viewport_top_line = scrollback_len as u64;
        let history = lugterm_protocol::PaneHistory {
            pane_id: pane.id.clone(),
            cols,
            rows,
            scrollback_len,
            viewport_top_line,
            base_line: 0,
            revision: pane.revision,
            cursor_x: pane.cursor_x.min(cols.saturating_sub(1)),
            cursor_y: pane.cursor_y.min(rows.saturating_sub(1)),
            lines: all
                .into_iter()
                .map(|text| lugterm_protocol::HistoryLine {
                    ansi: text.clone(),
                    text,
                    wrapped: false,
                })
                .collect(),
        };
        assert!(workspace.apply_history(history));
    }

    fn visual_workspace(snapshot: &Snapshot) -> WorkspaceUi {
        let mut workspace = WorkspaceUi::new();
        let keymap = Keymap::default();
        let now = std::time::Instant::now();
        workspace.begin_leader(now);
        let _ = workspace.handle_leader_key(&key(KeyCode::Char('v')), Some(snapshot), &keymap, now);
        let lines: Vec<String> = snapshot.panes[0].lines.clone();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        apply_test_history(&mut workspace, snapshot, &refs);
        workspace
    }

    #[test]
    fn visual_cursor_geometry_matrix_respects_status_chrome_headers_and_tiny_canvases() {
        let custom_borders = [
            BorderStyle::Rounded,
            BorderStyle::Minimal,
            BorderStyle::Hidden,
        ];
        let status_positions = [
            StatusPosition::Top,
            StatusPosition::Bottom,
            StatusPosition::Hidden,
        ];
        let sizes = [(80u16, 24u16), (30, 8), (19, 3), (8, 2), (4, 1)];
        for status in status_positions {
            for border in custom_borders {
                for header in [true, false] {
                    for (cols, rows) in sizes {
                        let mut ui = UiConfig::default();
                        ui.status.position = status;
                        ui.pane.border = border;
                        ui.pane.header = header;
                        let layout = ScreenLayout::new(&ui, cols, rows);
                        let outer = Rect::new(0, 0, cols, layout.content_rows);
                        let content = test_content_rect(&ui, outer);
                        let mut pane =
                            test_pane("p1", 1, "shell", true, outer, content, vec!["sh"]);
                        pane.cursor_x = 0;
                        pane.cursor_y = 0;
                        let mut snapshot = test_snapshot(vec![pane]);
                        snapshot.width = cols;
                        snapshot.height = layout.content_rows;
                        *snapshot.ui = ui.clone();
                        let workspace = visual_workspace(&snapshot);
                        assert_eq!(
                            workspace.mode(),
                            WorkspaceMode::Visual,
                            "status={status:?} border={border:?} header={header} size={cols}x{rows}"
                        );
                        let manager = Manager::new();
                        let help = HelpOverlay::new();
                        let mode = effective_mode(&help, &manager, &workspace);
                        let frame = build_frame_with_state(
                            &snapshot,
                            &manager,
                            &help,
                            &workspace,
                            mode,
                            cols,
                            rows,
                            true,
                            ColorMode::TrueColor,
                        );
                        let placement = pane_content_rect(&snapshot.panes[0], layout)
                            .expect("visual placement inside tiny canvas");
                        assert_eq!(frame.cursor, Some((placement.x, placement.y)));
                        let (x, y) = (placement.x, placement.y);
                        assert!(x < cols && y < rows);
                        assert_ne!(layout.status_row, Some(y));
                        assert!(
                            x >= content.x
                                && x < content.x + content.width
                                && y >= content.y + layout.content_offset_y
                                && y < content.y + layout.content_offset_y + content.height,
                            "cursor outside content for status={status:?} border={border:?} size={cols}x{rows}: ({x},{y}) content={content:?}"
                        );
                        let cell = frame.canvas.cell(x, y).expect("marker cell");
                        let theme = Theme::with_color_mode(&snapshot.ui, ColorMode::TrueColor);
                        assert_eq!(
                            cell.style.bg, theme.primary,
                            "status={status:?} border={border:?} header={header} size={cols}x{rows} at=({x},{y})"
                        );
                        assert!(cell.style.attrs & ATTR_UNDERLINE != 0);
                        assert!(frame.to_ansi(ColorMode::TrueColor).ends_with("\x1b[?25h"));
                        if border != BorderStyle::Hidden && content != outer {
                            assert!(
                                x > outer.x || y > outer.y + layout.content_offset_y,
                                "cursor landed on pane chrome"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn visual_cursor_wide_char_marker_and_cursor_restoration() {
        let left = Rect::new(0, 0, 40, 23);
        let left_content = Rect::new(2, 1, 37, 21);
        let mut pane = test_pane("p1", 1, "shell", true, left, left_content, vec!["A界B"]);
        pane.cursor_x = 1;
        pane.cursor_y = 0;
        pane.cursor_visible = true;
        let snapshot = test_snapshot(vec![pane]);
        let manager = Manager::new();
        let help = HelpOverlay::new();
        let mut workspace = visual_workspace(&snapshot);
        assert_eq!(
            workspace.visual().map(|visual| visual.cursor.pos()),
            Some(TextPos::new(0, 1))
        );
        let mode = effective_mode(&help, &manager, &workspace);
        let frame = build_frame_with_state(
            &snapshot,
            &manager,
            &help,
            &workspace,
            mode,
            80,
            24,
            true,
            ColorMode::TrueColor,
        );
        assert_eq!(frame.cursor, Some((3, 1)));
        let theme = Theme::with_color_mode(&snapshot.ui, ColorMode::TrueColor);
        let wide = frame.canvas.cell(3, 1).expect("wide marker");
        assert_eq!(wide.ch, '界');
        assert_eq!(wide.style.bg, theme.primary);
        let trailing = frame.canvas.cell(4, 1).expect("wide trailing cell");
        assert_eq!(trailing.ch, '\0');
        assert_eq!(trailing.style.bg, theme.primary);

        // Right moves to column 3 (skipping trailing column 2); left returns
        // to the wide start and never lands on the trailing half-cell.
        let now = std::time::Instant::now();
        workspace.handle_modal_key(&key(KeyCode::Right), Some(&snapshot), now, 10);
        assert_eq!(
            workspace.visual().map(|visual| visual.cursor.pos()),
            Some(TextPos::new(0, 3))
        );
        workspace.handle_modal_key(&key(KeyCode::Left), Some(&snapshot), now, 10);
        assert_eq!(
            workspace.visual().map(|visual| visual.cursor.pos()),
            Some(TextPos::new(0, 1))
        );

        // Escape restores the normal PTY cursor position and removes the
        // selection marker style from that cell.
        workspace.handle_modal_key(&key(KeyCode::Esc), Some(&snapshot), now, 10);
        assert_eq!(workspace.mode(), WorkspaceMode::Normal);
        let normal_mode = effective_mode(&help, &manager, &workspace);
        let normal = build_frame_with_state(
            &snapshot,
            &manager,
            &help,
            &workspace,
            normal_mode,
            80,
            24,
            true,
            ColorMode::TrueColor,
        );
        assert_eq!(normal.cursor, Some((3, 1)));
        let normal_cell = normal.canvas.cell(3, 1).expect("normal cursor cell");
        assert_eq!(normal_cell.ch, '界');
        assert_ne!(normal_cell.style.bg, theme.primary);

        // PTY cursor visibility and visual cursor are independent: an
        // application that hides its cursor still gets a visible visual
        // cursor, and hiding restores on exit.
        let mut hidden_pane = snapshot.panes[0].clone();
        hidden_pane.cursor_visible = false;
        let hidden_snapshot = test_snapshot(vec![hidden_pane]);
        let mut workspace = visual_workspace(&hidden_snapshot);
        let visual_mode = effective_mode(&help, &manager, &workspace);
        let frame = build_frame_with_state(
            &hidden_snapshot,
            &manager,
            &help,
            &workspace,
            visual_mode,
            80,
            24,
            true,
            ColorMode::TrueColor,
        );
        assert_eq!(frame.cursor, Some((3, 1)));
        workspace.handle_modal_key(&key(KeyCode::Esc), Some(&hidden_snapshot), now, 10);
        let normal_mode = effective_mode(&help, &manager, &workspace);
        let normal = build_frame_with_state(
            &hidden_snapshot,
            &manager,
            &help,
            &workspace,
            normal_mode,
            80,
            24,
            true,
            ColorMode::TrueColor,
        );
        assert_eq!(normal.cursor, None);
    }

    #[test]
    fn theme_presets_change_rendered_colors() {
        let mut snapshot = sample_snapshot();
        snapshot.ui.theme = ThemeConfig::from_preset(ThemePreset::Light);
        let manager = Manager::new();
        let frame = build_frame(&snapshot, &manager, 80, 24, true, ColorMode::TrueColor);
        let cell = frame.canvas.cell(0, 0).expect("cell");
        let light = Theme::with_color_mode(&snapshot.ui, ColorMode::TrueColor);
        assert_eq!(cell.style.bg, light.background);
    }
}
