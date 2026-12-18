# Implementation status

This is the single authoritative implementation status matrix for the current
source tree (version 0.1.0, no tagged releases yet). Public documentation avoids
maintaining a competing detailed checklist.

Legend: **Implemented** (tested/current), **Partial** (real but bounded or
platform-specific), **Planned** (designed/announced, not available),
**Unsupported** (explicitly unavailable, returns clear error).

## Platform support

| Area | Linux | macOS | Other Unix | Windows |
|---|---|---|---|---|
| Build/check/test | Implemented (primary) | Implemented (core/TUI tests) | Expected to build | Implemented check; local tests |
| Server, PTY, IPC, attach | Implemented | Implemented | Expected | Unsupported (`unavailable`) |
| Activity detection | Implemented (`/proc` foreground group) | Partial (root-command fallback) | Partial (fallback) | Unsupported (no runtime) |
| Local CLI/config/doctor/completions | Implemented | Implemented | Implemented | Implemented |

## Feature matrix

| Subsystem | Status | Evidence / notes |
|---|---|---|
| Server lifecycle (start/run/stop/restart/reload/status, single instance, socket cleanup) | Implemented | `runtime/server.rs`, `client.rs`, `runtime.rs` tests |
| Versioned framed IPC, handshake, request correlation, pushed snapshots | Implemented | `runtime/ipc.rs`, `protocol`, `runtime/runtime.rs` tests |
| PTY allocation/spawn/input/output/resize/process-group cleanup | Implemented | `runtime/pty.rs`, runtime PTY tests |
| VT screen model (SGR/256/true-color, alt screen, scrollback, viewport top-line tracking, cursor/status queries, modes) | Implemented | `lugterm-terminal`, unit tests |
| Sessions (new/list/attach/detach/switch/rename/close/groups) | Implemented | engine, CLI, TUI, tests |
| Window management (new/list/select/next/prev/last/1–9/rename/close with confirm/reorder/relative shift/move/contiguous renumbering) | Implemented | engine/CLI/TUI/tmux tests |
| Pane management (split/close with confirm/focus/cycle/swap/move within or across windows/zoom/directional resize/list/capture/send/hide/show/mark) | Implemented | engine/layout/CLI/runtime/tmux tests |
| Buffers (list/show/set/paste/delete, copy target `copy`) | Implemented | engine/CLI tests |
| Hooks (config/runtime, events, test, persisted hooks.json, async timeout) | Implemented | engine/CLI/runtime tests |
| Session export/import (`lugterm-v1` JSON, optional scrollback) | Implemented | engine/CLI/runtime tests |
| Configuration strict KDL v2, paths, `config path/show/get/validate`, diagnostics | Implemented | `lugterm-config` tests, CLI tests |
| Live UI/keybinding reload + inset resizing | Implemented | engine/runtime/TUI reload tests |
| Pane cards, responsive headers, border styles, marks/zoom badges | Implemented | renderer tests, snapshots |
| Shared TUI geometry/coordinate clipping (workspace, screen, content-local, status/border/header/tiny-canvas bounds, Unicode cell-normalization, hit testing) | Implemented | `geometry.rs` tests, renderer matrix tests, tmux cursor checks |
| Status bar (components/order, flexible tab allocation prioritizing active window, ellipsis truncation, unicode width, +N overflow, compact, responsive hiding) | Implemented | renderer, snapshots, TUI PTY and tmux tests |
| Window list keyboard navigation (leader n/p/b, 1–9, `<`/`>` relative reorder, Window Select) + live external sync | Implemented | TUI PTY/tmux tests, snapshots |
| Visible leader mode, feedback, invalid/cancel, no keybinding timeout, configurable 34-action prefix keymap | Implemented | workspace tests, TUI PTY/tmux tests |
| Modal modes: NORMAL, LEADER, COMMAND, VISUAL, COPY, RESIZE, SESSION/WINDOW SELECT, PROMPT, CONFIRM, SEARCH, MANAGER, HELP | Implemented | workspace/manager/render tests, TUI PTY tests |
| Session Select (create/rename/close/switch) | Implemented | workspace tests, TUI PTY tests |
| Window Select (create/rename/close/reorder/move/switch) | Implemented | workspace tests, TUI PTY/tmux tests |
| Visual mode cursor (visible cell cursor initialized from PTY cursor, arrows/hjkl cell navigation including wide-character cells, content/chrome/status boundaries, adjacent-pane edge transitions, viewport scroll anchoring, swap/move/focus/cancel, persistent feedback, resize/zoom safety) | Implemented | geometry/workspace/render/engine/tmux tests, snapshots |
| Copy/scrollback view (line navigation, anchor selection, copy to buffer `copy`) | Implemented | workspace/render tests, TUI tests |
| Resize mode and direct grow bindings (directional 5% toward edge, shrink from edge, nearest target-edge boundary, adjacent exchange, nested sibling preservation, minimum per-leaf dimensions, cell-exact grow/shrink reversibility, Shift/uppercase/arrow decoding) | Implemented | layout/engine/workspace/tmux tests |
| Command mode parser/execution with inline errors | Implemented | workspace tests |
| Floating Lugterm Manager (sections, ranked fuzzy search, prompts/confirm, actions, sync, focus ownership) | Implemented | manager tests, TUI PTY tests, snapshots |
| Shortcut help overlay generated from active keymap | Implemented | help/render tests, PTY test, snapshots |
| Transparent terminal-default theme, presets, overrides, color capability fallback | Implemented | config/theme/canvas tests, PTY transparency test |
| Activity detection + configurable exact agent rules + window running marker | Partial | Linux `/proc` foreground groups plus same-group shell descendants; other Unix root-command fallback; WAITING/BUSY never inferred |
| CLI canonical tree, aliases/shortcuts, nested help, global options | Implemented | CLI tests |
| `connect`/`c` attach-or-create, default session, clear errors, detached server survival | Implemented | CLI/TUI PTY tests |
| JSON output + stderr JSON errors + stable exit codes | Implemented | CLI tests, error tests |
| Completions bash/zsh/fish/nushell | Implemented | CLI tests |
| `doctor` diagnostics (human/JSON) | Implemented | unit/CLI tests |
| `lugterm-sdk` foundation (ids/capabilities/metadata/version/errors) | Implemented | SDK unit tests |
| Plugin host/runtime, sidecar JSON-RPC, plugin UI/config | Planned | SDK foundation only; no loading/runtime |
| Declarative KDL layout files (tabs/splits/templates/parameters) | Planned | Not parsed; unknown nodes rejected |
| Floating panes / stacked panes | Planned | Not available |
| Configurable non-prefix modal/Manager keybinding tables | Planned | Only 34 leader-prefix actions configurable; legacy `timeout-ms` accepted and ignored |
| Which-key, command palette | Planned | Not available |
| Status format templates and refresh intervals | Planned | Status components/labels/order/limit/compact configurable |
| Copy-mode regex/incremental search, system clipboard | Planned | Copies to server buffer `copy` |
| Automatic session resurrection across server restarts | Planned | Export/import available; live processes end on server stop |
| Mouse support | Planned | No mouse reporting; visual mode is keyboard-only |
| External tmux-driven TUI harness and isolated Release validation script | Implemented | `apps/lugterm/tests/tmux_tui.rs`, `scripts/validate-release-tui.sh` |
| Windows named-pipe IPC / ConPTY | Planned | Windows runtime returns `unavailable` |
| Authenticated TCP transport / remote attach / packaging automation | Planned | Unix local socket only |
| Diagnostics for tracing filter via `LUGTERM_LOG` and `-v` | Implemented | logging tests / docs |

## Notes and invariants

- Every displayed mode is implemented and owns input; non-existent modes are
  never shown. `SCROLL` is represented as `COPY`; pane select as `VISUAL`;
  `PLUGIN INTERACTION` is not implemented.
- Engine owns state; runtime executes effects; CLI/TUI/Manager route through
  shared IPC requests. External CLI mutations update attached clients through
  server snapshots.
- Keyboard interaction has no application-level leader timeout. Pending leader
  state persists until a valid action, Escape, invalid key feedback, or another
  leader press. Escape remains a literal key in `NORMAL`; terminal escape
  sequence parsing stays in crossterm.
- Window indices are contiguous `1..=N` after create, close, reorder, relative
  shift, and move. Active-pane/window actions that do not target an explicit
  visual/selector item resolve the active target server-side so rapid key
  sequences cannot act on stale client snapshots.
- Visual mode uses one explicit pane-content-local cell cursor rendered as a
  selection marker and terminal cursor independent of the application's PTY
  cursor; it is viewport-local (scrollback text selection remains in COPY mode)
  and tracks the same absolute terminal line across full-screen scrolls via
  `viewport_top_line`. Resizing moves the boundary at the target edge and
  exchanges cells with the adjacent subtree, keeping nested same-orientation
  siblings at their exact dimensions and every feasible leaf at least one cell.
- The default theme does not emit an opaque full-screen background; explicit
  themes do.
- Known platform limits and roadmap items above are also summarized in the
  public website (`web/src/content/docs/introduction/status.md`,
  `reference/compatibility.md`) with links back to this file.
