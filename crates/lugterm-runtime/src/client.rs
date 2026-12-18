//! Async IPC client and server auto-start helpers.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lugterm_config::{self as config, paths::LugtermPaths};
use lugterm_protocol::{
    ClientMessage, PROTOCOL_VERSION, Request, ResponseData, RpcError, RpcResult, ServerMessage,
    ServerStatus,
};
use tokio::net::UnixStream;
use tokio::time::{sleep, timeout};

use crate::RuntimeError;
use crate::ipc;
use crate::server::resolve_socket_path;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const START_TIMEOUT: Duration = Duration::from_secs(5);

/// Connection configuration for client requests.
#[derive(Debug, Clone)]
pub struct ConnectionOptions {
    /// Socket path.
    pub socket: PathBuf,
    /// Configuration override passed to an auto-started server.
    pub config: Option<PathBuf>,
    /// Automatically start a background server if none is running.
    pub auto_start: bool,
}

impl ConnectionOptions {
    /// Builds connection options from CLI globals.
    pub fn new(
        socket: Option<&Path>,
        config: Option<&Path>,
        auto_start: bool,
    ) -> Result<Self, RuntimeError> {
        Ok(Self {
            socket: resolve_socket_path(socket)?,
            config: config.map(Path::to_path_buf),
            auto_start,
        })
    }
}

/// Maps an IPC error payload into a typed runtime error.
pub fn map_rpc_error(err: RpcError) -> RuntimeError {
    match err.code.as_str() {
        "not_found" => RuntimeError::NotFound(err.message),
        "conflict" => RuntimeError::Conflict(err.message),
        "invalid_input" => RuntimeError::InvalidInput(err.message),
        "config_error" => RuntimeError::Config(err.message),
        "unavailable" => RuntimeError::Unavailable(err.message),
        _ => RuntimeError::Remote {
            code: err.code,
            message: err.message,
            hint: err.hint,
        },
    }
}

async fn connect_and_handshake(socket: &Path) -> Result<UnixStream, RuntimeError> {
    let mut stream = UnixStream::connect(socket).await?;
    ipc::write_frame(
        &mut stream,
        &ClientMessage::Hello {
            version: PROTOCOL_VERSION,
        },
    )
    .await?;
    let response = timeout(
        HANDSHAKE_TIMEOUT,
        ipc::read_frame::<_, ServerMessage>(&mut stream),
    )
    .await
    .map_err(|_| RuntimeError::Unavailable("server handshake timed out".to_owned()))??;
    match response {
        Some(ServerMessage::Welcome { .. }) => Ok(stream),
        Some(ServerMessage::Reject { reason }) => Err(RuntimeError::Unavailable(reason)),
        Some(_) => Err(RuntimeError::Unavailable(
            "unexpected server handshake response".to_owned(),
        )),
        None => Err(RuntimeError::Unavailable(
            "server closed connection during handshake".to_owned(),
        )),
    }
}

/// Connects to the server, optionally auto-starting it in the background.
pub async fn connect(options: &ConnectionOptions) -> Result<UnixStream, RuntimeError> {
    match connect_and_handshake(&options.socket).await {
        Ok(stream) => Ok(stream),
        Err(RuntimeError::Io(_)) if options.auto_start => {
            spawn_server_detached(&options.socket, options.config.as_deref())?;
            let deadline = Instant::now() + START_TIMEOUT;
            loop {
                match connect_and_handshake(&options.socket).await {
                    Ok(stream) => return Ok(stream),
                    Err(err) => {
                        if Instant::now() >= deadline {
                            return Err(RuntimeError::Unavailable(format!(
                                "server did not start at {}: {err}",
                                options.socket.display()
                            )));
                        }
                        sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        }
        Err(err) => Err(err),
    }
}

/// Sends one request and returns its typed response.
pub async fn send_request(
    options: &ConnectionOptions,
    request: Request,
) -> Result<ResponseData, RuntimeError> {
    let mut stream = connect(options).await?;
    ipc::write_frame(&mut stream, &ClientMessage::Request { id: 1, request }).await?;
    loop {
        let response = timeout(
            REQUEST_TIMEOUT,
            ipc::read_frame::<_, ServerMessage>(&mut stream),
        )
        .await
        .map_err(|_| RuntimeError::Unavailable("request timed out".to_owned()))??;
        match response {
            Some(ServerMessage::Response { id: 1, result }) => match result {
                RpcResult::Ok(data) => return Ok(data),
                RpcResult::Error(err) => return Err(map_rpc_error(err)),
            },
            Some(ServerMessage::Response { .. }) => continue,
            Some(ServerMessage::Closed { reason }) => {
                return Err(RuntimeError::Unavailable(reason));
            }
            Some(ServerMessage::Update { .. }) => continue,
            Some(ServerMessage::Welcome { .. }) | Some(ServerMessage::Reject { .. }) => continue,
            None => {
                return Err(RuntimeError::Unavailable(
                    "server closed the connection".to_owned(),
                ));
            }
        }
    }
}

/// Queries server status without auto-starting a server.
pub async fn server_status(socket: &Path) -> Result<ServerStatus, RuntimeError> {
    let options = ConnectionOptions {
        socket: socket.to_path_buf(),
        config: None,
        auto_start: false,
    };
    match send_request(&options, Request::Status).await {
        Ok(ResponseData::Status(status)) => Ok(status),
        Ok(_) => Err(RuntimeError::Failed(
            "server returned an unexpected status response".to_owned(),
        )),
        Err(RuntimeError::Io(err)) => Err(RuntimeError::Unavailable(format!(
            "server is not running at {} ({err})",
            socket.display()
        ))),
        Err(err) => Err(err),
    }
}

/// Checks whether a server answers on the socket.
pub async fn server_is_running(socket: &Path) -> bool {
    server_status(socket).await.is_ok()
}

/// Spawns a detached server process.
pub fn spawn_server_detached(
    socket: &Path,
    config_override: Option<&Path>,
) -> Result<(), RuntimeError> {
    let exe = std::env::current_exe()?;
    let paths = LugtermPaths::resolve().map_err(|err| RuntimeError::Config(err.to_string()))?;
    let _ = std::fs::create_dir_all(paths.state_dir());
    let log_path = paths.state_dir().join("server.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    let mut command = std::process::Command::new(exe);
    command.arg("--socket").arg(socket);
    if let Some(config) = config_override {
        command.arg("--config").arg(config);
    }
    command.arg("server").arg("run");
    command.stdin(std::process::Stdio::null());
    match log {
        Some(log) => {
            let err_log = log.try_clone().ok();
            command.stdout(log);
            if let Some(err_log) = err_log {
                command.stderr(err_log);
            } else {
                command.stderr(std::process::Stdio::null());
            }
        }
        None => {
            command.stdout(std::process::Stdio::null());
            command.stderr(std::process::Stdio::null());
        }
    }
    // Run the background server in its own process group so a controlling
    // terminal closing when the auto-starting CLI exits does not deliver SIGHUP
    // to the server.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command.spawn().map_err(|err| {
        RuntimeError::Unavailable(format!("could not start server process: {err}"))
    })?;
    Ok(())
}

/// Waits until a freshly started server answers, returning its status.
pub async fn wait_for_server(socket: &Path) -> Result<ServerStatus, RuntimeError> {
    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        match server_status(socket).await {
            Ok(status) => return Ok(status),
            Err(err) => {
                if Instant::now() >= deadline {
                    return Err(RuntimeError::Unavailable(format!(
                        "server did not become ready: {err}"
                    )));
                }
                sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

/// Reads and validates a configuration file for local config commands.
pub fn load_config_value(path: Option<&Path>) -> Result<(config::Config, PathBuf), RuntimeError> {
    Ok(config::load(path)?)
}
