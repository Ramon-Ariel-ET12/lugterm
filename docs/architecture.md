# Architecture

Lugterm separates presentation, application state, infrastructure, and pure
domain models across workspace crates. The goal is a single authoritative state
machine behind every interface, with no duplicated business logic.

## Layers and boundaries

| Layer | Crates | Responsibility |
|---|---|---|
| Domain/model | `lugterm-terminal`, `lugterm-layout`, `lugterm-config`, `lugterm-sdk` | Pure algorithms, configuration schema, terminal state, identifiers |
| Application state | `lugterm-engine`, `lugterm-protocol` | Authoritative workspace state and side-effect descriptions; serializable protocol DTOs |
| Infrastructure | `lugterm-runtime` | PTY/process execution, IPC framing, Unix server, client transport/auto-start |
| Presentation | `lugterm-tui` | Pure UI state machines, rendering, themes, keymap, Manager, workspace modes |
| Application composition | `apps/lugterm` | CLI parsing/dispatch, attach event loop, diagnostics, user-facing errors |

The engine is deliberately free of OS side effects. Mutating methods return
`(ResponseData, Vec<Effect>)`; the server executes effects. The TUI is also pure:
it receives snapshots and key events and produces render frames and actions that
the attach loop maps to IPC requests.

## End-to-end data flow

```text
 user / script
   │
   ├── CLI command (apps/lugterm/src/cli)
   │       └── Request ──> lugterm-runtime::client ──> Unix socket
   │
   └── Attach TUI (apps/lugterm/src/attach + lugterm-tui)
           ├── key/paste ──> ClientInput or workspace/manager action Request
           └── snapshots <── server Updates

 server (lugterm-runtime::server actor loop)
   ├── deserializes Request
   ├── calls Engine method
   │       └── -> (ResponseData, Vec<Effect>)
   ├── executes Effects: spawn/write/resize/kill PTY, run hook
   ├── feeds PTY output into Engine terminals, writes terminal responses back
   ├── marks sessions dirty; 33 ms tick sends coalesced Snapshot Updates
   └── sends RpcResult::Ok/Error to the requesting connection
```

### Source of truth

- `Engine` owns sessions, windows, panes, layout trees, terminal screens,
  buffers, groups, hooks, and target resolution.
- The server owns live `PtyHandle`s, client connections/attachments, dirty
  session set, config path/override, and shutdown state.
- Attached clients hold a copy of the latest `Snapshot` plus local modal UI
  state. Local state never overrides server state: selection/actions resolve to
  shared IPC requests and re-sync from authoritative updates.
- CLI commands hold no state between invocations.

### Snapshots and rendering

`Engine::snapshot` builds serializable `Snapshot` data: content dimensions,
session/window/pane summaries, active IDs, leader key, marked flag, pane content
rectangles and activity, terminal revision/scrollback metadata, sessions list,
active window index, and the full serialized `UiConfig`. `PaneHistory` requests
return the authoritative scrollback + visible grid rows for text modes.
Server connections attached to a session receive `ServerMessage::Update {
    snapshot
}` when that session is dirty and on demand.

`lugterm-tui::render` composes a cell canvas from a snapshot and local modal
state (manager/help/workspace/flash). `attach.rs` writes the resulting ANSI
frame to stdout. The renderer never reads files, env vars, or server state
directly except through passed snapshot/config data.

### Modal ownership and focus

Input routing order in `attach.rs` is effectively: help overlay, Manager,
pending leader, transient overlays (prompt/confirm/selector/command), text modes
(SEARCH, VISUAL, SCROLL), then normal pane input. Public keyboard modes are
exactly NORMAL, LEADER, SCROLL, VISUAL, and SEARCH; overlays do not add modes.
Only NORMAL sends bytes/paste to the active pane.

Focus is server-authoritative. Opening/closing the Manager or selectors does not
mutate the active pane; closing returns input to the server-reported active
pane. Workspace actions that change focus (`PaneFocus`, `PaneSelect`,
`PaneSwap`, session/window selection) are explicit requests. Manager actions map
to the same requests through the attach loop.

## Configuration reload

`server reload` loads the config file via `lugterm-config` and calls
`Engine::reload_config`, returning updated response data and effects. The server
updates the engine config and recomputes pane content sizes (and resizes PTYs)
when border insets change; subsequent snapshots carry the new `UiConfig` so
attached clients re-theme, re-keybind, and re-layout live. Invalid config keeps
the previous effective config.

## Error strategy

Each layer exposes typed errors appropriate to its role:

- `lugterm-config::ConfigError` — invalid KDL/semantic values (`Invalid`),
  invalid lookup input (`InvalidInput`), JSON projection (`Serialization`).
- `lugterm-engine::EngineError` — invalid input, not found, conflict; converts to
  `RpcError`.
- `lugterm-runtime::RuntimeError` — I/O, invalid input, failed operation,
  config, not found, conflict, unavailable, remote structured error,
  serialization.
- `apps/lugterm::LugtermError` — user-facing CLI error with stable JSON codes,
  hints, and exit-code mapping (`0`, `1`, `2`, `3`, `8`). Converts from
  `ConfigError` and `RuntimeError`, preserving categories.

The server converts engine/runtime failures into `RpcResult::Error(RpcError)`;
clients map them back into runtime errors and then app errors. Logging is via
`tracing` to stderr and does not replace returned errors.

## Plugin boundary (planned)

`crates/lugterm-sdk` is a versioned boundary crate with identifiers,
capabilities, metadata, and errors. The planned runtime is an out-of-process
sidecar speaking JSON-RPC over stdio, keeping plugins off the terminal I/O path.
No plugin loading or host services exist in the current tree.

## Documentation and status ownership

- Internal engineering truth: this directory.
- Public user behavior: `web/` documentation site.
- Implementation status: [status.md](status.md) (single matrix).
- Historical changes: root `CHANGELOG.md`.
