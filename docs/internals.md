# Engine, configuration, and presentation internals

## Engine state model

`crates/lugterm-engine/src/engine.rs` owns all in-memory multiplexer state:

- `Session`: stable id, name, ordered window ids, active/last window, optional
  group, content cols/rows, creation sequence, attached client ids.
- `Window`: stable id, owning session, 1-based index, name, `LayoutNode`
  tree, active/last pane, optional zoomed pane.
- `Pane`: stable id, owning window, title, cwd, command, hidden/marked flags,
  optional pid.
- Terminals: `HashMap<PaneId, Terminal>` in the engine.
- Named `buffers`, session `groups`, configured/runtime `hooks`, and counters
  for IDs/sequences.

Operations return `Result<(ResponseData, Vec<Effect>), EngineError>`; methods
must not perform I/O. `Effect` covers `SpawnPane`, `KillPane`, `WritePane`,
`ResizePane`, and `RunHook`.

### Target resolution

Target grammar supports `SESSION:WINDOW.PANE`, names, 1-based indices, and stable
IDs: `$N`/`sN` sessions, `@N`/`wN` windows, `%N`/`pN` panes. Malformed or unknown
targets fail before mutation. Session targets resolve to the active window/pane;
window targets resolve to the active pane. Names are validated (no numeric-only
names or disallowed separators/control characters). The CLI uses
`LUGTERM_SESSION`/`LUGTERM_WINDOW`/`LUGTERM_PANE` context as default targets when
`-t` is absent.

### Cascade and lifecycle

- Closing a pane removes it from the layout tree; closing the last pane closes the
  window; closing the last window closes the session. Pane exit triggers the same
  cascade and emits `pane-closed`/`window-closed`/`session-closed` hooks.
- Zoom limits layout interaction to the active pane and restores the tree when
  toggled off.
- Hidden panes remain in state but are excluded from visible layout geometry.
- Window indices are renumbered contiguously `1..=N` on close, reorder, relative
  shift, and move; closing the active window selects the next window (or the
  previous one when closing the last) without leaving orphaned indices.
- `pane_move` supports both cross-window moves and same-window repositioning
  (before/after or beside the window's active anchor), preserving pane IDs,
  terminal buffers, and live processes.
- Buffers/groups are server-lifetime; runtime hooks persist separately.
- Export (`lugterm-v1` JSON) serializes windows/layout/panes/optional scrollback;
  import reconstructs topology and returns `SpawnPane` effects for fresh
  processes.

### Content rectangles and geometry

`lugterm-layout` owns the binary split tree (`Horizontal`/`Vertical` splits
with proportional ratios clamped to at least one cell per side) and directional
focus search. `LayoutNode::resize(target, direction, grow, amount, area)` moves
the nearest matching boundary in the requested direction: `grow` expands the
target toward that edge, `grow = false` contracts it from that edge. Missing
boundaries return `false` without mutation, and geometry invariants (no overlap,
panes tile the window, positive dimensions) hold under repeated adjustments.
The engine computes each pane's outer card rectangle from the layout and then
its inner content rectangle from `UiConfig`:

- `rounded`/`square` with sufficient size reserve one row top/bottom and
  columns left/right (plus header/padding), `minimal` reserves a top rule, and
  `hidden` uses full bounds; tiny panes fall back to borderless content.
- Terminal screens and PTY resize effects use the content rectangle; CLI
  `pane list` and pane view DTOs carry both outer geometry and content geometry.
- Terminal resize crops/pads content; it does not reflow scrollback.

### Activity

`activity.rs` transforms OS process data into `ProcessActivity`
(`lugterm_protocol`):

- Linux reads `/proc/<pid>/stat` and process names, distinguishes foreground
  process group (`tpgid`) from root pgrp, inspects non-shell descendants sharing
  a non-interactive shell's process group, maps shell prompt/nested shell to
  `IDLE`, active foreground/non-shell command to `RUNNING`, and matches exact
  configured agent basenames (case-insensitive).
- Non-Linux uses the root-command heuristic: shell command → `IDLE`, other root
  command → `RUNNING` with agent basename matching; foreground process groups are
  not inspected. Exited roots map to `EXITED`/`ERROR` via exit code where known.
- `WAITING`/`BUSY` are reserved for explicit integrations and are never inferred.
- Window summaries count panes with `ActivityState::Running` for status markers.

## Terminal model

`crates/lugterm-terminal` is a synchronous VT model over `vte::Parser`:

- Maintains primary/alternate screen grids, cursor visibility/position,
  application cursor keys, bracketed paste, title, scrollback deque, pending
  responses (DSR/DA), and `viewport_top_line` (absolute terminal line at visible
  row zero, advanced on full-screen scrolls and saved/restored across alternate
  screens).
- Handles cursor movement, erase/insert/delete, scroll regions, SGR
  colors/256/true-color/attributes, line wrapping, Unicode width, and resize
  crop/pad.
- `feed` returns response bytes for the server to write back to the PTY.
- `capture` renders plain text with optional scrollback/last-N lines for
  `pane capture`; `render_ansi_lines` produces SGR-encoded rows consumed by the
  TUI.

## Configuration internals

`lugterm-config` splits parsing across `lib.rs` (top level, hooks, value
get/show), `ui.rs` (UI schema, colors/presets, status/modes/symbols/manager/
activity, default `status.max-windows = 8`), and `keymap.rs` (34 configurable
leader-prefix actions, no timeout; legacy `timeout-ms` is accepted as an
ignored integer for pre-0.2 config compatibility). Shared strict
helpers (`no_children`, `no_arguments`, `see_once`, typed argument parsers,
`semantic_error`) produce `ConfigError::Invalid` messages with
`path:line:column` from KDL spans. Booleans accept KDL v2 `#true`/`#false` and
quoted strings. `get_value` supports top-level keys, `ui`, `ui.*`, and keybinding
values; `show_config`/`render_kdl` emit valid KDL.

Theme presets resolve to palettes (`ColorSpec` default/ANSI/RGB), with overrides
in `ThemeConfig`. `default`/`minimal` use `default` base colors plus ANSI accents
(transparent terminal background); `dark`/`light`/`high-contrast` use explicit
colors. `lugterm-tui::theme` turns palettes into cell styles per color capability
and preserves reverse video for default/default cells.

## TUI internals (`crates/lugterm-tui`)

- `canvas`: fixed-size cell grid (char + style) supporting wide characters and
  serializing to ANSI frames; `ansi` parses pane row SGR into cells.
- `geometry`: single coordinate model shared by workspace and renderer.
  Workspace coordinates are `Snapshot`/`PaneView` coordinates excluding the
  status bar; screen coordinates add the top-status offset
  (`content_offset_y`); content-local cells are 0-based `(column,row)` inside the
  clipped pane content viewport (`pane_content_rect`); `viewport_top_line` maps
  visible rows to absolute terminal lines without treating them as scrollback
  indices. Helpers cover status top/bottom/hidden and small-terminal visibility,
  pane card/content clipping, Unicode wide-cell normalization, directional cell
  movement (skipping trailing wide cells), and content hit testing.
- `render`: computes layout-aware frames using `geometry::ScreenLayout` and
  shared pane card/content clipping. Pane cards use rounded/square/minimal/
  hidden borders; headers prioritize focus/title and truncate with ellipsis;
  visual mode draws a selection-styled marker cell at the content-local cursor
  and places the terminal cursor there independently of the PTY application
  cursor, highlights the selected pane in the secondary color, and shows a
  persistent mode hint; status bar is bottom/top/hidden with a flexible layout
  solver:
  it drops right badges, then center badges, then non-mode left components
  before shrinking tabs, reserves a fair tab budget, prioritizes the active tab
  (dropping its running marker before truncating its name), ellipsizes long
  inactive names with Unicode width handling, and summarizes `max-windows`
  overflow with `+N` counts. Overlays:
  Manager, help, selectors, copy view, command/prompt/confirm input bars, flash
  toast. Compact thresholds (e.g. manager compact under narrow widths, status
  hidden below 20 columns or 3 rows) are deterministic in the renderer.
- `keymap`: maps configurable single-character keys after the leader to
  `PrefixAction` (34 actions covering window, pane, resize, mode, and overlay
  commands) and generates human-readable key descriptions for help. There is no
  keybinding timeout state.
- `manager`: pure state machine with Sessions/Windows/Panes/Actions sections,
  fuzzy ranked search, prompts with validation (`TextInput`), destructive
  confirmation requiring explicit `y`, window reorder, pane actions, selection
  recovery by stable IDs, and no state mutation outside emitted
  `ManagerCommand`s.
- `workspace`: leader pending/cancel/invalid/flash feedback with no timeout;
  session and window selector state; prompt/confirm (window and pane close ask
  for explicit confirmation); command tokenizer/parser; visual mode state
  (`VisualState { original, selected, cursor: CellPos, anchor_line }`; entry
  prefers the valid PTY cursor and clamps into content bounds; arrows/hjkl move
  one content cell, skip wide trailing cells, clamp at content edges, and cross
  to the adjacent pane covering the current row/column; `Tab`/`Shift-Tab` cycle
  panes; swap/move/focus/cancel semantics are preserved; snapshot sync clamps
  after geometry changes and follows `viewport_top_line` scroll anchors); copy
  state; directional resize state (lowercase/uppercase/Shift/arrow variants). It
  emits `WorkspaceAction`s mapped by the attach loop to shared IPC requests.
  Active pane/window actions use server-resolved session targets to avoid stale
  snapshot races under rapid input. Snapshots prune stale visual/copy/selection
  state with feedback.
- `help`: generates sections/entries from the active keymap/config; scrolling is
  pure state.

`attach.rs` owns the async event loop: terminal raw mode/alternate screen guard,
dedicated IPC reader task with frame channel, resilient crossterm event reader
(transient poll/read errors do not kill keyboard input), status-row aware
sizing, manager poll ticker (150 ms while open, 120 ms after action throttle),
flash expiry tick (no keybinding timeout), and response handling that updates
local state and triggers redraws only when needed. Help/Manager/modal modes own
input; paste routes only to active inputs; no pane input is sent while modal.
Normal input encoding preserves Escape (`0x1b`), control bytes, and application
cursor key sequences.

## CLI composition (`apps/lugterm`)

`cli/args.rs` is the single source of CLI metadata. `cli/mod.rs` handles session,
window, pane, buffer, config, server, hook, doctor, completion, and connect
functions, prints human or JSON results, and maps errors. `connect` ensures the
server and session, attaches on an interactive TTY unless `--json`, and prints
non-interactive outcomes. `diagnostics/doctor.rs` stays read-only. `error.rs`
renders human/JSON errors and maps exit codes.
