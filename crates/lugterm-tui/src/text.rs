//! Shared terminal text document, cursor, selection, and search model.
//!
//! SCROLL, VISUAL, and SEARCH all operate on the same authoritative history
//! snapshot fetched from the server. Coordinate spaces are explicit:
//!
//! - **Absolute line**: `base_line + index` in this document. It is stable
//!   across incoming PTY output while the line stays retained in scrollback.
//! - **Column**: 0-based terminal display cell column within a row.
//! - **Viewport**: a window of `rows` rows starting at an absolute top line.
//!
//! Wide Unicode characters occupy two display columns and their continuation
//! cell is never presented as a cursor target.

use std::cmp::Ordering;

use lugterm_protocol::{HistoryLine, PaneHistory};
use unicode_width::UnicodeWidthChar;

/// A position in the pane's absolute scrollback/screen history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct TextPos {
    /// Absolute line number (`base_line` of the document plus index).
    pub line: u64,
    /// 0-based display column within the line.
    pub column: u16,
}

impl TextPos {
    /// Creates a text position.
    pub const fn new(line: u64, column: u16) -> Self {
        Self { line, column }
    }
}

/// Terminal viewport dimensions in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Viewport {
    /// Visible terminal columns.
    pub cols: u16,
    /// Visible terminal rows.
    pub rows: u16,
}

impl Viewport {
    /// Creates a viewport.
    pub const fn new(cols: u16, rows: u16) -> Self {
        Self { cols, rows }
    }
}

/// Active text selection granularity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionType {
    /// Individual character cells (vi style inclusive endpoint).
    #[default]
    Character,
    /// The word under the anchor/endpoint using tmux-like separators.
    Word,
    /// Complete logical lines, joining wrapped terminal rows.
    Line,
}

/// Independent cursor state for VISUAL mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextCursor {
    /// Target pane id.
    pub pane_id: String,
    /// Absolute terminal line.
    pub line: u64,
    /// 0-based display column (always a real selectable cell start).
    pub column: u16,
    /// Preferred column preserved during vertical movement.
    pub preferred_column: Option<u16>,
}

impl TextCursor {
    /// Builds a cursor positioned at `pos`.
    pub fn at(pane_id: impl Into<String>, pos: TextPos, preferred: Option<u16>) -> Self {
        Self {
            pane_id: pane_id.into(),
            line: pos.line,
            column: pos.column,
            preferred_column: preferred,
        }
    }

    /// Current text position.
    pub const fn pos(&self) -> TextPos {
        TextPos::new(self.line, self.column)
    }

    /// Sets the current position while optionally updating the preferred column.
    pub fn set(&mut self, pos: TextPos, keep_preferred: bool) {
        self.line = pos.line;
        self.column = pos.column;
        if !keep_preferred {
            self.preferred_column = Some(pos.column);
        }
    }
}

/// Explicit selection with anchor, endpoint, and selection type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextSelection {
    /// Fixed anchor where selection began.
    pub anchor: TextPos,
    /// Moving endpoint (usually the cursor position while extending).
    pub endpoint: TextPos,
    /// Selection granularity.
    pub kind: SelectionType,
}

/// A normalized inclusive/exclusive cell span on one absolute row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowSpan {
    /// Absolute line.
    pub line: u64,
    /// Inclusive start column.
    pub start: u16,
    /// Exclusive end column.
    pub end: u16,
}

/// A literal search match; `end` is exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatch {
    /// First matched cell.
    pub start: TextPos,
    /// Cell immediately after the last matched character.
    pub end: TextPos,
}

/// A character plus its display column and width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharCell {
    /// Character.
    pub ch: char,
    /// Start display column.
    pub column: u16,
    /// Display width (1 or 2).
    pub width: u16,
}

/// Immutable view of the server's authoritative terminal history for a pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneDocument {
    /// Pane id.
    pub pane_id: String,
    /// Terminal columns.
    pub cols: u16,
    /// Visible terminal rows.
    pub rows: u16,
    /// Absolute line of the first retained row.
    pub base_line: u64,
    /// Absolute line shown at the live viewport top.
    pub live_top_line: u64,
    /// Retained scrollback rows before the live grid.
    pub scrollback_len: usize,
    /// Content revision from the terminal.
    pub revision: u64,
    /// Live PTY cursor (column, row).
    pub live_cursor: (u16, u16),
    /// Rows oldest first, followed by the visible grid.
    pub lines: Vec<HistoryLine>,
}

impl PaneDocument {
    /// Builds a document from a protocol history response.
    pub fn from_history(history: PaneHistory) -> Self {
        let base_line = history
            .viewport_top_line
            .saturating_sub(history.scrollback_len as u64);
        let mut lines = history.lines;
        if lines.is_empty() {
            lines.push(HistoryLine {
                text: String::new(),
                ansi: String::new(),
                wrapped: false,
            });
        }
        Self {
            pane_id: history.pane_id,
            cols: history.cols.max(1),
            rows: history.rows.max(1),
            base_line,
            live_top_line: history.viewport_top_line.max(base_line),
            scrollback_len: history.scrollback_len,
            revision: history.revision,
            live_cursor: (history.cursor_x, history.cursor_y),
            lines,
        }
    }

    /// Number of retained rows.
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Absolute line of the last retained row.
    pub fn last_line(&self) -> u64 {
        self.base_line
            .saturating_add(self.lines.len().saturating_sub(1) as u64)
    }

    /// Returns a row by absolute line.
    pub fn line(&self, absolute: u64) -> Option<&HistoryLine> {
        let index = usize::try_from(absolute.checked_sub(self.base_line)?).ok()?;
        self.lines.get(index)
    }

    /// Converts an absolute line to a vector index.
    pub fn index_of(&self, absolute: u64) -> Option<usize> {
        usize::try_from(absolute.checked_sub(self.base_line)?)
            .ok()
            .filter(|index| *index < self.lines.len())
    }

    /// Row vector index of the live viewport top, clamped to available rows.
    pub fn live_top_index(&self) -> usize {
        self.index_of(self.live_top_line)
            .unwrap_or_else(|| self.lines.len().saturating_sub(self.rows as usize))
    }

    /// Maximum viewport top line for a viewport of `height` rows.
    pub fn max_top_line(&self, height: u16) -> u64 {
        let height = usize::from(height.max(1));
        let max_index = self.lines.len().saturating_sub(height);
        self.base_line.saturating_add(max_index as u64)
    }

    /// Clamps a viewport top line into retained bounds.
    pub fn clamp_top(&self, top: u64, height: u16) -> u64 {
        top.clamp(self.base_line, self.max_top_line(height))
    }

    /// Whether the row continues the previous row (terminal soft wrap).
    pub fn is_continuation(&self, absolute: u64) -> bool {
        self.line(absolute).is_some_and(|line| line.wrapped)
    }

    /// Returns character cells with display columns for one absolute line.
    pub fn char_cells(&self, absolute: u64) -> Vec<CharCell> {
        let Some(line) = self.line(absolute) else {
            return Vec::new();
        };
        let mut cells = Vec::new();
        let mut column = 0u16;
        for ch in line.text.chars() {
            let width = UnicodeWidthChar::width(ch).unwrap_or(0);
            if width == 0 {
                continue;
            }
            let width_u16 = u16::try_from(width).unwrap_or(1);
            cells.push(CharCell {
                ch,
                column,
                width: width_u16,
            });
            column = column.saturating_add(width_u16);
        }
        cells
    }

    /// Display width of a row's retained text.
    pub fn line_width(&self, absolute: u64) -> u16 {
        self.line(absolute).map_or(0, |line| {
            line.text
                .chars()
                .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(0))
                .sum::<usize>()
                .min(u16::MAX as usize) as u16
        })
    }

    /// Last valid cursor column on a line (start of the final character).
    pub fn max_cursor_column(&self, absolute: u64) -> u16 {
        let cells = self.char_cells(absolute);
        cells.last().map_or(0, |cell| cell.column)
    }

    /// Normalizes a position to a real selectable cell start within the document.
    pub fn normalize_pos(&self, pos: TextPos) -> Option<TextPos> {
        if self.lines.is_empty() {
            return None;
        }
        let line = pos.line.clamp(self.base_line, self.last_line());
        let cells = self.char_cells(line);
        let column = if cells.is_empty() {
            0
        } else {
            let col = pos.column.min(self.cols.saturating_sub(1));
            if let Some(cell) = cells
                .iter()
                .find(|cell| col >= cell.column && col < cell.column + cell.width)
            {
                cell.column
            } else if let Some(last) = cells.last() {
                if col < cells[0].column {
                    cells[0].column
                } else {
                    last.column
                }
            } else {
                0
            }
        };
        Some(TextPos::new(line, column))
    }

    /// Initial visual cursor from the live PTY cursor.
    pub fn live_cursor_pos(&self) -> TextPos {
        let line = self
            .live_top_line
            .saturating_add(u64::from(self.live_cursor.1));
        self.normalize_pos(TextPos::new(line, self.live_cursor.0))
            .unwrap_or(TextPos::new(self.live_top_line, 0))
    }

    /// First cursor position in the retained document.
    pub fn first_pos(&self) -> TextPos {
        TextPos::new(self.base_line, 0)
    }

    /// Last cursor position in the retained document.
    pub fn last_pos(&self) -> TextPos {
        let line = self.last_line();
        TextPos::new(line, self.max_cursor_column(line))
    }

    /// Moves the cursor left by one character on its line.
    pub fn move_left(&self, pos: TextPos) -> TextPos {
        let Some(pos) = self.normalize_pos(pos) else {
            return pos;
        };
        let cells = self.char_cells(pos.line);
        let index = cells.iter().position(|cell| cell.column == pos.column);
        match index.and_then(|idx| idx.checked_sub(1)) {
            Some(idx) => TextPos::new(pos.line, cells[idx].column),
            None => TextPos::new(pos.line, cells.first().map_or(0, |cell| cell.column)),
        }
    }

    /// Moves the cursor right by one character on its line.
    pub fn move_right(&self, pos: TextPos) -> TextPos {
        let Some(pos) = self.normalize_pos(pos) else {
            return pos;
        };
        let cells = self.char_cells(pos.line);
        let index = cells.iter().position(|cell| cell.column == pos.column);
        match index.and_then(|idx| cells.get(idx + 1)) {
            Some(cell) => TextPos::new(pos.line, cell.column),
            None => TextPos::new(pos.line, self.max_cursor_column(pos.line)),
        }
    }

    /// Moves the cursor up by `count` rows, preserving a preferred column.
    pub fn move_up(&self, pos: TextPos, preferred: Option<u16>, count: usize) -> TextPos {
        let Some(pos) = self.normalize_pos(pos) else {
            return pos;
        };
        let line = pos
            .line
            .saturating_sub(u64::try_from(count).unwrap_or(u64::MAX))
            .max(self.base_line);
        self.clamp_preferred(line, preferred.unwrap_or(pos.column))
    }

    /// Moves the cursor down by `count` rows, preserving a preferred column.
    pub fn move_down(&self, pos: TextPos, preferred: Option<u16>, count: usize) -> TextPos {
        let Some(pos) = self.normalize_pos(pos) else {
            return pos;
        };
        let line = pos
            .line
            .saturating_add(u64::try_from(count).unwrap_or(u64::MAX))
            .min(self.last_line());
        self.clamp_preferred(line, preferred.unwrap_or(pos.column))
    }

    /// Clamps a preferred column to a real character cell on `line`.
    pub fn clamp_preferred(&self, line: u64, column: u16) -> TextPos {
        let cells = self.char_cells(line);
        if cells.is_empty() {
            return TextPos::new(line, 0);
        }
        if let Some(cell) = cells
            .iter()
            .find(|cell| column >= cell.column && column < cell.column + cell.width)
        {
            return TextPos::new(line, cell.column);
        }
        // Pick the closest character start not exceeding the preferred column.
        let mut best = cells[0].column;
        for cell in &cells {
            if cell.column <= column {
                best = cell.column;
            }
        }
        TextPos::new(line, best)
    }

    /// Returns the character cell at exactly `pos` (normalized start).
    pub fn cell_at(&self, pos: TextPos) -> Option<CharCell> {
        let pos = self.normalize_pos(pos)?;
        self.char_cells(pos.line)
            .into_iter()
            .find(|cell| cell.column == pos.column)
    }

    /// Position immediately after the character at `pos`.
    pub fn after_cell(&self, pos: TextPos) -> TextPos {
        let Some(cell) = self.cell_at(pos) else {
            if pos.line < self.last_line() {
                return TextPos::new(pos.line + 1, 0);
            }
            return self.normalize_pos(pos).unwrap_or(pos);
        };
        let next_col = cell.column + cell.width;
        let line_width = self.line_width(pos.line);
        if next_col < line_width
            && let Some(next) = self
                .char_cells(pos.line)
                .into_iter()
                .find(|c| c.column >= next_col)
        {
            return TextPos::new(pos.line, next.column);
        }
        if pos.line < self.last_line() {
            TextPos::new(pos.line + 1, 0)
        } else {
            TextPos::new(pos.line, self.max_cursor_column(pos.line))
        }
    }

    /// Position of the previous character before `pos` in the document.
    pub fn prev_cell_pos(&self, pos: TextPos) -> Option<TextPos> {
        let pos = self.normalize_pos(pos)?;
        let cells = self.char_cells(pos.line);
        if let Some(prev) = cells.iter().rev().find(|cell| cell.column < pos.column) {
            return Some(TextPos::new(pos.line, prev.column));
        }
        if pos.line > self.base_line {
            let line = pos.line - 1;
            if self.line_width(line) > 0 {
                return Some(TextPos::new(line, self.max_cursor_column(line)));
            }
            return Some(TextPos::new(line, 0));
        }
        None
    }

    fn char_class(ch: char) -> CharClass {
        if ch.is_whitespace() {
            CharClass::Space
        } else if ch.is_alphanumeric() || ch == '_' {
            CharClass::Word
        } else {
            CharClass::Separator
        }
    }

    /// Move forward to the start of the next word `count` times.
    pub fn next_word(&self, pos: TextPos, count: usize) -> TextPos {
        let mut cur = self.normalize_pos(pos).unwrap_or(pos);
        for _ in 0..count.max(1) {
            let mut guard = self.lines.len().max(1) * 4 + 16;
            if let Some(cell) = self.cell_at(cur)
                && Self::char_class(cell.ch) != CharClass::Space
            {
                let class = Self::char_class(cell.ch);
                while guard > 0 {
                    guard -= 1;
                    let Some(cell) = self.cell_at(cur) else {
                        break;
                    };
                    if Self::char_class(cell.ch) != class {
                        break;
                    }
                    let next_col = cell.column + cell.width;
                    let width = self.line_width(cur.line);
                    if next_col < width {
                        cur = self
                            .char_cells(cur.line)
                            .into_iter()
                            .find(|c| c.column >= next_col)
                            .map_or(cur, |c| TextPos::new(cur.line, c.column));
                    } else if cur.line < self.last_line() && self.is_continuation(cur.line + 1) {
                        cur = TextPos::new(cur.line + 1, 0);
                    } else {
                        if cur.line < self.last_line() {
                            cur = TextPos::new(cur.line + 1, 0);
                        }
                        break;
                    }
                }
            }
            // Skip whitespace and empty rows.
            while guard > 0 {
                guard -= 1;
                match self.cell_at(cur) {
                    Some(cell) if Self::char_class(cell.ch) == CharClass::Space => {
                        cur = self.after_cell(cur);
                    }
                    Some(_) => break,
                    None => {
                        if cur.line >= self.last_line() {
                            break;
                        }
                        let next_line = cur.line + 1;
                        if self.line_width(cur.line) > 0 {
                            // Empty cell lookup only occurs at an empty row.
                        }
                        cur = TextPos::new(next_line, 0);
                    }
                }
            }
            cur = self.normalize_pos(cur).unwrap_or(cur);
        }
        cur
    }

    /// Move backward to the start of the previous word `count` times.
    pub fn previous_word(&self, pos: TextPos, count: usize) -> TextPos {
        let mut cur = self.normalize_pos(pos).unwrap_or(pos);
        for _ in 0..count.max(1) {
            let mut guard = self.lines.len().max(1) * 4 + 16;
            if let Some(cell) = self.cell_at(cur)
                && Self::char_class(cell.ch) != CharClass::Space
            {
                let class = Self::char_class(cell.ch);
                let start_of_current = self.expand_word_start(cur, class);
                if start_of_current != cur {
                    cur = start_of_current;
                    continue;
                }
            }
            // Move before current position, skipping whitespace.
            let mut found = None;
            while guard > 0 {
                guard -= 1;
                let Some(prev) = self.prev_cell_pos(cur) else {
                    break;
                };
                cur = prev;
                if let Some(cell) = self.cell_at(cur)
                    && Self::char_class(cell.ch) != CharClass::Space
                {
                    found = Some(cell);
                    break;
                }
            }
            if let Some(cell) = found {
                let class = Self::char_class(cell.ch);
                cur = self.expand_word_start(cur, class);
            }
        }
        cur
    }

    fn expand_word_start(&self, pos: TextPos, class: CharClass) -> TextPos {
        let mut cur = pos;
        let mut guard = self.lines.len().max(1) * 4 + 16;
        while guard > 0 {
            guard -= 1;
            let Some(prev) = self.prev_cell_pos(cur) else {
                break;
            };
            if prev.line != cur.line && !self.is_continuation(cur.line) {
                break;
            }
            let Some(cell) = self.cell_at(prev) else {
                break;
            };
            if Self::char_class(cell.ch) != class {
                break;
            }
            cur = prev;
        }
        cur
    }

    /// Move to the end of the current/next word `count` times.
    pub fn next_word_end(&self, pos: TextPos, count: usize) -> TextPos {
        let mut cur = self.normalize_pos(pos).unwrap_or(pos);
        for _ in 0..count.max(1) {
            let mut guard = self.lines.len().max(1) * 4 + 16;
            // If at the end of a word/separator, move one step before searching
            // for the next run.
            let mut moved_to_next = false;
            if let Some(cell) = self.cell_at(cur)
                && Self::char_class(cell.ch) != CharClass::Space
            {
                let class = Self::char_class(cell.ch);
                let next = self.step_same_word(cur, class);
                if next != cur {
                    cur = next;
                    moved_to_next = true;
                }
            }
            if !moved_to_next {
                // Move after current char (or next line) and skip whitespace.
                cur = self.after_cell(cur);
                while guard > 0 {
                    guard -= 1;
                    match self.cell_at(cur) {
                        Some(cell) if Self::char_class(cell.ch) == CharClass::Space => {
                            cur = self.after_cell(cur);
                        }
                        Some(_) => break,
                        None => {
                            if cur.line >= self.last_line() {
                                break;
                            }
                            cur = TextPos::new(cur.line + 1, 0);
                        }
                    }
                }
                if let Some(cell) = self.cell_at(cur)
                    && Self::char_class(cell.ch) != CharClass::Space
                {
                    let class = Self::char_class(cell.ch);
                    cur = self.step_same_word(cur, class);
                }
            }
            cur = self.normalize_pos(cur).unwrap_or(cur);
        }
        cur
    }

    fn step_same_word(&self, pos: TextPos, class: CharClass) -> TextPos {
        let mut cur = pos;
        let mut guard = self.lines.len().max(1) * 4 + 16;
        while guard > 0 {
            guard -= 1;
            let Some(cell) = self.cell_at(cur) else {
                break;
            };
            if Self::char_class(cell.ch) != class {
                break;
            }
            let next_col = cell.column + cell.width;
            let width = self.line_width(cur.line);
            if next_col < width {
                let Some(next) = self
                    .char_cells(cur.line)
                    .into_iter()
                    .find(|c| c.column >= next_col)
                else {
                    break;
                };
                if Self::char_class(next.ch) != class {
                    break;
                }
                cur = TextPos::new(cur.line, next.column);
            } else if cur.line < self.last_line() && self.is_continuation(cur.line + 1) {
                let next_line = cur.line + 1;
                let Some(first) = self.char_cells(next_line).into_iter().next() else {
                    break;
                };
                if Self::char_class(first.ch) != class {
                    break;
                }
                cur = TextPos::new(next_line, first.column);
            } else {
                break;
            }
        }
        cur
    }

    /// Finds the `count`th occurrence of `target` on the cursor's line.
    pub fn find_char(
        &self,
        pos: TextPos,
        target: char,
        forward: bool,
        count: usize,
    ) -> Option<TextPos> {
        let pos = self.normalize_pos(pos)?;
        let cells = self.char_cells(pos.line);
        let matches: Vec<CharCell> = if forward {
            cells
                .into_iter()
                .filter(|cell| cell.column > pos.column && cell.ch == target)
                .collect()
        } else {
            cells
                .into_iter()
                .rev()
                .filter(|cell| cell.column < pos.column && cell.ch == target)
                .collect()
        };
        matches
            .get(count.max(1).saturating_sub(1))
            .map(|cell| TextPos::new(pos.line, cell.column))
    }

    /// Returns the inclusive word span containing `pos`.
    pub fn word_span(&self, pos: TextPos) -> (TextPos, TextPos) {
        let Some(pos) = self.normalize_pos(pos) else {
            return (pos, pos);
        };
        let Some(cell) = self.cell_at(pos) else {
            return (pos, pos);
        };
        if Self::char_class(cell.ch) == CharClass::Space {
            // Select the whitespace run when the cursor is on whitespace.
            let mut start = pos;
            let mut end = pos;
            let mut guard = self.lines.len().max(1) * 4 + 16;
            while guard > 0 {
                guard -= 1;
                let Some(prev) = self.prev_cell_pos(start) else {
                    break;
                };
                let Some(prev_cell) = self.cell_at(prev) else {
                    break;
                };
                if Self::char_class(prev_cell.ch) != CharClass::Space {
                    break;
                }
                start = prev;
            }
            guard = self.lines.len().max(1) * 4 + 16;
            while guard > 0 {
                guard -= 1;
                let next_col = {
                    let Some(c) = self.cell_at(end) else {
                        break;
                    };
                    c.column + c.width
                };
                let width = self.line_width(end.line);
                let next = if next_col < width {
                    self.char_cells(end.line)
                        .into_iter()
                        .find(|c| c.column >= next_col)
                        .map(|c| TextPos::new(end.line, c.column))
                } else if end.line < self.last_line() {
                    Some(TextPos::new(end.line + 1, 0))
                } else {
                    None
                };
                let Some(next) = next else {
                    break;
                };
                let Some(next_cell) = self.cell_at(next) else {
                    break;
                };
                if Self::char_class(next_cell.ch) != CharClass::Space {
                    break;
                }
                end = next;
            }
            return (start, end);
        }
        let class = Self::char_class(cell.ch);
        let mut start = pos;
        let mut end = pos;
        let mut guard = self.lines.len().max(1) * 4 + 16;
        while guard > 0 {
            guard -= 1;
            let Some(prev) = self.prev_cell_pos(start) else {
                break;
            };
            if prev.line != start.line && !self.is_continuation(start.line) {
                break;
            }
            let Some(prev_cell) = self.cell_at(prev) else {
                break;
            };
            if Self::char_class(prev_cell.ch) != class {
                break;
            }
            start = prev;
        }
        guard = self.lines.len().max(1) * 4 + 16;
        while guard > 0 {
            guard -= 1;
            let Some(c) = self.cell_at(end) else {
                break;
            };
            let next_col = c.column + c.width;
            let width = self.line_width(end.line);
            let next = if next_col < width {
                self.char_cells(end.line)
                    .into_iter()
                    .find(|c| c.column >= next_col)
                    .map(|c| TextPos::new(end.line, c.column))
            } else if end.line < self.last_line() && self.is_continuation(end.line + 1) {
                self.char_cells(end.line + 1)
                    .into_iter()
                    .next()
                    .map(|cell| TextPos::new(end.line + 1, cell.column))
            } else {
                None
            };
            let Some(next) = next else {
                break;
            };
            let Some(next_cell) = self.cell_at(next) else {
                break;
            };
            if Self::char_class(next_cell.ch) != class {
                break;
            }
            end = next;
        }
        (start, end)
    }

    /// Finds the first/last row of the logical line containing `line`.
    pub fn logical_line_bounds(&self, line: u64) -> (u64, u64) {
        let line = line.clamp(self.base_line, self.last_line());
        let mut start = line;
        while start > self.base_line && self.is_continuation(start) {
            start -= 1;
        }
        let mut end = line;
        while end < self.last_line() && self.is_continuation(end + 1) {
            end += 1;
        }
        (start, end)
    }

    /// Normalized cell spans for selection rendering, `end` exclusive.
    pub fn selection_spans(&self, selection: &TextSelection) -> Vec<RowSpan> {
        if self.lines.is_empty() {
            return Vec::new();
        }
        let anchor = self
            .normalize_pos(selection.anchor)
            .unwrap_or(selection.anchor);
        let endpoint = self
            .normalize_pos(selection.endpoint)
            .unwrap_or(selection.endpoint);
        match selection.kind {
            SelectionType::Character => self.range_spans(anchor, endpoint, true),
            SelectionType::Word => {
                let (a_start, a_end) = self.word_span(anchor);
                let (b_start, b_end) = self.word_span(endpoint);
                let (start, end) = if a_start <= b_start {
                    (a_start, b_end)
                } else {
                    (b_start, a_end)
                };
                self.range_spans(start, end, true)
            }
            SelectionType::Line => {
                let low = anchor.line.min(endpoint.line);
                let high = anchor.line.max(endpoint.line);
                let (start_line, _) = self.logical_line_bounds(low);
                let (_, end_line) = self.logical_line_bounds(high);
                let mut spans = Vec::new();
                for line in start_line..=end_line {
                    spans.push(RowSpan {
                        line,
                        start: 0,
                        end: self.cols,
                    });
                }
                spans
            }
        }
    }

    fn range_spans(&self, a: TextPos, b: TextPos, inclusive: bool) -> Vec<RowSpan> {
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        let mut spans = Vec::new();
        for line in start.line..=end.line {
            let row_width = self.cols;
            let start_col = if line == start.line { start.column } else { 0 };
            let end_col = if line == end.line {
                let cell = self.cell_at(end);
                if inclusive {
                    cell.map_or(end.column.saturating_add(1), |c| c.column + c.width)
                } else {
                    end.column
                }
            } else {
                row_width
            };
            let start_col = start_col.min(row_width);
            let end_col = end_col.min(row_width);
            if end_col > start_col {
                spans.push(RowSpan {
                    line,
                    start: start_col,
                    end: end_col,
                });
            }
        }
        spans
    }

    /// Extracts the selected content, joining wrapped rows without newlines
    /// and preserving logical line distinctions.
    pub fn selection_text(&self, selection: &TextSelection) -> Option<String> {
        if self.lines.is_empty() {
            return None;
        }
        let anchor = self
            .normalize_pos(selection.anchor)
            .unwrap_or(selection.anchor);
        let endpoint = self
            .normalize_pos(selection.endpoint)
            .unwrap_or(selection.endpoint);
        match selection.kind {
            SelectionType::Line => {
                let low = anchor.line.min(endpoint.line);
                let high = anchor.line.max(endpoint.line);
                let (start_line, _) = self.logical_line_bounds(low);
                let (_, end_line) = self.logical_line_bounds(high);
                let mut out = String::new();
                let mut line = start_line;
                let mut logical_started = false;
                while line <= end_line {
                    let (logical_start, logical_end) = self.logical_line_bounds(line);
                    if logical_started {
                        out.push('\n');
                    }
                    logical_started = true;
                    out.push_str(&self.row_range_text(line, 0, self.cols, false));
                    for continuation in logical_start + 1..=logical_end {
                        if continuation > line {
                            out.push_str(&self.row_range_text(continuation, 0, self.cols, false));
                        }
                    }
                    line = logical_end + 1;
                }
                let trimmed = out.trim_end_matches([' ', '\t']).to_owned();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed)
                }
            }
            SelectionType::Character | SelectionType::Word => {
                let spans = self.selection_spans(selection);
                if spans.is_empty() {
                    return None;
                }
                let mut out = String::new();
                let mut previous_line: Option<u64> = None;
                for span in &spans {
                    if let Some(prev) = previous_line
                        && span.line != prev + 1
                    {
                        out.push('\n');
                    } else if let Some(prev) = previous_line
                        && span.line == prev + 1
                        && !self.is_continuation(span.line)
                    {
                        out.push('\n');
                    }
                    let row_text = self.row_range_text(span.line, span.start, span.end, true);
                    out.push_str(&row_text);
                    previous_line = Some(span.line);
                }
                let trimmed = out.trim_end_matches([' ', '\t']).to_owned();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed)
                }
            }
        }
    }

    /// Extracts characters in `[start_col, end_col)` from a row.
    fn row_range_text(&self, line: u64, start_col: u16, end_col: u16, _pad: bool) -> String {
        let Some(row) = self.line(line) else {
            return String::new();
        };
        let mut out = String::new();
        let mut column = 0u16;
        for ch in row.text.chars() {
            let width = UnicodeWidthChar::width(ch).unwrap_or(0);
            if width == 0 {
                continue;
            }
            let width_u16 = u16::try_from(width).unwrap_or(1);
            let char_end = column.saturating_add(width_u16);
            if char_end > start_col && column < end_col && column >= start_col {
                out.push(ch);
            }
            column = char_end;
        }
        out
    }

    /// Finds literal matches across the full retained history, joining
    /// wrapped rows into logical lines.
    pub fn find_matches(&self, query: &str, options: &SearchOptions) -> Vec<SearchMatch> {
        if query.is_empty() {
            return Vec::new();
        }
        let needle_lower: Vec<char> = if options.case_sensitive {
            Vec::new()
        } else {
            query.chars().flat_map(char::to_lowercase).collect()
        };
        let needle_chars: Vec<char> = if options.case_sensitive {
            query.chars().collect()
        } else {
            needle_lower.clone()
        };
        if needle_chars.is_empty() {
            return Vec::new();
        }
        let mut matches = Vec::new();
        let mut logical_start = self.base_line;
        while logical_start <= self.last_line() {
            let (start, end) = self.logical_line_bounds(logical_start);
            let mut chars: Vec<(char, TextPos, u16, char)> = Vec::new();
            for line in start..=end {
                for cell in self.char_cells(line) {
                    let folded: char = if options.case_sensitive {
                        cell.ch
                    } else {
                        cell.ch.to_lowercase().next().unwrap_or(cell.ch)
                    };
                    chars.push((cell.ch, TextPos::new(line, cell.column), cell.width, folded));
                }
            }
            let folded: Vec<char> = chars.iter().map(|entry| entry.3).collect();
            let mut index = 0usize;
            while index + needle_chars.len() <= chars.len() {
                let matched = (0..needle_chars.len())
                    .all(|offset| folded[index + offset] == needle_chars[offset]);
                if matched {
                    let start_entry = chars[index];
                    let last_entry = chars[index + needle_chars.len() - 1];
                    let before = if index > 0 {
                        Some(chars[index - 1].0)
                    } else {
                        None
                    };
                    let after = chars.get(index + needle_chars.len()).map(|entry| entry.0);
                    let word_boundary_ok = !options.whole_word
                        || (before.is_none_or(|ch| !is_word_char(ch))
                            && after.is_none_or(|ch| !is_word_char(ch)));
                    if word_boundary_ok {
                        matches.push(SearchMatch {
                            start: start_entry.1,
                            end: TextPos::new(
                                last_entry.1.line,
                                last_entry.1.column.saturating_add(last_entry.2),
                            ),
                        });
                    }
                    index += needle_chars.len();
                } else {
                    index += 1;
                }
            }
            logical_start = end + 1;
        }
        matches
    }

    /// Verifies whether a longer query extends a match starting at `start`.
    /// Used for incremental prefix search filtering without rescanning the
    /// whole scrollback on every typed character.
    pub fn match_at(
        &self,
        start: TextPos,
        query: &str,
        options: &SearchOptions,
    ) -> Option<SearchMatch> {
        if query.is_empty() {
            return None;
        }
        let start = self.normalize_pos(start)?;
        let needle_chars: Vec<char> = if options.case_sensitive {
            query.chars().collect()
        } else {
            query.chars().flat_map(char::to_lowercase).collect()
        };
        if needle_chars.is_empty() {
            return None;
        }
        let (logical_start, logical_end) = self.logical_line_bounds(start.line);
        let mut chars: Vec<(char, TextPos, u16, char)> = Vec::new();
        for line in logical_start..=logical_end {
            for cell in self.char_cells(line) {
                let folded = if options.case_sensitive {
                    cell.ch
                } else {
                    cell.ch.to_lowercase().next().unwrap_or(cell.ch)
                };
                chars.push((cell.ch, TextPos::new(line, cell.column), cell.width, folded));
            }
        }
        let start_index = chars.iter().position(|entry| entry.1 == start)?;
        if start_index + needle_chars.len() > chars.len() {
            return None;
        }
        let matches = needle_chars
            .iter()
            .enumerate()
            .all(|(offset, needle)| chars[start_index + offset].3 == *needle);
        if !matches {
            return None;
        }
        let before = start_index.checked_sub(1).map(|index| chars[index].0);
        let after = chars
            .get(start_index + needle_chars.len())
            .map(|entry| entry.0);
        if options.whole_word
            && !(before.is_none_or(|ch| !is_word_char(ch))
                && after.is_none_or(|ch| !is_word_char(ch)))
        {
            return None;
        }
        let last = chars[start_index + needle_chars.len() - 1];
        Some(SearchMatch {
            start,
            end: TextPos::new(last.1.line, last.1.column.saturating_add(last.2)),
        })
    }

    /// Incrementally filters previous matches when `query` extends `previous`
    /// with identical options. Returns `None` when a full rescan is required.
    pub fn filter_prefix_matches(
        &self,
        previous_query: &str,
        previous_matches: &[SearchMatch],
        query: &str,
        options: &SearchOptions,
    ) -> Option<Vec<SearchMatch>> {
        if options.whole_word
            || previous_query.is_empty()
            || query.len() <= previous_query.len()
            || !query.starts_with(previous_query)
        {
            return None;
        }
        let mut filtered = Vec::new();
        let mut next_allowed: Option<TextPos> = None;
        for old in previous_matches {
            if let Some(allowed) = next_allowed
                && old.start < allowed
            {
                continue;
            }
            if let Some(extended) = self.match_at(old.start, query, options) {
                next_allowed = Some(extended.end);
                filtered.push(extended);
            }
        }
        Some(filtered)
    }

    /// Converts a search match into row spans for rendering.
    pub fn match_spans(&self, search_match: &SearchMatch) -> Vec<RowSpan> {
        if search_match.start.line == search_match.end.line {
            let start = search_match.start.column.min(self.cols);
            let end = search_match.end.column.max(start).min(self.cols);
            return if end > start {
                vec![RowSpan {
                    line: search_match.start.line,
                    start,
                    end,
                }]
            } else {
                Vec::new()
            };
        }
        let mut spans = Vec::new();
        for line in search_match.start.line..=search_match.end.line {
            let start = if line == search_match.start.line {
                search_match.start.column.min(self.cols)
            } else {
                0
            };
            let end = if line == search_match.end.line {
                search_match.end.column.min(self.cols)
            } else {
                self.cols
            };
            if end > start {
                spans.push(RowSpan { line, start, end });
            }
        }
        spans
    }

    /// Whether `line` belongs to a wrapped logical line.
    pub fn logical_end_of(&self, line: u64) -> u64 {
        self.logical_line_bounds(line).1
    }
}

/// Search matching options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchOptions {
    /// Match case exactly when true.
    pub case_sensitive: bool,
    /// Require word boundaries around matches.
    pub whole_word: bool,
    /// Wrap navigation past the ends of history.
    pub wrap: bool,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            whole_word: false,
            wrap: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Space,
    Word,
    Separator,
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Compares two text positions.
pub fn compare_pos(a: TextPos, b: TextPos) -> Ordering {
    a.line.cmp(&b.line).then(a.column.cmp(&b.column))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(lines: &[(&str, bool)]) -> PaneDocument {
        let rows = lines
            .iter()
            .map(|(text, wrapped)| HistoryLine {
                text: (*text).to_owned(),
                ansi: (*text).to_owned(),
                wrapped: *wrapped,
            })
            .collect::<Vec<_>>();
        PaneDocument::from_history(PaneHistory {
            pane_id: "p1".to_owned(),
            cols: 20,
            rows: 5,
            scrollback_len: lines.len().saturating_sub(5),
            viewport_top_line: 10,
            base_line: 10,
            revision: 1,
            cursor_x: 0,
            cursor_y: 0,
            lines: rows,
        })
    }

    #[test]
    fn cursor_normalizes_wide_character_trailing_cells() {
        let d = doc(&[("a界b", false)]);
        assert_eq!(d.max_cursor_column(d.base_line), 3);
        assert_eq!(
            d.normalize_pos(TextPos::new(d.base_line, 2)),
            Some(TextPos::new(d.base_line, 1))
        );
        assert_eq!(
            d.move_right(TextPos::new(d.base_line, 1)),
            TextPos::new(d.base_line, 3)
        );
        assert_eq!(
            d.move_left(TextPos::new(d.base_line, 3)),
            TextPos::new(d.base_line, 1)
        );
    }

    #[test]
    fn word_motions_and_selection_follow_tmux_like_classes() {
        let d = doc(&[("foo bar-baz", false)]);
        let foo = TextPos::new(d.base_line, 0);
        let bar = d.next_word(foo, 1);
        assert_eq!(bar, TextPos::new(d.base_line, 4));
        let end_foo = d.next_word_end(foo, 1);
        assert_eq!(end_foo, TextPos::new(d.base_line, 2));
        let previous = d.previous_word(bar, 1);
        assert_eq!(previous, foo);
        let sel = TextSelection {
            anchor: foo,
            endpoint: TextPos::new(d.base_line, 2),
            kind: SelectionType::Character,
        };
        assert_eq!(d.selection_text(&sel).as_deref(), Some("foo"));
        let word_sel = TextSelection {
            anchor: TextPos::new(d.base_line, 5),
            endpoint: TextPos::new(d.base_line, 5),
            kind: SelectionType::Word,
        };
        assert_eq!(d.selection_text(&word_sel).as_deref(), Some("bar"));
    }

    #[test]
    fn line_selection_joins_wrapped_rows_and_copies_logical_lines() {
        let d = doc(&[("alpha", false), ("beta", true), ("gamma", false)]);
        let sel = TextSelection {
            anchor: TextPos::new(d.base_line, 0),
            endpoint: TextPos::new(d.base_line + 1, 0),
            kind: SelectionType::Line,
        };
        assert_eq!(d.selection_text(&sel).as_deref(), Some("alphabeta"));
        let logical = d.logical_line_bounds(d.base_line);
        assert_eq!(logical, (d.base_line, d.base_line + 1));
    }

    #[test]
    fn search_spans_wrapped_logical_lines_and_scales_to_large_scrollback() {
        let mut lines = Vec::with_capacity(10_500);
        lines.push(HistoryLine {
            text: "alpha ".to_owned(),
            ansi: "alpha ".to_owned(),
            wrapped: false,
        });
        lines.push(HistoryLine {
            text: "beta".to_owned(),
            ansi: "beta".to_owned(),
            wrapped: true,
        });
        for index in 0..10_000 {
            let text = if index % 1000 == 0 {
                format!("needle line {index}")
            } else {
                format!("filler line {index}")
            };
            lines.push(HistoryLine {
                ansi: text.clone(),
                text,
                wrapped: false,
            });
        }
        let doc = PaneDocument::from_history(PaneHistory {
            pane_id: "p1".to_owned(),
            cols: 80,
            rows: 24,
            scrollback_len: lines.len() - 24,
            viewport_top_line: (lines.len() - 24) as u64,
            base_line: 0,
            revision: 3,
            cursor_x: 0,
            cursor_y: 0,
            lines,
        });
        let options = SearchOptions::default();
        let wrapped = doc.find_matches("alpha beta", &options);
        assert_eq!(wrapped.len(), 1);
        assert_eq!(wrapped[0].start, TextPos::new(0, 0));
        assert_eq!(wrapped[0].end, TextPos::new(1, 4));
        let matches = doc.find_matches("needle", &options);
        assert_eq!(matches.len(), 10);
        assert_eq!(matches[0].start.line, 2);
        assert_eq!(matches[9].start.line, 9_002);
        let whole = SearchOptions {
            whole_word: true,
            ..options
        };
        assert_eq!(doc.find_matches("needle", &whole).len(), 10);
        // Incremental prefix filtering produces the same non-overlapping matches.
        let short = doc.find_matches("need", &options);
        let extended = doc
            .filter_prefix_matches("need", &short, "needle", &options)
            .expect("prefix search supported");
        assert_eq!(extended, matches);
        assert!(
            doc.filter_prefix_matches("needle", &matches, "ne", &options)
                .is_none()
        );
        assert!(
            doc.filter_prefix_matches("need", &short, "needle", &whole)
                .is_none(),
            "whole-word matching must rescan because boundaries depend on query end"
        );
    }

    #[test]
    fn search_handles_unicode_case_whole_word_and_multiple_matches() {
        let d = doc(&[("Foo foo food 世界", false), ("foo", false)]);
        let options = SearchOptions::default();
        let matches = d.find_matches("foo", &options);
        assert_eq!(matches.len(), 4);
        assert_eq!(matches[0].start, TextPos::new(d.base_line, 0));
        assert_eq!(matches[1].start, TextPos::new(d.base_line, 4));
        let whole = SearchOptions {
            whole_word: true,
            ..options
        };
        let matches = d.find_matches("foo", &whole);
        assert_eq!(matches.len(), 3);
        let sensitive = SearchOptions {
            case_sensitive: true,
            ..options
        };
        let matches = d.find_matches("Foo", &sensitive);
        assert_eq!(matches.len(), 1);
        let unicode = d.find_matches("世界", &options);
        assert_eq!(unicode.len(), 1);
        assert_eq!(unicode[0].start.column, 13);
        assert_eq!(unicode[0].end.column, 17);
        let unicode_whole = SearchOptions {
            case_sensitive: true,
            whole_word: true,
            wrap: true,
        };
        assert_eq!(d.find_matches("世界", &unicode_whole).len(), 1);
        let line = doc(&[("世界 foo", false)]);
        assert_eq!(line.find_matches("世界", &unicode_whole).len(), 1);
    }
}
