# Runtime internals

`lugterm-runtime` contains the OS-facing infrastructure: PTY/process handling,
IPC framing, the Unix-socket server, and the IPC client. On non-Unix targets it
exposes bounded stubs instead of a partial server.

## Socket and paths

- Resolution: `lugterm_config::paths::LugtermPaths`; `resolve_socket_path` uses
  `LUGTERM_SOCKET` or `--socket` override, otherwise
  `<runtime_dir>/lugterm.sock` where `runtime_dir` is `$XDG_RUNTIME_DIR/lugterm`
  (falling back to the state directory).
- Server startup creates parent directories; when the parent is the runtime
  directory (or ends with `lugterm`) it attempts `0700` permissions. The socket
  itself is set to `0600` on Unix.
- Before binding, if the socket exists, the server attempts a Unix connect. A
  successful connect means another server is live and startup fails with
  `Unavailable("server is already running at ...")`; otherwise the stale socket
  file is removed and binding proceeds.
- Server log: `<state_dir>/server.log` when auto-started detached.

## Handshake and framing

`ipc.rs` writes/reads **4-byte big-endian length + UTF-8 JSON** frames with a
16 MiB cap (`MAX_FRAME_SIZE`). Zero/oversized lengths are rejected.

Connection lifecycle (`server.rs::connection_loop`):

1. Wait up to 5 seconds for `ClientMessage::Hello { version }`.
2. Require exact `PROTOCOL_VERSION` (`1`); mismatch or unexpected message sends
   `ServerMessage::Reject { reason }` and closes.
3. Reply `ServerMessage::Welcome { version }`.
4. Read `ClientMessage::Request { id, request }`, dispatch via the actor channel
   and wait for `RpcResult`, write `ServerMessage::Response { id, result }`.
5. Requests on one connection are processed serially; each connection task also
   forwards server-pushed messages from its outbound `mpsc` channel to the
   writer.
6. Inbound framing runs on a dedicated reader task feeding a channel because
   `ipc::read_frame` is not cancellation-safe; selecting it directly against
   outbound snapshot pushes could cancel a partially-read request frame and
   desynchronize the connection under rapid input with concurrent snapshots.
7. `ServerMessage::Closed` ends the connection.

## Server actor loop

`run_server` creates `Engine`, PTY event channel, server event channel, and
`ServerState`, then enters a Tokio `select!` loop:

- `listener.accept()` spawns a `connection_loop` task with a new connection id.
- `ServerEvent::Connect` registers a client handle/outbound sender.
- `ServerEvent::Request` handles a request and sends the reply on a oneshot.
- `ServerEvent::Disconnect` removes the client and detaches its session
  attachment.
- `PtyEvent::Output` feeds bytes into the pane terminal (writing any terminal
  response bytes back to the PTY), marks the session dirty, and updates activity.
- `PtyEvent::Exited` calls `Engine::pane_exited`, executes cascade effects
  (killing panes/closing windows/sessions), and marks sessions dirty.
- A 33 ms interval (`SNAPSHOT_INTERVAL_MS`) flushes coalesced snapshot updates
  for dirty sessions to attached clients.
- `tokio::signal::ctrl_c()` initiates shutdown.
- On shutdown, the server sets `shutdown`, responds to a stopping request and
  pushes `Closed` before sleeping 50 ms for flush, kills all sessions/PTYs,
  removes the socket, and logs stop.

`ServerState` owns `Engine`, `HashMap<PaneId, PtyHandle>`, client handles
(including attachment session/cols/rows), dirty session set, socket/config
paths, start time, and shutdown flag. `resolve_socket_path` and shared
config/reload helpers live in the same crate.

## PTY and process management

`pty.rs` wraps `portable-pty`:

- `spawn_pane` opens a PTY, builds a command for the configured shell
  (`-lc <command>` when a command is provided; interactive shell otherwise),
  sets `TERM=xterm-256color`, `COLORTERM=truecolor`, and caller-provided
  `LUGTERM_*` context variables, sets cwd, and spawns.
- Reader and waiter threads send `PtyEvent::Output`/`Exited` over an unbounded
  Tokio channel.
- On Unix, the master process-group leader (or child pid) is recorded and
  `kill()` sends `SIGTERM` to the process group, calls the child killer, then
  sends `SIGKILL` to the process group. Resize forwards to the PTY master.
- `PtyHandle::write` locks the writer mutex and ignores write errors.

## Effects and hooks

`ServerState::execute_effects` handles `SpawnPane`, `KillPane`, `WritePane`,
`ResizePane`, and `RunHook`:

- Spawn failures log a warning and trigger `pane_exited` cascade cleanup.
- Kill removes the handle, kills the process group, and clears the stored pid.
- Hooks run through the configured shell asynchronously (`tokio::spawn`) with
  null stdio and a 15-second timeout; timeouts kill the child. `hook test`
  executes synchronously through a dedicated request path (10-second timeout) to
  return exit status and captured output.
- Hook ids are deterministic for config hooks (`config-N`) and runtime hooks
  (`hook-N` persisted in `<state_dir>/hooks.json`).

## Client and auto-start

`client.rs`:

- `ConnectionOptions` resolves socket/config/auto_start.
- `connect` attempts handshake; on `RuntimeError::Io` with `auto_start`, calls
  `spawn_server_detached` and polls every 50 ms until a 5-second deadline.
- `spawn_server_detached` spawns the current executable with `--socket`,
  optional `--config`, and `server run`; redirects stdout/stderr to
  `<state_dir>/server.log`; stdin null; on Unix calls `process_group(0)` so the
  detached server does not receive SIGHUP when the spawning terminal closes.
- `send_request` sends one request (id 1), waits up to 15 seconds for its
  response, ignores unrelated update/welcome frames, and maps `RpcError` into
  `RuntimeError`.
- `server_status` never auto-starts; `server_is_running` checks status;
  `wait_for_server` polls status up to its deadline after start/restart.

## Attach client lifecycle (runtime side)

- Attach starts the server if needed, connects, performs handshake, sends
  `SessionAttach { target, cols, rows, label }` and reads the initial snapshot.
- Attached clients advertise terminal dimensions; the server computes session
  content dimensions from the smallest attached client and subtracts one row
  when the client reports status bar visibility. Resizes send updated attach
  dimensions; session content resizes and PTYs receive new content rects.
- Multiple clients can attach; detaching removes the client but leaves the
  session and processes running. Reattaching sends a fresh snapshot.
- A dedicated reader task feeds frames into an unbounded channel so UI/timer
  branches in the attach `select!` cannot cancel a partially-read frame.

## Non-Unix behavior

`lugterm-runtime` compiles on Windows with `pty.rs` (portable-pty) but exposes
`server`/`client` stubs that return `RuntimeError::Unavailable("server runtime
is only supported on Unix in this build")`. `resolve_socket_path` remains
available for CLI validation. The app's `attach` module has an equivalent stub.
Named-pipe IPC and ConPTY are planned.

## Runtime errors and exit mapping

`RuntimeError` variants: `Io`, `InvalidInput`, `Failed`, `Config`, `NotFound`,
`Conflict`, `Unavailable`, `Remote { code, message, hint }`, `Serialization`.
`ConfigError` converts into `RuntimeError` preserving config vs input errors.
The app maps runtime errors to `LugtermError` and stable exit codes.
