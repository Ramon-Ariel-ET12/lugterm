#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::Parser;
use lugterm::cli::{Cli, run};
use lugterm::error::{EXIT_FAILURE, EXIT_USAGE, render_error};
use lugterm::logging;

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => return report_clap_error(err),
    };
    let json = cli.json;

    if let Err(err) = logging::init(cli.verbose) {
        eprintln!("warning: {err}");
    }

    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("{}", render_error(&err, json));
            ExitCode::from(err.exit_code().unwrap_or(EXIT_FAILURE))
        }
    }
}

fn report_clap_error(err: clap::Error) -> ExitCode {
    let exit_code = err.exit_code();
    let is_usage_error = err.use_stderr();
    let wants_json = std::env::args_os().any(|arg| arg == "--json");

    if is_usage_error && wants_json {
        let message = err.to_string();
        let payload = serde_json::json!({
            "error": {
                "code": "usage_error",
                "message": message.trim(),
                "exit": exit_code,
            }
        });
        match serde_json::to_string(&payload) {
            Ok(json) => eprintln!("{json}"),
            Err(_) => {
                let _ = err.print();
            }
        }
    } else {
        let _ = err.print();
    }

    let code = u8::try_from(exit_code).unwrap_or(EXIT_USAGE);
    ExitCode::from(code)
}
