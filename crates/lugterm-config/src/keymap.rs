//! Configurable leader-prefix keybindings.

use std::path::Path;

use kdl::KdlNode;
use serde::{Deserialize, Serialize};

use crate::ConfigError;

use super::semantic_error;
use super::ui::{escape, integer_argument, no_arguments, no_children, see_once, string_argument};

/// Configurable keys after the leader prefix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindingsConfig {
    /// Open the Lugterm Manager.
    pub manager: char,
    /// Show the keyboard shortcut help.
    pub help: char,
    /// Detach from the session.
    pub detach: char,
    /// Create a new window.
    #[serde(rename = "new-window")]
    pub new_window: char,
    /// Select the next window.
    #[serde(rename = "next-window")]
    pub next_window: char,
    /// Select the previous window.
    #[serde(rename = "previous-window")]
    pub previous_window: char,
    /// Return to the previously active window.
    #[serde(rename = "last-window")]
    pub last_window: char,
    /// Close the active window.
    #[serde(rename = "close-window")]
    pub close_window: char,
    /// Rename the active window.
    #[serde(rename = "rename-window")]
    pub rename_window: char,
    /// Move the active window one position left in the window order.
    #[serde(rename = "move-window-left")]
    pub move_window_left: char,
    /// Move the active window one position right in the window order.
    #[serde(rename = "move-window-right")]
    pub move_window_right: char,
    /// Split the active pane to the right.
    #[serde(rename = "split-right")]
    pub split_right: char,
    /// Split the active pane downward.
    #[serde(rename = "split-down")]
    pub split_down: char,
    /// Focus pane to the left.
    #[serde(rename = "focus-left")]
    pub focus_left: char,
    /// Focus pane downward.
    #[serde(rename = "focus-down")]
    pub focus_down: char,
    /// Focus pane upward.
    #[serde(rename = "focus-up")]
    pub focus_up: char,
    /// Focus pane to the right.
    #[serde(rename = "focus-right")]
    pub focus_right: char,
    /// Focus the next pane.
    #[serde(rename = "next-pane")]
    pub next_pane: char,
    /// Focus the previous pane.
    #[serde(rename = "previous-pane")]
    pub previous_pane: char,
    /// Focus the last focused pane.
    #[serde(rename = "last-pane")]
    pub last_pane: char,
    /// Move the active pane to another window.
    #[serde(rename = "move-pane")]
    pub move_pane: char,
    /// Grow the active pane toward the left.
    #[serde(rename = "grow-left")]
    pub grow_left: char,
    /// Grow the active pane downward.
    #[serde(rename = "grow-down")]
    pub grow_down: char,
    /// Grow the active pane upward.
    #[serde(rename = "grow-up")]
    pub grow_up: char,
    /// Grow the active pane toward the right.
    #[serde(rename = "grow-right")]
    pub grow_right: char,
    /// Close the active pane.
    #[serde(rename = "close-pane")]
    pub close_pane: char,
    /// Toggle zoom on the active pane.
    #[serde(rename = "zoom-pane")]
    pub zoom_pane: char,
    /// Open the window selector.
    #[serde(rename = "window-select")]
    pub window_select: char,
    /// Open the session selector.
    #[serde(rename = "session-select")]
    pub session_select: char,
    /// Open the resize parameter prompt (legacy action).
    #[serde(rename = "resize-pane")]
    pub resize_pane: char,
    /// Enter pane visual text selection mode.
    pub visual: char,
    /// Enter scrollback mode.
    #[serde(rename = "scroll", alias = "copy")]
    pub scroll: char,
    /// Enter command-line prompt.
    pub command: char,
    /// Enter terminal scrollback search.
    pub search: char,
    /// Shrink the active pane from its left edge.
    #[serde(rename = "shrink-left")]
    pub shrink_left: char,
    /// Swap active pane with another pane target.
    #[serde(rename = "swap-pane")]
    pub swap_pane: char,
    /// Shrink the active pane from its bottom edge.
    #[serde(rename = "shrink-down")]
    pub shrink_down: char,
    /// Shrink the active pane from its top edge.
    #[serde(rename = "shrink-up")]
    pub shrink_up: char,
    /// Shrink the active pane from its right edge.
    #[serde(rename = "shrink-right")]
    pub shrink_right: char,
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            manager: 'm',
            help: '?',
            detach: 'd',
            new_window: 'c',
            next_window: 'n',
            previous_window: 'p',
            last_window: 'b',
            close_window: '&',
            rename_window: 't',
            move_window_left: '<',
            move_window_right: '>',
            split_right: '%',
            split_down: '"',
            focus_left: 'h',
            focus_down: 'j',
            focus_up: 'k',
            focus_right: 'l',
            next_pane: 'o',
            previous_pane: 'O',
            last_pane: ';',
            move_pane: 'M',
            grow_left: 'H',
            grow_down: 'J',
            grow_up: 'K',
            grow_right: 'L',
            close_pane: 'x',
            zoom_pane: 'z',
            window_select: 'w',
            session_select: 's',
            resize_pane: 'r',
            visual: 'v',
            scroll: '[',
            command: ':',
            search: '/',
            shrink_left: '{',
            shrink_down: '(',
            shrink_up: ')',
            shrink_right: '}',
            swap_pane: 'S',
        }
    }
}

impl KeybindingsConfig {
    /// All key actions in stable order.
    pub fn actions(&self) -> [(&'static str, char); 39] {
        [
            ("manager", self.manager),
            ("help", self.help),
            ("detach", self.detach),
            ("new-window", self.new_window),
            ("next-window", self.next_window),
            ("previous-window", self.previous_window),
            ("last-window", self.last_window),
            ("close-window", self.close_window),
            ("rename-window", self.rename_window),
            ("move-window-left", self.move_window_left),
            ("move-window-right", self.move_window_right),
            ("split-right", self.split_right),
            ("split-down", self.split_down),
            ("focus-left", self.focus_left),
            ("focus-down", self.focus_down),
            ("focus-up", self.focus_up),
            ("focus-right", self.focus_right),
            ("next-pane", self.next_pane),
            ("previous-pane", self.previous_pane),
            ("last-pane", self.last_pane),
            ("move-pane", self.move_pane),
            ("grow-left", self.grow_left),
            ("grow-down", self.grow_down),
            ("grow-up", self.grow_up),
            ("grow-right", self.grow_right),
            ("close-pane", self.close_pane),
            ("zoom-pane", self.zoom_pane),
            ("window-select", self.window_select),
            ("session-select", self.session_select),
            ("resize-pane", self.resize_pane),
            ("visual", self.visual),
            ("scroll", self.scroll),
            ("command", self.command),
            ("search", self.search),
            ("shrink-left", self.shrink_left),
            ("shrink-down", self.shrink_down),
            ("shrink-up", self.shrink_up),
            ("shrink-right", self.shrink_right),
            ("swap-pane", self.swap_pane),
        ]
    }

    /// Looks up a keybinding value by its configuration name.
    pub fn get_value(&self, key: &str) -> Option<String> {
        self.actions()
            .into_iter()
            .find(|(name, _)| *name == key)
            .map(|(_, ch)| ch.to_string())
    }

    /// Renders the keybindings block for `config show`.
    pub fn render_kdl(&self) -> String {
        let mut out = String::new();
        out.push_str("keybindings {\n");
        for (name, ch) in self.actions() {
            out.push_str(&format!("        {name} \"{}\"\n", escape(&ch.to_string())));
        }
        out.push_str("    }\n");
        out
    }
}

/// Parses a `keybindings { ... }` node.
pub(crate) fn parse_keybindings(
    text: &str,
    path: &Path,
    node: &KdlNode,
) -> Result<KeybindingsConfig, ConfigError> {
    no_arguments(text, path, node)?;
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "keybindings must contain child nodes"))?;
    let mut config = KeybindingsConfig::default();
    let mut seen = Vec::new();
    let mut used_keys: Vec<(char, String)> = Vec::new();
    for child in children.nodes() {
        let raw_name = child.name().value();
        let name = if raw_name == "copy" {
            "scroll"
        } else {
            raw_name
        };
        see_once(&mut seen, text, path, child)?;
        no_children(text, path, child)?;
        if name == "timeout-ms" {
            // Accepted for compatibility with pre-0.2 configuration files. Leader
            // sequences no longer time out; the value is validated and ignored.
            let _ = integer_argument(text, path, child, "timeout-ms", 0, 60_000)?;
            continue;
        }
        if !config.actions().iter().any(|(action, _)| *action == name) {
            return Err(semantic_error(
                text,
                path,
                child,
                &format!("unknown keybinding action '{name}'"),
            ));
        }
        let raw = string_argument(text, path, child, name)?;
        let mut chars = raw.chars();
        let Some(ch) = chars.next() else {
            return Err(semantic_error(
                text,
                path,
                child,
                "keybinding must be a single character",
            ));
        };
        if chars.next().is_some() || ch.is_control() || ch.is_whitespace() {
            return Err(semantic_error(
                text,
                path,
                child,
                "keybinding must be a single printable non-space character",
            ));
        }
        if let Some((_, previous)) = used_keys.iter().find(|(key, _)| *key == ch) {
            return Err(semantic_error(
                text,
                path,
                child,
                &format!("duplicate key '{ch}' (already bound to '{previous}')"),
            ));
        }
        used_keys.push((ch, name.to_owned()));
        match name {
            "manager" => config.manager = ch,
            "help" => config.help = ch,
            "detach" => config.detach = ch,
            "new-window" => config.new_window = ch,
            "next-window" => config.next_window = ch,
            "previous-window" => config.previous_window = ch,
            "last-window" => config.last_window = ch,
            "close-window" => config.close_window = ch,
            "rename-window" => config.rename_window = ch,
            "move-window-left" => config.move_window_left = ch,
            "move-window-right" => config.move_window_right = ch,
            "split-right" => config.split_right = ch,
            "split-down" => config.split_down = ch,
            "focus-left" => config.focus_left = ch,
            "focus-down" => config.focus_down = ch,
            "focus-up" => config.focus_up = ch,
            "focus-right" => config.focus_right = ch,
            "next-pane" => config.next_pane = ch,
            "previous-pane" => config.previous_pane = ch,
            "last-pane" => config.last_pane = ch,
            "move-pane" => config.move_pane = ch,
            "grow-left" => config.grow_left = ch,
            "grow-down" => config.grow_down = ch,
            "grow-up" => config.grow_up = ch,
            "grow-right" => config.grow_right = ch,
            "close-pane" => config.close_pane = ch,
            "zoom-pane" => config.zoom_pane = ch,
            "window-select" => config.window_select = ch,
            "session-select" => config.session_select = ch,
            "resize-pane" => config.resize_pane = ch,
            "visual" => config.visual = ch,
            "scroll" => config.scroll = ch,
            "command" => config.command = ch,
            "search" => config.search = ch,
            "shrink-left" => config.shrink_left = ch,
            "shrink-down" => config.shrink_down = ch,
            "shrink-up" => config.shrink_up = ch,
            "shrink-right" => config.shrink_right = ch,
            "swap-pane" => config.swap_pane = ch,
            _ => {}
        }
    }
    // Check all effective bindings so an override cannot collide with another
    // action's default key.
    let actions = config.actions();
    for (index, (name, ch)) in actions.iter().enumerate() {
        for (other_name, other_ch) in actions.iter().skip(index + 1) {
            if ch == other_ch {
                return Err(semantic_error(
                    text,
                    path,
                    node,
                    &format!("duplicate key '{ch}' bound to '{name}' and '{other_name}'"),
                ));
            }
        }
    }
    Ok(config)
}
