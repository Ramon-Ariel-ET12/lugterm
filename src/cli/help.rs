//! Help rendering, command discovery, path resolution, and suggestions.
//!
//! All help text and command metadata are derived from the clap command
//! definition in [`super::args`], so parser, help, completions, and command
//! listings stay in sync.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use clap::{Arg, ArgAction, Command as ClapCommand};
use serde::Serialize;

use super::args::{
    Cli, IMPLEMENTED_PATHS, is_implemented_parts, planned_area_for_parts, quick_command_target,
};

/// Whether a command entry has subcommands or performs an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    /// A command group with subcommands.
    Group,
    /// A leaf command.
    Command,
}

/// Whether a command is operational in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandStatus {
    /// Implemented and operational.
    Implemented,
    /// Registered for the future CLI contract but not operational yet.
    Planned,
}

impl CommandStatus {
    /// Human-readable label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Implemented => "implemented",
            Self::Planned => "planned",
        }
    }
}

/// One entry in the command catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandEntry {
    /// Canonical command path, for example `session new`.
    pub path: String,
    /// Whether this entry is a group or a leaf command.
    pub kind: CommandKind,
    /// Full alias invocations excluding the canonical path, sorted.
    pub aliases: Vec<String>,
    /// Implementation status.
    pub status: CommandStatus,
    /// One-line summary.
    pub summary: String,
}

/// A token that could not be matched while scanning an invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownInput {
    /// The unmatched token.
    pub token: String,
    /// Canonical command path active when the token was encountered.
    pub context_path: Vec<String>,
    /// `true` when the token looks like an option.
    pub is_option: bool,
}

/// Result of scanning raw arguments against the command tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvocationScan {
    /// Canonical command path resolved from the arguments.
    pub path: Vec<String>,
    /// First unmatched token, if any.
    pub unknown: Option<UnknownInput>,
    /// Whether `--json` or `-o/--output json|jsonl` was requested.
    pub json_requested: bool,
    /// Canonical path active when the first `-h`/`--help` token appeared.
    pub help_path: Option<Vec<String>>,
}

/// Builds the canonical clap command tree and finalizes global propagation.
pub fn build_root() -> ClapCommand {
    let mut root = <Cli as clap::CommandFactory>::command();
    root.build();
    root
}

/// Builds a clap command tree configured for deterministic text rendering.
fn build_root_plain() -> ClapCommand {
    let mut root = build_root();
    root = root.color(clap::ColorChoice::Never);
    root
}

/// Returns a command's one-line summary.
fn summary_of(command: &ClapCommand) -> String {
    command
        .get_about()
        .or_else(|| command.get_long_about())
        .map(ToString::to_string)
        .map(|text| text.trim().replace('\n', " "))
        .unwrap_or_default()
}

/// Returns the label `canonical, alias1, alias2` for a command.
fn label_with_aliases(command: &ClapCommand) -> String {
    let mut parts = vec![command.get_name().to_owned()];
    parts.extend(command.get_visible_aliases().map(str::to_owned));
    parts.join(", ")
}

/// Returns a command's raw name and visible aliases.
fn segment_of(command: &ClapCommand) -> (String, Vec<String>) {
    (
        command.get_name().to_owned(),
        command.get_visible_aliases().map(str::to_owned).collect(),
    )
}

/// Finds a direct subcommand by name or alias.
fn find_child<'a>(parent: &'a ClapCommand, token: &str) -> Option<&'a ClapCommand> {
    parent.get_subcommands().find(|child| {
        !child.is_hide_set()
            && (child.get_name() == token || child.get_all_aliases().any(|alias| alias == token))
    })
}

/// Finds a canonical path's command, matching canonical names only.
fn lookup_canonical<'a>(root: &'a ClapCommand, path: &[String]) -> Option<&'a ClapCommand> {
    let mut current = root;
    for token in path {
        current = current
            .get_subcommands()
            .find(|child| child.get_name() == token)?;
    }
    Some(current)
}

/// Returns a cloned canonical command with the full bin name set.
fn canonical_command(root: &ClapCommand, path: &[String]) -> Option<ClapCommand> {
    let command = lookup_canonical(root, path)?;
    let mut clone = command.clone().color(clap::ColorChoice::Never);
    if !path.is_empty() {
        clone = clone.bin_name(format!("lugterm {}", path.join(" ")));
    }
    Some(clone)
}

/// Canonicalizes a scanned path, mapping quick commands to their targets.
fn canonicalize_path(path: Vec<String>) -> Vec<String> {
    if path.len() == 1
        && let Some(target) = quick_command_target(&path[0])
    {
        return target.iter().map(|part| (*part).to_owned()).collect();
    }
    path
}

/// Builds a map from canonical target path to top-level quick command forms.
fn shortcut_alias_map(root: &ClapCommand) -> Vec<(String, Vec<String>)> {
    let mut map: Vec<(String, Vec<String>)> = Vec::new();
    for child in root.get_subcommands() {
        let name = child.get_name();
        let Some(target) = quick_command_target(name) else {
            continue;
        };
        let target_path = target.join(" ");
        let mut forms = vec![name.to_owned()];
        forms.extend(child.get_visible_aliases().map(str::to_owned));
        if let Some((_, existing)) = map.iter_mut().find(|(path, _)| *path == target_path) {
            existing.extend(forms);
        } else {
            map.push((target_path, forms));
        }
    }
    for (_, forms) in &mut map {
        forms.sort();
        forms.dedup();
    }
    map
}

/// Generates all alias invocation forms for a command path.
fn alias_forms(segments: &[(String, Vec<String>)]) -> Vec<String> {
    let mut combos: Vec<Vec<String>> = vec![Vec::new()];
    for (name, aliases) in segments {
        let mut options = vec![name.clone()];
        options.extend(aliases.iter().cloned());
        let mut next = Vec::new();
        for prefix in &combos {
            for option in &options {
                let mut combo = prefix.clone();
                combo.push(option.clone());
                next.push(combo);
            }
        }
        combos = next;
    }
    let canonical = segments
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let forms: BTreeSet<String> = combos
        .into_iter()
        .map(|parts| parts.join(" "))
        .filter(|form| form != &canonical)
        .collect();
    forms.into_iter().collect()
}

/// Collects all canonical command entries in declaration order.
pub fn list_commands(root: &ClapCommand, include_planned: bool) -> Vec<CommandEntry> {
    let shortcuts = shortcut_alias_map(root);
    let mut entries = Vec::new();
    let mut segments: Vec<(String, Vec<String>)> = Vec::new();

    for child in root.get_subcommands() {
        if quick_command_target(child.get_name()).is_some() {
            continue;
        }
        segments.push(segment_of(child));
        visit_canonical(child, &mut segments, &shortcuts, &mut entries);
        segments.pop();
    }

    entries.retain(|entry| include_planned || entry.status == CommandStatus::Implemented);
    entries
}

fn visit_canonical(
    command: &ClapCommand,
    segments: &mut Vec<(String, Vec<String>)>,
    shortcuts: &[(String, Vec<String>)],
    entries: &mut Vec<CommandEntry>,
) {
    let parts: Vec<&str> = segments.iter().map(|(name, _)| name.as_str()).collect();
    let path = parts.join(" ");
    let mut aliases = alias_forms(segments);
    if let Some((_, forms)) = shortcuts.iter().find(|(target, _)| *target == path) {
        aliases.extend(forms.iter().cloned());
    }
    aliases.sort();
    aliases.dedup();

    let has_children = command.get_subcommands().next().is_some();
    let status = if is_implemented_parts(&parts) {
        CommandStatus::Implemented
    } else {
        CommandStatus::Planned
    };

    entries.push(CommandEntry {
        path,
        kind: if has_children {
            CommandKind::Group
        } else {
            CommandKind::Command
        },
        aliases,
        status,
        summary: summary_of(command),
    });

    for child in command.get_subcommands() {
        if child.is_hide_set() {
            continue;
        }
        segments.push(segment_of(child));
        visit_canonical(child, segments, shortcuts, entries);
        segments.pop();
    }
}

/// Renders the top-level help page.
pub fn render_root_help(root: &ClapCommand) -> String {
    let version = root.get_version().unwrap_or(env!("CARGO_PKG_VERSION"));
    let about = root
        .get_about()
        .map(ToString::to_string)
        .unwrap_or_else(|| "A modern, keyboard-first terminal multiplexer".to_owned());

    let mut implemented = Vec::new();
    let mut planned_groups = Vec::new();
    let mut quick = Vec::new();

    for child in root.get_subcommands() {
        if child.is_hide_set() {
            continue;
        }
        let name = child.get_name();
        if quick_command_target(name).is_some() {
            quick.push((label_with_aliases(child), summary_of(child)));
        } else if is_implemented_parts(&[name]) {
            implemented.push((label_with_aliases(child), summary_of(child)));
        } else {
            planned_groups.push((label_with_aliases(child), summary_of(child)));
        }
    }

    let global_args: Vec<&Arg> = root
        .get_arguments()
        .filter(|arg| {
            !arg.is_hide_set()
                && (arg.is_global_set() || arg.get_id() == "help" || arg.get_id() == "version")
        })
        .collect();

    let mut out = String::new();
    let _ = writeln!(out, "lugterm {version}");
    let _ = writeln!(out, "{about}");
    let _ = writeln!(out);
    let _ = writeln!(out, "USAGE:");
    let _ = writeln!(out, "  lugterm [GLOBAL OPTIONS] <COMMAND>");
    let _ = writeln!(out);

    write_section(&mut out, "IMPLEMENTED COMMANDS:", &implemented);
    write_section(
        &mut out,
        "PLANNED COMMANDS (registered; not operational in this build):",
        &planned_groups,
    );
    write_section(
        &mut out,
        "PLANNED QUICK COMMANDS (shortcuts; not operational in this build):",
        &quick,
    );

    let _ = writeln!(out, "GLOBAL OPTIONS:");
    write_args(&mut out, &global_args);
    let _ = writeln!(out);

    let _ = writeln!(out, "EXAMPLES:");
    let _ = writeln!(out, "  lugterm doctor --json");
    let _ = writeln!(out, "  lugterm doctor --socket /tmp/lugterm.sock");
    let _ = writeln!(out, "  lugterm completion bash > lugterm.bash");
    let _ = writeln!(out, "  lugterm commands --all --json");
    let _ = writeln!(out, "  lugterm help pane split");
    let _ = writeln!(out, "  lugterm man pane split > lugterm-pane-split.1");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Use 'lugterm <COMMAND> --help' for command-specific help."
    );
    let _ = writeln!(
        out,
        "Use 'lugterm help --all' to inspect the complete command reference."
    );
    let _ = writeln!(
        out,
        "Use 'lugterm commands --all' for a script-friendly command list."
    );
    out
}

fn write_section(out: &mut String, title: &str, rows: &[(String, String)]) {
    let _ = writeln!(out, "{title}");
    if rows.is_empty() {
        let _ = writeln!(out, "  (none)");
    } else {
        let width = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
        for (label, summary) in rows {
            let _ = writeln!(out, "  {label:<width$}  {summary}");
        }
    }
    let _ = writeln!(out);
}

fn write_args(out: &mut String, args: &[&Arg]) {
    let formatted: Vec<(String, String)> = args
        .iter()
        .filter_map(|arg| format_argument(arg, ArgScope::Globals))
        .collect();
    let width = formatted
        .iter()
        .map(|(label, _)| label.len())
        .max()
        .unwrap_or(0);
    for (label, details) in formatted {
        if details.is_empty() {
            let _ = writeln!(out, "  {label}");
        } else {
            let _ = writeln!(out, "  {label:<width$}  {details}");
        }
    }
}

/// Renders the complete command reference for `lugterm help --all`.
pub fn render_all_reference(root: &ClapCommand) -> String {
    let entries = list_commands(root, true);
    let global_args: Vec<&Arg> = root
        .get_arguments()
        .filter(|arg| {
            !arg.is_hide_set()
                && (arg.is_global_set() || arg.get_id() == "help" || arg.get_id() == "version")
        })
        .collect();

    let mut out = String::new();
    let _ = writeln!(out, "lugterm — complete command reference");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "GLOBAL OPTIONS (accepted before or after any command):"
    );
    write_args(&mut out, &global_args);
    let _ = writeln!(out);

    let implemented: Vec<&CommandEntry> = entries
        .iter()
        .filter(|entry| entry.status == CommandStatus::Implemented)
        .collect();
    let planned: Vec<&CommandEntry> = entries
        .iter()
        .filter(|entry| entry.status == CommandStatus::Planned)
        .collect();

    write_reference_entries(&mut out, root, "IMPLEMENTED COMMANDS", &implemented);
    write_reference_entries(
        &mut out,
        root,
        "PLANNED COMMANDS (registered; not operational in this build)",
        &planned,
    );
    out
}

fn write_reference_entries(
    out: &mut String,
    root: &ClapCommand,
    title: &str,
    entries: &[&CommandEntry],
) {
    let _ = writeln!(out, "{title}");
    let _ = writeln!(out);
    for entry in entries {
        let path: Vec<String> = entry.path.split(' ').map(str::to_owned).collect();
        let Some(command) = canonical_command(root, &path) else {
            continue;
        };
        let usage = command
            .clone()
            .render_usage()
            .to_string()
            .replace("Usage: ", "")
            .trim()
            .to_owned();
        let _ = writeln!(out, "  {usage}");
        if !entry.summary.is_empty() {
            let _ = writeln!(out, "    {}", entry.summary);
        }
        if !entry.aliases.is_empty() {
            let _ = writeln!(out, "    aliases: {}", entry.aliases.join(", "));
        }
        let _ = writeln!(out, "    status: {}", entry.status.label());
        if entry.status == CommandStatus::Planned {
            let parts: Vec<&str> = path.iter().map(String::as_str).collect();
            let area = planned_area_for_parts(&parts);
            let _ = writeln!(
                out,
                "    not operational: the {area} is not implemented yet"
            );
        }

        if command.get_subcommands().next().is_some() {
            let _ = writeln!(out, "    subcommands:");
            for child in command.get_subcommands() {
                if child.is_hide_set() {
                    continue;
                }
                let _ = writeln!(
                    out,
                    "      {:<16} {}",
                    label_with_aliases(child),
                    summary_of(child)
                );
            }
        }

        let args: Vec<&Arg> = command
            .get_arguments()
            .filter(|arg| !arg.is_positional())
            .collect();
        let positionals: Vec<&Arg> = command
            .get_arguments()
            .filter(|arg| arg.is_positional())
            .collect();

        let positionals: Vec<(String, String)> = positionals
            .iter()
            .filter_map(|arg| format_argument(arg, ArgScope::Command))
            .collect();
        if !positionals.is_empty() {
            let _ = writeln!(out, "    arguments:");
            write_indented_args(out, &positionals, "      ");
        }

        let options: Vec<(String, String)> = args
            .iter()
            .filter_map(|arg| format_argument(arg, ArgScope::Command))
            .collect();
        if !options.is_empty() {
            let _ = writeln!(out, "    options:");
            write_indented_args(out, &options, "      ");
        } else if command.get_subcommands().next().is_none() {
            let _ = writeln!(out, "    options: none (global options apply)");
        }
        let _ = writeln!(out);
    }
}

fn write_indented_args(out: &mut String, args: &[(String, String)], indent: &str) {
    let width = args.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    for (label, details) in args {
        if details.is_empty() {
            let _ = writeln!(out, "{indent}{label}");
        } else {
            let _ = writeln!(out, "{indent}{label:<width$}  {details}");
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArgScope {
    Globals,
    Command,
}

fn format_argument(arg: &Arg, scope: ArgScope) -> Option<(String, String)> {
    let is_help_or_version = arg.get_id() == "help" || arg.get_id() == "version";
    if arg.is_hide_set() {
        return None;
    }
    match scope {
        ArgScope::Globals => {
            if !(arg.is_global_set() || is_help_or_version) {
                return None;
            }
        }
        ArgScope::Command => {
            if arg.is_global_set() || is_help_or_version {
                return None;
            }
        }
    }

    let mut label = String::new();
    if arg.is_positional() {
        let names = arg
            .get_value_names()
            .map(|names| {
                names
                    .iter()
                    .map(|name| name.to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_else(|| arg.get_id().to_string().to_uppercase());
        let required = arg.is_required_set();
        if required {
            label.push('<');
        } else {
            label.push('[');
        }
        label.push_str(&names);
        if required {
            label.push('>');
        } else {
            label.push(']');
        }
        if arg_takes_value(arg) && matches!(arg.get_action(), ArgAction::Append) {
            label.push_str("...");
        }
    } else {
        if let Some(short) = arg.get_short() {
            let _ = write!(label, "-{short}, ");
        } else {
            label.push_str("    ");
        }
        if let Some(long) = arg.get_long() {
            let _ = write!(label, "--{long}");
        } else if let Some(long) = arg
            .get_long_and_visible_aliases()
            .and_then(|aliases| aliases.first().copied())
        {
            let _ = write!(label, "--{long}");
        }
        if arg_takes_value(arg) {
            let value_name = arg
                .get_value_names()
                .and_then(|names| names.first())
                .map(|name| name.to_string())
                .unwrap_or_else(|| arg.get_id().to_string().to_uppercase());
            let _ = write!(label, " <{value_name}>");
        }
    }

    let mut details = arg
        .get_help()
        .map(ToString::to_string)
        .unwrap_or_default()
        .replace('\n', " ");

    let mut metadata = Vec::new();
    let possible: Vec<String> = arg
        .get_possible_values()
        .into_iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| value.get_name().to_owned())
        .collect();
    if !possible.is_empty() {
        metadata.push(format!("[possible values: {}]", possible.join(", ")));
    }
    let action = arg.get_action();
    if !matches!(
        action,
        ArgAction::SetTrue | ArgAction::SetFalse | ArgAction::Count
    ) {
        let defaults: Vec<String> = arg
            .get_default_values()
            .iter()
            .map(|value| value.to_string_lossy().into_owned())
            .collect();
        if !defaults.is_empty() {
            metadata.push(format!("[default: {}]", defaults.join(", ")));
        }
    }
    if !metadata.is_empty() {
        if !details.is_empty() {
            details.push(' ');
        }
        details.push_str(&metadata.join(" "));
    }

    Some((label, details))
}

fn arg_takes_value(arg: &Arg) -> bool {
    matches!(arg.get_action(), ArgAction::Set | ArgAction::Append)
}

fn find_long_arg<'a>(command: &'a ClapCommand, name: &str) -> Option<&'a Arg> {
    command.get_arguments().find(|arg| {
        arg.get_long() == Some(name)
            || arg
                .get_long_and_visible_aliases()
                .is_some_and(|aliases| aliases.contains(&name))
    })
}

fn find_short_arg(command: &ClapCommand, short: char) -> Option<&Arg> {
    command
        .get_arguments()
        .find(|arg| arg.get_short() == Some(short))
}

/// Scans raw arguments and resolves the canonical command path.
///
/// This mirrors clap's option parsing closely enough to skip option values,
/// honor `--`, handle short clusters, detect JSON output requests, and stop at
/// the first help flag so help is rendered for the command active at that
/// point.
pub fn scan_invocation(root: &ClapCommand, args: &[String]) -> InvocationScan {
    let mut current = root;
    let mut path: Vec<String> = Vec::new();
    let mut unknown: Option<UnknownInput> = None;
    let mut json_requested = false;
    let mut help_path: Option<Vec<String>> = None;
    let mut options_ended = false;
    let mut path_locked = false;
    let mut index = 0;

    while index < args.len() {
        let token = &args[index];

        if !options_ended && token == "--" {
            options_ended = true;
            index += 1;
            continue;
        }

        if !options_ended && token.starts_with("--") {
            let long = token.strip_prefix("--").unwrap_or_default();
            let (name, inline) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (long, None),
            };
            if name == "help" {
                help_path = Some(canonicalize_path(path.clone()));
                break;
            }
            if name == "version" {
                index += 1;
                continue;
            }
            let Some(arg) = find_long_arg(current, name) else {
                if unknown.is_none() {
                    unknown = Some(UnknownInput {
                        token: token.clone(),
                        context_path: canonicalize_path(path.clone()),
                        is_option: true,
                    });
                }
                index += 1;
                continue;
            };
            if arg_takes_value(arg) {
                let value = match inline {
                    Some(value) => Some(value),
                    None if index + 1 < args.len() => {
                        index += 1;
                        Some(args[index].clone())
                    }
                    None => None,
                };
                if arg.get_long() == Some("output")
                    && value
                        .as_deref()
                        .is_some_and(|value| matches!(value, "json" | "jsonl"))
                {
                    json_requested = true;
                }
            } else if arg.get_long() == Some("json") {
                json_requested = true;
            }
            index += 1;
            continue;
        }

        if !options_ended && token.starts_with('-') && token != "-" {
            let shorts = token.strip_prefix('-').unwrap_or_default();
            let mut consumed_next = false;
            let mut unknown_short = false;
            let mut saw_help = false;
            for (offset, ch) in shorts.char_indices() {
                if ch == 'h' {
                    saw_help = true;
                    break;
                }
                if ch == 'V' {
                    break;
                }
                let Some(arg) = find_short_arg(current, ch) else {
                    unknown_short = true;
                    break;
                };
                if arg_takes_value(arg) {
                    let rest = &shorts[offset + ch.len_utf8()..];
                    let value = if !rest.is_empty() {
                        Some(rest.to_owned())
                    } else if index + 1 < args.len() {
                        consumed_next = true;
                        Some(args[index + 1].clone())
                    } else {
                        None
                    };
                    if arg.get_long() == Some("output")
                        && value
                            .as_deref()
                            .is_some_and(|value| matches!(value, "json" | "jsonl"))
                    {
                        json_requested = true;
                    }
                    break;
                }
            }
            if saw_help {
                help_path = Some(canonicalize_path(path.clone()));
                break;
            }
            if unknown_short && unknown.is_none() {
                unknown = Some(UnknownInput {
                    token: token.clone(),
                    context_path: canonicalize_path(path.clone()),
                    is_option: true,
                });
            }
            index += 1;
            if consumed_next {
                index += 1;
            }
            continue;
        }

        if options_ended {
            break;
        }

        if path_locked {
            index += 1;
            continue;
        }

        if current.get_subcommands().next().is_some() {
            if let Some(child) = find_child(current, token) {
                path.push(child.get_name().to_owned());
                current = child;
                index += 1;
            } else {
                if unknown.is_none() {
                    unknown = Some(UnknownInput {
                        token: token.clone(),
                        context_path: canonicalize_path(path.clone()),
                        is_option: false,
                    });
                }
                path_locked = true;
                index += 1;
            }
        } else {
            // Leaf command: remaining tokens are arguments or options.
            index += 1;
        }
    }

    InvocationScan {
        path: canonicalize_path(path),
        unknown,
        json_requested,
        help_path,
    }
}

/// Resolves a command path for `help`/`man`, returning suggestions on failure.
pub fn resolve_help_topic(
    root: &ClapCommand,
    tokens: &[String],
) -> Result<Vec<String>, (String, Vec<String>)> {
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let mut current = root;
    let mut path: Vec<String> = Vec::new();
    for token in tokens {
        if current.get_subcommands().next().is_none() {
            return Err((
                format!("unexpected argument '{token}' for '{}'", path.join(" ")),
                Vec::new(),
            ));
        }
        let Some(child) = find_child(current, token) else {
            let context = canonicalize_path(path.clone());
            let suggestions = suggest_commands(root, &context, token);
            let location = if path.is_empty() {
                String::new()
            } else {
                format!(" under '{}'", path.join(" "))
            };
            return Err((format!("unknown command '{token}'{location}"), suggestions));
        };
        path.push(child.get_name().to_owned());
        current = child;
    }
    Ok(canonicalize_path(path))
}

/// Returns a plain command clone for man page rendering.
pub fn command_for_path(root: &ClapCommand, path: &[String]) -> Option<ClapCommand> {
    canonical_command(root, path)
}

/// Renders help text for a canonical command path, or root help for an empty path.
pub fn render_help_for_path(root: &ClapCommand, path: &[String]) -> Option<String> {
    if path.is_empty() {
        return Some(render_root_help(root));
    }

    let mut command = canonical_command(root, path)?;
    let mut rendered = command.render_help().to_string();
    if !rendered.ends_with('\n') {
        rendered.push('\n');
    }
    let entry = list_commands(root, true)
        .into_iter()
        .find(|entry| entry.path == path.join(" "))?;

    rendered.push('\n');
    if !entry.aliases.is_empty() {
        let _ = writeln!(rendered, "Aliases: {}", entry.aliases.join(", "));
    }
    let _ = writeln!(rendered, "Status: {}", entry.status.label());
    if entry.status == CommandStatus::Planned {
        let parts: Vec<&str> = path.iter().map(String::as_str).collect();
        let area = planned_area_for_parts(&parts);
        let _ = writeln!(
            rendered,
            "Not operational: the {area} is not implemented in this build."
        );
        let _ = writeln!(
            rendered,
            "Hint: run 'lugterm commands --all' to inspect implemented and planned commands."
        );
    }
    Some(rendered)
}

/// Renders help for the invocation described by raw arguments.
pub fn help_text_for_invocation(args: &[String]) -> Option<String> {
    let root = build_root();
    let scan = scan_invocation(&root, args);
    let path = scan.help_path.unwrap_or(scan.path);
    render_help_for_path(&root, &path)
}

/// Computes deterministic suggestions for an unmatched token.
pub fn suggestions_for_unknown(
    root: &ClapCommand,
    context_path: &[String],
    token: &str,
    is_option: bool,
) -> Vec<String> {
    if is_option {
        suggest_options(root, context_path, token)
    } else {
        suggest_commands(root, context_path, token)
    }
}

/// Computes suggestions for the first unmatched token of an invocation.
pub fn suggestions_for_invocation(root: &ClapCommand, args: &[String]) -> Vec<String> {
    let scan = scan_invocation(root, args);
    let Some(unknown) = scan.unknown else {
        return Vec::new();
    };
    suggestions_for_unknown(
        root,
        &unknown.context_path,
        &unknown.token,
        unknown.is_option,
    )
}

fn suggest_commands(root: &ClapCommand, context_path: &[String], token: &str) -> Vec<String> {
    let query = token.to_lowercase();
    let entries = list_commands(root, true);
    let shortcuts = shortcut_alias_map(root);
    let mut scored: Vec<(u32, usize, String)> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for entry in entries {
        let parts: Vec<&str> = entry.path.split(' ').collect();
        if !context_path.is_empty() {
            if parts.len() <= context_path.len() {
                continue;
            }
            if parts[..context_path.len()]
                .iter()
                .zip(context_path.iter())
                .any(|(part, context)| *part != context.as_str())
            {
                continue;
            }
        }
        let Some(candidate_name) = parts.last() else {
            continue;
        };
        let Some(score) = match_score(&query, &candidate_name.to_lowercase()) else {
            continue;
        };

        let label = format!("lugterm {}", entry.path);
        if seen.insert(label.clone()) {
            scored.push((score, parts.len(), label));
        }

        if let Some((_, forms)) = shortcuts.iter().find(|(target, _)| *target == entry.path) {
            for form in forms {
                if form.contains(' ') {
                    continue;
                }
                let Some(form_score) = match_score(&query, &form.to_lowercase()) else {
                    continue;
                };
                let label = format!("lugterm {form}");
                if seen.insert(label.clone()) {
                    scored.push((form_score, 1, label));
                }
            }
        }
    }

    scored.sort();
    scored.dedup();
    scored
        .into_iter()
        .take(4)
        .map(|(_, _, label)| label)
        .collect()
}

fn suggest_options(root: &ClapCommand, context_path: &[String], token: &str) -> Vec<String> {
    let Some(query) = token.strip_prefix("--") else {
        return Vec::new();
    };
    let query = query.split('=').next().unwrap_or(query).to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }

    let command = lookup_canonical(root, context_path).unwrap_or(root);
    let mut long_names: BTreeSet<String> = BTreeSet::new();
    for arg in command.get_arguments().chain(root.get_arguments()) {
        if let Some(long) = arg.get_long() {
            long_names.insert(long.to_owned());
        }
    }

    let prefix = if context_path.is_empty() {
        "lugterm".to_owned()
    } else {
        format!("lugterm {}", context_path.join(" "))
    };

    let mut scored: Vec<(u32, String)> = Vec::new();
    for long in long_names {
        if let Some(score) = match_score(&query, &long.to_lowercase()) {
            scored.push((score, format!("{prefix} --{long}")));
        }
    }
    scored.sort();
    scored.dedup();
    scored.into_iter().take(3).map(|(_, label)| label).collect()
}

fn match_score(query: &str, candidate: &str) -> Option<u32> {
    if query.is_empty() {
        return None;
    }
    if query == candidate {
        return Some(0);
    }
    let max_len = query.chars().count().max(candidate.chars().count());
    if query.chars().count() >= 2 && candidate.starts_with(query) {
        return Some(1);
    }
    let threshold: u32 = match max_len {
        0..=3 => 0,
        4..=5 => 1,
        6..=8 => 2,
        _ => (max_len / 3) as u32,
    };
    let distance = levenshtein(query, candidate);
    if distance > 0 && distance <= threshold {
        Some(distance)
    } else {
        None
    }
}

fn levenshtein(left: &str, right: &str) -> u32 {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let mut previous: Vec<u32> = (0..=right.len()).map(|value| value as u32).collect();
    let mut current = vec![0u32; right.len() + 1];
    for (i, lch) in left.iter().enumerate() {
        current[0] = (i + 1) as u32;
        for (j, rch) in right.iter().enumerate() {
            let cost = u32::from(lch != rch);
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()]
}

/// Returns the implemented command paths for tests and documentation checks.
pub fn implemented_paths() -> Vec<String> {
    IMPLEMENTED_PATHS
        .iter()
        .map(|path| path.join(" "))
        .collect()
}

/// Returns a plain root command tree for tests.
pub fn plain_root() -> ClapCommand {
    build_root_plain()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> ClapCommand {
        build_root_plain()
    }

    #[test]
    fn catalog_contains_implemented_and_planned_entries() {
        let root = root();
        let all = list_commands(&root, true);
        let implemented = list_commands(&root, false);
        assert!(all.len() > implemented.len());
        assert!(
            implemented
                .iter()
                .all(|entry| entry.status == CommandStatus::Implemented)
        );
        assert!(implemented.iter().any(|entry| entry.path == "doctor"));
        assert!(implemented.iter().any(|entry| entry.path == "commands"));
        assert!(
            all.iter()
                .any(|entry| entry.path == "session" && entry.kind == CommandKind::Group)
        );
        assert!(
            all.iter()
                .any(|entry| entry.path == "session new" && entry.status == CommandStatus::Planned)
        );
        assert!(all.iter().any(|entry| entry.path == "pane split"));
        assert!(all.iter().any(|entry| entry.path == "config validate"));
    }

    #[test]
    fn aliases_include_domain_shortcuts_and_quick_commands() {
        let root = root();
        let all = list_commands(&root, true);
        let session_new = all
            .iter()
            .find(|entry| entry.path == "session new")
            .unwrap();
        assert!(session_new.aliases.contains(&"new".to_owned()));
        assert!(session_new.aliases.contains(&"s n".to_owned()));
        assert!(session_new.aliases.contains(&"s new".to_owned()));
        assert!(session_new.aliases.contains(&"session n".to_owned()));

        let session_attach = all
            .iter()
            .find(|entry| entry.path == "session attach")
            .unwrap();
        assert!(session_attach.aliases.contains(&"a".to_owned()));
        assert!(session_attach.aliases.contains(&"attach".to_owned()));
        assert!(session_attach.aliases.contains(&"s a".to_owned()));

        let doctor = all.iter().find(|entry| entry.path == "doctor").unwrap();
        assert_eq!(doctor.aliases, vec!["doc".to_owned()]);
    }

    #[test]
    fn scan_resolves_aliases_and_quick_commands() {
        let root = root();
        let args = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            scan_invocation(&root, &args(&["s", "n", "dev"])).path,
            vec!["session", "new"]
        );
        assert_eq!(
            scan_invocation(&root, &args(&["new", "dev"])).path,
            vec!["session", "new"]
        );
        assert_eq!(
            scan_invocation(&root, &args(&["p", "sp", "--direction", "down"])).path,
            vec!["pane", "split"]
        );
        assert_eq!(
            scan_invocation(&root, &args(&["--json", "doctor"])).path,
            vec!["doctor"]
        );
        assert_eq!(
            scan_invocation(&root, &args(&["--target", "dev", "pane", "split"])).path,
            vec!["pane", "split"]
        );
        assert_eq!(
            scan_invocation(&root, &args(&["-o", "json", "s", "ls"])).path,
            vec!["session", "list"]
        );
        assert_eq!(
            scan_invocation(&root, &args(&["a", "dev"])).path,
            vec!["session", "attach"]
        );
    }

    #[test]
    fn suggestions_handle_command_typos() {
        let root = root();
        let args = ["attch".to_owned()];
        let suggestions = suggestions_for_invocation(&root, &args);
        assert!(
            suggestions.contains(&"lugterm attach".to_owned()),
            "{suggestions:?}"
        );
        assert!(
            suggestions.contains(&"lugterm session attach".to_owned()),
            "{suggestions:?}"
        );
    }

    #[test]
    fn suggestions_handle_nested_command_typos() {
        let root = root();
        let args = ["pane".to_owned(), "splt".to_owned()];
        let suggestions = suggestions_for_invocation(&root, &args);
        assert!(
            suggestions.contains(&"lugterm pane split".to_owned()),
            "{suggestions:?}"
        );
    }

    #[test]
    fn suggestions_handle_option_typos() {
        let root = root();
        let args = ["doctor".to_owned(), "--colour".to_owned()];
        let suggestions = suggestions_for_invocation(&root, &args);
        assert!(
            suggestions.contains(&"lugterm doctor --color".to_owned()),
            "{suggestions:?}"
        );
    }

    #[test]
    fn root_help_separates_implemented_and_planned_commands() {
        let root = root();
        let help = render_root_help(&root);
        assert!(help.contains("IMPLEMENTED COMMANDS:"));
        assert!(help.contains("PLANNED COMMANDS"));
        assert!(help.contains("doctor, doc"));
        assert!(help.contains("session, s"));
        assert!(help.contains("GLOBAL OPTIONS:"));
        assert!(help.contains("--target <TARGET>"));
        assert!(help.contains("help --all"));
    }

    #[test]
    fn all_reference_lists_commands_options_and_statuses() {
        let root = root();
        let reference = render_all_reference(&root);
        assert!(reference.contains("IMPLEMENTED COMMANDS"));
        assert!(reference.contains("PLANNED COMMANDS"));
        assert!(reference.contains("lugterm session new [OPTIONS] [NAME]"));
        assert!(reference.contains("--direction <DIRECTION>"));
        assert!(reference.contains("[possible values: right, down, left, up]"));
        assert!(reference.contains("status: planned"));
        assert!(reference.contains("status: implemented"));
    }

    #[test]
    fn help_rendering_includes_aliases_and_planned_banner() {
        let root = root();
        let help = render_help_for_path(&root, &["pane".to_owned(), "split".to_owned()]).unwrap();
        assert!(help.contains("--direction"));
        assert!(help.contains("Aliases:"));
        assert!(help.contains("Status: planned"));
        assert!(help.contains("not implemented"));
    }

    #[test]
    fn scan_tracks_json_requests_accurately() {
        let root = root();
        let args = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(scan_invocation(&root, &args(&["--json", "doctor"])).json_requested);
        assert!(scan_invocation(&root, &args(&["doctor", "-o", "json"])).json_requested);
        assert!(scan_invocation(&root, &args(&["doctor", "--output=jsonl"])).json_requested);
        assert!(scan_invocation(&root, &args(&["-qojson", "completion", "tcsh"])).json_requested);
        assert!(
            scan_invocation(&root, &args(&["-qo", "json", "completion", "tcsh"])).json_requested
        );
        assert!(!scan_invocation(&root, &args(&["completion", "--", "--json"])).json_requested);
        assert!(!scan_invocation(&root, &args(&["-t", "--json", "bogus"])).json_requested);
        assert!(!scan_invocation(&root, &args(&["doctor", "-o", "human"])).json_requested);
        assert!(!scan_invocation(&root, &args(&["--color", "always", "doctor"])).json_requested);
    }

    #[test]
    fn scan_stops_at_the_first_help_flag() {
        let root = root();
        let args = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            scan_invocation(&root, &args(&["pane", "--help", "split"])).help_path,
            Some(vec!["pane".to_owned()])
        );
        assert_eq!(
            scan_invocation(&root, &args(&["--help", "doctor"])).help_path,
            Some(Vec::new())
        );
        assert_eq!(
            scan_invocation(&root, &args(&["s", "n", "--help"])).help_path,
            Some(vec!["session".to_owned(), "new".to_owned()])
        );
        assert_eq!(
            scan_invocation(&root, &args(&["-vh", "doctor"])).help_path,
            Some(Vec::new())
        );
    }

    #[test]
    fn every_catalog_alias_form_resolves_to_its_canonical_path() {
        let root = root();
        for entry in list_commands(&root, true) {
            let tokens: Vec<String> = entry.path.split(' ').map(str::to_owned).collect();
            assert_eq!(
                resolve_help_topic(&root, &tokens).unwrap(),
                tokens,
                "canonical path {} should resolve to itself",
                entry.path
            );
            for alias in &entry.aliases {
                let alias_tokens: Vec<String> = alias.split(' ').map(str::to_owned).collect();
                assert_eq!(
                    resolve_help_topic(&root, &alias_tokens).unwrap(),
                    tokens,
                    "alias '{alias}' should resolve to '{}'",
                    entry.path
                );
            }
        }
    }
}
