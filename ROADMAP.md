# Lugterm Roadmap

Status legend: **Done**, **Partial**, **Planned**.

The roadmap is delivered incrementally; `main` stays buildable after every
phase. A feature listed in a later phase is not an implemented feature.

## Phase 0 — Project foundation — Done

- Cargo workspace with `lugterm` and `lugterm-sdk`.
- Stable identifiers, structured errors, logging, XDG path resolution.
- CLI framework with canonical command tree, aliases, quick commands, global
  options, root/nested help, `help --all`, `commands` catalog, man pages,
  deterministic suggestions, and completions for Bash/Zsh/Fish/Nushell.
- Operational `doctor`, `completion`, `commands`, `help`, and `man` commands;
  planned runtime commands registered with explicit `not_implemented` errors.
- SDK foundation: API version, identifiers, capabilities, metadata, errors.
- Tests, CI (fmt, Clippy, check, test, docs), and documentation.
- Git repository and GitHub delivery.

Deliverable: a clean, compiling, tested Rust foundation.

## Phase 1 — Runtime foundation — Planned

- Server lifecycle and authoritative state actor.
- Versioned IPC protocol over Unix domain sockets with framing, correlation,
  handshake, and peer-credential checks.
- PTY allocation, process supervision, resize, signals, cleanup.
- VT emulation (ANSI/OSC, true color, 256 color, Unicode, alternate screen,
  scrollback, mouse, bracketed paste, focus reporting).
- Input/output forwarding and client lifecycle foundations.
- Structured integration tests using real pseudo-terminals and an isolated server.

Deliverable: a working client-server terminal runtime.

## Phase 2 — Core domain — Planned

- Sessions, windows, panes with stable IDs, focus management, split/resize,
  swap/move/zoom, groups.
- Target resolution and the shared application command layer.
- Command queue, validation, and structured results.
- Basic persistence and atomic snapshots.
- Session lifecycle, multiple clients, read-only clients.
- Copy mode foundation, buffers, capture/export.

Deliverable: a functional terminal multiplexer core.

## Phase 3 — TUI — Planned

- Ratatui renderer and crossterm input.
- Pane rendering, frames, focus indicators, status bar, tab bar, mode indicator.
- Themes, borders, icons, temporary messages.
- Keyboard system: configurable bindings, modal modes, leader key, key
  sequences, named tables, context-sensitive bindings, conflict detection.
- Command palette and which-key.

Deliverable: a usable, keyboard-driven interface driven entirely by the
server's authoritative state.

## Phase 4 — Layouts and configuration — Planned

- KDL configuration: imports, variables, scoped options, validation with file
  and line diagnostics, runtime reload, CLI overrides, generation, inspection.
- Layout engine: declarative KDL layouts, predefined and user layouts, nested
  layouts, proportional and fixed sizing, tabs, floating and stacked panes,
  responsive breakpoints, parameters, templates, serialization.
- Config-driven keybindings, themes, hooks, and plugin declarations.

Deliverable: a configurable terminal multiplexer with declarative layouts.

## Phase 5 — CLI and automation — Partial

Implemented (CLI contract and discoverability):

- Full hierarchical command framework, canonical names and aliases, quick
  commands, global options, and argument validation for every planned group.
- Root/nested help, `help --all` generated reference, `commands [--all]`
  human/JSON/JSONL catalog, deterministic suggestions, contextual help hints.
- Bash, Zsh, Fish, and Nushell completions including aliases and options;
  generated roff man pages (`lugterm man`).
- JSON/JSONL output framework (used by `doctor` and `commands`), structured
  errors on stderr, stable exit codes, color/TTY/NO_COLOR handling, broken-pipe
  handling.

Still planned:

- Executing session/window/pane/buffer/config/server/hook/status operations.
- Target resolution runtime, batch execution, stdin commands, command chaining.
- Format engine, hooks, pane capture/buffers operations, output redirection.
- Dynamic completion of live targets and event subscriptions; automation and
  wait primitives.

Deliverable: comprehensive CLI control and automation.

## Phase 6 — Advanced functionality — Planned

- Session resurrection, session and window groups, export/import.
- Disconnect recovery and reconnect resync.
- Copy mode search (incremental and regex), search history, line selection,
  internal copy buffers, clipboard integration.
- Activity, silence, and content monitoring.
- Advanced status formats and environment management.
- Synchronize input, marks, hidden/restored panes, adaptive layouts.

Deliverable: advanced multiplexer capabilities.

## Phase 7 — Rust plugin ecosystem — Planned

- `lugterm-sdk`: typed plugin API, versioned events and host services.
- Out-of-process plugin host over stdio JSON-RPC.
- Discovery, configuration, lifecycle, permissions, crash isolation, reload.
- Status bar extensions, navigation, session information, automation, custom UI
  where supported.
- Example plugins, SDK documentation, contract tests.

Deliverable: a usable Rust-native plugin development interface.

## Phase 8 — Production readiness — Planned

- Performance optimization, resource budgets, benchmarks.
- Concurrency, recovery, and reconnection testing; fuzzing.
- Windows named-pipe IPC and ConPTY support; protocol parity tests.
- Optional opt-in TCP transport extension.
- Security review, packaging, install scripts, man pages, release automation.
- `doctor` expansion, state/config/option inspection, metrics/profiling.

Deliverable: a production-ready foundation for Lugterm.
