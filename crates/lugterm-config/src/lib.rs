//! KDL configuration loading, validation, paths, and effective values.
//!
//! Configuration includes runtime settings, hooks, UI/theme/status/manager/
//! activity settings, and configurable leader-prefix keybindings. Parsing is
//! strict and reports `file:line:column` diagnostics.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod error;
mod keymap;
pub mod paths;
pub mod ui;

pub use error::ConfigError;

pub use keymap::KeybindingsConfig;
pub use ui::{
    ActivityConfig, AgentRule, BorderStyle, ColorSpec, HeaderField, ManagerConfig, ModeLabels,
    PaneUiConfig, StatusComponent, StatusConfig, StatusLabels, StatusPosition, SymbolsConfig,
    ThemeConfig, ThemePalette, ThemePreset, UiConfig,
};

use std::fs;
use std::path::{Path, PathBuf};

use kdl::{KdlDocument, KdlNode};
use serde::Serialize;

/// One hook configured in `config.kdl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConfigHook {
    /// Event name.
    pub event: String,
    /// Shell command.
    pub run: String,
}

/// Effective application configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Config {
    /// Leader key prefix (for example `M-space` or `C-b`).
    pub leader: String,
    /// Shell used for new panes.
    pub shell: String,
    /// Scrollback lines retained per pane.
    pub scrollback: usize,
    /// Configured hooks.
    pub hooks: Vec<ConfigHook>,
    /// TUI appearance, status bar, manager, and activity configuration.
    pub ui: UiConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            leader: "M-space".to_owned(),
            shell: default_shell(),
            scrollback: 10_000,
            hooks: Vec::new(),
            ui: UiConfig::default(),
        }
    }
}

/// Leader key specification parsed from configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeaderKey {
    /// Control modifier.
    pub ctrl: bool,
    /// Alt/meta modifier.
    pub alt: bool,
    /// Base character (lowercase).
    pub ch: char,
}

impl LeaderKey {
    /// Parses a leader string such as `M-space`, `C-b`, `C-a`, or `M-x`.
    pub fn parse(input: &str) -> Option<Self> {
        let mut rest = input.trim();
        let mut ctrl = false;
        let mut alt = false;
        if let Some(value) = rest.strip_prefix("C-").or_else(|| rest.strip_prefix("c-")) {
            ctrl = true;
            rest = value;
        } else if let Some(value) = rest.strip_prefix("M-").or_else(|| rest.strip_prefix("m-")) {
            alt = true;
            rest = value;
        }
        let ch = if rest.eq_ignore_ascii_case("space") {
            ' '
        } else {
            let mut chars = rest.chars();
            let ch = chars.next()?;
            if chars.next().is_some() || !ch.is_ascii_alphanumeric() {
                return None;
            }
            ch.to_ascii_lowercase()
        };
        Some(Self { ctrl, alt, ch })
    }
}

/// Default shell used when configuration does not specify one.
pub fn default_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "/bin/sh".to_owned())
}

/// Resolves the configuration file path.
pub fn config_path(override_path: Option<&Path>) -> Result<PathBuf, ConfigError> {
    if let Some(path) = override_path {
        return Ok(path.to_path_buf());
    }
    let paths =
        paths::LugtermPaths::resolve().map_err(|err| ConfigError::Invalid(err.to_string()))?;
    Ok(paths.config_dir().join("config.kdl"))
}

/// Loads configuration from disk; missing default file yields defaults.
pub fn load(override_path: Option<&Path>) -> Result<(Config, PathBuf), ConfigError> {
    let path = config_path(override_path)?;
    if !path.exists() {
        if override_path.is_some() {
            return Err(ConfigError::Invalid(format!(
                "configuration file {} does not exist",
                path.display()
            )));
        }
        return Ok((Config::default(), path));
    }
    let text = fs::read_to_string(&path)
        .map_err(|err| ConfigError::Invalid(format!("cannot read {}: {err}", path.display())))?;
    let config = parse_config(&text, &path)?;
    Ok((config, path))
}

/// Validates a configuration file (explicit path or resolved default).
pub fn validate_file(path: &Path) -> Result<Config, ConfigError> {
    let text = fs::read_to_string(path)
        .map_err(|err| ConfigError::Invalid(format!("cannot read {}: {err}", path.display())))?;
    parse_config(&text, path)
}

/// Parses and validates a KDL configuration document.
pub fn parse_config(text: &str, path: &Path) -> Result<Config, ConfigError> {
    let document = KdlDocument::parse(text).map_err(|err| {
        let mut message = format!("{}: invalid KDL", path.display());
        if let Some(diagnostic) = err.diagnostics.first() {
            let (line, column) = line_col(text, diagnostic.span.offset());
            message = format!(
                "{}:{line}:{column}: {}",
                path.display(),
                diagnostic
                    .message
                    .clone()
                    .unwrap_or_else(|| "invalid syntax".to_owned())
            );
            if let Some(label) = &diagnostic.label {
                message.push_str(&format!(" ({label})"));
            }
            if let Some(help) = &diagnostic.help {
                message.push_str(&format!("; help: {help}"));
            }
        }
        ConfigError::Invalid(message)
    })?;

    let mut config = Config::default();
    let mut seen_leader = false;
    let mut seen_shell = false;
    let mut seen_scrollback = false;

    for node in document.nodes() {
        let name = node.name().value();
        match name {
            "leader" => {
                if seen_leader {
                    return Err(semantic_error(text, path, node, "duplicate 'leader'"));
                }
                seen_leader = true;
                ensure_no_children(text, path, node)?;
                let value = single_string_arg(text, path, node, "leader")?;
                LeaderKey::parse(&value).ok_or_else(|| {
                    semantic_error(
                        text,
                        path,
                        node,
                        &format!("invalid leader '{value}' (expected e.g. \"M-space\")"),
                    )
                })?;
                config.leader = value;
            }
            "shell" => {
                if seen_shell {
                    return Err(semantic_error(text, path, node, "duplicate 'shell'"));
                }
                seen_shell = true;
                ensure_no_children(text, path, node)?;
                let value = single_string_arg(text, path, node, "shell")?;
                if value.trim().is_empty() {
                    return Err(semantic_error(text, path, node, "shell cannot be empty"));
                }
                config.shell = value;
            }
            "scrollback" => {
                if seen_scrollback {
                    return Err(semantic_error(text, path, node, "duplicate 'scrollback'"));
                }
                seen_scrollback = true;
                ensure_no_children(text, path, node)?;
                let entries = positional_entries(node);
                if entries.len() != 1 {
                    return Err(semantic_error(
                        text,
                        path,
                        node,
                        "scrollback expects one integer argument",
                    ));
                }
                let value = entries[0].as_integer().ok_or_else(|| {
                    semantic_error(text, path, node, "scrollback must be an integer")
                })?;
                if !(0..=1_000_000).contains(&value) {
                    return Err(semantic_error(
                        text,
                        path,
                        node,
                        "scrollback must be between 0 and 1000000",
                    ));
                }
                config.scrollback = usize::try_from(value).unwrap_or(10_000);
            }
            "hooks" => {
                let children = node.children().ok_or_else(|| {
                    semantic_error(text, path, node, "hooks must contain event nodes")
                })?;
                if !positional_entries(node).is_empty() {
                    return Err(semantic_error(
                        text,
                        path,
                        node,
                        "hooks does not take positional arguments",
                    ));
                }
                for child in children.nodes() {
                    if child.name().value() != "event" {
                        return Err(semantic_error(
                            text,
                            path,
                            child,
                            "expected 'event \"<name>\" { run \"<command>\" }' inside hooks",
                        ));
                    }
                    let event = single_string_arg(text, path, child, "event")?;
                    if event.trim().is_empty() {
                        return Err(semantic_error(
                            text,
                            path,
                            child,
                            "event name cannot be empty",
                        ));
                    }
                    let child_children = child.children().ok_or_else(|| {
                        semantic_error(text, path, child, "event must contain a 'run' node")
                    })?;
                    let mut run_found = false;
                    for run_node in child_children.nodes() {
                        if run_node.name().value() != "run" {
                            return Err(semantic_error(
                                text,
                                path,
                                run_node,
                                "expected 'run \"<command>\"' inside event",
                            ));
                        }
                        if run_found {
                            return Err(semantic_error(
                                text,
                                path,
                                run_node,
                                "duplicate 'run' in event",
                            ));
                        }
                        run_found = true;
                        ensure_no_children(text, path, run_node)?;
                        let run = single_string_arg(text, path, run_node, "run")?;
                        if run.trim().is_empty() {
                            return Err(semantic_error(
                                text,
                                path,
                                run_node,
                                "hook command cannot be empty",
                            ));
                        }
                        config.hooks.push(ConfigHook {
                            event: event.clone(),
                            run,
                        });
                    }
                    if !run_found {
                        return Err(semantic_error(
                            text,
                            path,
                            child,
                            "event requires a 'run \"<command>\"' child",
                        ));
                    }
                }
            }
            "ui" => {
                config.ui = ui::parse_ui(text, path, node)?;
            }
            other => {
                return Err(semantic_error(
                    text,
                    path,
                    node,
                    &format!("unknown configuration node '{other}'"),
                ));
            }
        }
    }
    Ok(config)
}

pub(crate) fn positional_entries(node: &KdlNode) -> Vec<&kdl::KdlValue> {
    node.entries()
        .iter()
        .filter(|entry| entry.name().is_none())
        .map(|entry| entry.value())
        .collect()
}

fn single_string_arg(
    text: &str,
    path: &Path,
    node: &KdlNode,
    name: &str,
) -> Result<String, ConfigError> {
    let entries = positional_entries(node);
    if entries.len() != 1 {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("{name} expects one string argument"),
        ));
    }
    entries[0]
        .as_string()
        .map(str::to_owned)
        .ok_or_else(|| semantic_error(text, path, node, &format!("{name} must be a string")))
}

fn ensure_no_children(text: &str, path: &Path, node: &KdlNode) -> Result<(), ConfigError> {
    if node.children().is_some() {
        return Err(semantic_error(
            text,
            path,
            node,
            &format!("'{}' does not accept child nodes", node.name().value()),
        ));
    }
    Ok(())
}

pub(crate) fn semantic_error(
    text: &str,
    path: &Path,
    node: &KdlNode,
    message: &str,
) -> ConfigError {
    let (line, column) = line_col(text, node.span().offset());
    ConfigError::Invalid(format!("{}:{line}:{column}: {message}", path.display()))
}

fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut column = 1usize;
    for (index, ch) in text.chars().enumerate() {
        if index >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

/// Looks up a single configuration value by dot-separated key.
pub fn get_value(config: &Config, key: &str) -> Result<String, ConfigError> {
    match key {
        "leader" => Ok(config.leader.clone()),
        "shell" => Ok(config.shell.clone()),
        "scrollback" => Ok(config.scrollback.to_string()),
        "hooks" => Ok(serde_json::to_string(&config.hooks)?),
        "ui" => Ok(serde_json::to_string(&config.ui)?),
        key if key.starts_with("ui.") => {
            let suffix = key.trim_start_matches("ui.");
            config.ui.get_value(suffix).ok_or_else(|| {
                ConfigError::InvalidInput(format!(
                    "unknown configuration key '{key}' (run 'lugterm config show' for available keys)"
                ))
            })
        }
        other => Err(ConfigError::InvalidInput(format!(
            "unknown configuration key '{other}' (valid keys: leader, shell, scrollback, hooks, ui.*)"
        ))),
    }
}

/// Renders configuration values for `config show`.
pub fn show_config(config: &Config) -> String {
    let mut out = String::new();
    out.push_str(&format!("leader \"{}\"\n", config.leader));
    out.push_str(&format!("shell \"{}\"\n", config.shell));
    out.push_str(&format!("scrollback {}\n", config.scrollback));
    out.push_str("hooks {\n");
    for hook in &config.hooks {
        out.push_str(&format!(
            "    event \"{}\" {{ run \"{}\" }}\n",
            hook.event,
            hook.run.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    out.push_str("}\n");
    out.push_str(&config.ui.render_kdl());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, ConfigError> {
        parse_config(text, Path::new("test.kdl"))
    }

    #[test]
    fn defaults_when_empty() {
        let config = parse("").unwrap();
        assert_eq!(config.leader, "M-space");
        assert_eq!(config.scrollback, 10_000);
    }

    #[test]
    fn parses_valid_configuration() {
        let config = parse(
            r#"
            leader "C-a"
            shell "/bin/zsh"
            scrollback 500
            hooks {
                event "session-created" { run "notify-send created" }
                event "pane-created" { run "echo pane" }
            }
            "#,
        )
        .unwrap();
        assert_eq!(config.leader, "C-a");
        assert_eq!(config.shell, "/bin/zsh");
        assert_eq!(config.scrollback, 500);
        assert_eq!(config.hooks.len(), 2);
        assert_eq!(config.hooks[0].event, "session-created");
    }

    #[test]
    fn reports_syntax_error_location() {
        let err = parse("leader \"C-a\"\n{ invalid").unwrap_err();
        let text = err.to_string();
        assert!(text.contains("test.kdl:2:"), "{text}");
    }

    #[test]
    fn reports_semantic_error_location() {
        let err = parse("leader \"C-a\"\nscrollback nope\n").unwrap_err();
        let text = err.to_string();
        assert!(text.contains("test.kdl:2:1"), "{text}");
        assert!(text.contains("scrollback"));
    }

    #[test]
    fn rejects_unknown_nodes_and_duplicates() {
        assert!(parse("bogus 1").is_err());
        assert!(parse("leader \"C-a\"\nleader \"C-b\"").is_err());
        assert!(parse("leader \"bad\"").is_err());
        assert!(parse("scrollback -1").is_err());
        assert!(parse("hooks { event \"x\" }").is_err());
    }

    #[test]
    fn parses_full_ui_configuration_and_round_trips_show() {
        let config = parse(
            r##"
            leader "C-a"
            ui {
                border "square"
                header #true
                header-fields "index" "title" "agent"
                activity {
                    enabled #true
                    agents {
                        agent "My Agent" "my-agent" "agent-bin"
                    }
                }
                status {
                    position "top"
                    left "mode" "session"
                    center "window-list"
                    right "pane-count" "connection"
                    separator "|"
                    labels {
                        connected "online"
                        panes "panes"
                    }
                }
                modes {
                    normal "N"
                    manager "M"
                    search "S"
                    prompt "P"
                    confirm "C"
                }
                symbols {
                    focused "*"
                    unfocused "-"
                    selected ">"
                    header-separator " / "
                    marked "!"
                    zoomed "Z"
                    active "+"
                    inactive "~"
                }
                manager {
                    width 80
                    height 70
                    border "minimal"
                    backdrop #false
                }
                theme {
                    preset "light"
                    primary "#123456"
                    border-focused "bright-blue"
                }
            }
            "##,
        )
        .unwrap();
        assert_eq!(config.ui.pane.border, BorderStyle::Square);
        assert_eq!(
            config.ui.pane.header_fields,
            vec![HeaderField::Index, HeaderField::Title, HeaderField::Agent]
        );
        assert_eq!(config.ui.activity.agents.len(), 1);
        assert_eq!(config.ui.activity.agents[0].name, "My Agent");
        assert_eq!(config.ui.status.position, StatusPosition::Top);
        assert_eq!(config.ui.status.separator, "|");
        assert_eq!(config.ui.status.labels.connected, "online");
        assert_eq!(config.ui.modes.normal, "N");
        assert_eq!(config.ui.modes.help, "HELP");
        assert_eq!(config.ui.symbols.focused, "*");
        assert_eq!(config.ui.manager.width, 80);
        assert_eq!(config.ui.manager.border, BorderStyle::Minimal);
        assert!(!config.ui.manager.backdrop);
        assert_eq!(config.ui.theme.preset, ThemePreset::Light);
        assert_eq!(
            config.ui.theme.primary,
            Some(ColorSpec::Rgb(0x12, 0x34, 0x56))
        );
        assert_eq!(
            config.ui.get_value("theme.border-focused"),
            Some("ansi:12".to_owned())
        );
        assert_eq!(
            config.ui.get_value("status.position"),
            Some("top".to_owned())
        );

        let shown = show_config(&config);
        assert!(shown.contains("ui {"), "{shown}");
        assert!(shown.contains("preset \"light\""), "{shown}");
        let reparsed = parse(&shown).expect("shown configuration should parse");
        assert_eq!(config, reparsed);
    }

    #[test]
    fn ui_configuration_is_backward_compatible_and_validated() {
        let old = parse("leader \"C-a\"\nscrollback 100\n").unwrap();
        assert_eq!(old.ui, UiConfig::default());
        assert_eq!(
            parse("ui { border \"diagonal\" }").unwrap_err().to_string(),
            "test.kdl:1:6: unknown border style 'diagonal' (expected rounded, square, minimal, or hidden)"
        );
        let err = parse("ui {\n  status {\n    position \"sideways\"\n  }\n}")
            .unwrap_err()
            .to_string();
        assert!(err.contains("test.kdl:3:5"), "{err}");
        assert!(err.contains("unknown status position"), "{err}");
        assert!(parse("ui { theme { preset \"neon\" } }").is_err());
        assert!(parse("ui { theme { primary \"#zzzzzz\" } }").is_err());
        assert!(parse("ui { manager { width 10 } }").is_err());
        assert!(parse("ui { header-fields \"title\" \"title\" }").is_err());
        assert!(parse("ui { status { left \"mystery\" } }").is_err());
        assert!(parse("ui { bogus 1 }").is_err());
        assert!(parse("ui { theme \"minimal\" }").is_ok());
        assert!(parse("ui { theme \"high-contrast\" }").is_ok());
    }

    #[test]
    fn parses_keybindings_status_window_options_and_modes() {
        let config = parse(
            r#"
            ui {
                status {
                    position "bottom"
                    max-windows 6
                    compact #true
                    labels { window-running "!" }
                }
                modes {
                    leader "LEAD"
                    command "CMD"
                    visual "VIS"
                    copy "CPY"
                    resize "RSZ"
                    session-select "SESS"
                    window-select "WIN"
                }
                keybindings {
                    manager "M"
                    timeout-ms 600
                }
            }
            "#,
        )
        .unwrap();
        assert_eq!(config.ui.status.max_windows, 6);
        assert!(config.ui.status.compact);
        assert_eq!(config.ui.status.labels.window_running, "!");
        assert_eq!(config.ui.modes.leader, "LEAD");
        assert_eq!(config.ui.modes.command, "CMD");
        assert_eq!(config.ui.modes.visual, "VIS");
        assert_eq!(config.ui.modes.copy, "CPY");
        assert_eq!(config.ui.modes.resize, "RSZ");
        assert_eq!(config.ui.modes.session_select, "SESS");
        assert_eq!(config.ui.modes.window_select, "WIN");
        assert_eq!(config.ui.keybindings.manager, 'M');
        assert_eq!(config.ui.keybindings.timeout_ms, 600);
        assert_eq!(
            config.ui.get_value("keybindings.manager"),
            Some("M".to_owned())
        );
        assert_eq!(
            config.ui.get_value("keybindings.timeout-ms"),
            Some("600".to_owned())
        );
        assert_eq!(
            config.ui.get_value("status.max-windows"),
            Some("6".to_owned())
        );

        let shown = show_config(&config);
        let reparsed = parse(&shown).expect("shown config parses");
        assert_eq!(config, reparsed);
    }

    #[test]
    fn rejects_invalid_keybindings() {
        let duplicate = parse("ui { keybindings { manager \"x\" } }")
            .unwrap_err()
            .to_string();
        assert!(duplicate.contains("duplicate key 'x'"), "{duplicate}");
        assert!(parse("ui { keybindings { manager \"mm\" } }").is_err());
        assert!(parse("ui { keybindings { manager \" \" } }").is_err());
        assert!(parse("ui { keybindings { manager \"\" } }").is_err());
        assert!(parse("ui { keybindings { timeout-ms 10 } }").is_err());
        assert!(parse("ui { keybindings { bogus \"k\" } }").is_err());
        assert!(parse("ui { status { max-windows 0 } }").is_err());
        assert!(parse("ui { status { max-windows 99 } }").is_err());
        assert!(parse("ui { status { compact #true } }").is_ok());
    }

    #[test]
    fn default_theme_inherits_terminal_background() {
        let palette = UiConfig::default().theme.resolve();
        assert_eq!(palette.background, ColorSpec::Default);
        assert_eq!(palette.foreground, ColorSpec::Default);
        assert_eq!(palette.status_background, ColorSpec::Default);
        assert_eq!(palette.panel_background, ColorSpec::Default);
    }

    #[test]
    fn color_specs_parse_and_normalize() {
        assert_eq!(ColorSpec::parse("default").unwrap(), ColorSpec::Default);
        assert_eq!(ColorSpec::parse("Blue").unwrap(), ColorSpec::Ansi(4));
        assert_eq!(
            ColorSpec::parse("bright-white").unwrap(),
            ColorSpec::Ansi(15)
        );
        assert_eq!(ColorSpec::parse("ansi:200").unwrap(), ColorSpec::Ansi(200));
        assert_eq!(
            ColorSpec::parse("#A1B2C3").unwrap(),
            ColorSpec::Rgb(0xa1, 0xb2, 0xc3)
        );
        assert_eq!(ColorSpec::parse("#A1B2C3").unwrap().to_string(), "#a1b2c3");
        assert!(ColorSpec::parse("ansi:256").is_err());
        assert!(ColorSpec::parse("#123").is_err());
        assert!(ColorSpec::parse("").is_err());
    }

    #[test]
    fn leader_parser_handles_modifiers() {
        assert_eq!(
            LeaderKey::parse("M-space"),
            Some(LeaderKey {
                ctrl: false,
                alt: true,
                ch: ' '
            })
        );
        assert_eq!(
            LeaderKey::parse("C-space"),
            Some(LeaderKey {
                ctrl: true,
                alt: false,
                ch: ' '
            })
        );
        assert_eq!(
            LeaderKey::parse("C-b"),
            Some(LeaderKey {
                ctrl: true,
                alt: false,
                ch: 'b'
            })
        );
        assert_eq!(
            LeaderKey::parse("M-x"),
            Some(LeaderKey {
                ctrl: false,
                alt: true,
                ch: 'x'
            })
        );
        assert_eq!(LeaderKey::parse("C-"), None);
        assert_eq!(LeaderKey::parse("C-abc"), None);
    }
}
