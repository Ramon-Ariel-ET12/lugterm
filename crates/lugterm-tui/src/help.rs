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
        HelpEntry::Section("Five modes".to_owned()),
        row(
            "NORMAL".to_owned(),
            "Forward input to the active PTY; Leader opens workspace actions",
        ),
        row(
            "LEADER".to_owned(),
            "Wait for a workspace shortcut; Esc cancels; no timeout",
        ),
        row(
            "SCROLL".to_owned(),
            "Browse pane scrollback without touching the PTY",
        ),
        row(
            "VISUAL".to_owned(),
            "tmux-style text cursor and selection; copy to 'copy' buffer",
        ),
        row(
            "SEARCH".to_owned(),
            "Terminal scrollback search in query or results phase",
        ),
        HelpEntry::Section("Leader shortcuts".to_owned()),
        row(p(PrefixAction::Help), "Show this help"),
        row(p(PrefixAction::Manager), "Open the Lugterm Manager"),
        row(p(PrefixAction::Command), "Open transient command prompt"),
        row(
            p(PrefixAction::Search),
            "Search active pane scrollback (terminal SEARCH)",
        ),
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
                "{prefix}  {} {} {} {}",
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
            "Grow active pane left / down / up / right (repeatable)",
        ),
        row(
            format!(
                "{prefix}  {} {} {} {}",
                keymap.key_for(PrefixAction::ShrinkLeft),
                keymap.key_for(PrefixAction::ShrinkDown),
                keymap.key_for(PrefixAction::ShrinkUp),
                keymap.key_for(PrefixAction::ShrinkRight)
            ),
            "Shrink active pane from left / bottom / top / right edge (repeatable)",
        ),
        row(
            p(PrefixAction::ResizePane),
            "Open transient resize prompt (grow/shrink direction amount)",
        ),
        row(
            p(PrefixAction::SwapPane),
            "Swap active pane with a pane target prompt",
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
        row(p(PrefixAction::Visual), "Enter VISUAL text selection"),
        row(p(PrefixAction::Scroll), "Enter SCROLL history browsing"),
        HelpEntry::Section("SCROLL keys".to_owned()),
        row(
            "j/k or ↓/↑".to_owned(),
            "Scroll one line toward newer/older output",
        ),
        row("Ctrl+d / Ctrl+u".to_owned(), "Half-page down / up"),
        row(
            "Ctrl+f / Ctrl+b · PgDn/PgUp".to_owned(),
            "Full-page down / up",
        ),
        row(
            "g / G · Home/End".to_owned(),
            "Jump to top of history / live bottom",
        ),
        row("/ or ?".to_owned(), "Enter SEARCH forward / backward"),
        row(
            "v".to_owned(),
            "Transition to VISUAL at this scroll position",
        ),
        row(
            "Esc or q".to_owned(),
            "Leave SCROLL preserving this scroll position",
        ),
        HelpEntry::Section("VISUAL keys".to_owned()),
        row(
            "h j k l / arrows".to_owned(),
            "Move cell cursor (wide chars never split)",
        ),
        row(
            "0 / $ · w/b/e".to_owned(),
            "Line start/end · next/previous word/end",
        ),
        row(
            "Ctrl+f/b / Ctrl+d/u · H/M/L".to_owned(),
            "Page/half-page · top/middle/bottom visible line",
        ),
        row("g / G".to_owned(), "First / last line of history"),
        row(
            "f/F char · ; / ,".to_owned(),
            "Find character forward/back; repeat or reverse",
        ),
        row("1-9 prefix".to_owned(), "Numeric repeat count for motions"),
        row(
            "Space / v · V · W · Tab".to_owned(),
            "Start character selection · line · word · cycle type",
        ),
        row(
            "y or Enter".to_owned(),
            "Copy selection to server buffer 'copy' and exit",
        ),
        row("c".to_owned(), "Clear selection without leaving VISUAL"),
        row(
            "/ or ?".to_owned(),
            "Search while preserving selection and viewport",
        ),
        row(
            "Esc".to_owned(),
            "Clear selection, or exit VISUAL when no selection",
        ),
        HelpEntry::Section("SEARCH keys".to_owned()),
        row(
            "Query: chars Backspace/Delete ←/→".to_owned(),
            "Edit query; live highlights update",
        ),
        row(
            "Query: Enter / Esc".to_owned(),
            "Confirm to results / cancel to previous mode",
        ),
        row(
            "Results: n / N".to_owned(),
            "Next / previous match in search direction",
        ),
        row(
            "Results: c · w · r".to_owned(),
            "Toggle case sensitivity · whole word · wraparound",
        ),
        row(
            "Results: j/k PgUp/PgDn Ctrl+d/u/f/b g/G".to_owned(),
            "Keep search active and scroll history",
        ),
        row(
            "Results: / or ?".to_owned(),
            "Start a new forward/backward query",
        ),
        row(
            "Results: Esc".to_owned(),
            "Return to previous mode preserving current view",
        ),
        row(
            "COMMAND prompt: :".to_owned(),
            "Commands: new-window, next/prev/last-window, move-window-left/right, split, close-pane, move-pane, swap, zoom, resize/shrink, focus, rename-window, move-window, session, search, search-backward, manager-search, reload, detach, help",
        ),
        row(
            "Prompt/confirm".to_owned(),
            "Enter submit · Esc cancel · y/n confirm · Ctrl-U clear",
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
            6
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
        assert!(all_keys.contains("SCROLL keys"));
        assert!(all_keys.contains("VISUAL keys"));
        assert!(all_keys.contains("SEARCH keys"));
        assert!(all_keys.contains("Shrink active pane"));
        assert!(all_keys.contains("move-window-left/right"));
        for action in [
            PrefixAction::Scroll,
            PrefixAction::ShrinkLeft,
            PrefixAction::ShrinkDown,
            PrefixAction::ShrinkUp,
            PrefixAction::ShrinkRight,
            PrefixAction::Search,
        ] {
            let key = keymap.key_for(action);
            assert!(all_keys.contains(&key.to_string()), "missing {action:?}");
        }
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
