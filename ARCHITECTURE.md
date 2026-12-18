# Lugterm Architecture

Lugterm is a Rust terminal multiplexer with an authoritative in-process
application engine, an asynchronous Unix-socket server, an IPC client/CLI, and
an interactive attach TUI.

## Layering

```text
CLI / attach TUI
      |
IPC client (client.rs)  <--JSON frames-->  server (server.rs)
                                                |
                                         engine (application)
                                                |
                                  domain models / layout / terminal / config
                                                |
                              infrastructure: PTY, process, sockets, hooks
```

- `src/cli/` (presentation) parses arguments with Clap and renders human/JSON
  responses. It contains no runtime business logic; commands call the server
  through `src/client.rs`.
- `src/attach.rs` is the interactive TUI client. It renders snapshots pushed by
  the server and forwards input/resize/prefix actions as IPC requests.
- `src/engine.rs` is the authoritative application engine. It owns sessions,
  windows, panes, layout trees, terminal screens, buffers, groups, and hooks as
  pure state. Mutations return `Effect` values (spawn/write/resize/kill pane,
  run hook) that the server executes.
- `src/layout.rs` is a binary split tree with proportional sizing, geometry
  calculation, focus navigation, and resize/swap operations.
- `src/terminal.rs` is a VT screen model built on the `vte` parser: cursor
  movement, erase/scroll regions, SGR/256/true color, alternate screen,
  scrollback, titles, bracketed-paste and cursor-key modes, status queries.
- `src/config/` resolves XDG paths (`paths.rs`) and parses/validates KDL
  configuration (`mod.rs`).
- `src/server.rs` runs the accept loop, connection tasks, PTY threads, hook
  execution, attach snapshots, and graceful shutdown.
- `src/pty.rs` wraps `portable-pty`: PTY allocation, child process spawning,
  reader/wait threads, resize, and process-group termination.
- `src/protocol.rs` defines the versioned request/response/snapshot DTOs.
- `src/ipc.rs` implements length-prefixed JSON framing (4-byte big-endian
  length + UTF-8 JSON, 16 MiB frame cap).
- `src/client.rs` implements handshake/request handling, error mapping, server
  auto-start, and status queries.
- `src/error.rs` defines typed errors and stable exit codes (`0` success, `1`
  failure, `2` usage, `3` server unavailable, `8` config error).
- `src/diagnostics/doctor.rs` performs read-only environment checks.
- `lugterm-sdk` is the public plugin API boundary (types and versioning; runtime
  planned).

## Runtime model

### Server and IPC

The server binds a Unix domain socket (`$XDG_RUNTIME_DIR/lugterm/lugterm.sock`
or `--socket`/`LUGTERM_SOCKET`) with user-only permissions and refuses duplicate
instances. Connections perform a `Hello`/`Welcome` handshake with protocol
version `1`, then exchange correlated `Request`/`Response` frames and
server-pushed `Update` snapshots or `Closed` notifications.

A server actor loop owns `ServerState` (engine, PTYs, clients) and receives:

- connection accept events,
- client requests/disconnect events from per-connection tasks,
- PTY output/exit events from reader/wait threads,
- a 33 ms tick that flushes coalesced attach snapshots.

Each connection task writes responses and pushed updates through an outbound
channel. PTY reader/wait threads send output/exit events over a dedicated
channel; the server feeds output into the pane terminal model, writes terminal
responses (e.g. cursor position reports) back to the PTY, and broadcasts
updated snapshots to attached clients.

### Sessions, windows, panes

- `Session` holds name/id, ordered windows, active/last window, group, content
  size, and attached client ids.
- `Window` holds id/session/index/name, a `LayoutNode` split tree, active/last
  pane, and optional zoomed pane.
- `Pane` holds id/window/title/cwd/command, hidden/marked flags, process id, and
  a terminal screen in `Engine::terminals`.
- Window/pane indices resolve 1-based in layout order; stable ids use
  `sN`/`$N`, `wN`/`@N`, `pN`/`%N`.

Target resolution supports `SESSION:WINDOW.PANE`, names, 1-based indices,
stable ids, and default session/window/pane contexts from CLI environment
variables (`LUGTERM_SESSION`, `LUGTERM_WINDOW`, `LUGTERM_PANE`) set for
processes spawned inside panes.

Closing the last pane closes its window; closing the last window closes its
session. Pane processes that exit are removed through the same cascade, with
hooks emitted and PTY resources released.

### PTYs and child cleanup

Each pane has a master/slave PTY pair. The child runs the configured shell
(`shell` config / `$SHELL` / `/bin/sh`) with `-lc <command>` for `--cmd`, or an
interactive shell otherwise. The PTY environment sets `TERM=xterm-256color`,
`COLORTERM=truecolor`, and `LUGTERM_*` context variables. Reader and waiter
threads forward output/exit to the server; `pty.rs` tracks the process group and
sends `SIGTERM`/`SIGKILL` to the group plus the child killer on close or server
shutdown.

### Attach TUI

Attached clients send `SessionAttach` with terminal dimensions. The server
tracks each client's attachment and resizes the session to the smallest
attached client's dimensions (rows exclude the client's status bar). Snapshots
contain ANSI-rendered rows, cursor state, window summaries, and the leader key.
The client renders panes and a status bar, handles terminal resize notifications
and prefix actions, forwards raw input bytes (including key sequences, bracketed
paste text, and application-cursor-mode arrows), and restores raw mode/alternate
screen through a RAII guard on exit. Multiple clients receive the same snapshot
stream; detaching keeps sessions and processes running; reattaching resumes the
current screen.

### Configuration and hooks

KDL configuration supports `leader`, `shell`, `scrollback`, and `hooks { event
"<name>" { run "<command>" } }` with strict validation and `file:line:column`
errors. Servers load configuration at start and on `server reload` without
dropping sessions. Runtime hooks added via `hook add` persist in
`<state_dir>/hooks.json`. Hook commands execute asynchronously with bounded
timeout and event/environment context; `hook test` runs them synchronously and
returns output/exit status.

### Persistence and export/import

Live state is owned by the running server; sessions survive client detach and
reconnect but not server stop/restart. `session export` serializes topology
(names, layout tree, pane cwd/command/title/flags, optional scrollback) as
`lugterm-v1` JSON; `session import` reconstructs the session and spawns fresh
processes. Buffers and session groups live for the server session lifetime.

## Plugin runtime decision (planned)

Options considered:

| Option | Assessment |
|---|---|
| Native dynamic library | Rejected: Rust has no stable ABI; crashes and ABI coupling make it unsafe; capabilities cannot be enforced in-process. |
| WASM runtime | Not now: large runtime/host surface with no concrete requirement yet. |
| Out-of-process sidecar over stdio JSON-RPC | **Chosen for the planned plugin phase**: crash/memory isolation, no unstable ABI, enforceable host capability checks, deadlines, process-group cleanup. |

`lugterm-sdk` stays small and synchronous; plugins will never sit on the
terminal byte/keystroke path.

## Dependencies

| Crate | Purpose |
|---|---|
| `clap` (+ derive), `clap_complete`, `clap_complete_nushell` | CLI parsing, nested help, aliases, shell completions |
| `tokio` | Async runtime, Unix socket server/client, channels, timers, signals, hook processes |
| `portable-pty` | Cross-platform PTY allocation, child spawning, resize |
| `vte` | Escape-sequence parser for the terminal screen model |
| `unicode-width` | Unicode cell width calculation |
| `crossterm` | Raw mode, alternate screen, input events, terminal size for attach client |
| `kdl` | KDL configuration parsing |
| `serde`, `serde_json` | IPC protocol, JSON output, export format |
| `thiserror` | Structured error definitions |
| `tracing`, `tracing-subscriber` | Structured logging to stderr |
| `nix` (signal feature) | Safe process-group signalling for PTY cleanup |
| `lugterm-sdk` (path) | Stable identifiers and plugin API foundation |

## Key decisions and assumptions

- Clap definitions in `src/cli/args.rs` are the sole CLI metadata source; custom
  help/registry/man commands from the previous phase were removed.
- Planned status is not a separate command registry: all listed commands are
  operational. Unsupported roadmap features are documented rather than exposed
  as fake command handlers.
- `--json` prints structured response DTOs; JSON errors go to stderr with stable
  codes. Human-only outputs (`completion`) reject `--json` implicitly by not
  mixing machine output (completion is a raw script on stdout).
- Session/window/pane operations go through one application engine shared by
  CLI and attach actions; IPC transports commands/results and contains no
  domain logic.
- Terminal scrollback is bounded by configuration; terminal resize preserves
  content by cropping/padding rows/columns (no reflow).
- Server start auto-spawns `lugterm server run` detached with stdout/stderr
  redirected to `<state_dir>/server.log`. `server stop` kills process groups and
  removes the socket.
- Persistence across server restarts is deliberately not automatic; live PTYs
  cannot be resumed across processes, and `export`/`import` provides explicit
  topology transfer. Automatic resurrection remains roadmapped.

## Platform scope

Linux is the primary validated platform (native PTY tests use Unix PTYs and
tmux comparison tests require Unix). Unix-socket IPC and PTY code build and run
on macOS. Non-Unix builds currently compile with local CLI/config/doctor commands
and return a clear `unavailable` error for runtime/server/attach operations;
Windows named-pipe IPC and ConPTY support remain planned for Phase 8.
