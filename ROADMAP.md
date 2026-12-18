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

- Interactive attach client renders pane snapshots, status bar, window list,
  cursor state, raw-mode terminal with restore on exit.
- Prefix keybindings: detach, new window, next/prev window, split right/down,
  focus directions/next/last, close pane, zoom toggle; configurable leader key.
- Resize handling, multi-client smallest-size policy, reconnection.

Planned:

- Full Ratatui widget system, themes, pane frames/borders, mouse support.
- Configurable modal keybinding tables, named tables, inheritance/overrides,
  context conditions, conflict detection, command chaining, which-key,
  command palette, copy-mode UI.

## Phase 4 — Layouts and configuration — Partial

Done:

- KDL configuration with strict validation and line/column diagnostics for
  `leader`, `shell`, `scrollback`, and event hooks.
- `config path/show/get/validate`, runtime `server reload` applying leader,
  shell, hooks (scrollback for new panes).

Planned:

- Declarative KDL layout files (tabs, nested splits, floating/stacked panes,
  initial commands, templates, parameters, project layouts, layout CLI load/
  replace/export).
- Scoped options (project/session/window/pane), imports, variables, keybinding
  and theme configuration, plugin declarations.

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

Planned:

- Sync input across pane groups, activity/silence/content monitoring,
  advanced status formats, search history and regex copy mode, automatic
  session resurrection, advanced window grouping.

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
