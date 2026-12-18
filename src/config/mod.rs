//! KDL configuration loading, validation, and effective values.

pub mod paths;

use std::fs;
use std::path::{Path, PathBuf};

use kdl::{KdlDocument, KdlNode};
use serde::Serialize;

use crate::error::LugtermError;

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
    /// Leader key prefix (for example `C-b`).
    pub leader: String,
    /// Shell used for new panes.
    pub shell: String,
    /// Scrollback lines retained per pane.
    pub scrollback: usize,
    /// Configured hooks.
    pub hooks: Vec<ConfigHook>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            leader: "C-b".to_owned(),
            shell: default_shell(),
            scrollback: 10_000,
            hooks: Vec::new(),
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
    /// Parses a leader string such as `C-b`, `C-a`, or `M-x`.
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
        let mut chars = rest.chars();
        let ch = chars.next()?;
        if chars.next().is_some() || !ch.is_ascii_alphanumeric() {
            return None;
        }
        Some(Self {
            ctrl,
            alt,
            ch: ch.to_ascii_lowercase(),
        })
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
pub fn config_path(override_path: Option<&Path>) -> Result<PathBuf, LugtermError> {
    if let Some(path) = override_path {
        return Ok(path.to_path_buf());
    }
    let paths =
        paths::LugtermPaths::resolve().map_err(|err| LugtermError::Config(err.to_string()))?;
    Ok(paths.config_dir().join("config.kdl"))
}

/// Loads configuration from disk; missing default file yields defaults.
pub fn load(override_path: Option<&Path>) -> Result<(Config, PathBuf), LugtermError> {
    let path = config_path(override_path)?;
    if !path.exists() {
        if override_path.is_some() {
            return Err(LugtermError::Config(format!(
                "configuration file {} does not exist",
                path.display()
            )));
        }
        return Ok((Config::default(), path));
    }
    let text = fs::read_to_string(&path)
        .map_err(|err| LugtermError::Config(format!("cannot read {}: {err}", path.display())))?;
    let config = parse_config(&text, &path)?;
    Ok((config, path))
}

/// Validates a configuration file (explicit path or resolved default).
pub fn validate_file(path: &Path) -> Result<Config, LugtermError> {
    let text = fs::read_to_string(path)
        .map_err(|err| LugtermError::Config(format!("cannot read {}: {err}", path.display())))?;
    parse_config(&text, path)
}

/// Parses and validates a KDL configuration document.
pub fn parse_config(text: &str, path: &Path) -> Result<Config, LugtermError> {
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
        LugtermError::Config(message)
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
                        &format!("invalid leader '{value}' (expected e.g. \"C-b\")"),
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

fn positional_entries(node: &KdlNode) -> Vec<&kdl::KdlValue> {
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
) -> Result<String, LugtermError> {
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

fn ensure_no_children(text: &str, path: &Path, node: &KdlNode) -> Result<(), LugtermError> {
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

fn semantic_error(text: &str, path: &Path, node: &KdlNode, message: &str) -> LugtermError {
    let (line, column) = line_col(text, node.span().offset());
    LugtermError::Config(format!("{}:{line}:{column}: {message}", path.display()))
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
pub fn get_value(config: &Config, key: &str) -> Result<String, LugtermError> {
    match key {
        "leader" => Ok(config.leader.clone()),
        "shell" => Ok(config.shell.clone()),
        "scrollback" => Ok(config.scrollback.to_string()),
        "hooks" => Ok(serde_json::to_string(&config.hooks)?),
        other => Err(LugtermError::InvalidInput(format!(
            "unknown configuration key '{other}' (valid keys: leader, shell, scrollback, hooks)"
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, LugtermError> {
        parse_config(text, Path::new("test.kdl"))
    }

    #[test]
    fn defaults_when_empty() {
        let config = parse("").unwrap();
        assert_eq!(config.leader, "C-b");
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
    fn leader_parser_handles_modifiers() {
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
