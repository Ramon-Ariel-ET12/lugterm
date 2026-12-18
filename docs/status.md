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
| VT screen model (SGR/256/true-color, alt screen, scrollback, viewport top-line tracking, structured history rows with wrap metadata/revision, main-screen scrollback reflow on width resize, cursor/status queries, modes) | Implemented | `lugterm-terminal`, unit tests |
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
| Shared terminal text document model (authoritative scrollback + visible rows, absolute line/cell coordinates, tmux-style word classes, wrapped logical lines, selection extraction, literal search, incremental prefix cache invalidated by revision) | Implemented | `text.rs` tests, workspace/render/tmux tests |
| Status bar (components/order, flexible tab allocation prioritizing active window, ellipsis truncation, unicode width, +N overflow, compact, responsive hiding) | Implemented | renderer, snapshots, TUI PTY and tmux tests |
| Window list keyboard navigation (leader n/p/b, 1–9, `<`/`>` relative reorder, Window Select) + live external sync | Implemented | TUI PTY/tmux tests, snapshots |
| Visible leader mode, feedback, invalid/cancel, no keybinding timeout, configurable 39-action prefix keymap (including direct shrink actions) | Implemented | workspace/keymap tests, TUI PTY/tmux tests |
| Exactly five public interaction modes: NORMAL, LEADER, SCROLL, VISUAL, SEARCH | Implemented | workspace enum/state tests, renderer/render tests, TUI/tmux tests |
| Transient UI contexts (prompts, confirmations, session/window selectors, command input, Manager/Help overlays) layered over the five modes without adding public keyboard modes | Implemented | workspace/manager/render/TUI tests |
| Session Select (create/rename/close/switch) | Implemented | workspace tests, TUI PTY tests |
| Window Select (create/rename/close/reorder/move/switch) | Implemented | workspace tests, TUI PTY/tmux tests |
| SCROLL mode (authoritative history, line/half/full-page, top/bottom, per-pane preserved position across exit, new output does not force bottom, explicit reset, search/visual transitions, pane closure cleanup) | Implemented | text/workspace/render/TUI/tmux tests |
| VISUAL mode (tmux-style text cursor/selection over terminal content, absolute line/column + preferred column, vi motions including 0/$, w/b/e, g/G, H/M/L, f/F/;/, numeric counts, Ctrl+f/b/d/u, character/word/line selection with wrapped logical lines, Unicode wide cells, viewport auto-scroll, copy to server buffer `copy`, Esc clear/exit, search round-trip) | Implemented | text/workspace/render/TUI/tmux tests plus tmux Copy Mode semantic comparison |
| SEARCH mode (terminal scrollback search, query editing + result navigation phases, literal forward/backward, n/N, case sensitivity, whole-word, wraparound, Unicode, wrapped logical lines, all/current result highlighting, viewport navigation, cache invalidation/incremental prefix filtering, state-preserving transitions and repeat last search) | Implemented | text/workspace/render/TUI/tmux tests |
| Repeatable direct Leader resize actions (grow left/down/up/right and shrink left/down/up/right, nearest target-edge boundary, adjacent exchange, nested sibling preservation, minimum per-leaf dimensions, cell-exact grow/shrink reversibility) plus transient resize prompt | Implemented | layout/engine/keymap/workspace/tmux tests |
| Transient command prompt parser/execution with inline errors | Implemented | workspace tests |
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
| Configurable non-prefix modal/Manager keybinding tables | Planned | Only 39 leader-prefix actions configurable; legacy `timeout-ms` accepted and ignored |
| Which-key, command palette | Planned | Not available |
| Status format templates and refresh intervals | Planned | Status components/labels/order/limit/compact configurable |
| Regex search, rectangular selection, and system clipboard | Planned | Literal incremental search with options implemented; copies to server buffer `copy` only |
| Automatic session resurrection across server restarts | Planned | Export/import available; live processes end on server stop |
| Mouse support | Planned | No mouse reporting; SCROLL/VISUAL/SEARCH are keyboard-only |
| External tmux-driven TUI harness and isolated Release validation script | Implemented | `apps/lugterm/tests/tmux_tui.rs`, `scripts/validate-release-tui.sh` |
| Windows named-pipe IPC / ConPTY | Planned | Windows runtime returns `unavailable` |
| Authenticated TCP transport / remote attach / packaging automation | Planned | Unix local socket only |
| Diagnostics for tracing filter via `LUGTERM_LOG` and `-v` | Implemented | logging tests / docs |

## Notes and invariants

- The public keyboard state machine exposes exactly five modes: `NORMAL`,
  `LEADER`, `SCROLL`, `VISUAL`, and `SEARCH`. Prompts, confirmations, command
  input, session/window selectors, Manager, and Help are transient UI contexts
  layered over those modes and do not add public keyboard modes. Manager search
  (workspace entities) remains distinct from terminal `SEARCH` (pane history).
  `PLUGIN INTERACTION` is not implemented.
- Engine owns state; runtime executes effects; CLI/TUI/Manager route through
  shared IPC requests. External CLI mutations update attached clients through
  server snapshots. `PaneHistory` requests return the authoritative terminal
  history (scrollback + visible grid rows with ANSI styling, wrap metadata, raw
  PTY cursor, base/live line positions, and content revision); SCROLL, VISUAL,
  and SEARCH share one cached `PaneDocument` per pane and refresh it only when
  the terminal revision changes.
- Keyboard interaction has no application-level leader timeout. Pending leader
  state persists until a valid action, Escape, invalid key feedback, or another
  leader press. Escape remains a literal key in `NORMAL`; terminal escape
  sequence parsing stays in crossterm. All pane/window/session management,
  repeatable directional grow/shrink actions, selectors, command prompt,
  Manager, and Help are reached through Leader actions or their overlays.
- Window indices are contiguous `1..=N` after create, close, reorder, relative
  shift, and move. Active-pane/window actions resolve their active target
  server-side so rapid key sequences cannot act on stale client snapshots.
- SCROLL keeps each pane's viewport anchored to absolute terminal lines while
  browsing: new PTY output does not jump to the bottom, exiting preserves the
  pane's scroll position, re-entering restores it, and switching panes does not
  reuse another pane's scroll state. Exiting to `NORMAL` leaves the pane scrolled
  until an explicit `G`/`Ctrl+c` bottom action.
- VISUAL selects terminal content, not panes. Its cursor owns absolute line and
  display column plus preferred column; selections are character-, word-, or
  logical-line-based, join wrapped rows correctly, skip trailing wide-character
  cells, and render independent selection/cursor/search-match styles with an
  ANSI cursor position independent of the PTY application cursor. Copy writes
  selected text to the existing server buffer `copy`.
- SEARCH searches the focused pane's terminal history with literal forward or
  backward queries, case sensitivity, whole-word matching, wraparound, result
  highlighting, query/results internal phases, and state-preserving transitions
  to/from NORMAL, SCROLL, and VISUAL. Matches are cached by document revision
  and extended incrementally for typed prefixes; scrollback changes invalidate
  the cache.
- The terminal reflows main-screen history on width changes (preserving wrapped
  logical lines and wide-character pairing) and exposes revision and wrap
  metadata. Resize moves the boundary at the target edge and exchanges cells
  with the adjacent subtree, keeping nested same-orientation siblings at their
  exact dimensions and every feasible leaf at least one cell.
- The default theme does not emit an opaque full-screen background; explicit
  themes do.
- Known platform limits and roadmap items above are also summarized in the
  public website (`web/src/content/docs/introduction/status.md`,
  `reference/compatibility.md`) with links back to this file.
