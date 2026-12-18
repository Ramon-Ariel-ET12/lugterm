//! Configurable leader-prefix keybindings.

use std::path::Path;

use kdl::KdlNode;
use serde::{Deserialize, Serialize};

use crate::error::LugtermError;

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
    /// Focus the last focused pane.
    #[serde(rename = "last-pane")]
    pub last_pane: char,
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
    /// Enter resize mode.
    #[serde(rename = "resize-pane")]
    pub resize_pane: char,
    /// Enter pane visual mode.
    pub visual: char,
    /// Enter scrollback copy mode.
    pub copy: char,
    /// Enter command mode.
    pub command: char,
    /// Open manager search.
    pub search: char,
    /// Leader sequence timeout in milliseconds.
    #[serde(rename = "timeout-ms")]
    pub timeout_ms: u16,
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
            split_right: '%',
            split_down: '"',
            focus_left: 'h',
            focus_down: 'j',
            focus_up: 'k',
            focus_right: 'l',
            next_pane: 'o',
            last_pane: ';',
            close_pane: 'x',
            zoom_pane: 'z',
            window_select: 'w',
            session_select: 's',
            resize_pane: 'r',
            visual: 'v',
            copy: '[',
            command: ':',
            search: '/',
            timeout_ms: 1500,
        }
    }
}

impl KeybindingsConfig {
    /// All key actions in stable order (excluding timeout).
    pub fn actions(&self) -> [(&'static str, char); 23] {
        [
            ("manager", self.manager),
            ("help", self.help),
            ("detach", self.detach),
            ("new-window", self.new_window),
            ("next-window", self.next_window),
            ("previous-window", self.previous_window),
            ("split-right", self.split_right),
            ("split-down", self.split_down),
            ("focus-left", self.focus_left),
            ("focus-down", self.focus_down),
            ("focus-up", self.focus_up),
            ("focus-right", self.focus_right),
            ("next-pane", self.next_pane),
            ("last-pane", self.last_pane),
            ("close-pane", self.close_pane),
            ("zoom-pane", self.zoom_pane),
            ("window-select", self.window_select),
            ("session-select", self.session_select),
            ("resize-pane", self.resize_pane),
            ("visual", self.visual),
            ("copy", self.copy),
            ("command", self.command),
            ("search", self.search),
        ]
    }

    /// Looks up a keybinding value by its configuration name.
    pub fn get_value(&self, key: &str) -> Option<String> {
        match key {
            "timeout-ms" => Some(self.timeout_ms.to_string()),
            other => self
                .actions()
                .into_iter()
                .find(|(name, _)| *name == other)
                .map(|(_, ch)| ch.to_string()),
        }
    }

    /// Renders the keybindings block for `config show`.
    pub fn render_kdl(&self) -> String {
        let mut out = String::new();
        out.push_str("keybindings {\n");
        for (name, ch) in self.actions() {
            out.push_str(&format!("        {name} \"{}\"\n", escape(&ch.to_string())));
        }
        out.push_str(&format!("        timeout-ms {}\n", self.timeout_ms));
        out.push_str("    }\n");
        out
    }
}

/// Parses a `keybindings { ... }` node.
pub(crate) fn parse_keybindings(
    text: &str,
    path: &Path,
    node: &KdlNode,
) -> Result<KeybindingsConfig, LugtermError> {
    no_arguments(text, path, node)?;
    let children = node
        .children()
        .ok_or_else(|| semantic_error(text, path, node, "keybindings must contain child nodes"))?;
    let mut config = KeybindingsConfig::default();
    let mut seen = Vec::new();
    let mut used_keys: Vec<(char, String)> = Vec::new();
    for child in children.nodes() {
        let name = child.name().value();
        see_once(&mut seen, text, path, child)?;
        no_children(text, path, child)?;
        if name == "timeout-ms" {
            let value = integer_argument(text, path, child, "timeout-ms", 200, 10_000)?;
            config.timeout_ms = u16::try_from(value).unwrap_or(1500);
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
            "split-right" => config.split_right = ch,
            "split-down" => config.split_down = ch,
            "focus-left" => config.focus_left = ch,
            "focus-down" => config.focus_down = ch,
            "focus-up" => config.focus_up = ch,
            "focus-right" => config.focus_right = ch,
            "next-pane" => config.next_pane = ch,
            "last-pane" => config.last_pane = ch,
            "close-pane" => config.close_pane = ch,
            "zoom-pane" => config.zoom_pane = ch,
            "window-select" => config.window_select = ch,
            "session-select" => config.session_select = ch,
            "resize-pane" => config.resize_pane = ch,
            "visual" => config.visual = ch,
            "copy" => config.copy = ch,
            "command" => config.command = ch,
            "search" => config.search = ch,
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
