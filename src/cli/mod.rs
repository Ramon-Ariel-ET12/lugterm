//! Command-line interface.
//!
//! The CLI is a thin presentation layer: argument definitions live in
//! [`args`], help/discovery/suggestions in [`help`], output helpers in
//! [`output`]. Commands invoke application functionality and render results;
//! no business logic lives here.

pub mod args;
pub mod help;
pub mod output;

pub use args::{
    Cli, Command, CompletionShell, GlobalArgs, OperationTimeout, PaneSize, is_implemented_parts,
};
pub use help::{
    CommandEntry, CommandKind, CommandStatus, build_root, help_text_for_invocation, list_commands,
    render_all_reference, render_root_help, suggestions_for_invocation, suggestions_for_unknown,
};
pub use output::{ColorChoice, OutputFormat, Style, write_bytes_stdout, write_stdout};
use std::fmt::Write as _;

use clap::{Command as ClapCommand, CommandFactory, FromArgMatches};
use clap_complete::Shell as ClapShell;
use clap_complete_nushell::Nushell;

use crate::diagnostics::DoctorReport;
use crate::diagnostics::doctor::DoctorOptions;
use crate::error::{EXIT_FAILURE, EXIT_SUCCESS, LugtermError};

/// Parses CLI arguments from the process environment.
pub fn parse_from_env() -> Result<Cli, clap::Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    parse_cli(args)
}

/// Parses CLI arguments.
///
/// Clap errors and help are rendered deterministically as plain text; `--color`
/// controls ANSI styling of human command output (doctor/commands).
pub fn parse_cli(args: Vec<String>) -> Result<Cli, clap::Error> {
    let command = <Cli as CommandFactory>::command().color(clap::ColorChoice::Never);
    let matches =
        command.try_get_matches_from(std::iter::once("lugterm".to_owned()).chain(args))?;
    <Cli as FromArgMatches>::from_arg_matches(&matches)
}

/// Returns `true` when raw arguments request JSON or JSONL output.
pub fn wants_json_output(args: &[String]) -> bool {
    let root = build_root();
    help::scan_invocation(&root, args).json_requested
}

/// Executes a parsed command and returns the process exit code.
pub fn run(cli: Cli) -> Result<u8, LugtermError> {
    let format = cli.global.output_format();
    let style =
        Style::new(format == OutputFormat::Human && output::stdout_color_choice(cli.global.color));

    let Some(command) = cli.command else {
        if format.is_json() {
            return Err(LugtermError::Usage(
                "--output json requires a command; try 'lugterm commands --all --json' or 'lugterm doctor --json'"
                    .to_owned(),
            ));
        }
        let root = build_root();
        write_stdout(&render_root_help(&root))?;
        return Ok(EXIT_SUCCESS);
    };

    tracing::debug!(command = %command.canonical_name(), format = %format, "dispatching command");

    match command {
        Command::Doctor => run_doctor(&cli.global, format, style),
        Command::Completion { shell } => {
            reject_machine_output(format, "completion")?;
            run_completion(shell)
        }
        Command::Commands { all } => run_commands(format, all, style),
        Command::Help { all, command } => {
            reject_machine_output(format, "help")?;
            run_help(all, &command)
        }
        Command::Man { command } => {
            reject_machine_output(format, "man")?;
            run_man(&command)
        }
        other => Err(LugtermError::NotImplemented {
            command: other.canonical_name(),
            area: other.planned_area(),
        }),
    }
}

fn reject_machine_output(format: OutputFormat, command: &str) -> Result<(), LugtermError> {
    if format.is_json() {
        return Err(LugtermError::Usage(format!(
            "--output {format} is not supported for '{command}'"
        )));
    }
    Ok(())
}

fn run_doctor(global: &GlobalArgs, format: OutputFormat, style: Style) -> Result<u8, LugtermError> {
    let options = DoctorOptions {
        socket_override: global.socket.clone(),
        config_override: global.config.clone(),
    };
    let report = DoctorReport::run_with_options(&options);
    let mut output = match format {
        OutputFormat::Human => report.render_human_with_color(style.is_colored()),
        OutputFormat::Json => report.to_json()?,
        OutputFormat::Jsonl => report.to_jsonl()?,
    };
    if !output.ends_with('\n') {
        output.push('\n');
    }
    write_stdout(&output)?;

    Ok(if report.has_failures() {
        EXIT_FAILURE
    } else {
        EXIT_SUCCESS
    })
}

fn run_completion(shell: CompletionShell) -> Result<u8, LugtermError> {
    let mut command = build_root();
    let mut buffer: Vec<u8> = Vec::new();
    match shell {
        CompletionShell::Bash => {
            clap_complete::generate(ClapShell::Bash, &mut command, "lugterm", &mut buffer);
        }
        CompletionShell::Zsh => {
            clap_complete::generate(ClapShell::Zsh, &mut command, "lugterm", &mut buffer);
        }
        CompletionShell::Fish => {
            clap_complete::generate(ClapShell::Fish, &mut command, "lugterm", &mut buffer);
        }
        CompletionShell::Nushell => {
            clap_complete::generate(Nushell, &mut command, "lugterm", &mut buffer);
            let script = String::from_utf8_lossy(&buffer).into_owned();
            buffer = augment_nushell_aliases(&script, &command).into_bytes();
        }
    }
    write_bytes_stdout(&buffer)?;
    Ok(EXIT_SUCCESS)
}

/// clap_complete_nushell emits extern definitions for canonical command names
/// only. Duplicate each extern block for every alias form so aliases receive
/// the same flag and value completion.
fn augment_nushell_aliases(script: &str, root: &ClapCommand) -> String {
    let mut aliases_by_path = std::collections::BTreeMap::new();
    for entry in list_commands(root, true) {
        if !entry.aliases.is_empty() {
            aliases_by_path.insert(format!("lugterm {}", entry.path), entry.aliases);
        }
    }

    let lines: Vec<&str> = script.lines().collect();
    let mut extra = String::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        if let Some(rest) = line.strip_prefix("  export extern \"lugterm ")
            && let Some(command_path) = rest.strip_suffix("\" [")
        {
            let key = format!("lugterm {command_path}");
            let mut end = index + 1;
            while end < lines.len() && lines[end] != "  ]" {
                end += 1;
            }
            if end < lines.len()
                && let Some(aliases) = aliases_by_path.get(&key)
            {
                for alias in aliases {
                    let _ = writeln!(extra, "  export extern \"lugterm {alias}\" [");
                    for body_line in &lines[index + 1..=end] {
                        extra.push_str(body_line);
                        extra.push('\n');
                    }
                    extra.push('\n');
                }
            }
            index = end;
        }
        index += 1;
    }

    if extra.is_empty() {
        return script.to_owned();
    }
    let extra = extra.trim_end_matches('\n');
    if let Some(position) = script.rfind("\n}\n\nexport use completions *") {
        let (before, after) = script.split_at(position);
        format!("{before}\n{extra}{after}")
    } else {
        format!("{script}\n{extra}\n")
    }
}

fn run_commands(format: OutputFormat, all: bool, style: Style) -> Result<u8, LugtermError> {
    let root = build_root();
    let all_entries = list_commands(&root, true);
    let has_planned = all_entries
        .iter()
        .any(|entry| entry.status == CommandStatus::Planned);
    let selected: Vec<CommandEntry> = if all {
        all_entries
    } else {
        all_entries
            .into_iter()
            .filter(|entry| entry.status == CommandStatus::Implemented)
            .collect()
    };

    match format {
        OutputFormat::Human => {
            let text = render_commands_human(&selected, all, has_planned, style);
            write_stdout(&text)?;
        }
        OutputFormat::Json => {
            let document = serde_json::json!({
                "schema_version": 1,
                "ok": true,
                "data": { "commands": selected }
            });
            let mut text = serde_json::to_string_pretty(&document)?;
            text.push('\n');
            write_stdout(&text)?;
        }
        OutputFormat::Jsonl => {
            let mut text = String::new();
            for entry in &selected {
                let line = serde_json::json!({
                    "schema_version": 1,
                    "ok": true,
                    "data": entry
                });
                text.push_str(&serde_json::to_string(&line)?);
                text.push('\n');
            }
            write_stdout(&text)?;
        }
    }
    Ok(EXIT_SUCCESS)
}

fn render_commands_human(
    entries: &[CommandEntry],
    include_planned: bool,
    has_planned: bool,
    style: Style,
) -> String {
    let mut out = String::new();
    let implemented: Vec<CommandEntry> = entries
        .iter()
        .filter(|entry| entry.status == CommandStatus::Implemented)
        .cloned()
        .collect();
    let planned: Vec<CommandEntry> = entries
        .iter()
        .filter(|entry| entry.status == CommandStatus::Planned)
        .cloned()
        .collect();

    write_command_table(&mut out, "IMPLEMENTED COMMANDS", &implemented, style, false);
    if include_planned {
        write_command_table(
            &mut out,
            "PLANNED COMMANDS (not operational in this build)",
            &planned,
            style,
            true,
        );
    } else if has_planned {
        out.push_str("Use 'lugterm commands --all' to include planned commands.\n");
    }
    out
}

fn write_command_table(
    out: &mut String,
    title: &str,
    entries: &[CommandEntry],
    style: Style,
    planned: bool,
) {
    let heading = if planned {
        style.warn(title)
    } else {
        style.heading(title)
    };
    let _ = writeln!(out, "{heading} ({})", entries.len());
    if entries.is_empty() {
        let _ = writeln!(out, "  (none)\n");
        return;
    }

    let path_width = entries
        .iter()
        .map(|entry| entry.path.len())
        .max()
        .unwrap_or(0)
        .max("COMMAND".len());
    let alias_strings: Vec<String> = entries
        .iter()
        .map(|entry| {
            if entry.aliases.is_empty() {
                "-".to_owned()
            } else {
                entry.aliases.join(", ")
            }
        })
        .collect();
    let alias_width = alias_strings
        .iter()
        .map(String::len)
        .max()
        .unwrap_or(0)
        .max("ALIASES".len());

    let header = style.dim(&format!(
        "{:<path_width$}  {:<alias_width$}  SUMMARY",
        "COMMAND", "ALIASES"
    ));
    let _ = writeln!(out, "  {header}");
    for (entry, aliases) in entries.iter().zip(alias_strings.iter()) {
        let _ = writeln!(
            out,
            "  {:<path_width$}  {:<alias_width$}  {}",
            entry.path, aliases, entry.summary
        );
    }
    let _ = writeln!(out);
}

fn run_help(all: bool, command: &[String]) -> Result<u8, LugtermError> {
    if all && !command.is_empty() {
        return Err(LugtermError::Usage(
            "cannot combine --all with a command path".to_owned(),
        ));
    }
    let root = build_root();
    let text = if all {
        render_all_reference(&root)
    } else {
        let path = help::resolve_help_topic(&root, command)
            .map_err(|(message, suggestions)| topic_error(message, &suggestions))?;
        help::render_help_for_path(&root, &path).ok_or_else(|| {
            LugtermError::Failed(format!("failed to render help for '{}'", path.join(" ")))
        })?
    };
    let text = if text.ends_with('\n') {
        text
    } else {
        format!("{text}\n")
    };
    write_stdout(&text)?;
    Ok(EXIT_SUCCESS)
}

fn run_man(command: &[String]) -> Result<u8, LugtermError> {
    let root = build_root();
    let path = help::resolve_help_topic(&root, command)
        .map_err(|(message, suggestions)| topic_error(message, &suggestions))?;
    let mut cmd = help::command_for_path(&root, &path)
        .ok_or_else(|| LugtermError::Failed(format!("unknown man page '{}'", path.join(" "))))?;
    let status_note = if path.is_empty() {
        "STATUS: The CLI grammar, help, completion, man page, and command discovery are implemented; session/window/pane/config/server/hook/status commands are planned and not operational in this build.".to_owned()
    } else {
        cmd = cmd.bin_name(format!("lugterm {}", path.join(" ")));
        let parts: Vec<&str> = path.iter().map(String::as_str).collect();
        if is_implemented_parts(&parts) {
            "STATUS: Implemented in this build.".to_owned()
        } else {
            "STATUS: Planned. The underlying application runtime is not implemented in this build; invoking this command exits with code 9 (not_implemented).".to_owned()
        }
    };
    let previous_help = cmd
        .get_after_long_help()
        .or_else(|| cmd.get_after_help())
        .map(ToString::to_string)
        .unwrap_or_default();
    let after_help = if previous_help.trim().is_empty() {
        status_note
    } else {
        format!("{}\n\n{status_note}", previous_help.trim_end())
    };
    cmd = cmd.after_help(after_help);
    let man = clap_mangen::Man::new(cmd)
        .title(if path.is_empty() {
            "LUGTERM".to_owned()
        } else {
            format!("LUGTERM-{}", path.join("-").to_uppercase())
        })
        .source("lugterm")
        .manual("Lugterm Manual");
    let mut buffer: Vec<u8> = Vec::new();
    man.render(&mut buffer)
        .map_err(|err| LugtermError::Failed(format!("failed to render man page: {err}")))?;
    write_bytes_stdout(&buffer)?;
    Ok(EXIT_SUCCESS)
}

fn topic_error(message: String, suggestions: &[String]) -> LugtermError {
    if suggestions.is_empty() {
        return LugtermError::Usage(message);
    }
    let mut text = message;
    text.push_str("\n\nDid you mean:\n");
    for suggestion in suggestions {
        text.push_str("  ");
        text.push_str(suggestion);
        text.push('\n');
    }
    text.pop();
    LugtermError::Usage(text)
}

/// Renders a usage error with optional suggestions for clap failures.
pub fn format_clap_error(err: &clap::Error, raw_args: &[String], wants_json: bool) -> String {
    let base = err.to_string();
    let suggestions = suggestions_for_invocation(&build_root(), raw_args);

    let scan = help::scan_invocation(&build_root(), raw_args);
    let help_command = if scan.path.is_empty() {
        "lugterm --help".to_owned()
    } else {
        format!("lugterm {} --help", scan.path.join(" "))
    };

    if wants_json && err.use_stderr() {
        let payload = serde_json::json!({
            "error": {
                "code": "usage_error",
                "message": base.trim(),
                "exit": err.exit_code(),
                "suggestions": suggestions,
                "hint": format!("run '{help_command}' for usage and examples"),
            }
        });
        return serde_json::to_string(&payload).unwrap_or_else(|_| base.clone());
    }

    let mut text = base.trim_end().to_owned();
    let existing_lines: Vec<&str> = text.lines().map(str::trim).collect();
    let extra: Vec<&String> = suggestions
        .iter()
        .filter(|suggestion| !existing_lines.contains(&suggestion.as_str()))
        .collect();
    if !extra.is_empty() {
        text.push_str("\n\nDid you mean:\n");
        for suggestion in extra {
            let _ = writeln!(text, "  {suggestion}");
        }
        while text.ends_with('\n') {
            text.pop();
        }
    }
    if err.use_stderr() {
        let _ = write!(text, "\n\nRun '{help_command}' for usage and examples.");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn json_flag_is_accepted_before_and_after_subcommand() {
        let before = parse_cli(args(&["--json", "doctor"])).unwrap();
        assert!(before.global.json);
        assert!(matches!(before.command, Some(Command::Doctor)));

        let after = parse_cli(args(&["doctor", "--json"])).unwrap();
        assert!(after.global.json);
    }

    #[test]
    fn no_arguments_has_no_command() {
        let cli = parse_cli(Vec::new()).unwrap();
        assert!(cli.command.is_none());
    }

    #[test]
    fn completion_requires_a_known_shell() {
        assert!(parse_cli(args(&["completion", "bash"])).is_ok());
        assert!(parse_cli(args(&["completion", "nushell"])).is_ok());
        assert!(parse_cli(args(&["completion", "tcsh"])).is_err());
        assert!(parse_cli(args(&["completion"])).is_err());
    }

    #[test]
    fn unknown_subcommand_is_a_usage_error() {
        assert!(parse_cli(args(&["teleport"])).is_err());
    }

    #[test]
    fn global_options_work_before_and_after_subcommands() {
        let before = parse_cli(args(&[
            "-t",
            "dev",
            "-o",
            "json",
            "-q",
            "-vv",
            "-y",
            "-f",
            "--dry-run",
            "--color",
            "never",
            "--timeout",
            "5s",
            "doctor",
        ]))
        .unwrap();
        assert_eq!(before.global.target, vec!["dev".to_owned()]);
        assert_eq!(before.global.output_format(), OutputFormat::Json);
        assert!(before.global.quiet);
        assert_eq!(before.global.verbose, 2);
        assert!(before.global.yes);
        assert!(before.global.force);
        assert!(before.global.dry_run);
        assert_eq!(before.global.color, Some(ColorChoice::Never));
        assert_eq!(
            before.global.timeout.unwrap().duration(),
            std::time::Duration::from_secs(5)
        );

        let after = parse_cli(args(&["doctor", "-o", "jsonl", "-v"])).unwrap();
        assert_eq!(after.global.output_format(), OutputFormat::Jsonl);
        assert_eq!(after.global.verbose, 1);
    }

    #[test]
    fn repeated_targets_are_collected() {
        let cli = parse_cli(args(&["-t", "dev", "-t", "staging", "session", "close"])).unwrap();
        assert_eq!(
            cli.global.target,
            vec!["dev".to_owned(), "staging".to_owned()]
        );
    }

    #[test]
    fn conflicting_output_options_are_rejected() {
        assert!(parse_cli(args(&["--json", "-o", "jsonl", "doctor"])).is_err());
        assert!(parse_cli(args(&["--json", "-o", "json", "doctor"])).is_err());
    }

    #[test]
    fn double_dash_ends_option_parsing() {
        let cli = parse_cli(args(&["completion", "--", "bash"])).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Completion {
                shell: CompletionShell::Bash
            })
        ));
    }

    #[test]
    fn short_and_long_aliases_parse_to_the_same_canonical_path() {
        let cases = [
            (vec!["session", "new", "dev"], vec!["session", "new"]),
            (vec!["s", "n", "dev"], vec!["session", "new"]),
            (vec!["new", "dev"], vec!["session", "new"]),
            (vec!["session", "list"], vec!["session", "list"]),
            (vec!["s", "ls"], vec!["session", "list"]),
            (vec!["ls"], vec!["session", "list"]),
            (vec!["a", "dev"], vec!["session", "attach"]),
            (vec!["s", "rm", "dev"], vec!["session", "close"]),
            (vec!["kill", "dev"], vec!["session", "close"]),
            (
                vec!["p", "sp", "--direction", "down"],
                vec!["pane", "split"],
            ),
            (vec!["split", "--direction", "down"], vec!["pane", "split"]),
            (vec!["cfg", "validate"], vec!["config", "validate"]),
            (vec!["doc"], vec!["doctor"]),
            (vec!["comp", "bash"], vec!["completion"]),
        ];
        for (input, expected) in cases {
            let cli = parse_cli(args(&input)).unwrap();
            let command = cli.command.expect("subcommand");
            assert_eq!(command.canonical_path(), expected, "input: {input:?}");
        }
    }

    #[test]
    fn planned_commands_return_not_implemented_error() {
        let cli = parse_cli(args(&["session", "new", "dev"])).unwrap();
        let err = run(cli).unwrap_err();
        assert!(matches!(err, LugtermError::NotImplemented { .. }));
        assert_eq!(err.code(), "not_implemented");
    }
}
