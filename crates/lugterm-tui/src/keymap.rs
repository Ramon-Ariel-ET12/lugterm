//! Runtime keymap for configurable leader-prefix actions.

use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use lugterm_config::{KeybindingsConfig, UiConfig};

/// Actions available after pressing the leader key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixAction {
    /// Open the Lugterm Manager.
    Manager,
    /// Open the keyboard shortcut help overlay.
    Help,
    /// Detach from the session.
    Detach,
    /// Create a new window.
    NewWindow,
    /// Select the next window.
    NextWindow,
    /// Select the previous window.
    PreviousWindow,
    /// Split right.
    SplitRight,
    /// Split down.
    SplitDown,
    /// Focus pane left.
    FocusLeft,
    /// Focus pane down.
    FocusDown,
    /// Focus pane up.
    FocusUp,
    /// Focus pane right.
    FocusRight,
    /// Focus next pane.
    NextPane,
    /// Focus last focused pane.
    LastPane,
    /// Close active pane.
    ClosePane,
    /// Toggle zoom on active pane.
    ZoomPane,
    /// Open window selector.
    WindowSelect,
    /// Open session selector.
    SessionSelect,
    /// Enter pane resize mode.
    ResizePane,
    /// Enter pane visual selection mode.
    Visual,
    /// Enter scrollback copy mode.
    Copy,
    /// Enter command mode.
    Command,
    /// Open manager search mode.
    Search,
}

/// Resolved runtime keymap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    bindings: Vec<(PrefixAction, char)>,
    /// Leader sequence timeout.
    pub timeout: Duration,
}

impl Keymap {
    /// Builds a keymap from UI configuration.
    pub fn from_ui(ui: &UiConfig) -> Self {
        Self::from_config(&ui.keybindings)
    }

    /// Builds a keymap from keybinding configuration.
    pub fn from_config(config: &KeybindingsConfig) -> Self {
        Self {
            bindings: vec![
                (PrefixAction::Manager, config.manager),
                (PrefixAction::Help, config.help),
                (PrefixAction::Detach, config.detach),
                (PrefixAction::NewWindow, config.new_window),
                (PrefixAction::NextWindow, config.next_window),
                (PrefixAction::PreviousWindow, config.previous_window),
                (PrefixAction::SplitRight, config.split_right),
                (PrefixAction::SplitDown, config.split_down),
                (PrefixAction::FocusLeft, config.focus_left),
                (PrefixAction::FocusDown, config.focus_down),
                (PrefixAction::FocusUp, config.focus_up),
                (PrefixAction::FocusRight, config.focus_right),
                (PrefixAction::NextPane, config.next_pane),
                (PrefixAction::LastPane, config.last_pane),
                (PrefixAction::ClosePane, config.close_pane),
                (PrefixAction::ZoomPane, config.zoom_pane),
                (PrefixAction::WindowSelect, config.window_select),
                (PrefixAction::SessionSelect, config.session_select),
                (PrefixAction::ResizePane, config.resize_pane),
                (PrefixAction::Visual, config.visual),
                (PrefixAction::Copy, config.copy),
                (PrefixAction::Command, config.command),
                (PrefixAction::Search, config.search),
            ],
            timeout: Duration::from_millis(u64::from(config.timeout_ms)),
        }
    }

    /// Resolves a key event to a prefix action. Shift is allowed for symbols
    /// such as `?` and `%`; Ctrl/Alt-modified keys are not prefix bindings.
    pub fn resolve(&self, key: &KeyEvent) -> Option<PrefixAction> {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return None;
        }
        let KeyCode::Char(ch) = key.code else {
            return None;
        };
        self.bindings
            .iter()
            .find(|(_, bound)| *bound == ch)
            .map(|(action, _)| *action)
    }

    /// Returns the configured key for an action.
    pub fn key_for(&self, action: PrefixAction) -> char {
        self.bindings
            .iter()
            .find(|(candidate, _)| *candidate == action)
            .map(|(_, ch)| *ch)
            .unwrap_or('?')
    }

    /// Returns all bindings in stable order.
    pub fn bindings(&self) -> &[(PrefixAction, char)] {
        &self.bindings
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::from_config(&KeybindingsConfig::default())
    }
}

/// Human-readable key description for unknown leader keys.
pub fn describe_key(key: &KeyEvent) -> String {
    match key.code {
        KeyCode::Char(' ') => "Space".to_owned(),
        KeyCode::Char(ch) => ch.to_string(),
        KeyCode::Enter => "Enter".to_owned(),
        KeyCode::Tab => "Tab".to_owned(),
        KeyCode::BackTab => "Shift-Tab".to_owned(),
        KeyCode::Esc => "Esc".to_owned(),
        KeyCode::Backspace => "Backspace".to_owned(),
        KeyCode::Up => "↑".to_owned(),
        KeyCode::Down => "↓".to_owned(),
        KeyCode::Left => "←".to_owned(),
        KeyCode::Right => "→".to_owned(),
        _ => "key".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lugterm_config::KeybindingsConfig;

    #[test]
    fn defaults_are_complete_and_unique() {
        let config = KeybindingsConfig::default();
        let mut keys: Vec<char> = config.actions().into_iter().map(|(_, ch)| ch).collect();
        keys.sort_unstable();
        let before = keys.len();
        keys.dedup();
        assert_eq!(before, keys.len());
        let keymap = Keymap::from_config(&config);
        assert_eq!(keymap.key_for(PrefixAction::Manager), 'm');
        assert_eq!(keymap.key_for(PrefixAction::Help), '?');
        assert_eq!(keymap.key_for(PrefixAction::Command), ':');
        assert_eq!(keymap.key_for(PrefixAction::Copy), '[');
        assert_eq!(keymap.key_for(PrefixAction::Visual), 'v');
        assert_eq!(keymap.timeout, Duration::from_millis(1500));
    }

    #[test]
    fn custom_binding_resolves_and_ignores_modified_keys() {
        let config = KeybindingsConfig {
            manager: 'M',
            help: 'h', // keymap allows overrides; config validation rejects duplicates
            ..KeybindingsConfig::default()
        };
        let keymap = Keymap::from_config(&config);
        assert_eq!(
            keymap.resolve(&KeyEvent::new(KeyCode::Char('M'), KeyModifiers::NONE)),
            Some(PrefixAction::Manager)
        );
        assert_eq!(
            keymap.resolve(&KeyEvent::new(KeyCode::Char('h'), KeyModifiers::SHIFT)),
            Some(PrefixAction::Help)
        );
        assert_eq!(
            keymap.resolve(&KeyEvent::new(KeyCode::Char('m'), KeyModifiers::CONTROL)),
            None
        );
    }
}
