//! Command-line interface: parsing, dispatch, rendering.

pub mod args;

use std::fmt::Write as _;
use std::io::{self, IsTerminal, Read, Write};

use clap::{CommandFactory, Parser};
use clap_complete::Shell as ClapShell;
use clap_complete_nushell::Nushell;

use crate::attach;
use crate::client::{self, ConnectionOptions};
use crate::config;
use crate::diagnostics::DoctorReport;
use crate::diagnostics::doctor::DoctorOptions;
use crate::error::{EXIT_FAILURE, EXIT_SUCCESS, LugtermError};
use crate::protocol::{Request, ResponseData, ServerStatus};
use crate::server::resolve_socket_path;

pub use args::{
    Cli, Command, CompletionShell, ConnectArgs, GlobalArgs, PaneSplitArgs, SessionAttachArgs,
    SessionCloseArgs, SessionDetachArgs, SessionNewArgs,
};

/// Parses CLI arguments.
pub fn parse_cli(args: &[String]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once("lugterm".to_owned()).chain(args.iter().cloned()))
}

/// Executes a parsed command.
pub async fn run(cli: Cli) -> Result<u8, LugtermError> {
    let global = cli.global;
    let json = global.json;

    match cli.command {
        Command::Session { command } => run_session(command, &global).await,
        Command::New(args) => session_new(args, &global).await,
        Command::Ls => {
            let response = send_request(&global, true, Request::SessionList).await?;
            print_response(response, json)
        }
        Command::Connect(args) => connect_session(args, &global).await,
        Command::Attach(args) => session_attach(args, &global).await,
        Command::Detach(args) => session_detach(args, &global).await,
        Command::Kill(args) => session_close(args, &global).await,
        Command::Window { command } => run_window(command, &global).await,
        Command::Pane { command } => run_pane(command, &global).await,
        Command::Split(args) => pane_split(args, &global).await,
        Command::Buffer { command } => run_buffer(command, &global).await,
        Command::Config { command } => run_config(command, &global),
        Command::Server { command } => run_server_command(command, &global).await,
        Command::Hook { command } => run_hook(command, &global).await,
        Command::Status => server_status_output(&global, json).await,
        Command::Doctor => run_doctor(&global, json),
        Command::Completion { shell } => run_completion(shell),
    }
}

fn connection_options(
    global: &GlobalArgs,
    auto_start: bool,
) -> Result<ConnectionOptions, LugtermError> {
    ConnectionOptions::new(
        global.socket.as_deref(),
        global.config.as_deref(),
        auto_start,
    )
    .map_err(Into::into)
}

async fn send_request(
    global: &GlobalArgs,
    auto_start: bool,
    request: Request,
) -> Result<ResponseData, LugtermError> {
    let options = connection_options(global, auto_start)?;
    client::send_request(&options, request)
        .await
        .map_err(Into::into)
}

fn target_one(global: &GlobalArgs) -> Option<String> {
    global.target.last().cloned().or_else(|| {
        std::env::var("LUGTERM_PANE")
            .ok()
            .filter(|value| !value.is_empty())
            .or_else(|| {
                std::env::var("LUGTERM_SESSION")
                    .ok()
                    .filter(|value| !value.is_empty())
            })
    })
}

async fn run_session(
    command: args::SessionCommand,
    global: &GlobalArgs,
) -> Result<u8, LugtermError> {
    match command {
        args::SessionCommand::New(args) => session_new(args, global).await,
        args::SessionCommand::List => {
            let response = send_request(global, true, Request::SessionList).await?;
            print_response(response, global.json)
        }
        args::SessionCommand::Attach(args) => session_attach(args, global).await,
        args::SessionCommand::Detach(args) => session_detach(args, global).await,
        args::SessionCommand::Switch(args) => {
            let destination = args
                .session
                .or_else(|| global.target.last().cloned())
                .ok_or_else(|| {
                    LugtermError::Usage("session switch requires a destination session".to_owned())
                })?;
            let from = std::env::var("LUGTERM_SESSION")
                .ok()
                .filter(|value| !value.is_empty())
                .or_else(|| {
                    std::env::var("LUGTERM_PANE")
                        .ok()
                        .filter(|value| !value.is_empty())
                });
            let response = send_request(
                global,
                true,
                Request::SessionSwitch {
                    from,
                    target: destination,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::SessionCommand::Rename(args) => {
            let response = send_request(
                global,
                true,
                Request::SessionRename {
                    target: target_one(global),
                    name: args.name,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::SessionCommand::Close(args) => session_close(args, global).await,
        args::SessionCommand::Export(args) => {
            let response = send_request(
                global,
                true,
                Request::SessionExport {
                    target: target_one(global),
                    scrollback: args.scrollback,
                },
            )
            .await?;
            if let ResponseData::Exported { session, data, .. } = &response
                && let Some(path) = args.to
            {
                std::fs::write(&path, data)?;
                if global.json {
                    return print_response(response, true);
                }
                println!("exported session {session} to {}", path.display());
                return Ok(EXIT_SUCCESS);
            }
            print_response(response, global.json)
        }
        args::SessionCommand::Import(args) => {
            let data = match args.file.as_deref() {
                Some("-") | None => {
                    let mut buffer = String::new();
                    io::stdin().read_to_string(&mut buffer)?;
                    buffer
                }
                Some(file) => std::fs::read_to_string(file)?,
            };
            let response = send_request(
                global,
                true,
                Request::SessionImport {
                    data,
                    name: args.name,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::SessionCommand::Group(group) => match group.command {
            args::SessionGroupCommand::Add { group, sessions } => {
                let response = send_request(
                    global,
                    true,
                    Request::SessionGroupAdd {
                        group,
                        targets: sessions,
                    },
                )
                .await?;
                print_response(response, global.json)
            }
            args::SessionGroupCommand::Remove { group, sessions } => {
                let response = send_request(
                    global,
                    true,
                    Request::SessionGroupRemove {
                        group,
                        targets: sessions,
                    },
                )
                .await?;
                print_response(response, global.json)
            }
            args::SessionGroupCommand::List => {
                let response = send_request(global, true, Request::SessionGroupList).await?;
                print_response(response, global.json)
            }
            args::SessionGroupCommand::Delete { group } => {
                let response =
                    send_request(global, true, Request::SessionGroupDelete { group }).await?;
                print_response(response, global.json)
            }
        },
    }
}

async fn session_new(args: SessionNewArgs, global: &GlobalArgs) -> Result<u8, LugtermError> {
    let response = send_request(
        global,
        true,
        Request::SessionNew {
            name: args.name,
            cwd: args.cwd,
            command: args.command,
        },
    )
    .await?;
    let session_name = match &response {
        ResponseData::SessionCreated { session } => session.name.clone(),
        _ => String::new(),
    };
    if !args.detach && io::stdout().is_terminal() && !global.json {
        return attach::attach(
            global.socket.as_deref(),
            global.config.as_deref(),
            Some(session_name),
        )
        .await;
    }
    print_response(response, global.json)
}

#[derive(Debug, serde::Serialize)]
struct ConnectOutput {
    #[serde(rename = "type")]
    kind: &'static str,
    session: String,
    created: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    info: Option<crate::protocol::SessionInfo>,
}

async fn connect_session(args: ConnectArgs, global: &GlobalArgs) -> Result<u8, LugtermError> {
    let requested = args.session.or_else(|| target_one(global));
    let list = send_request(global, true, Request::SessionList).await?;
    let sessions = match list {
        ResponseData::Sessions { sessions } => sessions,
        _ => Vec::new(),
    };

    let (target_name, created) = if let Some(name) = requested {
        if sessions.iter().any(|session| session.name == name) {
            (name, false)
        } else {
            match send_request(
                global,
                true,
                Request::SessionNew {
                    name: Some(name.clone()),
                    cwd: args.cwd,
                    command: args.command,
                },
            )
            .await
            {
                Ok(ResponseData::SessionCreated { session }) => (session.name, true),
                Ok(_) => {
                    return Err(LugtermError::Failed(
                        "server returned an unexpected session response".to_owned(),
                    ));
                }
                Err(LugtermError::Conflict(_)) => (name, false),
                Err(err) => return Err(err),
            }
        }
    } else if let Some(current) = sessions
        .iter()
        .find(|session| session.active)
        .or_else(|| sessions.last())
    {
        (current.name.clone(), false)
    } else {
        match send_request(
            global,
            true,
            Request::SessionNew {
                name: None,
                cwd: args.cwd,
                command: args.command,
            },
        )
        .await?
        {
            ResponseData::SessionCreated { session } => (session.name, true),
            _ => {
                return Err(LugtermError::Failed(
                    "server returned an unexpected session response".to_owned(),
                ));
            }
        }
    };

    if io::stdout().is_terminal() && !global.json {
        return attach::attach(
            global.socket.as_deref(),
            global.config.as_deref(),
            Some(target_name),
        )
        .await;
    }

    let info = if let Ok(ResponseData::Sessions { sessions }) =
        send_request(global, true, Request::SessionList).await
    {
        sessions
            .into_iter()
            .find(|session| session.name == target_name)
    } else {
        None
    };
    if global.json {
        let payload = ConnectOutput {
            kind: "connect",
            session: target_name,
            created,
            info,
        };
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else if created {
        println!("created session {target_name}");
        println!("attach skipped: stdout is not a terminal");
    } else {
        println!("session {target_name} ready");
        println!("attach skipped: stdout is not a terminal");
    }
    Ok(EXIT_SUCCESS)
}

async fn session_attach(args: SessionAttachArgs, global: &GlobalArgs) -> Result<u8, LugtermError> {
    let target = args.session.or_else(|| target_one(global));
    attach::attach(global.socket.as_deref(), global.config.as_deref(), target).await
}

async fn session_detach(args: SessionDetachArgs, global: &GlobalArgs) -> Result<u8, LugtermError> {
    let target = args.session.or_else(|| target_one(global));
    let response = send_request(global, false, Request::SessionDetach { target }).await?;
    print_response(response, global.json)
}

async fn session_close(args: SessionCloseArgs, global: &GlobalArgs) -> Result<u8, LugtermError> {
    let mut targets = args.sessions;
    if targets.is_empty() && !global.target.is_empty() {
        targets = global.target.clone();
    }
    if !confirm(global, "close session(s)?")? {
        println!("aborted");
        return Ok(EXIT_FAILURE);
    }
    let response = send_request(global, true, Request::SessionClose { targets }).await?;
    print_response(response, global.json)
}

async fn run_window(command: args::WindowCommand, global: &GlobalArgs) -> Result<u8, LugtermError> {
    match command {
        args::WindowCommand::New(args) => {
            let response = send_request(
                global,
                true,
                Request::WindowNew {
                    target: target_one(global),
                    name: args.name,
                    cwd: args.cwd,
                    command: args.command,
                    index: args.index,
                    no_focus: args.no_focus,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::WindowCommand::List => {
            let response = send_request(
                global,
                true,
                Request::WindowList {
                    target: target_one(global),
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::WindowCommand::Select { selection } => {
            let response = send_request(
                global,
                true,
                Request::WindowSelect {
                    session: target_one(global),
                    selection,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::WindowCommand::Rename { name } => {
            let response = send_request(
                global,
                true,
                Request::WindowRename {
                    target: target_one(global),
                    name,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::WindowCommand::Close { windows } => {
            if !confirm(global, "close window(s)?")? {
                println!("aborted");
                return Ok(EXIT_FAILURE);
            }
            let response = send_request(
                global,
                true,
                Request::WindowClose {
                    target: target_one(global),
                    targets: windows,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::WindowCommand::Reorder {
            index,
            before,
            after,
        } => {
            let response = send_request(
                global,
                true,
                Request::WindowReorder {
                    target: target_one(global),
                    index,
                    before,
                    after,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::WindowCommand::Move { to_session, index } => {
            let response = send_request(
                global,
                true,
                Request::WindowMove {
                    target: target_one(global),
                    to_session,
                    index,
                },
            )
            .await?;
            print_response(response, global.json)
        }
    }
}

async fn run_pane(command: args::PaneCommand, global: &GlobalArgs) -> Result<u8, LugtermError> {
    match command {
        args::PaneCommand::Split(args) => pane_split(args, global).await,
        args::PaneCommand::Close { panes } => {
            if !confirm(global, "close pane(s)?")? {
                println!("aborted");
                return Ok(EXIT_FAILURE);
            }
            let response = send_request(
                global,
                true,
                Request::PaneClose {
                    target: target_one(global),
                    targets: panes,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Focus { direction } => {
            let response = send_request(
                global,
                true,
                Request::PaneFocus {
                    target: target_one(global),
                    direction: direction.into(),
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Swap { with } => {
            let response = send_request(
                global,
                true,
                Request::PaneSwap {
                    target: target_one(global),
                    with,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Move {
            to,
            index,
            before,
            after,
        } => {
            let response = send_request(
                global,
                true,
                Request::PaneMove {
                    target: target_one(global),
                    to_window: to,
                    index,
                    before,
                    after,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Zoom { on, off } => {
            let mode = if on {
                Some(true)
            } else if off {
                Some(false)
            } else {
                None
            };
            let response = send_request(
                global,
                true,
                Request::PaneZoom {
                    target: target_one(global),
                    mode,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Resize { grow, shrink, by } => {
            let (is_grow, edge) = if let Some(edge) = grow {
                (true, edge)
            } else if let Some(edge) = shrink {
                (false, edge)
            } else {
                return Err(LugtermError::InvalidInput(
                    "pane resize requires --grow or --shrink".to_owned(),
                ));
            };
            let response = send_request(
                global,
                true,
                Request::PaneResize {
                    target: target_one(global),
                    grow: is_grow,
                    direction: edge.into(),
                    amount: by,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::List { all } => {
            let response = send_request(
                global,
                true,
                Request::PaneList {
                    target: target_one(global),
                    all,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Capture {
            scrollback,
            lines,
            to_buffer,
            to,
        } => {
            let response = send_request(
                global,
                true,
                Request::PaneCapture {
                    target: target_one(global),
                    scrollback,
                    lines,
                },
            )
            .await?;
            let content = match &response {
                ResponseData::Capture { content } => content.clone(),
                _ => String::new(),
            };
            if let Some(buffer) = to_buffer {
                let _ = send_request(
                    global,
                    true,
                    Request::BufferSet {
                        name: buffer,
                        data: content,
                    },
                )
                .await?;
                if global.json {
                    return print_response(response, true);
                }
                println!("captured pane output into buffer");
                return Ok(EXIT_SUCCESS);
            }
            if let Some(path) = to {
                std::fs::write(&path, content)?;
                if global.json {
                    return print_response(response, true);
                }
                println!("captured pane output to {}", path.display());
                return Ok(EXIT_SUCCESS);
            }
            print_response(response, global.json)
        }
        args::PaneCommand::Send {
            text,
            stdin,
            enter,
            keys,
        } => {
            let mut data = Vec::new();
            if let Some(keys) = keys {
                data.extend(parse_keys(&keys)?);
            } else {
                if !text.is_empty() {
                    data.extend_from_slice(text.join(" ").as_bytes());
                }
                if stdin {
                    let mut buffer = String::new();
                    io::stdin().read_to_string(&mut buffer)?;
                    data.extend_from_slice(buffer.as_bytes());
                }
            }
            if enter {
                data.push(b'\r');
            }
            if data.is_empty() {
                return Err(LugtermError::InvalidInput("nothing to send".to_owned()));
            }
            let response = send_request(
                global,
                true,
                Request::PaneSend {
                    target: target_one(global),
                    data,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Hide => {
            let response = send_request(
                global,
                true,
                Request::PaneHide {
                    target: target_one(global),
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Show => {
            let response = send_request(
                global,
                true,
                Request::PaneShow {
                    target: target_one(global),
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::PaneCommand::Mark => {
            let response = send_request(
                global,
                true,
                Request::PaneMark {
                    target: target_one(global),
                },
            )
            .await?;
            print_response(response, global.json)
        }
    }
}

async fn pane_split(args: PaneSplitArgs, global: &GlobalArgs) -> Result<u8, LugtermError> {
    let response = send_request(
        global,
        true,
        Request::PaneSplit {
            target: target_one(global),
            direction: args.direction.into(),
            size: args.size,
            cwd: args.cwd,
            command: args.command,
            no_focus: args.no_focus,
        },
    )
    .await?;
    print_response(response, global.json)
}

async fn run_buffer(command: args::BufferCommand, global: &GlobalArgs) -> Result<u8, LugtermError> {
    match command {
        args::BufferCommand::List => {
            let response = send_request(global, true, Request::BufferList).await?;
            print_response(response, global.json)
        }
        args::BufferCommand::Show { name } => {
            let response = send_request(global, true, Request::BufferShow { name }).await?;
            print_response(response, global.json)
        }
        args::BufferCommand::Set { name, file } => {
            let data = match file.as_deref() {
                None | Some("-") => {
                    let mut buffer = String::new();
                    io::stdin().read_to_string(&mut buffer)?;
                    buffer
                }
                Some(path) => std::fs::read_to_string(path)?,
            };
            let response = send_request(global, true, Request::BufferSet { name, data }).await?;
            print_response(response, global.json)
        }
        args::BufferCommand::Paste { name, enter } => {
            let response = send_request(
                global,
                true,
                Request::BufferPaste {
                    name,
                    target: target_one(global),
                    enter,
                },
            )
            .await?;
            print_response(response, global.json)
        }
        args::BufferCommand::Delete { names } => {
            let response = send_request(global, true, Request::BufferDelete { names }).await?;
            print_response(response, global.json)
        }
    }
}

fn run_config(command: args::ConfigCommand, global: &GlobalArgs) -> Result<u8, LugtermError> {
    match command {
        args::ConfigCommand::Path => {
            let path = config::config_path(global.config.as_deref())?;
            if global.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({"path": path.display().to_string()})
                    )?
                );
            } else {
                println!("{}", path.display());
            }
            Ok(EXIT_SUCCESS)
        }
        args::ConfigCommand::Show { effective: _ } => {
            let (config, _path) = config::load(global.config.as_deref())?;
            if global.json {
                println!("{}", serde_json::to_string_pretty(&config)?);
            } else {
                print!("{}", config::show_config(&config));
            }
            Ok(EXIT_SUCCESS)
        }
        args::ConfigCommand::Get { key } => {
            let (config, _path) = config::load(global.config.as_deref())?;
            let value = config::get_value(&config, &key)?;
            if global.json {
                println!("{}", serde_json::to_string(&value)?);
            } else {
                println!("{value}");
            }
            Ok(EXIT_SUCCESS)
        }
        args::ConfigCommand::Validate { file } => {
            let (config, path) = if let Some(file) = file {
                let config = config::validate_file(&file)?;
                (config, file)
            } else if let Some(override_path) = &global.config {
                let config = config::validate_file(override_path)?;
                (config, override_path.clone())
            } else {
                let path = config::config_path(None)?;
                if path.exists() {
                    let config = config::validate_file(&path)?;
                    (config, path)
                } else {
                    (config::Config::default(), path)
                }
            };
            if global.json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "valid": true,
                        "path": path.display().to_string(),
                        "config": config,
                    }))?
                );
            } else {
                println!("configuration valid: {}", path.display());
            }
            Ok(EXIT_SUCCESS)
        }
    }
}

async fn run_server_command(
    command: args::ServerCommand,
    global: &GlobalArgs,
) -> Result<u8, LugtermError> {
    let socket = resolve_socket_path(global.socket.as_deref())?;
    match command {
        args::ServerCommand::Start => {
            if client::server_is_running(&socket).await {
                let status = client::server_status(&socket).await?;
                return print_response(ResponseData::Status(status), global.json);
            }
            client::spawn_server_detached(&socket, global.config.as_deref())?;
            let status = client::wait_for_server(&socket).await?;
            print_response(ResponseData::Status(status), global.json)
        }
        args::ServerCommand::Run => {
            crate::server::run_server(socket, global.config.clone()).await?;
            Ok(EXIT_SUCCESS)
        }
        args::ServerCommand::Stop => {
            if !client::server_is_running(&socket).await {
                return Err(LugtermError::Unavailable(format!(
                    "server is not running at {}",
                    socket.display()
                )));
            }
            if !confirm(global, "stop the server and terminate all sessions?")? {
                println!("aborted");
                return Ok(EXIT_FAILURE);
            }
            let response = send_request(global, false, Request::ServerStop).await?;
            // Wait for the socket to disappear / server to exit.
            for _ in 0..40 {
                if !client::server_is_running(&socket).await {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            print_response(response, global.json)
        }
        args::ServerCommand::Restart => {
            if client::server_is_running(&socket).await {
                if !confirm(global, "restart the server and terminate all sessions?")? {
                    println!("aborted");
                    return Ok(EXIT_FAILURE);
                }
                let _ = send_request(global, false, Request::ServerStop).await;
                for _ in 0..60 {
                    if !client::server_is_running(&socket).await {
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
            }
            client::spawn_server_detached(&socket, global.config.as_deref())?;
            let status = client::wait_for_server(&socket).await?;
            print_response(ResponseData::Status(status), global.json)
        }
        args::ServerCommand::Reload => {
            let response = send_request(global, false, Request::ReloadConfig).await?;
            print_response(response, global.json)
        }
        args::ServerCommand::Status => server_status_output(global, global.json).await,
    }
}

async fn run_hook(command: args::HookCommand, global: &GlobalArgs) -> Result<u8, LugtermError> {
    match command {
        args::HookCommand::List => {
            let response = send_request(global, true, Request::HookList).await?;
            print_response(response, global.json)
        }
        args::HookCommand::Add { event, run } => {
            let response = send_request(global, true, Request::HookAdd { event, run }).await?;
            print_response(response, global.json)
        }
        args::HookCommand::Remove { id } => {
            let response = send_request(global, true, Request::HookRemove { id }).await?;
            print_response(response, global.json)
        }
        args::HookCommand::Test { event } => {
            let response = send_request(global, true, Request::HookTest { event }).await?;
            print_response(response, global.json)
        }
    }
}

async fn server_status_output(global: &GlobalArgs, json: bool) -> Result<u8, LugtermError> {
    let socket = resolve_socket_path(global.socket.as_deref())?;
    let status = client::server_status(&socket).await?;
    print_response(ResponseData::Status(status), json)
}

fn run_doctor(global: &GlobalArgs, json: bool) -> Result<u8, LugtermError> {
    let options = DoctorOptions {
        socket_override: global.socket.clone(),
        config_override: global.config.clone(),
    };
    let report = DoctorReport::run_with_options(&options);
    let output = if json {
        report.to_json()?
    } else {
        report.render_human()
    };
    print_text(&output)?;
    Ok(if report.has_failures() {
        EXIT_FAILURE
    } else {
        EXIT_SUCCESS
    })
}

fn run_completion(shell: CompletionShell) -> Result<u8, LugtermError> {
    let mut command = Cli::command();
    let mut buffer = Vec::new();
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
        }
    }
    write_stdout_bytes(&buffer)?;
    Ok(EXIT_SUCCESS)
}

fn print_response(response: ResponseData, json: bool) -> Result<u8, LugtermError> {
    if json {
        let mut text = serde_json::to_string_pretty(&response)?;
        text.push('\n');
        print_text(&text)?;
        return Ok(EXIT_SUCCESS);
    }
    let text = render_human(&response);
    if !text.is_empty() {
        print_text(&text)?;
    }
    Ok(EXIT_SUCCESS)
}

fn render_human(response: &ResponseData) -> String {
    match response {
        ResponseData::Ok => String::new(),
        ResponseData::Pong { version } => format!("pong (protocol {version})\n"),
        ResponseData::Status(status) => render_status(status),
        ResponseData::SessionCreated { session } => {
            format!("created session {} ({})\n", session.name, session.id)
        }
        ResponseData::Sessions { sessions } => {
            if sessions.is_empty() {
                return "no sessions\n".to_owned();
            }
            let rows: Vec<Vec<String>> = sessions
                .iter()
                .map(|session| {
                    vec![
                        session.name.clone(),
                        session.id.clone(),
                        session.windows.to_string(),
                        session.attached_clients.to_string(),
                        if session.active { "yes" } else { "no" }.to_owned(),
                        session.group.clone().unwrap_or_default(),
                    ]
                })
                .collect();
            table(
                &["SESSION", "ID", "WINDOWS", "CLIENTS", "ACTIVE", "GROUP"],
                &rows,
            )
        }
        ResponseData::Attached { session, .. } => format!("attached to session {session}\n"),
        ResponseData::Window { window } => format!(
            "window {}:{} {} ({}){}\n",
            window.session,
            window.index,
            window.name,
            window.id,
            if window.active { " [active]" } else { "" }
        ),
        ResponseData::Windows { windows } => {
            if windows.is_empty() {
                return "no windows\n".to_owned();
            }
            let rows: Vec<Vec<String>> = windows
                .iter()
                .map(|window| {
                    vec![
                        window.session.clone(),
                        window.index.to_string(),
                        window.name.clone(),
                        window.id.clone(),
                        window.pane_count.to_string(),
                        if window.active { "yes" } else { "no" }.to_owned(),
                        if window.zoomed { "yes" } else { "no" }.to_owned(),
                    ]
                })
                .collect();
            table(
                &[
                    "SESSION", "INDEX", "NAME", "ID", "PANES", "ACTIVE", "ZOOMED",
                ],
                &rows,
            )
        }
        ResponseData::Pane { pane } => format!(
            "pane {} {}:{} {} {}x{} {}{}{}\n",
            pane.id,
            pane.session,
            pane.window_index,
            pane.title,
            pane.width,
            pane.height,
            if pane.active { "[active] " } else { "" },
            if pane.hidden { "[hidden] " } else { "" },
            if pane.marked { "[marked]" } else { "" }
        ),
        ResponseData::Panes { panes } => {
            if panes.is_empty() {
                return "no panes\n".to_owned();
            }
            let rows: Vec<Vec<String>> = panes
                .iter()
                .map(|pane| {
                    vec![
                        pane.id.clone(),
                        format!("{}:{}.{}", pane.session, pane.window_index, pane.index),
                        pane.window_name.clone(),
                        pane.title.clone(),
                        format!("{}x{}", pane.width, pane.height),
                        pane.pid
                            .map_or_else(|| "-".to_owned(), |pid| pid.to_string()),
                        if pane.active { "yes" } else { "no" }.to_owned(),
                        if pane.hidden { "yes" } else { "no" }.to_owned(),
                        if pane.marked { "yes" } else { "no" }.to_owned(),
                    ]
                })
                .collect();
            table(
                &[
                    "PANE", "TARGET", "WINDOW", "TITLE", "SIZE", "PID", "ACTIVE", "HIDDEN",
                    "MARKED",
                ],
                &rows,
            )
        }
        ResponseData::Capture { content } => content.clone(),
        ResponseData::PaneHistory { history } => {
            let mut out: Vec<&str> = history
                .lines
                .iter()
                .map(|line| line.text.as_str())
                .collect();
            while out.last().is_some_and(|line| line.trim_end().is_empty()) {
                out.pop();
            }
            if out.is_empty() {
                String::new()
            } else {
                let mut text = out.join("\n");
                text.push('\n');
                text
            }
        }
        ResponseData::Buffers { buffers } => {
            if buffers.is_empty() {
                return "no buffers\n".to_owned();
            }
            let rows: Vec<Vec<String>> = buffers
                .iter()
                .map(|buffer| vec![buffer.name.clone(), buffer.size.to_string()])
                .collect();
            table(&["BUFFER", "BYTES"], &rows)
        }
        ResponseData::BufferContent { content, .. } => content.clone(),
        ResponseData::Hooks { hooks } => {
            if hooks.is_empty() {
                return "no hooks\n".to_owned();
            }
            let rows: Vec<Vec<String>> = hooks
                .iter()
                .map(|hook| {
                    vec![
                        hook.id.clone(),
                        hook.event.clone(),
                        hook.source.clone(),
                        hook.run.clone(),
                    ]
                })
                .collect();
            table(&["ID", "EVENT", "SOURCE", "COMMAND"], &rows)
        }
        ResponseData::Hook { hook } => {
            format!("added hook {} for {}\n", hook.id, hook.event)
        }
        ResponseData::HookTest { results } => {
            if results.is_empty() {
                return "no matching hooks\n".to_owned();
            }
            let mut out = String::new();
            for result in results {
                let _ = writeln!(
                    out,
                    "{} exit={} {}{}",
                    result.id,
                    result
                        .exit_code
                        .map_or_else(|| "?".to_owned(), |code| code.to_string()),
                    if result.output.is_empty() { "" } else { ": " },
                    result.output
                );
            }
            out
        }
        ResponseData::Exported { data, .. } => data.clone(),
        ResponseData::Imported { session } => {
            format!("imported session {} ({})\n", session.name, session.id)
        }
        ResponseData::Groups { groups } => {
            if groups.is_empty() {
                return "no groups\n".to_owned();
            }
            let mut out = String::new();
            for group in groups {
                let _ = writeln!(out, "{}: {}", group.name, group.sessions.join(", "));
            }
            out
        }
        ResponseData::Reloaded {
            path,
            leader,
            hooks,
        } => format!("reloaded configuration {path} (leader {leader}, hooks {hooks})\n"),
        ResponseData::Stopping => "server stopping\n".to_owned(),
        ResponseData::ManagerState { sessions } => {
            if sessions.is_empty() {
                return "no sessions\n".to_owned();
            }
            let mut out = String::new();
            for session in sessions {
                let _ = writeln!(
                    out,
                    "session {} ({} windows{}{})",
                    session.name,
                    session.windows.len(),
                    if session.attached_clients > 0 {
                        format!(", {} clients", session.attached_clients)
                    } else {
                        String::new()
                    },
                    if session.active { ", active" } else { "" }
                );
                for window in &session.windows {
                    let _ = writeln!(
                        out,
                        "  window {}:{} ({} panes{})",
                        window.index,
                        window.name,
                        window.panes.len(),
                        if window.active { ", active" } else { "" }
                    );
                    for pane in &window.panes {
                        let _ = writeln!(
                            out,
                            "    pane {} {} {}x{} {}",
                            pane.index,
                            pane.title,
                            pane.width,
                            pane.height,
                            pane.activity.state.label()
                        );
                    }
                }
            }
            out
        }
    }
}

fn render_status(status: &ServerStatus) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "server running");
    let _ = writeln!(out, "pid: {}", status.pid);
    let _ = writeln!(
        out,
        "version: {} (protocol {})",
        status.version, status.protocol
    );
    let _ = writeln!(out, "socket: {}", status.socket);
    let _ = writeln!(out, "config: {}", status.config);
    let _ = writeln!(out, "leader: {}", status.leader);
    let _ = writeln!(out, "sessions: {}", status.sessions);
    let _ = writeln!(out, "clients: {}", status.clients);
    let _ = writeln!(out, "uptime: {}ms", status.uptime_ms);
    out
}

fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|header| header.len()).collect();
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            if index < widths.len() {
                widths[index] = widths[index].max(cell.len());
            }
        }
    }
    let mut out = String::new();
    let header_line: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(index, header)| format!("{header:<width$}", width = widths[index]))
        .collect();
    let _ = writeln!(out, "{}", header_line.join("  ").trim_end());
    for row in rows {
        let line: Vec<String> = row
            .iter()
            .enumerate()
            .map(|(index, cell)| format!("{cell:<width$}", width = widths[index]))
            .collect();
        let _ = writeln!(out, "{}", line.join("  ").trim_end());
    }
    out
}

fn print_text(text: &str) -> Result<(), LugtermError> {
    let mut stdout = io::stdout().lock();
    match stdout
        .write_all(text.as_bytes())
        .and_then(|_| stdout.flush())
    {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn write_stdout_bytes(bytes: &[u8]) -> Result<(), LugtermError> {
    let mut stdout = io::stdout().lock();
    match stdout.write_all(bytes).and_then(|_| stdout.flush()) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn confirm(global: &GlobalArgs, prompt: &str) -> Result<bool, LugtermError> {
    if global.yes {
        return Ok(true);
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Ok(true);
    }
    eprint!("{prompt} [y/N] ");
    io::stderr().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(matches!(
        line.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

fn parse_keys(spec: &str) -> Result<Vec<u8>, LugtermError> {
    let mut out = Vec::new();
    for token in spec.split_whitespace() {
        if let Some(rest) = token
            .strip_prefix("C-")
            .or_else(|| token.strip_prefix("c-"))
        {
            let mut chars = rest.chars();
            let ch = chars
                .next()
                .ok_or_else(|| LugtermError::InvalidInput(format!("invalid key '{token}'")))?;
            if chars.next().is_some() {
                return Err(LugtermError::InvalidInput(format!("invalid key '{token}'")));
            }
            let code = match ch.to_ascii_lowercase() {
                ' ' | '@' => 0,
                'a'..='z' => (ch.to_ascii_lowercase() as u8) & 0x1f,
                '[' => 27,
                '\\' => 28,
                ']' => 29,
                '^' => 30,
                '_' => 31,
                _ => return Err(LugtermError::InvalidInput(format!("invalid key '{token}'"))),
            };
            out.push(code);
            continue;
        }
        if let Some(rest) = token
            .strip_prefix("M-")
            .or_else(|| token.strip_prefix("m-"))
        {
            out.push(0x1b);
            out.extend_from_slice(rest.as_bytes());
            continue;
        }
        match token {
            "Enter" | "Return" | "CR" => out.push(b'\r'),
            "Tab" => out.push(b'\t'),
            "BTab" | "BackTab" => out.extend_from_slice(b"\x1b[Z"),
            "Esc" | "Escape" => out.push(0x1b),
            "BSpace" | "Backspace" => out.push(0x7f),
            "Space" => out.push(b' '),
            "Up" => out.extend_from_slice(b"\x1b[A"),
            "Down" => out.extend_from_slice(b"\x1b[B"),
            "Right" => out.extend_from_slice(b"\x1b[C"),
            "Left" => out.extend_from_slice(b"\x1b[D"),
            "Home" => out.extend_from_slice(b"\x1b[H"),
            "End" => out.extend_from_slice(b"\x1b[F"),
            "PageUp" | "PPage" => out.extend_from_slice(b"\x1b[5~"),
            "PageDown" | "NPage" => out.extend_from_slice(b"\x1b[6~"),
            "Insert" | "IC" => out.extend_from_slice(b"\x1b[2~"),
            "Delete" | "DC" => out.extend_from_slice(b"\x1b[3~"),
            other => {
                if other.chars().count() == 1 {
                    out.extend_from_slice(other.as_bytes());
                } else {
                    return Err(LugtermError::InvalidInput(format!("unknown key '{other}'")));
                }
            }
        }
    }
    Ok(out)
}
