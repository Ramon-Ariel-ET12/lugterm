//! Runtime keymap for configurable leader-prefix actions.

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
    /// Return to the previously active window.
    LastWindow,
    /// Close the active window.
    CloseWindow,
    /// Rename the active window.
    RenameWindow,
    /// Move the active window one position left.
    MoveWindowLeft,
    /// Move the active window one position right.
    MoveWindowRight,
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
    /// Focus previous pane.
    PreviousPane,
    /// Focus last focused pane.
    LastPane,
    /// Move the active pane to another window.
    MovePane,
    /// Grow the active pane toward the left.
    GrowLeft,
    /// Grow the active pane downward.
    GrowDown,
    /// Grow the active pane upward.
    GrowUp,
    /// Grow the active pane toward the right.
    GrowRight,
    /// Close active pane.
    ClosePane,
    /// Toggle zoom on active pane.
    ZoomPane,
    /// Open window selector.
    WindowSelect,
    /// Open session selector.
    SessionSelect,
    /// Open the resize parameter prompt (legacy resize action).
    ResizePane,
    /// Enter text selection mode.
    Visual,
    /// Enter scrollback mode.
    Scroll,
    /// Open the transient command prompt.
    Command,
    /// Enter terminal scrollback search.
    Search,
    /// Shrink the active pane from its left edge.
    ShrinkLeft,
    /// Shrink the active pane from its bottom edge.
    ShrinkDown,
    /// Shrink the active pane from its top edge.
    ShrinkUp,
    /// Shrink the active pane from its right edge.
    ShrinkRight,
    /// Swap the active pane with another pane target.
    SwapPane,
}

/// Resolved runtime keymap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    bindings: Vec<(PrefixAction, char)>,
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
                (PrefixAction::LastWindow, config.last_window),
                (PrefixAction::CloseWindow, config.close_window),
                (PrefixAction::RenameWindow, config.rename_window),
                (PrefixAction::MoveWindowLeft, config.move_window_left),
                (PrefixAction::MoveWindowRight, config.move_window_right),
                (PrefixAction::SplitRight, config.split_right),
                (PrefixAction::SplitDown, config.split_down),
                (PrefixAction::FocusLeft, config.focus_left),
                (PrefixAction::FocusDown, config.focus_down),
                (PrefixAction::FocusUp, config.focus_up),
                (PrefixAction::FocusRight, config.focus_right),
                (PrefixAction::NextPane, config.next_pane),
                (PrefixAction::PreviousPane, config.previous_pane),
                (PrefixAction::LastPane, config.last_pane),
                (PrefixAction::MovePane, config.move_pane),
                (PrefixAction::GrowLeft, config.grow_left),
                (PrefixAction::GrowDown, config.grow_down),
                (PrefixAction::GrowUp, config.grow_up),
                (PrefixAction::GrowRight, config.grow_right),
                (PrefixAction::ClosePane, config.close_pane),
                (PrefixAction::ZoomPane, config.zoom_pane),
                (PrefixAction::WindowSelect, config.window_select),
                (PrefixAction::SessionSelect, config.session_select),
                (PrefixAction::ResizePane, config.resize_pane),
                (PrefixAction::Visual, config.visual),
                (PrefixAction::Scroll, config.scroll),
                (PrefixAction::Command, config.command),
                (PrefixAction::Search, config.search),
                (PrefixAction::ShrinkLeft, config.shrink_left),
                (PrefixAction::ShrinkDown, config.shrink_down),
                (PrefixAction::ShrinkUp, config.shrink_up),
                (PrefixAction::ShrinkRight, config.shrink_right),
                (PrefixAction::SwapPane, config.swap_pane),
            ],
        }
    }

    /// Resolves a key event to a prefix action. Shift is allowed for symbols
    /// such as `?` and uppercase action keys; Ctrl/Alt-modified keys are not
    /// prefix bindings.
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
        assert_eq!(before, 39);
        let keymap = Keymap::from_config(&config);
        assert_eq!(keymap.key_for(PrefixAction::Manager), 'm');
        assert_eq!(keymap.key_for(PrefixAction::Help), '?');
        assert_eq!(keymap.key_for(PrefixAction::Command), ':');
        assert_eq!(keymap.key_for(PrefixAction::Scroll), '[');
        assert_eq!(keymap.key_for(PrefixAction::Visual), 'v');
        assert_eq!(keymap.key_for(PrefixAction::LastWindow), 'b');
        assert_eq!(keymap.key_for(PrefixAction::MoveWindowLeft), '<');
        assert_eq!(keymap.key_for(PrefixAction::GrowRight), 'L');
        assert_eq!(keymap.key_for(PrefixAction::ShrinkRight), '}');
        assert_eq!(keymap.key_for(PrefixAction::SwapPane), 'S');
        assert_eq!(keymap.bindings().len(), 39);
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

    #[test]
    fn every_default_binding_resolves_to_its_action() {
        let keymap = Keymap::default();
        let bindings = keymap.bindings().to_vec();
        assert_eq!(bindings.len(), 39);
        for (action, ch) in bindings {
            let modifiers = if ch.is_uppercase() {
                KeyModifiers::SHIFT
            } else {
                KeyModifiers::NONE
            };
            let event = KeyEvent::new(KeyCode::Char(ch), modifiers);
            assert_eq!(
                keymap.resolve(&event),
                Some(action),
                "binding {ch:?} did not resolve to {action:?}"
            );
            assert_eq!(keymap.key_for(action), ch);
        }
    }

    #[test]
    fn shifted_directional_actions_resolve_distinctly() {
        let keymap = Keymap::default();
        assert_eq!(
            keymap.resolve(&KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE)),
            Some(PrefixAction::FocusRight)
        );
        assert_eq!(
            keymap.resolve(&KeyEvent::new(KeyCode::Char('L'), KeyModifiers::SHIFT)),
            Some(PrefixAction::GrowRight)
        );
        assert_eq!(
            keymap.resolve(&KeyEvent::new(KeyCode::Char('o'), KeyModifiers::NONE)),
            Some(PrefixAction::NextPane)
        );
        assert_eq!(
            keymap.resolve(&KeyEvent::new(KeyCode::Char('O'), KeyModifiers::SHIFT)),
            Some(PrefixAction::PreviousPane)
        );
    }
}
