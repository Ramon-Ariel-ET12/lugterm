//! Runtime theme resolution and terminal color capability fallback.

use lugterm_config::{ColorSpec, ThemePalette, UiConfig};
use lugterm_terminal as terminal;

/// Runtime color value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiColor {
    /// Terminal default color.
    #[default]
    Default,
    /// ANSI palette index.
    Ansi(u8),
    /// 24-bit RGB.
    Rgb(u8, u8, u8),
}

impl From<ColorSpec> for UiColor {
    fn from(value: ColorSpec) -> Self {
        match value {
            ColorSpec::Default => Self::Default,
            ColorSpec::Ansi(index) => Self::Ansi(index),
            ColorSpec::Rgb(red, green, blue) => Self::Rgb(red, green, blue),
        }
    }
}

/// Detected color capability of the output terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorMode {
    /// 24-bit color supported.
    #[default]
    TrueColor,
    /// 256-color palette only.
    Ansi256,
    /// 16-color palette only.
    Ansi16,
    /// Monochrome (attributes and symbols only).
    Mono,
}

impl ColorMode {
    /// Detects capability from common environment variables.
    pub fn detect() -> Self {
        Self::detect_with(|key| std::env::var(key).ok())
    }

    /// Detects capability from an injected environment lookup.
    pub fn detect_with<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        if lookup("NO_COLOR").is_some_and(|value| !value.is_empty()) {
            return Self::Mono;
        }
        let term = lookup("TERM").unwrap_or_default().to_ascii_lowercase();
        if term == "dumb" {
            return Self::Mono;
        }
        let colorterm = lookup("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        if colorterm.contains("truecolor") || colorterm.contains("24bit") {
            return Self::TrueColor;
        }
        if term.contains("truecolor")
            || term.contains("direct")
            || term.contains("kitty")
            || term.contains("alacritty")
            || term.contains("wezterm")
            || term.contains("foot")
            || term.contains("ghostty")
        {
            return Self::TrueColor;
        }
        if term.contains("256") {
            return Self::Ansi256;
        }
        if term.contains("color") || term.starts_with("xterm") || term.starts_with("screen") {
            return Self::Ansi16;
        }
        Self::Ansi16
    }
}

/// Style attribute bits used by the UI canvas.
pub const ATTR_BOLD: u8 = 1 << 0;
/// Dim/faint attribute.
pub const ATTR_DIM: u8 = 1 << 1;
/// Italic attribute.
pub const ATTR_ITALIC: u8 = 1 << 2;
/// Underline attribute.
pub const ATTR_UNDERLINE: u8 = 1 << 3;
/// Reverse-video attribute.
pub const ATTR_REVERSE: u8 = 1 << 4;

/// Resolved visual style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    /// Foreground color.
    pub fg: UiColor,
    /// Background color.
    pub bg: UiColor,
    /// Attribute bits.
    pub attrs: u8,
}

impl Style {
    /// Creates a style with foreground/background and no attributes.
    pub const fn new(fg: UiColor, bg: UiColor) -> Self {
        Self { fg, bg, attrs: 0 }
    }

    /// Adds the bold attribute.
    pub const fn bold(mut self) -> Self {
        self.attrs |= ATTR_BOLD;
        self
    }

    /// Adds the dim attribute.
    pub const fn dim(mut self) -> Self {
        self.attrs |= ATTR_DIM;
        self
    }

    /// Adds the underline attribute.
    pub const fn underline(mut self) -> Self {
        self.attrs |= ATTR_UNDERLINE;
        self
    }

    /// Sets or clears the reverse attribute.
    pub const fn reverse(mut self, enabled: bool) -> Self {
        if enabled {
            self.attrs |= ATTR_REVERSE;
        } else {
            self.attrs &= !ATTR_REVERSE;
        }
        self
    }

    /// Returns a copy with reversed foreground/background when requested.
    ///
    /// When both colors are terminal defaults, the reverse attribute is kept
    /// so the terminal itself performs the inversion instead of losing it.
    pub fn resolved(mut self) -> Self {
        if self.attrs & ATTR_REVERSE != 0 {
            if self.fg == UiColor::Default && self.bg == UiColor::Default {
                return self;
            }
            std::mem::swap(&mut self.fg, &mut self.bg);
            self.attrs &= !ATTR_REVERSE;
        }
        self
    }
}

/// Converted runtime palette for a UI configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    /// Underlying resolved palette data.
    pub palette: ThemePalette,
    /// Effective background.
    pub background: UiColor,
    /// Effective foreground.
    pub foreground: UiColor,
    /// Primary accent.
    pub primary: UiColor,
    /// Secondary accent.
    pub secondary: UiColor,
    /// Muted metadata text.
    pub muted: UiColor,
    /// Default border.
    pub border: UiColor,
    /// Focused border.
    pub border_focused: UiColor,
    /// Unfocused border.
    pub border_unfocused: UiColor,
    /// Status bar background.
    pub status_bg: UiColor,
    /// Status bar foreground.
    pub status_fg: UiColor,
    /// Normal mode color.
    pub mode_normal: UiColor,
    /// Manager mode color.
    pub mode_manager: UiColor,
    /// Search mode color.
    pub mode_search: UiColor,
    /// Prompt mode color.
    pub mode_prompt: UiColor,
    /// Confirm mode color.
    pub mode_confirm: UiColor,
    /// Error color.
    pub error: UiColor,
    /// Warning color.
    pub warning: UiColor,
    /// Running color.
    pub running: UiColor,
    /// Idle color.
    pub idle: UiColor,
    /// Waiting color.
    pub waiting: UiColor,
    /// Selection background.
    pub selection_bg: UiColor,
    /// Selection foreground.
    pub selection_fg: UiColor,
    /// Panel background.
    pub panel_bg: UiColor,
    /// Panel foreground.
    pub panel_fg: UiColor,
    /// Panel border.
    pub panel_border: UiColor,
    /// Terminal color capability.
    pub color_mode: ColorMode,
}

impl Theme {
    /// Resolves a theme from UI configuration and detected color mode.
    pub fn from_config(ui: &UiConfig) -> Self {
        Self::with_color_mode(ui, ColorMode::detect())
    }

    /// Resolves a theme with an explicit color capability.
    pub fn with_color_mode(ui: &UiConfig, color_mode: ColorMode) -> Self {
        let palette = ui.theme.resolve();
        let color = |value: ColorSpec| UiColor::from(value);
        Self {
            background: color(palette.background),
            foreground: color(palette.foreground),
            primary: color(palette.primary),
            secondary: color(palette.secondary),
            muted: color(palette.muted),
            border: color(palette.border),
            border_focused: color(palette.border_focused),
            border_unfocused: color(palette.border_unfocused),
            status_bg: color(palette.status_background),
            status_fg: color(palette.status_foreground),
            mode_normal: color(palette.mode_normal),
            mode_manager: color(palette.mode_manager),
            mode_search: color(palette.mode_search),
            mode_prompt: color(palette.mode_prompt),
            mode_confirm: color(palette.mode_confirm),
            error: color(palette.error),
            warning: color(palette.warning),
            running: color(palette.running),
            idle: color(palette.idle),
            waiting: color(palette.waiting),
            selection_bg: color(palette.selection_background),
            selection_fg: color(palette.selection_foreground),
            panel_bg: color(palette.panel_background),
            panel_fg: color(palette.panel_foreground),
            panel_border: color(palette.panel_border),
            palette,
            color_mode,
        }
    }

    /// Style for normal text.
    pub const fn base(&self) -> Style {
        Style::new(self.foreground, self.background)
    }

    /// Style for muted metadata.
    pub const fn muted_style(&self) -> Style {
        Style::new(self.muted, self.background)
    }

    /// Maps a terminal cell's colors and attributes into a UI style.
    pub fn terminal_cell(&self, cell: &terminal::Cell) -> Style {
        let mut fg = match cell.fg {
            terminal::Color::Default => self.foreground,
            terminal::Color::Indexed(index) => ansi_color(index),
            terminal::Color::Rgb(red, green, blue) => UiColor::Rgb(red, green, blue),
        };
        let mut bg = match cell.bg {
            terminal::Color::Default => self.background,
            terminal::Color::Indexed(index) => ansi_color(index),
            terminal::Color::Rgb(red, green, blue) => UiColor::Rgb(red, green, blue),
        };
        let mut attrs = 0u8;
        if cell.attrs & 0b0000_0001 != 0 {
            attrs |= ATTR_BOLD;
        }
        if cell.attrs & 0b0000_0010 != 0 {
            attrs |= ATTR_DIM;
        }
        if cell.attrs & 0b0000_0100 != 0 {
            attrs |= ATTR_ITALIC;
        }
        if cell.attrs & 0b0000_1000 != 0 {
            attrs |= ATTR_UNDERLINE;
        }
        if cell.attrs & 0b0001_0000 != 0 {
            if fg == UiColor::Default && bg == UiColor::Default {
                attrs |= ATTR_REVERSE;
            } else {
                std::mem::swap(&mut fg, &mut bg);
            }
        }
        Style { fg, bg, attrs }
    }
}

/// Standard 16-color palette plus xterm 256-color cube conversion.
pub fn ansi_color(index: u8) -> UiColor {
    const BASE: [(u8, u8, u8); 16] = [
        (0x1c, 0x1c, 0x1c),
        (0xcd, 0x31, 0x31),
        (0x0d, 0xbc, 0x79),
        (0xe5, 0xe5, 0x10),
        (0x24, 0x72, 0xc8),
        (0xbc, 0x3f, 0xbc),
        (0x11, 0xa8, 0xcd),
        (0xe5, 0xe5, 0xe5),
        (0x66, 0x66, 0x66),
        (0xf1, 0x4c, 0x4c),
        (0x23, 0xd1, 0x8b),
        (0xf5, 0xf5, 0x43),
        (0x3b, 0x8e, 0xea),
        (0xd6, 0x70, 0xd6),
        (0x29, 0xb8, 0xdb),
        (0xff, 0xff, 0xff),
    ];
    if index < 16 {
        let (red, green, blue) = BASE[index as usize];
        return UiColor::Rgb(red, green, blue);
    }
    let index = index as u16;
    if index >= 232 {
        let level = 8 + (index - 232) * 10;
        let value = u8::try_from(level.min(255)).unwrap_or(255);
        return UiColor::Rgb(value, value, value);
    }
    let cube = index - 16;
    let red = cube / 36;
    let green = (cube % 36) / 6;
    let blue = cube % 6;
    let component = |value: u16| -> u8 {
        if value == 0 {
            0
        } else {
            u8::try_from(55 + value * 40).unwrap_or(255)
        }
    };
    UiColor::Rgb(component(red), component(green), component(blue))
}

/// Finds the nearest xterm 256-color index for an RGB color.
pub fn nearest_ansi256(red: u8, green: u8, blue: u8) -> u8 {
    let mut best = 16u8;
    let mut best_distance = u32::MAX;
    for index in 16..=255u8 {
        let UiColor::Rgb(cr, cg, cb) = ansi_color(index) else {
            continue;
        };
        let distance = color_distance(red, green, blue, cr, cg, cb);
        if distance < best_distance {
            best_distance = distance;
            best = index;
        }
    }
    best
}

/// Finds the nearest base 16-color index for an RGB color.
pub fn nearest_ansi16(red: u8, green: u8, blue: u8) -> u8 {
    let mut best = 0u8;
    let mut best_distance = u32::MAX;
    for index in 0..16u8 {
        let UiColor::Rgb(cr, cg, cb) = ansi_color(index) else {
            continue;
        };
        let distance = color_distance(red, green, blue, cr, cg, cb);
        if distance < best_distance {
            best_distance = distance;
            best = index;
        }
    }
    best
}

fn color_distance(r1: u8, g1: u8, b1: u8, r2: u8, g2: u8, b2: u8) -> u32 {
    let dr = i32::from(r1) - i32::from(r2);
    let dg = i32::from(g1) - i32::from(g2);
    let db = i32::from(b1) - i32::from(b2);
    let distance = dr * dr * 3 + dg * dg * 4 + db * db * 2;
    u32::try_from(distance).unwrap_or(u32::MAX)
}

/// Appends SGR parameters for a color in the active mode.
pub fn push_sgr_color(
    out: &mut String,
    color: UiColor,
    foreground: bool,
    mode: ColorMode,
    any_color_written: &mut bool,
) {
    if mode == ColorMode::Mono || color == UiColor::Default {
        return;
    }
    let base = if foreground { 38 } else { 48 };
    let simple_fg = if foreground { 30 } else { 40 };
    let bright_fg = if foreground { 90 } else { 100 };
    let index = match (mode, color) {
        (ColorMode::TrueColor, UiColor::Rgb(red, green, blue)) => {
            out.push_str(&format!(";{base};2;{red};{green};{blue}"));
            *any_color_written = true;
            return;
        }
        (ColorMode::Ansi256, UiColor::Rgb(red, green, blue)) => nearest_ansi256(red, green, blue),
        (ColorMode::Ansi16, UiColor::Rgb(red, green, blue)) => nearest_ansi16(red, green, blue),
        (ColorMode::TrueColor, UiColor::Ansi(index)) => {
            if index < 8 {
                out.push_str(&format!(";{}", simple_fg + u16::from(index)));
            } else if index < 16 {
                out.push_str(&format!(";{}", bright_fg + u16::from(index - 8)));
            } else {
                out.push_str(&format!(";{base};5;{index}"));
            }
            *any_color_written = true;
            return;
        }
        (_, UiColor::Ansi(index)) => index,
        _ => return,
    };
    if index < 8 {
        out.push_str(&format!(";{}", simple_fg + u16::from(index)));
    } else if index < 16 {
        out.push_str(&format!(";{}", bright_fg + u16::from(index - 8)));
    } else if mode == ColorMode::Ansi16 {
        let mapped = if let UiColor::Rgb(red, green, blue) = ansi_color(index) {
            nearest_ansi16(red, green, blue)
        } else {
            0
        };
        if mapped < 8 {
            out.push_str(&format!(";{}", simple_fg + u16::from(mapped)));
        } else {
            out.push_str(&format!(";{}", bright_fg + u16::from(mapped - 8)));
        }
    } else {
        out.push_str(&format!(";{base};5;{index}"));
    }
    *any_color_written = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use lugterm_config::{ThemeConfig, ThemePreset, UiConfig};

    #[test]
    fn color_mode_detection_respects_env() {
        assert_eq!(
            ColorMode::detect_with(|k| match k {
                "TERM" => Some("xterm-256color".to_owned()),
                "COLORTERM" => Some("truecolor".to_owned()),
                _ => None,
            }),
            ColorMode::TrueColor
        );
        assert_eq!(
            ColorMode::detect_with(|k| match k {
                "TERM" => Some("xterm-256color".to_owned()),
                _ => None,
            }),
            ColorMode::Ansi256
        );
        assert_eq!(
            ColorMode::detect_with(|k| match k {
                "TERM" => Some("xterm".to_owned()),
                _ => None,
            }),
            ColorMode::Ansi16
        );
        assert_eq!(
            ColorMode::detect_with(|k| match k {
                "TERM" => Some("dumb".to_owned()),
                _ => None,
            }),
            ColorMode::Mono
        );
        assert_eq!(
            ColorMode::detect_with(|k| match k {
                "TERM" => Some("xterm-256color".to_owned()),
                "NO_COLOR" => Some("1".to_owned()),
                _ => None,
            }),
            ColorMode::Mono
        );
    }

    #[test]
    fn presets_are_resolvable_and_overrides_apply() {
        let mut ui = UiConfig::default();
        let default_bg = Theme::with_color_mode(&ui, ColorMode::TrueColor).background;
        ui.theme = ThemeConfig::from_preset(ThemePreset::Light);
        let light = Theme::with_color_mode(&ui, ColorMode::TrueColor);
        assert_ne!(light.background, default_bg);
        assert_eq!(light.background, UiColor::Rgb(0xf6, 0xf8, 0xfa));

        ui.theme.primary = Some(ColorSpec::parse("#123456").expect("color"));
        let overridden = Theme::with_color_mode(&ui, ColorMode::TrueColor);
        assert_eq!(overridden.primary, UiColor::Rgb(0x12, 0x34, 0x56));
    }

    #[test]
    fn xterm_color_conversion_round_trips() {
        assert_eq!(ansi_color(1), UiColor::Rgb(0xcd, 0x31, 0x31));
        assert_eq!(ansi_color(196), UiColor::Rgb(255, 0, 0));
        assert_eq!(ansi_color(232), UiColor::Rgb(8, 8, 8));
        assert_eq!(nearest_ansi256(255, 0, 0), 196);
        assert_eq!(nearest_ansi16(255, 0, 0), 1);
    }

    #[test]
    fn sgr_color_fallback_modes_emit_expected_parameters() {
        let mut out = String::new();
        let mut written = false;
        push_sgr_color(
            &mut out,
            UiColor::Rgb(255, 0, 0),
            true,
            ColorMode::TrueColor,
            &mut written,
        );
        assert!(written);
        assert_eq!(out, ";38;2;255;0;0");

        let mut out = String::new();
        let mut written = false;
        push_sgr_color(
            &mut out,
            UiColor::Rgb(0xcd, 0x31, 0x31),
            true,
            ColorMode::Ansi16,
            &mut written,
        );
        assert_eq!(out, ";31");

        let mut out = String::new();
        let mut written = false;
        push_sgr_color(
            &mut out,
            UiColor::Rgb(255, 0, 0),
            true,
            ColorMode::Mono,
            &mut written,
        );
        assert!(!written);
        assert!(out.is_empty());
    }
}
