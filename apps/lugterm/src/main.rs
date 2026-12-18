#![forbid(unsafe_code)]

use std::process::ExitCode;

use clap::{CommandFactory, Parser, error::ErrorKind};
use lugterm::cli::{Cli, run};
use lugterm::error::{EXIT_FAILURE, render_error};
use lugterm::logging;

#[tokio::main]
async fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.is_empty() {
        let mut command = Cli::command();
        let _ = command.print_help();
        println!();
        return ExitCode::SUCCESS;
    }
    let wants_json = raw_args
        .iter()
        .take_while(|arg| arg.as_str() != "--")
        .any(|arg| arg == "--json");
    let cli = match Cli::try_parse_from(std::iter::once("lugterm".to_owned()).chain(raw_args)) {
        Ok(cli) => cli,
        Err(err) => {
            let kind = err.kind();
            if matches!(kind, ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
                let _ = err.print();
                return ExitCode::SUCCESS;
            }
            let exit = u16::try_from(err.exit_code()).unwrap_or(2) as u8;
            if wants_json {
                let payload = serde_json::json!({
                    "error": {
                        "code": "usage_error",
                        "message": err.to_string().trim(),
                        "exit": exit,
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
            return ExitCode::from(exit);
        }
    };
    let json_mode = cli.global.json;
    if let Err(err) = logging::init(cli.global.verbose) {
        eprintln!("warning: {err}");
    }
    match run(cli).await {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("{}", render_error(&err, json_mode));
            ExitCode::from(err.exit_code().unwrap_or(EXIT_FAILURE))
        }
    }
}
