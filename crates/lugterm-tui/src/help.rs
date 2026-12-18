//! Keyboard shortcut help overlay state and content.

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::keymap::{Keymap, PrefixAction};

/// Result of handling a key while the help overlay owns focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpOutcome {
    /// Key was consumed without closing help.
    None,
    /// Help should close and return input to the workspace.
    Close,
}

/// One rendered line of help content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpEntry {
    /// Section heading.
    Section(String),
    /// Key binding and description.
    Shortcut {
        /// Key or key combination.
        keys: String,
        /// Human-readable action.
        description: String,
    },
}

/// Formats a configured leader token for display (for example `M-space` to
/// `Alt+Space`).
pub fn format_leader(raw: &str) -> String {
    let trimmed = raw.trim();
    let (modifier, rest) = if let Some(rest) = trimmed
        .strip_prefix("C-")
        .or_else(|| trimmed.strip_prefix("c-"))
    {
        ("Ctrl", rest)
    } else if let Some(rest) = trimmed
        .strip_prefix("M-")
        .or_else(|| trimmed.strip_prefix("m-"))
    {
        ("Alt", rest)
    } else {
        return trimmed.to_owned();
    };
    if rest.eq_ignore_ascii_case("space") {
        format!("{modifier}+Space")
    } else if rest.chars().count() == 1 {
        format!("{modifier}+{}", rest.to_ascii_uppercase())
    } else {
        format!("{modifier}+{rest}")
    }
}

/// Returns the shortcut entries shown by the help overlay.
pub fn help_entries(leader: &str, keymap: &Keymap) -> Vec<HelpEntry> {
    let prefix = format_leader(leader);
    let p = |action: PrefixAction| format!("{prefix}  {}", keymap.key_for(action));
    let row = |keys: String, description: &str| HelpEntry::Shortcut {
        keys,
        description: description.to_owned(),
    };
    vec![
        HelpEntry::Section("Workspace shortcuts".to_owned()),
        row(p(PrefixAction::Help), "Show this help"),
        row(p(PrefixAction::Manager), "Open the Lugterm Manager"),
        row(p(PrefixAction::Command), "Enter command mode"),
        row(p(PrefixAction::Search), "Search sessions in the manager"),
        row(p(PrefixAction::SessionSelect), "Select / manage sessions"),
        row(p(PrefixAction::WindowSelect), "Select / manage windows"),
        row(p(PrefixAction::Detach), "Detach from the session"),
        row(p(PrefixAction::NewWindow), "Create a new window"),
        row(p(PrefixAction::NextWindow), "Select next window"),
        row(p(PrefixAction::PreviousWindow), "Select previous window"),
        row(
            p(PrefixAction::LastWindow),
            "Return to previously active window",
        ),
        row(format!("{prefix}  1-9"), "Select window by index"),
        row(
            p(PrefixAction::CloseWindow),
            "Close active window (confirm)",
        ),
        row(p(PrefixAction::RenameWindow), "Rename active window"),
        row(
            format!(
                "{prefix}  {} / {}",
                keymap.key_for(PrefixAction::MoveWindowLeft),
                keymap.key_for(PrefixAction::MoveWindowRight)
            ),
            "Move active window left / right",
        ),
        row(p(PrefixAction::SplitRight), "Split pane right"),
        row(p(PrefixAction::SplitDown), "Split pane down"),
        row(
            format!(
                "{prefix}  {} {} {} {} / arrows",
                keymap.key_for(PrefixAction::FocusLeft),
                keymap.key_for(PrefixAction::FocusDown),
                keymap.key_for(PrefixAction::FocusUp),
                keymap.key_for(PrefixAction::FocusRight)
            ),
            "Focus pane in a direction",
        ),
        row(
            format!(
                "{prefix}  {} {} {} {}",
                keymap.key_for(PrefixAction::GrowLeft),
                keymap.key_for(PrefixAction::GrowDown),
                keymap.key_for(PrefixAction::GrowUp),
                keymap.key_for(PrefixAction::GrowRight)
            ),
            "Grow active pane left / down / up / right (5%)",
        ),
        row(
            format!(
                "{prefix}  {} {} {} / {}",
                keymap.key_for(PrefixAction::NextPane),
                keymap.key_for(PrefixAction::PreviousPane),
                keymap.key_for(PrefixAction::LastPane),
                keymap.key_for(PrefixAction::MovePane)
            ),
            "Next / previous / last pane; move pane to window",
        ),
        row(p(PrefixAction::ClosePane), "Close active pane (confirm)"),
        row(p(PrefixAction::ZoomPane), "Toggle pane zoom"),
        row(
            p(PrefixAction::ResizePane),
            "Enter resize mode (repeatable arrow adjustments)",
        ),
        row(
            p(PrefixAction::Visual),
            "Enter visual mode with visible pane cell cursor",
        ),
        row(p(PrefixAction::Copy), "Enter copy / scrollback mode"),
        HelpEntry::Section("Mode keys".to_owned()),
        row(
            "VISUAL: h j k l / arrows".to_owned(),
            "Move the visible cursor by cell inside pane content",
        ),
        row(
            "VISUAL: Tab / Shift-Tab".to_owned(),
            "Cycle the selected pane in layout order / cross at edges",
        ),
        row(
            "VISUAL: Enter / s / m / Esc".to_owned(),
            "Focus / swap with original / move to window / cancel",
        ),
        row(
            "RESIZE: arrows h j k l".to_owned(),
            "Grow active pane toward direction by 5%",
        ),
        row(
            "RESIZE: Shift+arrows / H J K L".to_owned(),
            "Shrink active pane from that side by 5%",
        ),
        row("RESIZE: Enter / Esc".to_owned(), "Leave resize mode"),
        row("COPY: ↑ ↓ / PgUp PgDn".to_owned(), "Scroll captured lines"),
        row(
            "COPY: Space / y / Enter / Esc".to_owned(),
            "Select / copy to 'copy' / exit",
        ),
        row(
            "COMMAND: :".to_owned(),
            "Commands: new-window, next/prev/last-window, move-window-left/right, split, close-pane, move-pane, zoom, resize/shrink, focus, rename-window, move-window, session, detach, help",
        ),
        row(
            "PROMPT: Enter / Esc / Ctrl-U".to_owned(),
            "Submit / cancel / clear input",
        ),
        row(
            "CONFIRM: y or Enter  ·  n or Esc".to_owned(),
            "Confirm / cancel action",
        ),
        HelpEntry::Section("Lugterm Manager".to_owned()),
        row("Tab / Shift-Tab / ← →".to_owned(), "Switch section"),
        row("↑ ↓ / PgUp PgDn".to_owned(), "Move or page selection"),
        row("Home / End".to_owned(), "First / last item"),
        row("Enter".to_owned(), "Activate selection or run action"),
        row("/".to_owned(), "Search current section (fuzzy)"),
        row("Esc".to_owned(), "Clear filter / close manager or help"),
        row("n / r / x".to_owned(), "New / rename / close item"),
        row("[ / ]".to_owned(), "Reorder window (Windows)"),
        row("s / d".to_owned(), "Split pane right / down (Panes)"),
        row("z / + / -".to_owned(), "Zoom / resize pane (Panes)"),
        row(
            "y / Enter  ·  n / Esc".to_owned(),
            "Confirm / cancel action",
        ),
        row("Ctrl-U".to_owned(), "Clear prompt or search input"),
    ]
}

/// Scrollable help overlay state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelpOverlay {
    open: bool,
    scroll: usize,
}

impl HelpOverlay {
    /// Creates a closed help overlay.
    pub fn new() -> Self {
        Self::default()
    }

    /// Opens help at the top.
    pub fn open(&mut self) {
        self.open = true;
        self.scroll = 0;
    }

    /// Closes help and resets scroll.
    pub fn close(&mut self) {
        self.open = false;
        self.scroll = 0;
    }

    /// Whether help currently owns keyboard input.
    pub const fn is_open(&self) -> bool {
        self.open
    }

    /// Current scroll offset in content lines.
    pub const fn scroll(&self) -> usize {
        self.scroll
    }

    /// Handles one key while help is open.
    pub fn handle_key(
        &mut self,
        key: &KeyEvent,
        visible_rows: usize,
        total_lines: usize,
    ) -> HelpOutcome {
        if !self.open || key.kind == KeyEventKind::Release {
            return HelpOutcome::None;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if key.code == KeyCode::Esc
            || (!ctrl && !alt && matches!(key.code, KeyCode::Char('?') | KeyCode::Char('q')))
        {
            self.close();
            return HelpOutcome::Close;
        }
        if ctrl || alt {
            return HelpOutcome::None;
        }
        let page = visible_rows.max(1);
        let max_scroll = total_lines.saturating_sub(page);
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.scroll = self.scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.scroll = self.scroll.saturating_add(1).min(max_scroll);
            }
            KeyCode::PageUp => {
                self.scroll = self.scroll.saturating_sub(page);
            }
            KeyCode::PageDown => {
                self.scroll = self.scroll.saturating_add(page).min(max_scroll);
            }
            KeyCode::Home => {
                self.scroll = 0;
            }
            KeyCode::End => {
                self.scroll = max_scroll;
            }
            _ => {}
        }
        self.scroll = self.scroll.min(max_scroll);
        HelpOutcome::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn formats_leader_tokens() {
        assert_eq!(format_leader("M-space"), "Alt+Space");
        assert_eq!(format_leader("C-space"), "Ctrl+Space");
        assert_eq!(format_leader("C-a"), "Ctrl+A");
        assert_eq!(format_leader("M-x"), "Alt+X");
        assert_eq!(format_leader("x"), "x");
    }

    #[test]
    fn entries_include_prefix_manager_and_help_shortcuts() {
        let entries = help_entries("M-space", &Keymap::default());
        let shortcuts = entries
            .iter()
            .filter_map(|entry| match entry {
                HelpEntry::Shortcut { keys, description } => {
                    Some((keys.as_str(), description.as_str()))
                }
                HelpEntry::Section(_) => None,
            })
            .collect::<Vec<_>>();
        assert!(
            shortcuts
                .iter()
                .any(|(keys, _)| keys.contains("Alt+Space  ?"))
        );
        assert!(
            shortcuts
                .iter()
                .any(|(keys, _)| keys.contains("Alt+Space  m"))
        );
        assert!(
            shortcuts
                .iter()
                .any(|(_, description)| *description == "Show this help")
        );
        assert!(
            shortcuts
                .iter()
                .any(|(_, description)| *description == "Open the Lugterm Manager")
        );
        assert_eq!(
            entries
                .iter()
                .filter(|entry| matches!(entry, HelpEntry::Section(_)))
                .count(),
            3
        );
    }

    #[test]
    fn entries_cover_every_configured_prefix_action_and_new_mode_hints() {
        let keymap = Keymap::default();
        let entries = help_entries("M-space", &keymap);
        let all_keys: String = entries
            .iter()
            .map(|entry| match entry {
                HelpEntry::Shortcut { keys, description } => {
                    format!("{keys} :: {description}")
                }
                HelpEntry::Section(title) => title.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        for action in [
            PrefixAction::LastWindow,
            PrefixAction::CloseWindow,
            PrefixAction::RenameWindow,
            PrefixAction::MoveWindowLeft,
            PrefixAction::MoveWindowRight,
            PrefixAction::PreviousPane,
            PrefixAction::MovePane,
            PrefixAction::GrowLeft,
            PrefixAction::GrowDown,
            PrefixAction::GrowUp,
            PrefixAction::GrowRight,
            PrefixAction::ClosePane,
            PrefixAction::ZoomPane,
            PrefixAction::Visual,
        ] {
            let key = keymap.key_for(action);
            assert!(
                all_keys.contains(&format!("Alt+Space  {key}"))
                    || all_keys.contains(&key.to_string()),
                "help missing binding for {action:?} key {key}"
            );
        }
        assert!(all_keys.contains("Close active pane (confirm)"));
        assert!(all_keys.contains("VISUAL: Enter / s / m / Esc"));
        assert!(all_keys.contains("RESIZE: Shift+arrows / H J K L"));
        assert!(all_keys.contains("move-window-left/right"));
    }

    #[test]
    fn open_close_and_scrolling_clamp() {
        let mut help = HelpOverlay::new();
        assert!(!help.is_open());
        help.open();
        assert!(help.is_open());
        assert_eq!(help.scroll(), 0);
        let total = help_entries("M-space", &Keymap::default()).len();
        for _ in 0..100 {
            assert_eq!(
                help.handle_key(&key(KeyCode::Down), 5, total),
                HelpOutcome::None
            );
        }
        assert_eq!(help.scroll(), total - 5);
        help.handle_key(&key(KeyCode::PageUp), 5, total);
        assert_eq!(help.scroll(), (total - 5).saturating_sub(5));
        help.handle_key(&key(KeyCode::Home), 5, total);
        assert_eq!(help.scroll(), 0);
        help.handle_key(&key(KeyCode::End), 5, total);
        assert_eq!(help.scroll(), total - 5);
        help.handle_key(&key(KeyCode::Up), 5, total);
        assert_eq!(help.scroll(), total - 6);
        help.handle_key(&key(KeyCode::Char('j')), 5, total);
        assert_eq!(help.scroll(), total - 5);
        assert_eq!(
            help.handle_key(&key(KeyCode::Esc), 5, total),
            HelpOutcome::Close
        );
        assert!(!help.is_open());
        assert_eq!(help.scroll(), 0);
    }

    #[test]
    fn q_and_question_mark_close_but_release_is_ignored() {
        let mut help = HelpOverlay::new();
        help.open();
        let total = help_entries("M-space", &Keymap::default()).len();
        let release = KeyEvent::new_with_kind(
            KeyCode::Char('q'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        );
        assert_eq!(help.handle_key(&release, 10, total), HelpOutcome::None);
        assert!(help.is_open());
        assert_eq!(
            help.handle_key(&key(KeyCode::Char('?')), 10, total),
            HelpOutcome::Close
        );
        help.open();
        assert_eq!(
            help.handle_key(&key(KeyCode::Char('q')), 10, total),
            HelpOutcome::Close
        );
    }

    #[test]
    fn ctrl_and_alt_modified_keys_do_not_scroll_or_close() {
        let mut help = HelpOverlay::new();
        help.open();
        let total = help_entries("M-space", &Keymap::default()).len();
        let alt_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::ALT);
        assert_eq!(help.handle_key(&alt_q, 5, total), HelpOutcome::None);
        assert!(help.is_open());
        let ctrl_down = KeyEvent::new(KeyCode::Down, KeyModifiers::CONTROL);
        assert_eq!(help.handle_key(&ctrl_down, 5, total), HelpOutcome::None);
        assert_eq!(help.scroll(), 0);
    }
}
