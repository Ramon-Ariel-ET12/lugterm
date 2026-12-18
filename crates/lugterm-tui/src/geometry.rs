//! Shared TUI geometry and coordinate transformations.
//!
//! Coordinate spaces used across the workspace and renderer:
//!
//! - **Workspace coordinates**: origin at the top-left of the pane workspace
//!   (the area assigned to panes, excluding the status bar). `Snapshot`
//!   dimensions and `PaneView` `x`/`y`/`width`/`height` and
//!   `content_x`/`content_y`/`content_width`/`content_height` are workspace
//!   coordinates.
//! - **Screen coordinates**: the actual terminal canvas (`cols` x `rows`).
//!   When the status bar is visible at the top, workspace coordinates are
//!   shifted down by one row (`content_offset_y`); a bottom status bar leaves
//!   the offset at zero and reserves the last row.
//! - **Content-local cell coordinates**: a 0-based `(column, row)` relative
//!   to the pane's visible content viewport (`PaneView::content_*`).
//!   Terminal/PTY cursor coordinates and the visible terminal grid rows share
//!   this origin and stay inside this viewport.
//! - **Scrollback coordinates**: not used by visual mode. Visual selection is
//!   explicitly viewport-local; copy mode owns scrollback capture. A pane's
//!   `viewport_top_line` identifies which absolute terminal line is at local
//!   row zero so visual cursors can follow content across full-screen scrolls
//!   without confusing screen rows with scrollback indices.
//!
//! All transformations between these spaces live in this module so the
//! renderer and workspace state machine share one deterministic definition.

use lugterm_config::{StatusPosition, UiConfig};
use lugterm_layout::Rect;
use lugterm_protocol::PaneView;
use unicode_width::UnicodeWidthChar;

use crate::ansi::parse_ansi_line;

/// Whether the status bar fits and is configured visible.
pub fn status_visible(ui: &UiConfig, cols: u16, rows: u16) -> bool {
    let cols = cols.max(1);
    let rows = rows.max(1);
    ui.status.position != StatusPosition::Hidden && cols >= 20 && rows >= 3
}

/// Screen-space layout derived from UI configuration and terminal dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenLayout {
    /// Terminal columns.
    pub cols: u16,
    /// Terminal rows.
    pub rows: u16,
    /// Whether the status bar is rendered.
    pub status_visible: bool,
    /// Canvas row occupied by the status bar, when visible.
    pub status_row: Option<u16>,
    /// Number of rows available to panes.
    pub content_rows: u16,
    /// Vertical shift from workspace coordinates to screen coordinates.
    pub content_offset_y: u16,
}

impl ScreenLayout {
    /// Computes the screen layout for a terminal canvas.
    pub fn new(ui: &UiConfig, cols: u16, rows: u16) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        let show_status = status_visible(ui, cols, rows);
        let status_height = u16::from(show_status);
        let content_rows = rows.saturating_sub(status_height);
        let content_offset_y = if show_status && ui.status.position == StatusPosition::Top {
            1
        } else {
            0
        };
        let status_row = if show_status {
            Some(if ui.status.position == StatusPosition::Top {
                0
            } else {
                rows.saturating_sub(1)
            })
        } else {
            None
        };
        Self {
            cols,
            rows,
            status_visible: show_status,
            status_row,
            content_rows,
            content_offset_y,
        }
    }

    /// Workspace rectangle in screen coordinates.
    pub const fn workspace_rect(self) -> Rect {
        Rect::new(0, self.content_offset_y, self.cols, self.content_rows)
    }
}

/// A 0-based cell inside a pane's visible content viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellPos {
    /// Column relative to the pane content viewport.
    pub column: u16,
    /// Row relative to the pane content viewport (visible terminal row).
    pub row: u16,
}

impl CellPos {
    /// Creates a content-local cell position.
    pub const fn new(column: u16, row: u16) -> Self {
        Self { column, row }
    }
}

/// A resolved visible visual cursor position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisualCursorPlacement {
    /// Content-local cell actually rendered.
    pub cell: CellPos,
    /// Screen coordinate (column, row).
    pub screen: (u16, u16),
}

/// Pane dimensions in content-local cells.
pub fn pane_content_size(pane: &PaneView) -> Option<(u16, u16)> {
    (pane.content_width > 0 && pane.content_height > 0)
        .then_some((pane.content_width, pane.content_height))
}

/// Pane card rectangle in screen coordinates, clipped to the canvas content
/// area (never the status bar).
pub fn pane_card_rect(pane: &PaneView, layout: ScreenLayout) -> Option<Rect> {
    if pane.x >= layout.cols || pane.y >= layout.content_rows {
        return None;
    }
    let card_x = pane.x;
    let card_y = pane.y.saturating_add(layout.content_offset_y);
    let card_w = pane.width.min(layout.cols.saturating_sub(card_x));
    let card_h = pane.height.min(layout.content_rows.saturating_sub(pane.y));
    if card_w == 0 || card_h == 0 {
        return None;
    }
    Some(Rect::new(card_x, card_y, card_w, card_h))
}

/// Clips a pane's outer card and workspace content viewport to the screen
/// workspace, returning the selectable content rectangle in screen
/// coordinates.
pub fn clip_pane_content(outer: Rect, content: Rect, layout: ScreenLayout) -> Option<Rect> {
    if outer.x >= layout.cols || outer.y >= layout.content_rows {
        return None;
    }
    let card_x = outer.x;
    let card_y = outer.y.saturating_add(layout.content_offset_y);
    let card_w = outer.width.min(layout.cols.saturating_sub(card_x));
    let card_h = outer
        .height
        .min(layout.content_rows.saturating_sub(outer.y));
    if card_w == 0 || card_h == 0 {
        return None;
    }
    let content_x = content.x;
    let content_y = content.y.saturating_add(layout.content_offset_y);
    let content_w = content
        .width
        .min(card_x.saturating_add(card_w).saturating_sub(content_x));
    let content_h = content
        .height
        .min(card_y.saturating_add(card_h).saturating_sub(content_y));
    if content_w == 0 || content_h == 0 {
        return None;
    }
    Some(Rect::new(content_x, content_y, content_w, content_h))
}

/// Pane content viewport in screen coordinates, clipped to the pane card and
/// workspace content area. This is the only selectable region for visual mode.
pub fn pane_content_rect(pane: &PaneView, layout: ScreenLayout) -> Option<Rect> {
    clip_pane_content(
        Rect::new(pane.x, pane.y, pane.width, pane.height),
        Rect::new(
            pane.content_x,
            pane.content_y,
            pane.content_width,
            pane.content_height,
        ),
        layout,
    )
}

/// Returns the display spans `(start_column, width)` actually drawn for a
/// pane row, using the same ANSI parsing and clipping rules as the renderer.
fn rendered_row_spans(pane: &PaneView, row: u16, max_width: u16) -> Vec<(u16, u16)> {
    let mut spans = Vec::new();
    let mut cursor_x = 0u16;
    let Some(line) = pane.lines.get(usize::from(row)) else {
        return spans;
    };
    for parsed in parse_ansi_line(line) {
        let ch = if parsed.ch.is_control() {
            ' '
        } else {
            parsed.ch
        };
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            continue;
        }
        let width_u16 = u16::try_from(width).unwrap_or(1);
        if cursor_x.saturating_add(width_u16) > max_width {
            break;
        }
        spans.push((cursor_x, width_u16));
        cursor_x = cursor_x.saturating_add(width_u16);
    }
    spans
}

/// Normalizes a column so it never lands on the trailing half of a wide
/// character and stays inside `0..max_width`.
fn normalize_rendered_column(pane: &PaneView, row: u16, column: u16, max_width: u16) -> u16 {
    let column = column.min(max_width.saturating_sub(1));
    for (start, width) in rendered_row_spans(pane, row, max_width) {
        if column >= start && column < start.saturating_add(width) {
            return start;
        }
    }
    column
}

/// Clamps and normalizes a content-local cell into the visible pane content
/// bounds, adjusting off trailing halves of double-width characters.
pub fn normalize_cell(
    pane: &PaneView,
    cell: CellPos,
    max_width: u16,
    max_height: u16,
) -> Option<CellPos> {
    if max_width == 0 || max_height == 0 {
        return None;
    }
    let row = cell.row.min(max_height.saturating_sub(1));
    let column = normalize_rendered_column(pane, row, cell.column, max_width);
    Some(CellPos::new(column, row))
}

/// Returns the display width (1 or 2) of the cell at the given position.
pub fn cell_width_at(pane: &PaneView, cell: CellPos, max_width: u16) -> u16 {
    if max_width == 0 {
        return 1;
    }
    let normalized = normalize_rendered_column(pane, cell.row, cell.column, max_width);
    if let Some((_, width)) = rendered_row_spans(pane, cell.row, max_width)
        .into_iter()
        .find(|(start, _)| *start == normalized)
    {
        width.max(1)
    } else {
        1
    }
}

/// The initial visual cursor for a pane: the PTY cursor position when it is
/// inside the visible content viewport, clamped and Unicode-normalized.
pub fn initial_visual_cell(pane: &PaneView) -> Option<CellPos> {
    let (width, height) = pane_content_size(pane)?;
    normalize_cell(
        pane,
        CellPos::new(pane.cursor_x.min(width - 1), pane.cursor_y.min(height - 1)),
        width,
        height,
    )
}

/// Moves one content cell in a cardinal direction within the same pane.
///
/// Returns `None` when the requested movement would leave the pane's content
/// bounds; the caller may then transition to an adjacent pane or report the
/// boundary. Double-width characters are stepped over as a single cell so the
/// cursor never lands on a trailing half-cell.
pub fn move_cell(
    pane: &PaneView,
    cell: CellPos,
    direction: lugterm_layout::Direction,
    max_width: u16,
    max_height: u16,
) -> Option<CellPos> {
    use lugterm_layout::Direction;
    let current = normalize_cell(pane, cell, max_width, max_height)?;
    let next = match direction {
        Direction::Left => {
            if current.column == 0 {
                return None;
            }
            CellPos::new(current.column - 1, current.row)
        }
        Direction::Right => {
            let width = cell_width_at(pane, current, max_width).max(1);
            if current.column.saturating_add(width) >= max_width {
                return None;
            }
            CellPos::new(current.column.saturating_add(width), current.row)
        }
        Direction::Up => {
            if current.row == 0 {
                return None;
            }
            CellPos::new(current.column, current.row - 1)
        }
        Direction::Down => {
            if current.row.saturating_add(1) >= max_height {
                return None;
            }
            CellPos::new(current.column, current.row + 1)
        }
    };
    normalize_cell(pane, next, max_width, max_height)
}

/// Resolves a content-local cell to its screen coordinate within the clipped
/// pane content viewport. The returned cell is the normalized cell that must
/// be drawn and may differ from the input when geometry changed transiently.
pub fn visual_cursor_screen(
    pane: &PaneView,
    layout: ScreenLayout,
    cell: CellPos,
) -> Option<VisualCursorPlacement> {
    let content = pane_content_rect(pane, layout)?;
    let local = normalize_cell(pane, cell, content.width, content.height)?;
    let x = content.x.checked_add(local.column)?;
    let y = content.y.checked_add(local.row)?;
    if x >= layout.cols || y >= layout.rows || layout.status_row == Some(y) {
        return None;
    }
    Some(VisualCursorPlacement {
        cell: local,
        screen: (x, y),
    })
}

/// Converts a content-local cell in workspace coordinates (without status
/// offset) for pane transitions and tests.
pub fn workspace_cell_origin(pane: &PaneView) -> (u16, u16) {
    (pane.content_x, pane.content_y)
}

/// Tests whether a screen coordinate lies inside a pane's selectable content
/// viewport.
pub fn hit_test_pane_content(
    panes: &[PaneView],
    layout: ScreenLayout,
    x: u16,
    y: u16,
) -> Option<(&PaneView, CellPos)> {
    for pane in panes {
        let Some(content) = pane_content_rect(pane, layout) else {
            continue;
        };
        if x >= content.x
            && x < content.x.saturating_add(content.width)
            && y >= content.y
            && y < content.y.saturating_add(content.height)
        {
            return Some((
                pane,
                CellPos::new(x.saturating_sub(content.x), y.saturating_sub(content.y)),
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use lugterm_config::UiConfig;
    use lugterm_protocol::ProcessActivity;

    fn pane(lines: &[&str]) -> PaneView {
        PaneView {
            id: "p1".to_owned(),
            x: 0,
            y: 0,
            width: 30,
            height: 12,
            active: true,
            zoomed: false,
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            cursor_x: 0,
            cursor_y: 0,
            cursor_visible: true,
            app_cursor: false,
            index: 1,
            title: "shell".to_owned(),
            cwd: None,
            marked: false,
            activity: ProcessActivity::default(),
            content_x: 2,
            content_y: 1,
            content_width: 27,
            content_height: 10,
            viewport_top_line: 0,
            revision: 0,
            scrollback_len: 0,
            total_lines: 10,
        }
    }

    #[test]
    fn status_offsets_account_for_top_bottom_hidden_and_small_terminals() {
        let mut ui = UiConfig::default();
        let bottom = ScreenLayout::new(&ui, 80, 24);
        assert!(bottom.status_visible);
        assert_eq!(bottom.content_offset_y, 0);
        assert_eq!(bottom.content_rows, 23);
        assert_eq!(bottom.status_row, Some(23));

        ui.status.position = StatusPosition::Top;
        let top = ScreenLayout::new(&ui, 80, 24);
        assert!(top.status_visible);
        assert_eq!(top.content_offset_y, 1);
        assert_eq!(top.content_rows, 23);
        assert_eq!(top.status_row, Some(0));

        ui.status.position = StatusPosition::Hidden;
        let hidden = ScreenLayout::new(&ui, 80, 24);
        assert!(!hidden.status_visible);
        assert_eq!(hidden.content_offset_y, 0);
        assert_eq!(hidden.content_rows, 24);
        assert_eq!(hidden.status_row, None);

        let tiny = ScreenLayout::new(&UiConfig::default(), 10, 2);
        assert!(!tiny.status_visible);
        assert_eq!(tiny.content_rows, 2);
    }

    #[test]
    fn pane_content_excludes_chrome_and_status_rows() {
        let mut ui = UiConfig::default();
        ui.status.position = StatusPosition::Top;
        let layout = ScreenLayout::new(&ui, 80, 24);
        let pane = pane(&["hello"]);
        let content = pane_content_rect(&pane, layout).expect("content");
        assert_eq!(content, Rect::new(2, 2, 27, 10));
        assert_eq!(
            visual_cursor_screen(&pane, layout, CellPos::new(0, 0)).map(|p| p.screen),
            Some((2, 2))
        );
        // Status row itself is never selectable.
        assert!(hit_test_pane_content(std::slice::from_ref(&pane), layout, 2, 0).is_none());
        assert!(hit_test_pane_content(std::slice::from_ref(&pane), layout, 1, 2).is_none());
        assert!(hit_test_pane_content(std::slice::from_ref(&pane), layout, 29, 2).is_none());
    }

    #[test]
    fn wide_char_navigation_skips_trailing_cells() {
        let pane = pane(&["A界B", "界"]);
        let width = pane.content_width;
        let height = pane.content_height;
        // Columns: A=0, 界=1..2, B=3.
        let at_a = normalize_cell(&pane, CellPos::new(0, 0), width, height).unwrap();
        assert_eq!(at_a, CellPos::new(0, 0));
        let at_wide = move_cell(&pane, at_a, lugterm_layout::Direction::Right, width, height)
            .expect("wide start");
        assert_eq!(at_wide, CellPos::new(1, 0));
        // A trailing half-cell normalizes back to the wide character start.
        assert_eq!(
            normalize_cell(&pane, CellPos::new(2, 0), width, height),
            Some(CellPos::new(1, 0))
        );
        let at_b = move_cell(
            &pane,
            at_wide,
            lugterm_layout::Direction::Right,
            width,
            height,
        )
        .expect("B");
        assert_eq!(at_b, CellPos::new(3, 0));
        let back = move_cell(&pane, at_b, lugterm_layout::Direction::Left, width, height)
            .expect("wide start from right");
        assert_eq!(back, CellPos::new(1, 0));
        // Vertical movement onto a row starting with a wide char normalizes
        // the same column to that character's start (columns 0 and 1).
        let below = move_cell(
            &pane,
            at_wide,
            lugterm_layout::Direction::Down,
            width,
            height,
        )
        .expect("down");
        assert_eq!(below, CellPos::new(0, 1));
        let at_col2_row1 = normalize_cell(&pane, CellPos::new(1, 1), width, height).unwrap();
        assert_eq!(at_col2_row1, CellPos::new(0, 1));
    }

    #[test]
    fn clamped_geometry_never_places_cursor_in_chrome_or_out_of_bounds() {
        let mut ui = UiConfig::default();
        ui.pane.border = lugterm_config::BorderStyle::Hidden;
        ui.pane.header = false;
        let layout = ScreenLayout::new(&ui, 80, 24);
        let mut pane = pane(&["abcdef"]);
        pane.content_x = 0;
        pane.content_y = 0;
        pane.content_width = 30;
        pane.content_height = 12;
        let placement = visual_cursor_screen(&pane, layout, CellPos::new(999, 999)).unwrap();
        assert_eq!(placement.cell, CellPos::new(29, 11));
        assert_eq!(placement.screen, (29, 11));

        // A pane clipped by a very short terminal clamps into visible rows.
        let short = ScreenLayout::new(&UiConfig::default(), 20, 3);
        let placement = visual_cursor_screen(&pane, short, CellPos::new(5, 9)).unwrap();
        assert!(placement.screen.1 < short.content_rows);
        assert_ne!(short.status_row, Some(placement.screen.1));
    }
}
