//! Minimal SGR ANSI parser for server-rendered pane rows.

use super::theme::{
    ATTR_BOLD, ATTR_DIM, ATTR_ITALIC, ATTR_REVERSE, ATTR_UNDERLINE, Style, Theme, UiColor,
};

/// Terminal style before theme default colors are applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ParsedStyle {
    /// Foreground color, or `None` for terminal default.
    pub fg: Option<UiColor>,
    /// Background color, or `None` for terminal default.
    pub bg: Option<UiColor>,
    /// UI attribute bits.
    pub attrs: u8,
}

impl ParsedStyle {
    /// Resolves terminal default colors against a theme and swaps reverse video.
    pub fn resolve(self, theme: &Theme) -> Style {
        let mut fg = self.fg.unwrap_or(theme.foreground);
        let mut bg = self.bg.unwrap_or(theme.background);
        let mut attrs = self.attrs;
        if attrs & ATTR_REVERSE != 0 {
            if fg == UiColor::Default && bg == UiColor::Default {
                // Keep terminal-native reverse video when both colors are default.
            } else {
                std::mem::swap(&mut fg, &mut bg);
                attrs &= !ATTR_REVERSE;
            }
        }
        Style { fg, bg, attrs }
    }
}

/// One parsed character with its terminal style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedCell {
    /// Character.
    pub ch: char,
    /// Terminal style.
    pub style: ParsedStyle,
}

/// Parses a single server-rendered row string containing SGR sequences.
pub fn parse_ansi_line(input: &str) -> Vec<ParsedCell> {
    let mut cells = Vec::new();
    let mut style = ParsedStyle::default();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            if chars.peek() == Some(&'[') {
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
                    apply_sgr(&sequence, &mut style);
                }
            }
            continue;
        }
        if ch == '\0' || ch == '\n' || ch == '\r' {
            continue;
        }
        cells.push(ParsedCell { ch, style });
    }
    cells
}

fn apply_sgr(sequence: &str, style: &mut ParsedStyle) {
    let codes: Vec<u16> = if sequence.is_empty() {
        vec![0]
    } else {
        sequence
            .split(';')
            .map(|part| {
                if part.is_empty() {
                    0
                } else {
                    part.parse::<u16>().unwrap_or(0)
                }
            })
            .collect()
    };
    let mut index = 0usize;
    while index < codes.len() {
        let code = codes[index];
        index += 1;
        match code {
            0 => *style = ParsedStyle::default(),
            1 => style.attrs |= ATTR_BOLD,
            2 => style.attrs |= ATTR_DIM,
            3 => style.attrs |= ATTR_ITALIC,
            4 => style.attrs |= ATTR_UNDERLINE,
            7 => style.attrs |= ATTR_REVERSE,
            22 => style.attrs &= !(ATTR_BOLD | ATTR_DIM),
            23 => style.attrs &= !ATTR_ITALIC,
            24 => style.attrs &= !ATTR_UNDERLINE,
            27 => style.attrs &= !ATTR_REVERSE,
            30..=37 => style.fg = Some(UiColor::Ansi((code - 30) as u8)),
            40..=47 => style.bg = Some(UiColor::Ansi((code - 40) as u8)),
            90..=97 => style.fg = Some(UiColor::Ansi((code - 90 + 8) as u8)),
            100..=107 => style.bg = Some(UiColor::Ansi((code - 100 + 8) as u8)),
            38 | 48 => {
                let foreground = code == 38;
                let Some(kind) = codes.get(index).copied() else {
                    break;
                };
                index += 1;
                match kind {
                    5 => {
                        let Some(value) = codes.get(index).copied() else {
                            break;
                        };
                        index += 1;
                        let value = u8::try_from(value.min(255)).unwrap_or(0);
                        if foreground {
                            style.fg = Some(UiColor::Ansi(value));
                        } else {
                            style.bg = Some(UiColor::Ansi(value));
                        }
                    }
                    2 => {
                        let (Some(red), Some(green), Some(blue)) = (
                            codes.get(index).copied(),
                            codes.get(index + 1).copied(),
                            codes.get(index + 2).copied(),
                        ) else {
                            break;
                        };
                        index += 3;
                        let color = UiColor::Rgb(
                            u8::try_from(red.min(255)).unwrap_or(0),
                            u8::try_from(green.min(255)).unwrap_or(0),
                            u8::try_from(blue.min(255)).unwrap_or(0),
                        );
                        if foreground {
                            style.fg = Some(color);
                        } else {
                            style.bg = Some(color);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::UiConfig;
    use crate::tui::theme::{ColorMode, Theme};

    #[test]
    fn parses_plain_text() {
        let cells = parse_ansi_line("hello");
        assert_eq!(cells.len(), 5);
        assert_eq!(cells[0].ch, 'h');
        assert_eq!(cells[0].style, ParsedStyle::default());
    }

    #[test]
    fn parses_sgr_colors_and_reset() {
        let cells = parse_ansi_line("\x1b[0;1;31;44mR\x1b[0mN");
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].ch, 'R');
        assert_eq!(cells[0].style.fg, Some(UiColor::Ansi(1)));
        assert_eq!(cells[0].style.bg, Some(UiColor::Ansi(4)));
        assert!(cells[0].style.attrs & ATTR_BOLD != 0);
        assert_eq!(cells[1].style, ParsedStyle::default());
    }

    #[test]
    fn parses_extended_and_rgb_colors() {
        let cells = parse_ansi_line("\x1b[38;5;200mA\x1b[38;2;1;2;3;48;2;4;5;6mB");
        assert_eq!(cells[0].style.fg, Some(UiColor::Ansi(200)));
        assert_eq!(cells[1].style.fg, Some(UiColor::Rgb(1, 2, 3)));
        assert_eq!(cells[1].style.bg, Some(UiColor::Rgb(4, 5, 6)));
    }

    #[test]
    fn reverse_swaps_explicit_colors_and_preserves_default_reverse() {
        let default_theme = Theme::with_color_mode(&UiConfig::default(), ColorMode::TrueColor);
        let preserved = ParsedStyle {
            fg: None,
            bg: None,
            attrs: ATTR_REVERSE,
        }
        .resolve(&default_theme);
        assert_eq!(preserved.fg, UiColor::Default);
        assert_eq!(preserved.bg, UiColor::Default);
        assert!(preserved.attrs & ATTR_REVERSE != 0);

        let ui = UiConfig {
            theme: crate::config::ThemeConfig::from_preset(crate::config::ThemePreset::Dark),
            ..UiConfig::default()
        };
        let theme = Theme::with_color_mode(&ui, ColorMode::TrueColor);
        let style = ParsedStyle {
            fg: None,
            bg: None,
            attrs: ATTR_REVERSE,
        }
        .resolve(&theme);
        assert_eq!(style.fg, theme.background);
        assert_eq!(style.bg, theme.foreground);
        assert_eq!(style.attrs & ATTR_REVERSE, 0);
    }

    #[test]
    fn ignores_incomplete_and_unknown_sequences() {
        let cells = parse_ansi_line("\x1b[38;5mA\x1b[999mB\x1b[2J");
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].ch, 'A');
        assert_eq!(cells[1].ch, 'B');
    }
}
