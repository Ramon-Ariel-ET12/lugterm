# IPC protocol

The protocol is defined by `crates/lugterm-protocol` and transported by
`lugterm-runtime::ipc` over Unix domain sockets. It is an internal client/server
interface; the CLI is the supported automation boundary.

## Framing

- Each frame is a 4-byte big-endian unsigned length followed by UTF-8 JSON.
- Maximum frame size is 16 MiB (`MAX_FRAME_SIZE`); zero or oversized lengths are
  rejected.
- Framing functions are transport-generic over `AsyncRead`/`AsyncWrite`; EOF and
  connection reset read as clean close (`Ok(None)`).

## Version and handshake

`PROTOCOL_VERSION = 1`. Every connection starts with:

```text
client -> ClientMessage::Hello { version }
server -> ServerMessage::Welcome { version } | Reject { reason }
```

The server requires an exact version match and rejects other messages before a
handshake. Handshake timeout is 5 seconds.

After handshake:

- Client sends `ClientMessage::Request { id, request }`.
- Server replies `ServerMessage::Response { id, result }` where `result` is
  `RpcResult::Ok(ResponseData)` or `RpcResult::Error(RpcError)`.
- Attached clients receive `ServerMessage::Update { snapshot }` and
  `ServerMessage::Closed { reason }`.
- Request correlation is by `id`; responses on a connection preserve request
  order because each connection task processes requests serially.
- Session targets in pane/window requests (`$N`) are resolved against the
  authoritative active window/pane at execution time. TUI actions that mean
  "active pane/window" use these targets rather than stale snapshot IDs.
- `WindowShift { target, offset }` moves a window by a relative order offset;
  session targets resolve the active window server-side.

## DTO ownership

- `lugterm-protocol::ClientMessage`/`ServerMessage`/`RpcResult`/`RpcError`: wire
  envelope.
- `Request`: all client operations (sessions, windows, panes, buffers, groups,
  hooks, config reload, attach/input/resize/detach, manager state/pane select,
  server stop).
- `ResponseData`: typed successes (session/window/pane/buffer/hook/group DTOs,
  snapshots, status, manager state, export data, attached/stopped/
  reloaded/closed signals, etc.).
- Snapshot DTOs: `Snapshot`, `WindowSummary`, `PaneView`, `SessionInfo`,
  `ManagerState`/`ManagerSession`/`ManagerWindow`/`ManagerPane`, `PaneInfo`,
  `HookInfo`, `HookTestResult`, `ServerStatus`.
- `ActivityState` and `ProcessActivity` are serialized activity summaries; they
  live in `lugterm-protocol` so presentation and engine share the wire shape
  without TUI depending on engine code.
- `lugterm-protocol` embeds `UiConfig` in `Snapshot` and layout enums in
  requests/responses. It performs no I/O.

## Request families

| Area | Requests |
|---|---|
| Server | `Status`, `Ping`, `ServerStop`, `ReloadConfig` |
| Sessions | `SessionNew`, `SessionList`, `SessionAttach`, `SessionDetach`, `SessionSwitch`, `SessionRename`, `SessionClose`, `SessionExport`, `SessionImport`, group add/remove/list/delete |
| Windows | `WindowNew`, `WindowList`, `WindowSelect`, `WindowRename`, `WindowClose`, `WindowReorder`, `WindowShift`, `WindowMove` |
| Panes | `PaneSplit`, `PaneClose`, `PaneFocus`, `PaneSelect`, `PaneSwap`, `PaneMove`, `PaneZoom`, `PaneResize`, `PaneList`, `PaneHide`, `PaneShow`, `PaneMark`, `PaneCapture`, `PaneSend`, `PaneHistory` |
| Buffers | list/show/set/paste/delete |
| Hooks | list/add/remove/test |
| Attach | `ClientInput`, `ClientResize`, `ClientDetach`, `SessionAttach`, `ManagerState`, `PaneSelect` |
| Side effects | `Effect` is engine-internal and never crosses the socket; the server executes it and returns response data |

`Request::SessionAttach` stores client attachment state on the server; the client
then receives snapshots as `Update` pushes until detach/close.

## Snapshots and updates

A snapshot includes session/window/pane summaries, active IDs, active window
index, leader key, marked pane, UI configuration, pane content geometry, and
activity. Each `PaneView` carries outer workspace geometry (`x`/`y`/`width`/
`height`), content viewport geometry (`content_x`/`content_y`/`content_width`/
`content_height` excluding border/header chrome), the PTY cursor position and
visibility, `viewport_top_line` (absolute live viewport top), `revision`
(terminal content revision), `scrollback_len`, and `total_lines`
(`serde(default)` for compatibility). `PaneInfo` from `pane list` also exposes
outer `x`/`y` and content geometry.

`Request::PaneHistory { target }` returns `ResponseData::PaneHistory { history }`
where `PaneHistory` contains `pane_id`, terminal `cols`/`rows`, `scrollback_len`,
`viewport_top_line`, `base_line`, `revision`, raw PTY `cursor_x`/`cursor_y`, and
`lines: Vec<HistoryLine>` (oldest first: scrollback rows followed by visible grid
rows). Each `HistoryLine` has plain `text` (trimmed except trailing spaces on a
row followed by a wrapped continuation), SGR `ansi`, and `wrapped` (true when
this row continues the previous logical line). Clients fetch or refresh history
when entering/continuing SCROLL/VISUAL/SEARCH or when a persisted scrolled pane's
snapshot revision changes. The server marks sessions dirty on mutations, PTY
output/exit, resizes, reloads, and attachment changes; a 33 ms tick flushes
coalesced updates for dirty sessions. `ManagerState` provides authoritative
workspace entity data for Manager overlays and is unrelated to terminal search.

## Error payloads

`RpcError { code, message, hint? }` preserves stable codes such as `not_found`,
`conflict`, `invalid_input`, `config_error`, and `unavailable`. Clients map
these into `RuntimeError` and then app `LugtermError`, preserving code and hint
in JSON error output.

## Compatibility

Version 1 is the only protocol currently implemented. Major/handshake version
changes are required for incompatible message shapes. Wire DTOs are internal:
CLI JSON output DTOs are the public machine-readable contract. Tests cover
protocol round trips and runtime client/server integration; the suite of DTOs
is intentionally data-only to keep versioning and testing straightforward.
