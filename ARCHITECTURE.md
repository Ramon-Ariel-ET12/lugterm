# Lugterm Architecture

This document describes the implemented Phase 0 structure and the target
architecture for later phases. Anything marked **planned** is not implemented
yet.

## Principles

1. The background server owns authoritative runtime state.
2. The CLI and TUI are clients sharing one application command layer; neither
   owns business logic.
3. IPC transports commands and events without implementing business logic.
4. The domain layer does not depend on the CLI, TUI, IPC, or persistence.
5. PTY processes have explicit lifecycle ownership.
6. Terminal emulation is separated from terminal rendering.
7. No global mutable state; asynchronous boundaries are explicit and
   message-passing is preferred.
8. The plugin boundary is independent of internal implementation details.
9. Persistence is not the source of truth for live runtime state.
10. Workspace layout: application in one package (`lugterm`) plus the required
    `lugterm-sdk` crate. Internal modules are preferred over extra crates.

## Current structure (Phase 0)

```text
lugterm/
├── Cargo.toml              workspace + application package
├── src/
│   ├── main.rs             CLI entry point, exit-code and error rendering
│   ├── lib.rs              module declarations and version
│   ├── error.rs            LugtermError, stable error codes, exit codes
│   ├── logging.rs          tracing initialization to stderr
│   ├── domain/
│   │   └── mod.rs          re-exports stable identifiers from lugterm-sdk
│   ├── config/
│   │   ├── mod.rs
│   │   └── paths.rs        XDG + LUGTERM_* path resolution
│   ├── diagnostics/
│   │   ├── mod.rs
│   │   └── doctor.rs       environment checks, human/JSON reports
│   └── cli/
│       ├── mod.rs          dispatch, doctor/commands/help/man/completion
│       ├── args.rs         canonical clap command tree, aliases, validation
│       ├── help.rs         help rendering, discovery, scanning, suggestions
│       └── output.rs       output formats, color policy, safe stdout writes
├── lugterm-sdk/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── version.rs      API_VERSION and compatibility rules
│       ├── ids.rs          SessionId, WindowId, PaneId
│       ├── capability.rs   Capability declarations
│       ├── metadata.rs     PluginMetadata validation
│       └── error.rs        SdkError
├── tests/
│   └── cli.rs              end-to-end CLI tests with isolated environments
├── docs/
└── .github/workflows/ci.yml
```

Dependency direction today:

```text
main -> cli -> diagnostics -> config
                    |
                    +-> lugterm-sdk (identifiers, API version)
error <- main, cli, logging, config
```

The CLI is intentionally a thin presentation layer. `src/cli/args.rs` is the
single source of truth for the command grammar, aliases, global options, and
subcommands. `help.rs` derives help, `help --all`, `commands`, suggestions, and
path resolution from that same Clap definition; completions and man pages are
generated from it as well.

Operational commands in this build: `doctor` (environment checks),
`completion` (shell scripts), `commands` (catalog in human/JSON/JSONL), `help`
(root/command help and full reference), and `man` (roff output). The session,
window, pane, buffer, config, server, hook, and status command groups plus the
quick shortcuts are registered as the stable planned CLI contract; they parse
and validate arguments, help marks them `Status: planned`, and invoking them
returns a structured `not_implemented` error (exit code 9) until the
corresponding runtime phases land. No planned command reports success or
mutates state.

## Target module layout (planned)

```text
src/
├── main.rs        dispatch: server | CLI | TUI | hidden internal modes
├── domain/        ids, session/window/pane/layout/buffer state, commands, events
├── terminal/      VT parser callbacks -> screen grid, cells, scrollback, modes
├── layout/        split tree, sizing, focus, directional navigation
├── config/        KDL parsing, merging, validation with file/line diagnostics
├── application/   command execution, effect planning, hooks orchestration
├── infrastructure/
│   ├── ipc/       framing and transport (Unix socket; Windows pipe later)
│   ├── pty/       PTY spawn, pumps, resize, signal, process-group cleanup
│   ├── process/   child supervision and reaping
│   ├── terminal/  terminal adapter glue
│   └── persistence/ atomic snapshots, export/import
├── presentation/
│   ├── cli/       parsing, formatting, exit codes
│   └── tui/       ratatui rendering, crossterm input, view state
├── protocol/      versioned DTOs, errors, event topics
├── client/        typed request/subscription client shared by CLI and TUI
├── automation/    hooks, filters, monitoring
├── plugin/        sidecar supervisor, capability checks, SDK adapter
└── diagnostics/   doctor, tracing, state/config inspection, metrics
```

Dependency rules for the target layout:

```text
main -> cli | tui | server
cli, tui -> client -> protocol + ipc
server -> application, ipc, protocol, pty, persistence, automation, plugin
application -> domain, config, layout, terminal (pure models)
plugin -> lugterm-sdk
```

CLI, TUI, and the client never import domain internals, PTY, or terminal
emulation directly. Protocol DTOs stay separate from domain types; the server
maps between them.

## Concurrency and ownership model (planned)

- **`Engine` (application):** synchronous and I/O-free. It owns all
  authoritative state and exposes `handle(input) -> Transition { events,
  effects }`. Inputs are validated, state is mutated, and effects such as
  `SpawnPty`, `WritePty`, `KillPty`, `RunHook`, or `CallPlugin` are returned.
- **Server actor:** one Tokio task owns the `Engine` and processes inputs from
  connections, PTY workers, hooks, plugins, and timers. State is never shared
  behind locks.
- **PTY workers:** each pane uses blocking worker threads (matching
  `portable-pty`'s blocking API): a reader batching output, a writer serializing
  input/resize/control, and a waiter reaping child exit. Channels are bounded;
  a slow consumer backpressures the reader instead of dropping bytes.
- **Connections:** one task per accepted IPC connection, multiplexing requests,
  responses, and subscribed events. Requests carry reply destinations into the
  actor rather than awaiting execution inline.
- **Event bus:** a fan-out task with per-subscription bounded queues and
  monotonic sequence numbers. Slow subscribers are marked stale and must fetch
  a fresh snapshot or disconnect.
- **Clients:** CLI is one-shot; the TUI keeps only view state and sends input
  and resize commands to the server. Neither mutates domain state directly.
- **Shutdown:** stop accepting, stop the actor, emit shutdown, terminate PTY
  process groups and plugin children, wait a bounded grace period, then kill
  and reap survivors. Detaching a client never stops the server.

## IPC protocol (planned)

- One server per user under `$XDG_RUNTIME_DIR/lugterm/` with restrictive
  directory permissions and an advisory lock preventing duplicate servers.
  Stale sockets are removed only while holding the lock.
- Transport-agnostic framing over `AsyncRead + AsyncWrite`: 4-byte big-endian
  length prefix (bounded, e.g. 1 MiB) followed by UTF-8 JSON. Only `ipc` knows
  the framing.
- Handshake: first frame `Hello { protocol_major, protocol_minor, role,
  capabilities }`, answered by `Welcome` or `Reject` within a timeout. A major
  mismatch closes the connection with a clear error; minor versions are
  additive.
- Requests carry a per-connection `id` and a command. Responses echo the `id`
  with a result or a structured error (`code`, `message`, `retryable`).
- Subscriptions carry an initial snapshot and the next event sequence
  atomically; gaps force a client resync. Requests are at-most-once with no
  replay after reconnect.
- Permission boundary: on Unix, peer credentials (`SO_PEERCRED` via Tokio's
  Unix peer credentials) must match the server UID; directory permissions alone
  are not sufficient. Same-UID clients are trusted for local control in early
  phases. Limits cap connections, in-flight requests, subscriptions, and frame
  sizes.
- Windows transport: same protocol over a current-user named pipe, implemented
  in a later phase. The protocol and server code remain unchanged.

## Plugin runtime decision (planned)

Options considered:

| Option | Assessment |
|---|---|
| Native dynamic library (`dlopen`) | Rejected. Rust has no stable ABI; compiler and ownership coupling is unsafe, a plugin panic can take down the server, and capabilities cannot be enforced in-process. |
| WASM runtime | Not now. Strong isolation but a large runtime and host surface; no concrete requirement justifies it yet. The SDK contract can later target a WASM host without changing plugin-facing logic. |
| Out-of-process sidecar over stdio | **Chosen.** Crash/memory isolation, no unstable ABI, cross-platform, enforceable capability checks, deadlines, and process-group cleanup. Cost is serialization and call latency, so plugins stay on the control plane and never on the terminal byte path. |

`lugterm-sdk` stays small and synchronous (std + `serde`), exposing a `Plugin`
trait, a capability-scoped host handle, stable wire DTOs, and stdio transport.
Host configuration declares plugin executable, arguments, environment, and
granted capabilities. The host spawns plugins, performs an API/capability
handshake, supervises crashes with backoff and a crash-loop cutoff, and shuts
them down with a deadline then process-group kill. API-level permissions are
not OS sandboxing; an optional sandbox launcher can be added later.

## Dependency decisions

Implemented in Phase 0:

| Crate | Purpose | Rationale |
|---|---|---|
| `clap` (derive, env) | CLI parsing, help, subcommands | The CLI is a core product feature; clap provides consistent parsing, validation, and help with minimal code. |
| `clap_complete`, `clap_complete_nushell` | Completions for four required shells | Directly satisfies completion requirements for Bash, Zsh, Fish, and Nushell; aliases are included for all four (Nushell alias externs are generated from the same command catalog). |
| `clap_mangen` | Man page generation | Generates roff man pages directly from the canonical Clap definition, avoiding a second command reference. |
| `serde`, `serde_json` | Structured JSON output | Standard, well-maintained serialization for diagnostics and future IPC/SDK DTOs. |
| `thiserror` | Structured error types | Ergonomic error definitions without hand-written boilerplate. |
| `tracing`, `tracing-subscriber` | Structured logging | Required diagnostics foundation; explicit env filter and stderr writer. |
| `lugterm-sdk` (path) | Public identifiers and API version | Establishes the intentional SDK crate boundary. |

Deferred until their phases need them (candidates, not commitments):

| Area | Candidate | Phase |
|---|---|---|
| Async runtime, sockets, tasks, signals | `tokio` (narrow features) | 1 |
| PTY allocation and ConPTY | `portable-pty` | 1 |
| VT escape state machine | `vte` | 1 |
| Unicode width/graphemes | `unicode-width`, `unicode-segmentation` | 1 |
| KDL configuration/layouts | `kdl` | 4 |
| TUI rendering and input | `ratatui`, `crossterm` | 3 |
| Unix process groups/credentials | `libc` (confined `unsafe`) | 1 |

No async runtime, TUI, terminal, or config dependencies are added before the
corresponding phase. The workspace forbids `unsafe`; any future exception must
be confined to a platform adapter and documented.

## Key decisions and assumptions

- **SDK identifiers.** `SessionId`, `WindowId`, and `PaneId` live in
  `lugterm-sdk` because they are part of the public plugin contract and must
  stay stable; the application domain re-exports them rather than duplicating
  identifier types. Internal domain structures remain private to the app.
- **Path resolution.** Paths follow XDG conventions on all platforms, with
  explicit `LUGTERM_CONFIG_DIR`, `LUGTERM_DATA_DIR`, `LUGTERM_CACHE_DIR`,
  `LUGTERM_STATE_DIR`, `LUGTERM_RUNTIME_DIR`, and `LUGTERM_SOCKET` overrides.
  Resolution takes an injected lookup function for deterministic tests and no
  global mutable state.
- **Exit codes (current).** `0` success, `1` command/diagnostic failure, `2`
  usage error, `9` registered command whose runtime is not implemented.
  Additional codes (`3` unavailable, etc.) are reserved in `error.rs` and the
  full contract is specified in `docs/cli.md`.
- **JSON errors.** In JSON mode (`--json` or `-o json|jsonl`), structured
  errors are written to stderr so stdout remains reserved for successful
  command output. Human-only commands (`help`, `man`, `completion`) reject
  machine output with a usage error.
- **CLI metadata single source.** Clap's command tree defines commands,
  aliases, options, defaults, possible values, and summaries. Root help and
  `help --all` are rendered from it; implemented status is an explicit small
  set (`IMPLEMENTED_PATHS`) so planned commands cannot be advertised as
  operational. Quick commands are separate top-level Clap commands sharing the
  same argument structs and canonical operation path.
- **Global flags.** Global options are Clap `global = true` arguments and work
  before or after subcommands. Short flags are assigned uniquely: `-t` target,
  `-o` output, `-q` quiet, `-v` verbose, `-y` yes, `-f` force, `-h` help, `-V`
  version; domain shorts are limited to `-d` detach, `-D` direction, and `-s`
  size. Split direction is never overloaded onto `-h`/`-v`; directional values
  use explicit words (`right`, `down`, `left`, `up`). `--` ends option parsing.
- **Suggestions.** Deterministic Levenshtein/prefix matching over canonical
  command paths, quick aliases, and option names; ambiguous prefixes are never
  auto-executed and suggestions never execute anything.
- **Persistence vs live state.** The server owns live PTYs and state; snapshots
  are durability records restored explicitly. Resurrection restores topology,
  layout, working directory, environment allowlist, and scrollback, and spawns
  fresh shells with a visible notice; it never claims process continuity.
- **Multi-client sizing.** The smallest attached client wins by default, with a
  documented per-client override.
- **Auto-size vs manual resize.** Manual resize pins a pane's size until
  explicitly cleared; auto-size applies to unpinned panes.
- **Which-key and command palette.** Both are views over the same command and
  keybinding registries; there is no separate configuration for each.
- **Sync input** applies to explicit pane/tab groups, never implicitly across
  sessions.
- **Hooks** are asynchronous by default; synchronous hooks are opt-in with a
  bounded timeout and explicit environment allowlist.

## Platform scope

Linux is the primary development and CI platform. macOS is supported through
the same Unix transport with path defaults; Windows compilation and CLI tests
run in CI, while Windows named-pipe IPC and ConPTY support are implemented in
Phase 8 behind the transport abstraction. Compatibility with other multiplexers
is never claimed unless implemented and tested.
