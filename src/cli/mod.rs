//! Command-line interface.
//!
//! The CLI is a thin presentation layer: it parses arguments, invokes the
//! shared application command layer, and renders human or JSON output. No
//! business logic lives here.

use std::io::{self, Write};

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell as ClapShell;
use clap_complete_nushell::Nushell;

use crate::diagnostics::DoctorReport;
use crate::error::{EXIT_FAILURE, EXIT_SUCCESS, LugtermError};

/// Top-level command-line parser for Lugterm.
#[derive(Debug, Parser)]
#[command(
    name = "lugterm",
    version,
    about = "A modern, keyboard-first terminal multiplexer",
    long_about = None,
    arg_required_else_help = true
)]
pub struct Cli {
    /// Emit machine-readable JSON output instead of human-readable text.
    #[arg(long, global = true)]
    pub json: bool,
    /// Increase logging verbosity (equivalent to LUGTERM_LOG=debug).
    #[arg(short, long, global = true)]
    pub verbose: bool,
    /// Subcommand to execute.
    #[command(subcommand)]
    pub command: Command,
}

/// Top-level subcommands available in this phase.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check the local environment and installation health.
    Doctor,
    /// Print a shell completion script for lugterm.
    Completion {
        /// Target shell.
        #[arg(value_enum)]
        shell: CompletionShell,
    },
}

/// Shells supported by `lugterm completion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CompletionShell {
    /// Bourne Again SHell.
    Bash,
    /// Z shell.
    Zsh,
    /// Friendly Interactive SHell.
    Fish,
    /// Nushell.
    Nushell,
}

/// Executes a parsed command and returns the process exit code.
pub fn run(cli: Cli) -> Result<u8, LugtermError> {
    match cli.command {
        Command::Doctor => run_doctor(cli.json),
        Command::Completion { shell } => {
            write_completions(shell)?;
            Ok(EXIT_SUCCESS)
        }
    }
}

fn run_doctor(json: bool) -> Result<u8, LugtermError> {
    let report = DoctorReport::run();
    let mut output = if json {
        report.to_json()?
    } else {
        report.render_human()
    };
    if !output.ends_with('\n') {
        output.push('\n');
    }

    let mut stdout = io::stdout().lock();
    stdout.write_all(output.as_bytes())?;
    stdout.flush()?;

    Ok(if report.has_failures() {
        EXIT_FAILURE
    } else {
        EXIT_SUCCESS
    })
}

fn write_completions(shell: CompletionShell) -> Result<(), LugtermError> {
    let mut command = Cli::command();
    let mut stdout = io::stdout().lock();
    match shell {
        CompletionShell::Bash => {
            clap_complete::generate(ClapShell::Bash, &mut command, "lugterm", &mut stdout)
        }
        CompletionShell::Zsh => {
            clap_complete::generate(ClapShell::Zsh, &mut command, "lugterm", &mut stdout)
        }
        CompletionShell::Fish => {
            clap_complete::generate(ClapShell::Fish, &mut command, "lugterm", &mut stdout)
        }
        CompletionShell::Nushell => {
            clap_complete::generate(Nushell, &mut command, "lugterm", &mut stdout)
        }
    }
    stdout.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn json_flag_is_accepted_before_and_after_subcommand() {
        let before = Cli::try_parse_from(["lugterm", "--json", "doctor"]).unwrap();
        assert!(before.json);
        assert!(matches!(before.command, Command::Doctor));

        let after = Cli::try_parse_from(["lugterm", "doctor", "--json"]).unwrap();
        assert!(after.json);
    }

    #[test]
    fn completion_requires_a_known_shell() {
        assert!(Cli::try_parse_from(["lugterm", "completion", "bash"]).is_ok());
        assert!(Cli::try_parse_from(["lugterm", "completion", "nushell"]).is_ok());
        assert!(Cli::try_parse_from(["lugterm", "completion", "tcsh"]).is_err());
        assert!(Cli::try_parse_from(["lugterm", "completion"]).is_err());
    }

    #[test]
    fn unknown_subcommand_is_a_usage_error() {
        assert!(Cli::try_parse_from(["lugterm", "teleport"]).is_err());
    }
}
