//! VT terminal model used for pane capture and client rendering.
//!
//! This crate is a pure, synchronous screen model with no runtime or UI
//! dependencies beyond `vte` and `unicode-width`.
//!
//! This is a compact screen model implemented on top of the `vte` escape parser.
//! It supports the sequences needed by interactive shells and common TUI
//! programs: cursor movement, erase, scroll regions, SGR colors, alternate
//! screen, mouse/bracketed-paste mode tracking, titles, and status queries.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::collections::VecDeque;

use unicode_width::UnicodeWidthChar;
use vte::{Params, Perform};

const ATTR_BOLD: u8 = 1 << 0;
const ATTR_DIM: u8 = 1 << 1;
const ATTR_ITALIC: u8 = 1 << 2;
const ATTR_UNDERLINE: u8 = 1 << 3;
const ATTR_REVERSE: u8 = 1 << 4;

/// Terminal color value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// Default foreground/background.
    Default,
    /// xterm 256-color index.
    Indexed(u8),
    /// 24-bit RGB color.
    Rgb(u8, u8, u8),
}

/// One terminal cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// Character; `'\0'` marks the trailing half of a wide character.
    pub ch: char,
    /// Foreground color.
    pub fg: Color,
    /// Background color.
    pub bg: Color,
    /// Attribute bits.
    pub attrs: u8,
    /// Whether the cell was explicitly written rather than left blank.
    pub used: bool,
}

impl Cell {
    /// Blank cell with default colors.
    pub const fn blank() -> Self {
        Self {
            ch: ' ',
            fg: Color::Default,
            bg: Color::Default,
            attrs: 0,
            used: false,
        }
    }
}

/// One terminal row in scrollback order, including styling and wrap metadata.
///
/// `wrapped` means this row is a continuation of the previous row because the
/// logical line exceeded the terminal width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    /// Plain text with trailing blank cells removed (or full row when wrapped).
    pub text: String,
    /// ANSI SGR styled rendering of the row.
    pub ansi: String,
    /// Whether this row continues the previous row.
    pub wrapped: bool,
}

/// Full terminal state plus escape parser.
pub struct Terminal {
    parser: vte::Parser,
    screen: Screen,
}

impl Terminal {
    /// Creates a terminal with the given dimensions and scrollback limit.
    pub fn new(cols: usize, rows: usize, scrollback_limit: usize) -> Self {
        Self {
            parser: vte::Parser::new(),
            screen: Screen::new(cols, rows, scrollback_limit),
        }
    }

    /// Feeds bytes from the PTY and returns response bytes to write back.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<u8> {
        if !bytes.is_empty() {
            self.screen.revision = self.screen.revision.wrapping_add(1);
        }
        self.parser.advance(&mut self.screen, bytes);
        self.screen.take_responses()
    }

    /// Resizes the terminal grid, reflowing main-screen history when width changes.
    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.screen.revision = self.screen.revision.wrapping_add(1);
        self.screen.resize(cols, rows);
    }

    /// Current column count.
    pub fn cols(&self) -> usize {
        self.screen.cols
    }

    /// Current row count.
    pub fn rows(&self) -> usize {
        self.screen.rows
    }

    /// Cursor column.
    pub fn cursor_x(&self) -> usize {
        self.screen.cursor_x
    }

    /// Cursor row.
    pub fn cursor_y(&self) -> usize {
        self.screen.cursor_y
    }

    /// Cursor visibility.
    pub fn cursor_visible(&self) -> bool {
        self.screen.cursor_visible
    }

    /// Whether application cursor key mode (DECCKM) is active.
    pub fn application_cursor(&self) -> bool {
        self.screen.app_cursor
    }

    /// Whether bracketed paste mode is enabled.
    pub fn bracketed_paste(&self) -> bool {
        self.screen.bracketed_paste
    }

    /// Terminal window title from OSC 0/1/2.
    pub fn title(&self) -> &str {
        &self.screen.title
    }

    /// Absolute terminal line currently displayed at visible row zero.
    ///
    /// Changes when the visible grid scrolls; used by the TUI to keep a
    /// viewport cursor anchored to the same terminal line across scrolls.
    pub fn viewport_top_line(&self) -> u64 {
        self.screen.viewport_top_line
    }

    /// Returns the plain text of the screen and optionally scrollback.
    pub fn capture(&self, include_scrollback: bool, lines: Option<usize>) -> String {
        self.screen.capture(include_scrollback, lines)
    }

    /// Returns all history rows (scrollback oldest first, then the visible grid).
    pub fn history_rows(&self) -> Vec<HistoryRow> {
        self.screen.history_rows()
    }

    /// Number of rows currently retained in scrollback.
    pub fn scrollback_len(&self) -> usize {
        self.screen.scrollback.len()
    }

    /// Monotonic terminal content revision, bumped on feed, resize, and reset.
    pub fn revision(&self) -> u64 {
        self.screen.revision
    }

    /// Renders every row as an ANSI-styled string.
    pub fn render_ansi_lines(&self) -> Vec<String> {
        self.screen.render_ansi_lines()
    }

    /// Resets the terminal state.
    pub fn reset(&mut self) {
        let revision = self.screen.revision.wrapping_add(1);
        self.screen = Screen::new(
            self.screen.cols,
            self.screen.rows,
            self.screen.scrollback_limit,
        );
        self.screen.revision = revision;
    }
}

type SavedScreen = Option<(Vec<Vec<Cell>>, Vec<bool>, (usize, usize), u64)>;

struct Screen {
    cols: usize,
    rows: usize,
    grid: Vec<Vec<Cell>>,
    grid_wrapped: Vec<bool>,
    scrollback: VecDeque<Vec<Cell>>,
    scrollback_wrapped: VecDeque<bool>,
    scrollback_limit: usize,
    revision: u64,
    /// Absolute line number at visible row zero.
    viewport_top_line: u64,
    cursor_x: usize,
    cursor_y: usize,
    wrap_pending: bool,
    saved_cursor: (usize, usize),
    scroll_top: usize,
    scroll_bottom: usize,
    origin_mode: bool,
    auto_wrap: bool,
    cursor_visible: bool,
    alt_screen: bool,
    main_saved: SavedScreen,
    title: String,
    app_cursor: bool,
    bracketed_paste: bool,
    responses: Vec<u8>,
    current_fg: Color,
    current_bg: Color,
    current_attrs: u8,
}

impl Screen {
    fn new(cols: usize, rows: usize, scrollback_limit: usize) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            cols,
            rows,
            grid: vec![vec![Cell::blank(); cols]; rows],
            grid_wrapped: vec![false; rows],
            scrollback: VecDeque::new(),
            scrollback_wrapped: VecDeque::new(),
            scrollback_limit,
            revision: 0,
            viewport_top_line: 0,
            cursor_x: 0,
            cursor_y: 0,
            wrap_pending: false,
            saved_cursor: (0, 0),
            scroll_top: 0,
            scroll_bottom: rows - 1,
            origin_mode: false,
            auto_wrap: true,
            cursor_visible: true,
            alt_screen: false,
            main_saved: None,
            title: String::new(),
            app_cursor: false,
            bracketed_paste: false,
            responses: Vec::new(),
            current_fg: Color::Default,
            current_bg: Color::Default,
            current_attrs: 0,
        }
    }

    fn take_responses(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.responses)
    }

    fn resize(&mut self, cols: usize, rows: usize) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return;
        }
        if self.alt_screen {
            self.grid.resize_with(rows, || vec![Cell::blank(); cols]);
            for row in &mut self.grid {
                row.resize(cols, Cell::blank());
            }
            self.grid_wrapped.resize(rows, false);
            self.grid_wrapped.truncate(rows);
            self.grid_wrapped.fill(false);
            self.cols = cols;
            self.rows = rows;
            self.cursor_x = self.cursor_x.min(cols - 1);
            self.cursor_y = self.cursor_y.min(rows - 1);
            self.scroll_top = 0;
            self.scroll_bottom = rows - 1;
            self.wrap_pending = false;
            if let Some((main_grid, main_wrapped, cursor, top_line)) = &mut self.main_saved {
                let (mut reflowed, mut reflowed_wrapped) =
                    reflow_rows(main_grid, main_wrapped, cols);
                if reflowed.len() > rows {
                    let start = reflowed.len().saturating_sub(rows);
                    reflowed.drain(..start);
                    reflowed_wrapped.drain(..start);
                    *top_line = top_line.saturating_add(start as u64);
                }
                *main_grid = reflowed;
                *main_wrapped = reflowed_wrapped;
                cursor.0 = cursor.0.min(cols - 1);
                cursor.1 = cursor.1.min(rows - 1);
            }
            return;
        }

        let old_base = self
            .viewport_top_line
            .saturating_sub(self.scrollback.len() as u64);
        let old_cursor_row = self.scrollback.len() + self.cursor_y;
        let old_cursor_x = self.cursor_x;
        let mut old_rows: Vec<Vec<Cell>> = Vec::with_capacity(old_cursor_row + self.rows);
        let mut old_wrapped: Vec<bool> = Vec::with_capacity(old_cursor_row + self.rows);
        for index in 0..self.scrollback.len() {
            if let Some(row) = self.scrollback.get(index) {
                old_rows.push(row.clone());
                old_wrapped.push(self.scrollback_wrapped.get(index).copied().unwrap_or(false));
            }
        }
        old_rows.extend(self.grid.iter().cloned());
        old_wrapped.extend(self.grid_wrapped.iter().copied());

        // Group historical rows into logical lines using continuation flags.
        let mut groups: Vec<Vec<(Vec<Cell>, bool)>> = Vec::new();
        let mut row_group: Vec<(usize, usize)> = Vec::with_capacity(old_rows.len());
        for (index, row) in old_rows.into_iter().enumerate() {
            let wrapped = old_wrapped.get(index).copied().unwrap_or(false);
            if wrapped && !groups.is_empty() {
                let group_index = groups.len() - 1;
                let row_index = groups[group_index].len();
                groups[group_index].push((row, wrapped));
                row_group.push((group_index, row_index));
            } else {
                groups.push(vec![(row, false)]);
                row_group.push((groups.len() - 1, 0));
            }
        }

        let mut new_rows: Vec<Vec<Cell>> = Vec::new();
        let mut new_wrapped: Vec<bool> = Vec::new();
        let mut mapped_cursor = 0usize;
        let mut mapped_cursor_x = 0usize;
        let mut cursor_found = false;
        let cursor_group = row_group.get(old_cursor_row).copied();

        for (group_index, group) in groups.iter().enumerate() {
            let mut flat: Vec<Cell> = Vec::new();
            let mut row_offsets: Vec<usize> = Vec::with_capacity(group.len());
            for (row, _) in group {
                row_offsets.push(flat.len());
                let keep = row_used_len(row);
                flat.extend(row.iter().take(keep).copied());
            }
            let (wrapped_rows, offset_map) = wrap_cells(&flat, cols);
            let row_base = new_rows.len();
            if let Some((target_group, target_row)) = cursor_group
                && target_group == group_index
                && !cursor_found
            {
                let offset = row_offsets.get(target_row).copied().unwrap_or(0) + old_cursor_x;
                let (local_row, local_col) = offset_map
                    .get(offset)
                    .copied()
                    .unwrap_or((wrapped_rows.len().saturating_sub(1), 0));
                mapped_cursor = row_base + local_row;
                mapped_cursor_x = local_col.min(cols - 1);
                cursor_found = true;
            }
            for (row_index, row) in wrapped_rows.into_iter().enumerate() {
                new_rows.push(row);
                new_wrapped.push(row_index > 0);
            }
        }

        let new_total = new_rows.len();
        let desired_start = mapped_cursor.saturating_sub(self.cursor_y);
        let max_start = new_total.saturating_sub(rows);
        let start = desired_start.min(max_start);
        let mut new_scrollback = VecDeque::new();
        let mut new_scrollback_wrapped = VecDeque::new();
        for (index, row) in new_rows.iter().take(start).cloned().enumerate() {
            new_scrollback.push_back(row);
            new_scrollback_wrapped.push_back(new_wrapped.get(index).copied().unwrap_or(false));
        }
        let mut new_grid: Vec<Vec<Cell>> = new_rows.into_iter().skip(start).take(rows).collect();
        let mut new_grid_wrapped: Vec<bool> =
            new_wrapped.iter().skip(start).take(rows).copied().collect();
        while new_grid.len() < rows {
            new_grid.push(vec![Cell::blank(); cols]);
            new_grid_wrapped.push(false);
        }

        self.cols = cols;
        self.rows = rows;
        self.grid = new_grid;
        self.grid_wrapped = new_grid_wrapped;
        self.scrollback = new_scrollback;
        self.scrollback_wrapped = new_scrollback_wrapped;
        self.viewport_top_line = old_base.saturating_add(start as u64);
        while self.scrollback.len() > self.scrollback_limit {
            self.scrollback.pop_front();
            self.scrollback_wrapped.pop_front();
        }
        self.cursor_y = mapped_cursor.saturating_sub(start).min(rows - 1);
        self.cursor_x = mapped_cursor_x.min(cols - 1);
        self.scroll_top = 0;
        self.scroll_bottom = rows - 1;
        self.wrap_pending = false;
    }

    fn blank_row(&self) -> Vec<Cell> {
        vec![Cell::blank(); self.cols]
    }

    fn enter_alt_screen(&mut self, clear: bool) {
        if self.alt_screen {
            return;
        }
        self.main_saved = Some((
            self.grid.clone(),
            self.grid_wrapped.clone(),
            (self.cursor_x, self.cursor_y),
            self.viewport_top_line,
        ));
        self.alt_screen = true;
        self.viewport_top_line = 0;
        if clear {
            self.grid = vec![self.blank_row(); self.rows];
            self.grid_wrapped = vec![false; self.rows];
        }
        self.cursor_x = 0;
        self.cursor_y = 0;
        self.wrap_pending = false;
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
    }

    fn leave_alt_screen(&mut self) {
        if !self.alt_screen {
            return;
        }
        if let Some((grid, wrapped, (x, y), top_line)) = self.main_saved.take() {
            self.grid = grid;
            self.grid_wrapped = wrapped;
            self.grid_wrapped.resize(self.rows, false);
            self.grid_wrapped.truncate(self.rows);
            self.viewport_top_line = top_line;
            self.cursor_x = x.min(self.cols - 1);
            self.cursor_y = y.min(self.rows - 1);
        } else {
            self.grid = vec![self.blank_row(); self.rows];
            self.grid_wrapped = vec![false; self.rows];
            self.viewport_top_line = 0;
        }
        self.alt_screen = false;
        self.wrap_pending = false;
        self.scroll_top = 0;
        self.scroll_bottom = self.rows - 1;
    }

    fn scroll_up(&mut self, top: usize, bottom: usize) {
        if top > bottom || bottom >= self.rows {
            return;
        }
        if top == 0 && bottom == self.rows - 1 {
            self.viewport_top_line = self.viewport_top_line.saturating_add(1);
            if !self.alt_screen
                && self.scrollback_limit > 0
                && let Some(row) = self.grid.first().cloned()
            {
                let wrapped = self.grid_wrapped.first().copied().unwrap_or(false);
                self.scrollback.push_back(row);
                self.scrollback_wrapped.push_back(wrapped);
                while self.scrollback.len() > self.scrollback_limit {
                    self.scrollback.pop_front();
                    self.scrollback_wrapped.pop_front();
                }
            }
        }
        for y in top..bottom {
            self.grid[y] = self.grid[y + 1].clone();
            self.grid_wrapped[y] = self.grid_wrapped.get(y + 1).copied().unwrap_or(false);
        }
        self.grid[bottom] = self.blank_row();
        if let Some(flag) = self.grid_wrapped.get_mut(bottom) {
            *flag = false;
        }
    }

    fn scroll_down(&mut self, top: usize, bottom: usize) {
        if top > bottom || bottom >= self.rows {
            return;
        }
        if top == 0 && bottom == self.rows - 1 {
            self.viewport_top_line = self.viewport_top_line.saturating_sub(1);
        }
        for y in (top + 1..=bottom).rev() {
            self.grid[y] = self.grid[y - 1].clone();
            self.grid_wrapped[y] = self.grid_wrapped.get(y - 1).copied().unwrap_or(false);
        }
        self.grid[top] = self.blank_row();
        if let Some(flag) = self.grid_wrapped.get_mut(top) {
            *flag = false;
        }
    }

    fn line_feed(&mut self) {
        self.wrap_pending = false;
        if self.cursor_y == self.scroll_bottom {
            self.scroll_up(self.scroll_top, self.scroll_bottom);
        } else if self.cursor_y + 1 < self.rows {
            self.cursor_y += 1;
        }
        if let Some(flag) = self.grid_wrapped.get_mut(self.cursor_y) {
            *flag = false;
        }
    }

    fn wrap_line(&mut self) {
        self.line_feed();
        if let Some(flag) = self.grid_wrapped.get_mut(self.cursor_y) {
            *flag = true;
        }
    }

    fn put_char(&mut self, ch: char) {
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            return;
        }
        if self.wrap_pending && self.auto_wrap {
            self.cursor_x = 0;
            self.wrap_line();
        }
        if width > 1 && self.cursor_x + 1 >= self.cols {
            if self.auto_wrap {
                self.cursor_x = 0;
                self.wrap_line();
            } else {
                return;
            }
        }
        let y = self.cursor_y.min(self.rows - 1);
        let x = self.cursor_x.min(self.cols - 1);
        let cell = Cell {
            ch,
            fg: self.current_fg,
            bg: self.current_bg,
            attrs: self.current_attrs,
            used: true,
        };
        self.grid[y][x] = cell;
        if width > 1 && x + 1 < self.cols {
            let mut continuation = cell;
            continuation.ch = '\0';
            self.grid[y][x + 1] = continuation;
        }
        let advance = width.max(1);
        if x + advance >= self.cols {
            self.cursor_x = self.cols - 1;
            self.wrap_pending = self.auto_wrap;
        } else {
            self.cursor_x = x + advance;
            self.wrap_pending = false;
        }
    }

    fn erase_display(&mut self, mode: u16) {
        match mode {
            0 => {
                for x in self.cursor_x..self.cols {
                    self.grid[self.cursor_y][x] = Cell::blank();
                }
                for y in self.cursor_y + 1..self.rows {
                    self.grid[y] = self.blank_row();
                    if let Some(flag) = self.grid_wrapped.get_mut(y) {
                        *flag = false;
                    }
                }
            }
            1 => {
                for y in 0..self.cursor_y {
                    self.grid[y] = self.blank_row();
                    if let Some(flag) = self.grid_wrapped.get_mut(y) {
                        *flag = false;
                    }
                }
                for x in 0..=self.cursor_x.min(self.cols - 1) {
                    self.grid[self.cursor_y][x] = Cell::blank();
                }
            }
            2 | 3 => {
                for y in 0..self.rows {
                    self.grid[y] = self.blank_row();
                    if let Some(flag) = self.grid_wrapped.get_mut(y) {
                        *flag = false;
                    }
                }
                if mode == 3 {
                    self.scrollback.clear();
                    self.scrollback_wrapped.clear();
                }
            }
            _ => {}
        }
    }

    fn erase_line(&mut self, mode: u16) {
        let y = self.cursor_y;
        match mode {
            0 => {
                for x in self.cursor_x..self.cols {
                    self.grid[y][x] = Cell::blank();
                }
            }
            1 => {
                for x in 0..=self.cursor_x.min(self.cols - 1) {
                    self.grid[y][x] = Cell::blank();
                }
            }
            2 => {
                self.grid[y] = self.blank_row();
                if let Some(flag) = self.grid_wrapped.get_mut(y) {
                    *flag = false;
                }
            }
            _ => {}
        }
    }

    fn insert_lines(&mut self, count: usize) {
        let bottom = self.scroll_bottom;
        let top = self.cursor_y;
        if top > bottom {
            return;
        }
        for _ in 0..count.max(1) {
            for y in (top + 1..=bottom).rev() {
                self.grid[y] = self.grid[y - 1].clone();
                self.grid_wrapped[y] = self.grid_wrapped.get(y - 1).copied().unwrap_or(false);
            }
            self.grid[top] = self.blank_row();
            if let Some(flag) = self.grid_wrapped.get_mut(top) {
                *flag = false;
            }
        }
    }

    fn delete_lines(&mut self, count: usize) {
        let bottom = self.scroll_bottom;
        let top = self.cursor_y;
        if top > bottom {
            return;
        }
        for _ in 0..count.max(1) {
            for y in top..bottom {
                self.grid[y] = self.grid[y + 1].clone();
                self.grid_wrapped[y] = self.grid_wrapped.get(y + 1).copied().unwrap_or(false);
            }
            self.grid[bottom] = self.blank_row();
            if let Some(flag) = self.grid_wrapped.get_mut(bottom) {
                *flag = false;
            }
        }
    }

    fn insert_chars(&mut self, count: usize) {
        let y = self.cursor_y;
        let x = self.cursor_x;
        let count = count.max(1).min(self.cols - x);
        for _ in 0..count {
            self.grid[y].pop();
            self.grid[y].insert(x, Cell::blank());
        }
    }

    fn delete_chars(&mut self, count: usize) {
        let y = self.cursor_y;
        let x = self.cursor_x;
        let count = count.max(1).min(self.cols - x);
        for _ in 0..count {
            self.grid[y].remove(x);
            self.grid[y].push(Cell::blank());
        }
    }

    fn erase_chars(&mut self, count: usize) {
        let y = self.cursor_y;
        let x = self.cursor_x;
        let count = count.max(1).min(self.cols - x);
        for offset in 0..count {
            self.grid[y][x + offset] = Cell::blank();
        }
    }

    fn save_cursor(&mut self) {
        self.saved_cursor = (self.cursor_x, self.cursor_y);
    }

    fn restore_cursor(&mut self) {
        self.cursor_x = self.saved_cursor.0.min(self.cols - 1);
        self.cursor_y = self.saved_cursor.1.min(self.rows - 1);
        self.wrap_pending = false;
    }

    fn apply_sgr(&mut self, params: &Params) {
        let groups: Vec<&[u16]> = params.iter().collect();
        if groups.is_empty() {
            self.reset_sgr();
            return;
        }
        let mut index = 0;
        while index < groups.len() {
            let group = groups[index];
            let code = group[0];
            match code {
                0 => self.reset_sgr(),
                1 => self.current_attrs |= ATTR_BOLD,
                2 => self.current_attrs |= ATTR_DIM,
                3 => self.current_attrs |= ATTR_ITALIC,
                4 => self.current_attrs |= ATTR_UNDERLINE,
                7 => self.current_attrs |= ATTR_REVERSE,
                22 => self.current_attrs &= !(ATTR_BOLD | ATTR_DIM),
                23 => self.current_attrs &= !ATTR_ITALIC,
                24 => self.current_attrs &= !ATTR_UNDERLINE,
                27 => self.current_attrs &= !ATTR_REVERSE,
                30..=37 => self.current_fg = Color::Indexed((code - 30) as u8),
                39 => self.current_fg = Color::Default,
                40..=47 => self.current_bg = Color::Indexed((code - 40) as u8),
                49 => self.current_bg = Color::Default,
                90..=97 => self.current_fg = Color::Indexed((code - 90 + 8) as u8),
                100..=107 => self.current_bg = Color::Indexed((code - 100 + 8) as u8),
                38 | 48 => {
                    let is_fg = code == 38;
                    if let Some(color) = parse_extended_color(&groups, &mut index, group) {
                        if is_fg {
                            self.current_fg = color;
                        } else {
                            self.current_bg = color;
                        }
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }

    fn reset_sgr(&mut self) {
        self.current_fg = Color::Default;
        self.current_bg = Color::Default;
        self.current_attrs = 0;
    }

    fn history_rows(&self) -> Vec<HistoryRow> {
        let mut source: Vec<(&Vec<Cell>, bool)> =
            Vec::with_capacity(self.scrollback.len() + self.grid.len());
        for (index, row) in self.scrollback.iter().enumerate() {
            source.push((
                row,
                self.scrollback_wrapped.get(index).copied().unwrap_or(false),
            ));
        }
        for (index, row) in self.grid.iter().enumerate() {
            source.push((row, self.grid_wrapped.get(index).copied().unwrap_or(false)));
        }
        let mut rows = Vec::with_capacity(source.len());
        for (index, (row, wrapped)) in source.iter().enumerate() {
            let followed_by_wrap = source
                .get(index + 1)
                .is_some_and(|(_, next_wrapped)| *next_wrapped);
            rows.push(HistoryRow {
                text: if followed_by_wrap {
                    row_text_preserve(row)
                } else {
                    row_text(row)
                },
                ansi: render_row_ansi(row, ""),
                wrapped: *wrapped,
            });
        }
        rows
    }

    fn capture(&self, include_scrollback: bool, lines: Option<usize>) -> String {
        let mut all: Vec<String> = Vec::new();
        if include_scrollback {
            for row in &self.scrollback {
                all.push(row_text(row));
            }
        }
        for row in &self.grid {
            all.push(row_text(row));
        }
        while all.last().is_some_and(|line| line.trim_end().is_empty()) {
            all.pop();
        }
        if let Some(limit) = lines
            && all.len() > limit
        {
            all = all.split_off(all.len() - limit);
        }
        if all.is_empty() {
            String::new()
        } else {
            let mut out = all.join("\n");
            out.push('\n');
            out
        }
    }

    fn render_ansi_lines(&self) -> Vec<String> {
        self.grid
            .iter()
            .map(|row| render_row_ansi(row, &self.title))
            .collect()
    }
}

fn row_used_len(row: &[Cell]) -> usize {
    row.iter()
        .rposition(|cell| cell.used)
        .map_or(0, |index| index + 1)
}

/// Wraps a flat stream of cells into `cols`-wide rows while preserving wide
/// character pairing, returning per-cell destination offsets for cursor maps.
fn wrap_cells(cells: &[Cell], cols: usize) -> (Vec<Vec<Cell>>, Vec<(usize, usize)>) {
    let cols = cols.max(1);
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut map = vec![(0usize, 0usize); cells.len() + 1];
    let mut current = vec![Cell::blank(); cols];
    let mut row = 0usize;
    let mut col = 0usize;
    for (index, cell) in cells.iter().enumerate() {
        if cell.ch == '\0' {
            map[index] = (row, col.saturating_sub(1));
            continue;
        }
        let width = UnicodeWidthChar::width(cell.ch)
            .unwrap_or(1)
            .max(1)
            .min(cols);
        if col.saturating_add(width) > cols && col > 0 {
            rows.push(std::mem::replace(&mut current, vec![Cell::blank(); cols]));
            row = rows.len();
            col = 0;
        }
        map[index] = (row, col);
        current[col] = *cell;
        if width > 1 && col + 1 < cols {
            let mut continuation = *cell;
            continuation.ch = '\0';
            current[col + 1] = continuation;
        }
        col = (col + width).min(cols);
    }
    rows.push(current);
    map[cells.len()] = (row, col.saturating_sub(1).min(cols - 1));
    (rows, map)
}

fn reflow_rows(rows: &[Vec<Cell>], wrapped: &[bool], cols: usize) -> (Vec<Vec<Cell>>, Vec<bool>) {
    if rows.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut groups: Vec<Vec<(Vec<Cell>, bool)>> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let flag = wrapped.get(index).copied().unwrap_or(false);
        if flag && !groups.is_empty() {
            if let Some(group) = groups.last_mut() {
                group.push((row.clone(), true));
            }
        } else {
            groups.push(vec![(row.clone(), false)]);
        }
    }
    let mut out_rows = Vec::new();
    let mut out_wrapped = Vec::new();
    for group in groups {
        let mut flat = Vec::new();
        for (row, _) in &group {
            let keep = row_used_len(row);
            flat.extend(row.iter().take(keep).copied());
        }
        let (wrapped_rows, _) = wrap_cells(&flat, cols);
        for (index, row) in wrapped_rows.into_iter().enumerate() {
            out_rows.push(row);
            out_wrapped.push(index > 0);
        }
    }
    (out_rows, out_wrapped)
}

fn parse_extended_color(groups: &[&[u16]], index: &mut usize, group: &[u16]) -> Option<Color> {
    // Colon form arrives as a single subparameter group: 38;2;r;g;b or 38;5;n.
    if group.len() >= 5 && group[1] == 2 {
        return Some(Color::Rgb(
            u8::try_from(group[2].min(255)).ok()?,
            u8::try_from(group[3].min(255)).ok()?,
            u8::try_from(group[4].min(255)).ok()?,
        ));
    }
    if group.len() >= 3 && group[1] == 5 {
        return Some(Color::Indexed(u8::try_from(group[2].min(255)).ok()?));
    }
    // Semicolon form: the following parameter groups are color components.
    let selector = groups.get(*index + 1).map(|slice| slice[0])?;
    match selector {
        5 => {
            let value = groups.get(*index + 2).map(|slice| slice[0])?;
            *index += 2;
            Some(Color::Indexed(u8::try_from(value.min(255)).ok()?))
        }
        2 => {
            let r = groups.get(*index + 2).map(|slice| slice[0])?;
            let g = groups.get(*index + 3).map(|slice| slice[0])?;
            let b = groups.get(*index + 4).map(|slice| slice[0])?;
            *index += 4;
            Some(Color::Rgb(
                u8::try_from(r.min(255)).ok()?,
                u8::try_from(g.min(255)).ok()?,
                u8::try_from(b.min(255)).ok()?,
            ))
        }
        _ => None,
    }
}

fn row_text(row: &[Cell]) -> String {
    let mut out = String::with_capacity(row.len());
    for cell in row {
        if cell.ch != '\0' {
            out.push(cell.ch);
        }
    }
    out.trim_end().to_owned()
}

fn row_text_preserve(row: &[Cell]) -> String {
    let mut out = String::new();
    for cell in row.iter().take(row_used_len(row)) {
        if cell.ch != '\0' {
            out.push(cell.ch);
        }
    }
    out
}

fn render_row_ansi(row: &[Cell], _title: &str) -> String {
    let mut out = String::new();
    let mut current_fg = Color::Default;
    let mut current_bg = Color::Default;
    let mut current_attrs = 0u8;
    for cell in row {
        if cell.ch == '\0' {
            continue;
        }
        if cell.fg != current_fg || cell.bg != current_bg || cell.attrs != current_attrs {
            out.push_str("\x1b[0");
            if cell.attrs & ATTR_BOLD != 0 {
                out.push_str(";1");
            }
            if cell.attrs & ATTR_DIM != 0 {
                out.push_str(";2");
            }
            if cell.attrs & ATTR_ITALIC != 0 {
                out.push_str(";3");
            }
            if cell.attrs & ATTR_UNDERLINE != 0 {
                out.push_str(";4");
            }
            if cell.attrs & ATTR_REVERSE != 0 {
                out.push_str(";7");
            }
            push_color(&mut out, cell.fg, true);
            push_color(&mut out, cell.bg, false);
            out.push('m');
            current_fg = cell.fg;
            current_bg = cell.bg;
            current_attrs = cell.attrs;
        }
        if cell.ch.is_control() {
            out.push(' ');
        } else {
            out.push(cell.ch);
        }
    }
    out.push_str("\x1b[0m");
    out
}

fn push_color(out: &mut String, color: Color, foreground: bool) {
    let base = if foreground { 38 } else { 48 };
    match color {
        Color::Default => {}
        Color::Indexed(index) => {
            if index < 8 {
                let code = if foreground { 30 } else { 40 } + u16::from(index);
                out.push(';');
                out.push_str(&code.to_string());
            } else if index < 16 {
                let code = if foreground { 90 } else { 100 } + u16::from(index - 8);
                out.push(';');
                out.push_str(&code.to_string());
            } else {
                out.push_str(&format!(";{base};5;{index}"));
            }
        }
        Color::Rgb(r, g, b) => {
            out.push_str(&format!(";{base};2;{r};{g};{b}"));
        }
    }
}

impl Perform for Screen {
    fn print(&mut self, c: char) {
        self.put_char(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x08 => {
                self.wrap_pending = false;
                self.cursor_x = self.cursor_x.saturating_sub(1);
            }
            0x09 => {
                self.wrap_pending = false;
                let next = (self.cursor_x / 8 + 1) * 8;
                self.cursor_x = next.min(self.cols - 1);
            }
            0x0a..=0x0c => self.line_feed(),
            0x0d => {
                self.wrap_pending = false;
                self.cursor_x = 0;
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, action: char) {
        let groups: Vec<&[u16]> = params.iter().collect();
        let param = |index: usize, default: u16| -> u16 {
            groups
                .get(index)
                .and_then(|group| group.first())
                .copied()
                .map_or(default, |value| if value == 0 { default } else { value })
        };
        let private = intermediates.contains(&b'?');
        let secondary = intermediates.contains(&b'>');
        self.wrap_pending = false;
        match action {
            'A' => {
                self.cursor_y = self.cursor_y.saturating_sub(usize::from(param(0, 1)));
            }
            'B' | 'e' => {
                self.cursor_y = (self.cursor_y + usize::from(param(0, 1))).min(self.rows - 1);
            }
            'C' | 'a' => {
                self.cursor_x = (self.cursor_x + usize::from(param(0, 1))).min(self.cols - 1);
            }
            'D' => {
                self.cursor_x = self.cursor_x.saturating_sub(usize::from(param(0, 1)));
            }
            'E' => {
                self.cursor_y = (self.cursor_y + usize::from(param(0, 1))).min(self.rows - 1);
                self.cursor_x = 0;
            }
            'F' => {
                self.cursor_y = self.cursor_y.saturating_sub(usize::from(param(0, 1)));
                self.cursor_x = 0;
            }
            'G' | '`' => {
                self.cursor_x = (usize::from(param(0, 1)) - 1).min(self.cols - 1);
            }
            'd' => {
                self.cursor_y = (usize::from(param(0, 1)) - 1).min(self.rows - 1);
            }
            'H' | 'f' => {
                let row = usize::from(param(0, 1)) - 1;
                let col = usize::from(param(1, 1)) - 1;
                let base = if self.origin_mode { self.scroll_top } else { 0 };
                self.cursor_y = (base + row).min(self.rows - 1);
                self.cursor_x = col.min(self.cols - 1);
            }
            'J' => self.erase_display(param(0, 0)),
            'K' => self.erase_line(param(0, 0)),
            'L' => self.insert_lines(usize::from(param(0, 1))),
            'M' => self.delete_lines(usize::from(param(0, 1))),
            '@' => self.insert_chars(usize::from(param(0, 1))),
            'P' => self.delete_chars(usize::from(param(0, 1))),
            'X' => self.erase_chars(usize::from(param(0, 1))),
            'S' => {
                let count = usize::from(param(0, 1));
                for _ in 0..count {
                    self.scroll_up(self.scroll_top, self.scroll_bottom);
                }
            }
            'T' => {
                let count = usize::from(param(0, 1));
                for _ in 0..count {
                    self.scroll_down(self.scroll_top, self.scroll_bottom);
                }
            }
            'm' => self.apply_sgr(params),
            'r' => {
                let top = usize::from(param(0, 1)) - 1;
                let bottom = usize::from(param(1, self.rows as u16)) - 1;
                let bottom = bottom.min(self.rows - 1);
                if top <= bottom {
                    self.scroll_top = top;
                    self.scroll_bottom = bottom;
                    self.cursor_x = 0;
                    self.cursor_y = if self.origin_mode { top } else { 0 };
                }
            }
            's' => self.save_cursor(),
            'u' => self.restore_cursor(),
            'h' | 'l' => {
                let enable = action == 'h';
                if private {
                    for group in &groups {
                        match group[0] {
                            1 => self.app_cursor = enable,
                            6 => self.origin_mode = enable,
                            7 => self.auto_wrap = enable,
                            25 => self.cursor_visible = enable,
                            47 | 1047 => {
                                if enable {
                                    self.enter_alt_screen(false);
                                } else {
                                    self.leave_alt_screen();
                                }
                            }
                            1048 => {
                                if enable {
                                    self.save_cursor();
                                } else {
                                    self.restore_cursor();
                                }
                            }
                            1049 => {
                                if enable {
                                    self.save_cursor();
                                    self.enter_alt_screen(true);
                                } else {
                                    self.leave_alt_screen();
                                    self.restore_cursor();
                                }
                            }
                            2004 => self.bracketed_paste = enable,
                            1000 | 1002 | 1003 | 1006 => {}
                            _ => {}
                        }
                    }
                }
            }
            'n' => match param(0, 0) {
                5 => self.responses.extend_from_slice(b"\x1b[0n"),
                6 => {
                    let row = self.cursor_y + 1;
                    let col = self.cursor_x + 1;
                    self.responses
                        .extend_from_slice(format!("\x1b[{row};{col}R").as_bytes());
                }
                _ => {}
            },
            'c' => {
                if secondary {
                    self.responses.extend_from_slice(b"\x1b[>0;10;1c");
                } else {
                    self.responses.extend_from_slice(b"\x1b[?1;2c");
                }
            }
            'b' => {
                if let Some(ch) = self
                    .grid
                    .get(self.cursor_y)
                    .and_then(|row| row.get(self.cursor_x))
                    .map(|cell| cell.ch)
                    && ch != '\0'
                {
                    for _ in 0..param(0, 1) {
                        self.put_char(ch);
                    }
                }
            }
            _ => {}
        }
        let _ = private;
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, byte: u8) {
        self.wrap_pending = false;
        match byte {
            b'7' => self.save_cursor(),
            b'8' => self.restore_cursor(),
            b'D' => self.line_feed(),
            b'E' => {
                self.cursor_x = 0;
                self.line_feed();
            }
            b'M' => {
                if self.cursor_y == self.scroll_top {
                    self.scroll_down(self.scroll_top, self.scroll_bottom);
                } else {
                    self.cursor_y = self.cursor_y.saturating_sub(1);
                }
            }
            b'c' => {
                let cols = self.cols;
                let rows = self.rows;
                let limit = self.scrollback_limit;
                *self = Screen::new(cols, rows, limit);
            }
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, params: &[&[u8]], _bell_terminated: bool) {
        if params.len() >= 2 && matches!(params[0], b"0" | b"1" | b"2") {
            self.title = String::from_utf8_lossy(params[1]).into_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_text_and_captures() {
        let mut term = Terminal::new(10, 2, 10);
        term.feed(b"hello");
        assert_eq!(term.capture(false, None), "hello\n");
    }

    #[test]
    fn handles_cursor_position_and_clear() {
        let mut term = Terminal::new(10, 3, 10);
        term.feed(b"\x1b[2;3HX\x1b[2J");
        assert!(term.capture(false, None).trim().is_empty());
        term.feed(b"\x1b[1;1Htop\x1b[3;1Hbottom");
        let text = term.capture(false, None);
        assert!(text.contains("top"));
        assert!(text.contains("bottom"));
    }

    #[test]
    fn scrolls_into_scrollback() {
        let mut term = Terminal::new(5, 2, 10);
        term.feed(b"one\r\ntwo\r\nthree");
        let screen = term.capture(false, None);
        assert!(!screen.contains("one"));
        let full = term.capture(true, None);
        assert!(full.contains("one"));
        assert!(full.contains("three"));
    }

    #[test]
    fn handles_alt_screen_restore() {
        let mut term = Terminal::new(10, 2, 10);
        term.feed(b"main\x1b[?1049hALT\x1b[?1049l");
        assert!(term.capture(false, None).contains("main"));
        assert!(!term.capture(false, None).contains("ALT"));
    }

    #[test]
    fn responds_to_cursor_position_query() {
        let mut term = Terminal::new(10, 5, 10);
        let responses = term.feed(b"\x1b[2;4H\x1b[6n");
        assert_eq!(responses, b"\x1b[2;4R");
    }

    #[test]
    fn renders_ansi_with_colors() {
        let mut term = Terminal::new(5, 1, 10);
        term.feed(b"\x1b[31mred\x1b[0m");
        let lines = term.render_ansi_lines();
        assert!(lines[0].contains("\x1b[0;31m"));
        assert!(lines[0].contains("red"));
    }

    #[test]
    fn tracks_modes_and_title() {
        let mut term = Terminal::new(10, 2, 10);
        term.feed(b"\x1b[?1h\x1b[?2004h\x1b]0;my title\x07");
        assert!(term.application_cursor());
        assert!(term.bracketed_paste());
        assert_eq!(term.title(), "my title");
    }

    #[test]
    fn tracks_viewport_top_line_across_scroll_and_alt_screen() {
        let mut term = Terminal::new(5, 2, 10);
        assert_eq!(term.viewport_top_line(), 0);
        term.feed(b"one\r\ntwo\r\nthree");
        assert_eq!(term.viewport_top_line(), 1);
        term.feed(b"\x1b[?1049h");
        assert_eq!(term.viewport_top_line(), 0);
        term.feed(b"alt1\r\nalt2\r\nalt3");
        assert_eq!(term.viewport_top_line(), 1);
        term.feed(b"\x1b[?1049l");
        assert_eq!(term.viewport_top_line(), 1);
        term.feed(b"\r\nfour\r\nfive");
        assert_eq!(term.viewport_top_line(), 3);
    }

    #[test]
    fn resize_preserves_content() {
        let mut term = Terminal::new(10, 2, 10);
        term.feed(b"hello");
        term.resize(5, 3);
        assert!(term.capture(false, None).contains("hello"));
    }

    #[test]
    fn history_rows_include_scrollback_wraps_and_revision() {
        let mut term = Terminal::new(6, 2, 10);
        let before = term.revision();
        term.feed(b"abcdefghij");
        assert!(term.revision() > before);
        let rows = term.history_rows();
        assert!(rows.iter().any(|row| row.text.starts_with("abcdef")));
        assert!(
            rows.iter()
                .any(|row| row.text.contains("ghij") && row.wrapped)
        );
        term.feed(b"\r\nline3\r\nline4");
        assert!(term.scrollback_len() >= 1);
        let rows = term.history_rows();
        assert_eq!(rows.len(), term.scrollback_len() + term.rows());
        assert!(rows.iter().any(|row| row.text == "line3"));
    }

    #[test]
    fn resize_reflows_wrapped_logical_lines_and_wide_characters() {
        let mut term = Terminal::new(6, 3, 20);
        term.feed("abcdefghij 世界".as_bytes());
        assert!(term.history_rows().iter().any(|row| row.wrapped));
        term.resize(12, 4);
        let rows = term.history_rows();
        let mut logical = String::new();
        for row in &rows {
            if !logical.is_empty() && !row.wrapped {
                logical.push('\n');
            }
            logical.push_str(&row.text);
        }
        assert!(!rows.iter().any(|row| row.text.contains('\0')));
        assert!(rows.iter().all(|row| row.text.chars().count() <= 12));
        assert!(
            logical.contains("abcdefghij 世界"),
            "logical={logical:?} rows={rows:?}"
        );
    }
}
