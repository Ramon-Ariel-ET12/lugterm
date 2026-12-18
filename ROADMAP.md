# Lugterm Roadmap

Status legend: **Done**, **Partial**, **Planned**.

A feature listed as planned or partial is not claimed as complete. The core
multiplexer runtime and the CLI command surface are operational; remaining gaps
are listed explicitly.

## Phase 0 — Project foundation — Done

- Cargo workspace with `lugterm` and `lugterm-sdk`.
- Stable identifiers, structured errors, logging, XDG path resolution.
- Clap CLI with nested help, aliases, global options, shell completions, and
  `doctor` diagnostics.
- Tests, CI (fmt, Clippy, check, test, docs), documentation.

## Phase 1 — Runtime foundation — Done

- Async Unix-socket server with versioned JSON framing, request correlation,
  handshake, and single-instance socket handling.
- PTY allocation and process supervision (`portable-pty`), reader/wait threads,
  resize propagation, process-group termination, server shutdown cleanup.
- VT terminal model (`vte`): ANSI escapes, SGR/256/true colors, alternate
  screen, scrollback, cursor movement, status responses, titles, mode tracking.
- Input/output forwarding, terminal queries, client detach/reconnect,
  auto-started background server.

## Phase 2 — Core domain — Partial

Done:

- Persistent sessions (while the server runs), windows, panes, stable IDs,
  active focus, target resolution by name/index/id.
- Split/close/focus/swap/move/zoom/resize/hide/show/mark, layout tree,
  proportional and cell/percent sizing, focus navigation.
- Buffer management (list/show/set/paste/delete), pane capture (with scrollback
  and line limits), pane input (text, stdin, key notation).
- Session groups, session export/import JSON, process-exit cascade, hooks for
  session/window/pane events.

Planned:

- Copy mode (vim navigation, selection, clipboard, incremental/regex search).
- Session resurrection across server restarts and disconnect recovery policies
  beyond reattach; automatic state snapshots.
- Multiple session/window group semantics beyond named session groups.

## Phase 3 — TUI — Partial

Done:

- Modern minimal card-based visual system: bordered panes, responsive headers
  (focus indicator/title priority, configurable fields, ellipsis truncation),
  focused/unfocused styling, marked/zoom badges, minimal/square/hidden borders,
  and compact borderless fallback for tiny panes.
- Status bar (bottom default, configurable top/hidden): mode indicator,
  session/window context, live navigable window list (`index:name`, active
  brackets/emphasis, running marker, `max-windows` overflow counts, active
  window kept visible, compact index-only mode), pane context/count, activity,
  connection; configurable components/order, icons/labels, separator, colors,
  and narrow-terminal dropping.
- Transparent terminal-default background by default (terminal foreground/
  background + ANSI accents, explicit backgrounds only when configured).
- Theme presets (default/minimal/dark/light/high-contrast) with per-property
  overrides, truecolor/256/16/mono fallbacks, and live config reload.
- OS-backed process/activity inspection and configurable agent name rules
  independent of rendering, including per-window running markers.
- Visible leader mode with immediate status/toast feedback, pending key
  handling, unknown-key errors, configurable timeout/expiry, and no shell leak.
- Modal status system with implemented input routing: `NORMAL`, `LEADER`,
  `COMMAND`, `VISUAL` (pane selection/swap), `COPY` (scrollback + line
  selection to buffer), `RESIZE`, `SESSION SELECT`, `WINDOW SELECT`, `PROMPT`,
  `CONFIRM`, `SEARCH`, `MANAGER`, and `HELP`.
- Keyboard-first management without the Manager: session/window selectors with
  create/rename/close/move/reorder, direct window index/navigation, resize mode,
  visual pane focus/swap, copy mode, command mode, manager search shortcut, and
  scrollable shortcut help.
- Floating Lugterm Manager (leader `m`) remains an optional visual control
  center: Sessions, Windows, Panes, Actions; ranked fuzzy search;
  create/rename/close with prompts and confirmations; switch session/window/
  focus pane; split/zoom/resize/close; window reorder; quick actions;
  authoritative polling/selection recovery; focus ownership and restoration;
  resize/compact/fallback rendering; failure notices.
- Configurable leader-prefix keymap with conflict validation and timeout.
- Prefix keybindings: detach, manager, new window, next/prev window, split
  right/down, focus directions/next/last, close pane, zoom toggle; configurable
  leader key.
- Resize handling, multi-client smallest-size policy, reconnection.

Planned:

- Mouse support, pane borders/theme beyond current cell renderer (for example a
  full widget framework if needed), configurable keys inside manager/selector/
  copy/visual/resize modes, which-key, command palette, copy-mode regex search
  and system clipboard, floating panes, status format templates and refresh
  intervals.

## Phase 4 — Layouts and configuration — Partial

Done:

- KDL configuration with strict validation and line/column diagnostics for
  `leader`, `shell`, `scrollback`, event hooks, and `ui { ... }`.
- Pane card/header fields, border styles, symbols, mode labels, status bar
  position/components/labels/separator/`max-windows`/compact mode, manager
  geometry/border/backdrop, activity rules, leader-prefix keybindings with
  conflict validation and timeout, theme presets/colors (transparent default),
  and config get/show/validate.
- `config path/show/get/validate`, runtime `server reload` applying leader,
  shell, hooks (scrollback for new panes), UI theme/status/borders, and pane
  content size recomputation without dropping sessions.

Planned:

- Declarative KDL layout files (tabs, nested splits, floating/stacked panes,
  initial commands, templates, parameters, project layouts, layout CLI load/
  replace/export).
- Scoped options (project/session/window/pane), imports, variables, keys
  configurable for non-prefix modal/manager actions, status format templates/
  refresh intervals, plugin declarations.

## Phase 5 — CLI and automation — Partial

Done:

- Hierarchical Clap CLI with aliases/shortcuts, global options before/after
  commands, nested help, usage errors, `--` handling.
- All listed session/window/pane/buffer/config/server/hook/status commands
  operational with real application behavior.
- JSON output and structured JSON errors, stable exit codes, shell completions
  for Bash/Zsh/Fish/Nushell, stdin input for send/buffer/import, confirmation
  prompts with `--yes`, non-interactive execution without blocking.
- Hooks, pane capture, buffers, pane output redirection to files/buffers.

Planned:

- Batch command files/chaining, format engine with variables/conditionals,
  dynamic completions from live server state, event subscriptions over a
  long-lived CLI control connection.

## Phase 6 — Advanced functionality — Partial

Done:

- Session export/import round trip, session groups, multi-client attach and
  resize policy, hide/show, zoom, swap/move across windows, marked panes,
  reconnection after detach, process/group cleanup.
- Process/agent activity inspection, floating manager control surface with
  external state synchronization and failure recovery, responsive themes/status
  customization.

Planned:

- Sync input across pane groups, silence/content monitoring and explicit
  agent waiting/busy integrations, advanced status formats/refresh intervals,
  search history and regex copy mode, automatic session resurrection, advanced
  window grouping.

## Phase 7 — Rust plugin ecosystem — Partial

Done:

- `lugterm-sdk` crate boundary: API version compatibility, stable IDs,
  capability declarations, plugin metadata validation, structured errors.

Planned:

- Plugin runtime host, sidecar stdio JSON-RPC transport, permissions, lifecycle,
  event/status-bar/navigation/automation extensions, examples and host tests.

## Phase 8 — Production readiness — Planned

- Benchmark and performance tuning under load.
- Fuzz targets for KDL, IPC framing, and terminal escape parsing; concurrency
  stress and recovery tests.
- Windows named-pipe IPC and ConPTY support; cross-platform packaging.
- Optional authenticated TCP transport, security review, release automation.
- Expanded diagnostics/metrics/profiling and installation scripts.
