//! Cell buffer and unicode-aware drawing primitives for the TUI renderer.

use unicode_width::UnicodeWidthChar;

use super::theme::{
    ATTR_BOLD, ATTR_DIM, ATTR_ITALIC, ATTR_UNDERLINE, ColorMode, Style, UiColor, push_sgr_color,
};

/// One character cell in a [`Canvas`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasCell {
    /// Character; `'\0'` marks the trailing half of a wide character.
    pub ch: char,
    /// Resolved visual style.
    pub style: Style,
}

impl CanvasCell {
    /// Blank cell with the given style.
    pub const fn blank(style: Style) -> Self {
        Self { ch: ' ', style }
    }
}

/// Off-screen terminal cell buffer.
#[derive(Debug, Clone)]
pub struct Canvas {
    width: u16,
    height: u16,
    cells: Vec<CanvasCell>,
}

impl Canvas {
    /// Creates a blank canvas filled with spaces.
    pub fn new(width: u16, height: u16, style: Style) -> Self {
        let count = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            cells: vec![CanvasCell::blank(style); count],
        }
    }

    /// Canvas width in cells.
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// Canvas height in rows.
    pub const fn height(&self) -> u16 {
        self.height
    }

    /// Clears the canvas with one style.
    pub fn clear(&mut self, style: Style) {
        for cell in &mut self.cells {
            *cell = CanvasCell::blank(style);
        }
    }

    /// Returns a cell when coordinates are in bounds.
    pub fn cell(&self, x: u16, y: u16) -> Option<&CanvasCell> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.cells
            .get(usize::from(y) * usize::from(self.width) + usize::from(x))
    }

    fn cell_mut(&mut self, x: u16, y: u16) -> Option<&mut CanvasCell> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let width = usize::from(self.width);
        self.cells.get_mut(usize::from(y) * width + usize::from(x))
    }

    /// Fills a rectangle, clipped to the canvas.
    pub fn fill_rect(&mut self, x: u16, y: u16, width: u16, height: u16, style: Style) {
        let x_end = x.saturating_add(width).min(self.width);
        let y_end = y.saturating_add(height).min(self.height);
        let mut cy = y;
        while cy < y_end {
            let mut cx = x;
            while cx < x_end {
                self.set_cell(cx, cy, ' ', style);
                cx = cx.saturating_add(1);
            }
            cy = cy.saturating_add(1);
        }
    }

    /// Places one character with wide-character handling.
    pub fn set_cell(&mut self, x: u16, y: u16, ch: char, style: Style) {
        if x >= self.width || y >= self.height {
            return;
        }
        if ch.is_control() {
            return;
        }
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if width == 0 {
            return;
        }
        self.clear_wide_overlap(x, y);
        if width == 2 {
            if x + 1 >= self.width {
                if let Some(cell) = self.cell_mut(x, y) {
                    cell.ch = ' ';
                    cell.style = style;
                }
                return;
            }
            self.clear_wide_overlap(x + 1, y);
            if let Some(cell) = self.cell_mut(x, y) {
                cell.ch = ch;
                cell.style = style;
            }
            if let Some(cell) = self.cell_mut(x + 1, y) {
                cell.ch = '\0';
                cell.style = style;
            }
        } else if let Some(cell) = self.cell_mut(x, y) {
            cell.ch = ch;
            cell.style = style;
        }
    }

    fn clear_wide_overlap(&mut self, x: u16, y: u16) {
        let width = self.width;
        let Some(index) = (y < self.height && x < width)
            .then(|| usize::from(y) * usize::from(width) + usize::from(x))
        else {
            return;
        };
        if self.cells.get(index).is_some_and(|cell| cell.ch == '\0')
            && x > 0
            && let Some(previous) = self.cells.get_mut(index - 1)
        {
            previous.ch = ' ';
        }
        if self
            .cells
            .get(index)
            .is_some_and(|cell| UnicodeWidthChar::width(cell.ch).unwrap_or(0) == 2)
            && x + 1 < width
            && let Some(next) = self.cells.get_mut(index + 1)
        {
            next.ch = ' ';
        }
    }

    /// Draws text clipped to `max_width` and the canvas bounds.
    ///
    /// Returns the number of terminal columns consumed.
    pub fn draw_text(&mut self, x: u16, y: u16, max_width: u16, text: &str, style: Style) -> u16 {
        if y >= self.height || max_width == 0 {
            return 0;
        }
        let limit = x.saturating_add(max_width).min(self.width);
        let mut cursor = x;
        for ch in text.chars() {
            let ch = if ch == '\n' || ch == '\r' || ch.is_control() {
                ' '
            } else {
                ch
            };
            let width = UnicodeWidthChar::width(ch).unwrap_or(0);
            if width == 0 {
                continue;
            }
            let width_u16 = u16::try_from(width).unwrap_or(1);
            if cursor.saturating_add(width_u16) > limit {
                break;
            }
            self.set_cell(cursor, y, ch, style);
            cursor = cursor.saturating_add(width_u16);
        }
        cursor.saturating_sub(x)
    }

    /// Draws text truncated with an ellipsis when wider than `max_width`.
    pub fn draw_fitted(&mut self, x: u16, y: u16, max_width: u16, text: &str, style: Style) -> u16 {
        let fitted = fit_text(text, usize::from(max_width));
        self.draw_text(x, y, max_width, &fitted, style)
    }

    /// Dims every cell outside `rect` (backdrop effect for floating panels).
    pub fn dim_outside(&mut self, x: u16, y: u16, width: u16, height: u16) {
        let x_end = x.saturating_add(width);
        let y_end = y.saturating_add(height);
        let canvas_width = self.width;
        for (index, cell) in self.cells.iter_mut().enumerate() {
            let cell_x = u16::try_from(index % usize::from(canvas_width)).unwrap_or(u16::MAX);
            let cell_y = u16::try_from(index / usize::from(canvas_width)).unwrap_or(u16::MAX);
            let inside = cell_x >= x && cell_x < x_end && cell_y >= y && cell_y < y_end;
            if !inside {
                cell.style.attrs |= ATTR_DIM;
            }
        }
    }

    /// Renders the canvas to an ANSI full-frame update string.
    pub fn to_ansi(&self, color_mode: ColorMode, cursor: Option<(u16, u16)>) -> String {
        let mut out = String::new();
        out.push_str("\x1b[?25l");
        if self.width == 0 || self.height == 0 {
            return out;
        }
        let mut current: Option<Style> = None;
        for y in 0..self.height {
            out.push_str(&format!("\x1b[{};1H", y + 1));
            for x in 0..self.width {
                let Some(cell) = self.cell(x, y) else {
                    continue;
                };
                if cell.ch == '\0' {
                    continue;
                }
                let style = cell.style.resolved();
                if current != Some(style) {
                    emit_sgr(&mut out, style, color_mode);
                    current = Some(style);
                }
                if cell.ch.is_control() {
                    out.push(' ');
                } else {
                    out.push(cell.ch);
                }
            }
        }
        out.push_str("\x1b[0m");
        match cursor {
            Some((x, y)) if x < self.width && y < self.height => {
                out.push_str(&format!("\x1b[{};{}H\x1b[?25h", y + 1, x + 1));
            }
            _ => out.push_str("\x1b[?25l"),
        }
        out
    }

    /// Renders plain text rows without ANSI styling (for tests/snapshots).
    pub fn to_plain(&self) -> String {
        let mut out = String::new();
        for y in 0..self.height {
            if y > 0 {
                out.push('\n');
            }
            for x in 0..self.width {
                if let Some(cell) = self.cell(x, y)
                    && cell.ch != '\0'
                {
                    out.push(cell.ch);
                }
            }
        }
        out
    }

    /// Renders plain text rows with trailing spaces removed.
    pub fn to_plain_trimmed(&self) -> String {
        self.to_plain()
            .lines()
            .map(str::trim_end)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn emit_sgr(out: &mut String, style: Style, color_mode: ColorMode) {
    out.push_str("\x1b[0");
    if style.attrs & ATTR_BOLD != 0 {
        out.push_str(";1");
    }
    if style.attrs & ATTR_DIM != 0 {
        out.push_str(";2");
    }
    if style.attrs & ATTR_ITALIC != 0 {
        out.push_str(";3");
    }
    if style.attrs & ATTR_UNDERLINE != 0 {
        out.push_str(";4");
    }
    if style.attrs & super::theme::ATTR_REVERSE != 0 {
        out.push_str(";7");
    }
    let mut color_written = false;
    push_sgr_color(out, style.fg, true, color_mode, &mut color_written);
    let mut bg_written = false;
    push_sgr_color(out, style.bg, false, color_mode, &mut bg_written);
    out.push('m');
}

/// Unicode display width of a string, ignoring control characters.
pub fn text_width(text: &str) -> usize {
    text.chars()
        .map(|ch| {
            if ch.is_control() {
                1
            } else {
                UnicodeWidthChar::width(ch).unwrap_or(0)
            }
        })
        .sum()
}

/// Truncates text with an ellipsis to fit within `max_width` columns.
pub fn fit_text(text: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if text_width(text) <= max_width {
        return text.to_owned();
    }
    if max_width == 1 {
        return "…".to_owned();
    }
    let budget = max_width - 1;
    let mut used = 0usize;
    let mut out = String::new();
    for ch in text.chars() {
        let ch = if ch == '\n' || ch == '\r' || ch.is_control() {
            ' '
        } else {
            ch
        };
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + width > budget {
            break;
        }
        out.push(ch);
        used += width;
    }
    out.push('…');
    out
}

/// Truncates text without an ellipsis to fit within `max_width` columns.
pub fn clip_text(text: &str, max_width: usize) -> String {
    let max_width = max_width.max(1);
    let Some(ch) = text.chars().next() else {
        return String::new();
    };
    if text_width(text) <= max_width {
        return text.to_owned();
    }
    let mut used = 0;
    let mut out = String::new();
    for ch in text.chars() {
        let ch = if ch.is_control() { ' ' } else { ch };
        let width = UnicodeWidthChar::width(ch).unwrap_or(0);
        if used + width > max_width {
            break;
        }
        out.push(ch);
        used += width;
    }
    if out.is_empty() && UnicodeWidthChar::width(ch).unwrap_or(1) <= max_width {
        out.push(ch);
    }
    out
}

/// Centers text in a width, returning padding columns.
pub fn center_offset(width: usize, text_width: usize) -> usize {
    width.saturating_sub(text_width) / 2
}

/// Convenience constructor for a default style.
pub const fn default_style() -> Style {
    Style {
        fg: UiColor::Default,
        bg: UiColor::Default,
        attrs: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::theme::Theme;

    fn style() -> Style {
        Theme::with_color_mode(&crate::config::UiConfig::default(), ColorMode::Mono).base()
    }

    #[test]
    fn draw_text_clips_and_handles_wide_characters() {
        let mut canvas = Canvas::new(8, 2, style());
        let used = canvas.draw_text(0, 0, 4, "a界bc", style());
        assert_eq!(used, 4);
        let plain = canvas.to_plain_trimmed();
        assert_eq!(plain, "a界b\n");
        // Wide continuation cells are not emitted twice.
        let mut canvas = Canvas::new(4, 1, style());
        canvas.set_cell(3, 0, '界', style());
        assert_eq!(canvas.cell(3, 0).map(|c| c.ch), Some(' '));
    }

    #[test]
    fn overwriting_wide_character_clears_halves() {
        let mut canvas = Canvas::new(4, 1, style());
        canvas.draw_text(0, 0, 4, "界a", style());
        canvas.set_cell(1, 0, 'b', style());
        assert_eq!(canvas.to_plain_trimmed(), " ba");
        canvas.set_cell(0, 0, 'x', style());
        assert_eq!(canvas.to_plain_trimmed(), "xba");
    }

    #[test]
    fn fit_text_respects_width_and_unicode() {
        assert_eq!(fit_text("hello", 10), "hello");
        assert_eq!(fit_text("hello", 4), "hel…");
        assert_eq!(fit_text("hello", 1), "…");
        assert_eq!(fit_text("界面测试", 5), "界面…");
        assert_eq!(fit_text("hello", 0), "");
    }

    #[test]
    fn to_ansi_hides_then_places_cursor() {
        let canvas = Canvas::new(3, 2, style());
        let ansi = canvas.to_ansi(ColorMode::Mono, Some((1, 1)));
        assert!(ansi.starts_with("\x1b[?25l"));
        assert!(ansi.contains("\x1b[2;2H\x1b[?25h"));
        let hidden = canvas.to_ansi(ColorMode::Mono, None);
        assert!(hidden.ends_with("\x1b[?25l"));
    }

    #[test]
    fn dim_outside_only_affects_outside_cells() {
        let mut canvas = Canvas::new(4, 2, style());
        canvas.dim_outside(1, 0, 2, 2);
        assert_eq!(canvas.cell(0, 0).map(|c| c.style.attrs), Some(ATTR_DIM));
        assert_eq!(canvas.cell(1, 0).map(|c| c.style.attrs), Some(0));
        assert_eq!(canvas.cell(3, 1).map(|c| c.style.attrs), Some(ATTR_DIM));
    }
}
