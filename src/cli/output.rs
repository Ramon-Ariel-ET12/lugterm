//! Output formatting helpers: formats, color detection, and safe stdout writes.

use std::fmt;
use std::io::{self, IsTerminal, Write};

use clap::ValueEnum;
use serde::Serialize;

use crate::error::LugtermError;

/// Machine-readable or human-readable output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    /// Human-readable text.
    Human,
    /// A single JSON document.
    Json,
    /// One JSON object per line.
    Jsonl,
}

impl OutputFormat {
    /// Returns `true` for JSON and JSONL output.
    pub const fn is_json(self) -> bool {
        matches!(self, Self::Json | Self::Jsonl)
    }

    /// Canonical format name used in help and error messages.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Human => "human",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
        }
    }
}

impl fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// When to use ANSI color in human output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ColorChoice {
    /// Color when writing to a terminal and `NO_COLOR` is not set.
    Auto,
    /// Always use color.
    Always,
    /// Never use color.
    Never,
}

/// Computes whether color should be emitted for a stream.
///
/// `NO_COLOR` disables automatic color (any non-empty value) and does not
/// override an explicit `--color always`.
pub fn color_enabled(
    choice: Option<ColorChoice>,
    is_tty: bool,
    no_color_set: bool,
    term_is_dumb: bool,
) -> bool {
    match choice.unwrap_or(ColorChoice::Auto) {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => is_tty && !no_color_set && !term_is_dumb,
    }
}

/// Color mode for the current process standard output.
pub fn stdout_color_choice(choice: Option<ColorChoice>) -> bool {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
    let term_dumb = std::env::var("TERM").is_ok_and(|term| term == "dumb");
    color_enabled(choice, io::stdout().is_terminal(), no_color, term_dumb)
}

/// Minimal ANSI styling helper used by human renderers.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    color: bool,
}

impl Style {
    /// Creates a style for the given color setting.
    pub const fn new(color: bool) -> Self {
        Self { color }
    }

    /// Returns `true` when color is enabled.
    pub const fn is_colored(self) -> bool {
        self.color
    }

    fn paint(self, code: &str, text: &str) -> String {
        if self.color {
            format!("\x1b[{code}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }

    /// Styles a heading.
    pub fn heading(self, text: &str) -> String {
        self.paint("1", text)
    }

    /// Styles an `ok` indicator.
    pub fn ok(self, text: &str) -> String {
        self.paint("32", text)
    }

    /// Styles a `warn` indicator.
    pub fn warn(self, text: &str) -> String {
        self.paint("33", text)
    }

    /// Styles a `fail` indicator.
    pub fn fail(self, text: &str) -> String {
        self.paint("31", text)
    }

    /// Styles a secondary/muted detail.
    pub fn dim(self, text: &str) -> String {
        self.paint("2", text)
    }
}

/// Writes UTF-8 data to stdout, treating a closed pipe as success.
pub fn write_stdout(data: &str) -> Result<(), LugtermError> {
    write_bytes_stdout(data.as_bytes())
}

/// Writes bytes to stdout, treating a closed pipe as success.
pub fn write_bytes_stdout(bytes: &[u8]) -> Result<(), LugtermError> {
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    write_to(&mut handle, bytes)?;
    Ok(())
}

fn write_to<W: Write>(writer: &mut W, bytes: &[u8]) -> io::Result<()> {
    match writer.write_all(bytes).and_then(|()| writer.flush()) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    struct BrokenPipeWriter;

    impl Write for BrokenPipeWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("disk full"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn broken_pipe_is_treated_as_success() {
        assert!(write_to(&mut BrokenPipeWriter, b"data").is_ok());
        assert!(write_to(&mut FailingWriter, b"data").is_err());
    }

    #[test]
    fn auto_color_requires_tty_and_respects_no_color_and_dumb_term() {
        assert!(color_enabled(None, true, false, false));
        assert!(!color_enabled(None, false, false, false));
        assert!(!color_enabled(Some(ColorChoice::Auto), true, true, false));
        assert!(!color_enabled(Some(ColorChoice::Auto), true, false, true));
        assert!(color_enabled(Some(ColorChoice::Always), false, true, true));
        assert!(!color_enabled(Some(ColorChoice::Never), true, false, false));
    }

    #[test]
    fn json_format_detection() {
        assert!(OutputFormat::Json.is_json());
        assert!(OutputFormat::Jsonl.is_json());
        assert!(!OutputFormat::Human.is_json());
    }

    #[test]
    fn style_paints_only_when_enabled() {
        let plain = Style::new(false);
        let color = Style::new(true);
        assert_eq!(plain.heading("Hi"), "Hi");
        assert!(color.heading("Hi").contains("\x1b[1m"));
        assert!(color.ok("ok").contains("\x1b[32m"));
        assert!(!plain.is_colored());
        assert!(color.is_colored());
    }
}
