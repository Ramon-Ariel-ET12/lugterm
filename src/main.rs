#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::error::ErrorKind;
use lugterm::cli::{
    format_clap_error, help_text_for_invocation, parse_cli, run, wants_json_output, write_stdout,
};
use lugterm::error::{EXIT_FAILURE, EXIT_USAGE, render_error};
use lugterm::logging;

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli(raw_args.clone()) {
        Ok(cli) => cli,
        Err(err) => return report_clap_error(err, &raw_args),
    };

    let json_output = cli.global.output_format().is_json();
    let quiet = cli.global.quiet;
    if let Err(err) = logging::init(cli.global.verbose, cli.global.quiet)
        && !quiet
    {
        eprintln!("warning: {err}");
    }

    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            if err.is_broken_pipe() {
                return ExitCode::SUCCESS;
            }
            eprintln!("{}", render_error(&err, json_output));
            ExitCode::from(err.exit_code().unwrap_or(EXIT_FAILURE))
        }
    }
}

fn report_clap_error(err: clap::Error, raw_args: &[String]) -> ExitCode {
    match err.kind() {
        ErrorKind::DisplayHelp => {
            let text = help_text_for_invocation(raw_args).unwrap_or_else(|| err.to_string());
            let text = ensure_newline(text);
            let _ = write_stdout(&text);
            return ExitCode::SUCCESS;
        }
        ErrorKind::DisplayVersion => {
            let text = ensure_newline(err.to_string());
            let _ = write_stdout(&text);
            return ExitCode::SUCCESS;
        }
        _ => {}
    }

    let wants_json = wants_json_output(raw_args);
    let exit_code = err.exit_code();
    let text = format_clap_error(&err, raw_args, wants_json);
    eprintln!("{text}");
    ExitCode::from(u8::try_from(exit_code).unwrap_or(EXIT_USAGE))
}

fn ensure_newline(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}
