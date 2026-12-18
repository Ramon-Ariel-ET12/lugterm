# Feature Acceptance Checklist

This checklist tracks verifiable acceptance criteria per phase. A feature is
complete only when its criteria are met, tested, formatted, linted, documented,
and reviewed. Status markers reflect the repository state; anything not marked
**Done** is not implemented.

## Phase 0 — Foundation — Done

- [x] Cargo workspace contains the `lugterm` application and `lugterm-sdk`.
- [x] Stable identifiers with parsing, display, and serde tests.
- [x] Structured error type with stable error codes and exit-code mapping.
- [x] Structured logging to stderr with `LUGTERM_LOG` / `--verbose`.
- [x] XDG path resolution with overrides and deterministic unit tests.
- [x] `lugterm doctor` human, JSON, and JSONL output; `--config`/`--socket`
      overrides; read-only; correct exit codes.
- [x] `lugterm completion` for Bash, Zsh, Fish, and Nushell, including aliases
      and options.
- [x] Modernized CLI discovery: root/no-argument help, nested help for every
      command, `help --all`, `commands [--all]` human/JSON/JSONL, generated man
      pages, alias-aware suggestions, and global options before/after commands.
- [x] Planned command groups registered with full parsing/validation and
      explicit exit-9 `not_implemented` errors; never advertised as operational.
- [x] SDK boundary established with API version, capabilities, metadata,
      identifiers, and errors, covered by unit tests.
- [x] End-to-end CLI tests use the compiled binary with isolated environments.
- [x] CI runs formatting, Clippy, check, tests, and docs build.
- [x] Documentation distinguishes implemented, partially implemented, and
      planned features.
- [x] Git repository initialized; remote delivery verified.

## Phase 1 — Runtime foundation — Planned

- [ ] Server starts, stops, and enforces a single instance per user/runtime dir.
- [ ] Versioned, framed IPC handshake with peer-credential checks and size
      limits passes protocol tests (partial frames, malformed payloads, version
      mismatch, disconnect).
- [ ] PTY spawn, resize, signal delivery, child reaping, and process-group
      cleanup work with no leaked processes.
- [ ] VT emulation passes conformance fixtures: SGR/truecolor/256 color,
      cursor/erase/scroll regions, alternate screen, scrollback, Unicode
      width/grapheme clusters, mouse modes, bracketed paste, focus reporting,
      OSC titles/hyperlinks/clipboard policy, malformed sequences.
- [ ] Input encoding and output forwarding work in real shells (bash/zsh/fish)
      and interactive TUI applications, tested via pseudo-terminals.
- [ ] Client detach leaves the server and processes running; reconnect
      foundations exist.

## Phase 2 — Core domain — Planned

- [ ] Sessions, windows, and panes support create, close, rename, list, focus,
      and stable IDs that survive reorder/reload.
- [ ] Target resolution by ID, name, index, direction, and search; ambiguous
      targets fail with actionable errors before mutation.
- [ ] Split, close, resize, swap, move, zoom, mark, hide/restore, and
      pane-to-window conversion behave correctly with defined auto-size vs
      manual-resize precedence.
- [ ] Layout tree serializes and restores topology; snapshots are atomic and
      corrupt files are rejected.
- [ ] Multiple clients share authoritative state; read-only clients cannot
      mutate; smallest-client resize policy is verified.
- [ ] Copy mode supports vim navigation, character/line selection, clipboard,
      incremental and regex search with history, capture, and export.
- [ ] Internal buffers support create, list, show, set, paste, delete, save,
      and load.

## Phase 3 — TUI — Planned

- [ ] Attach renders panes, frames, status bar, tab bar, focus/mode indicators,
      and temporary messages; detach exits cleanly without stopping sessions.
- [ ] Keyboard system supports configurable bindings, modal modes, leader key,
      key sequences/chords, named tables, inheritance, overrides,
      context-sensitive bindings, command chaining, temporary modes, vim-style
      navigation, and layout support.
- [ ] Keybinding conflict detection reports ambiguous chords.
- [ ] Which-key displays available commands after leader or configured sequence;
      command palette exposes the same command registry.
- [ ] Themes, borders, icons, widgets, configurable status bar, optional mouse
      support, and responsive rendering work on resize.
- [ ] Floating and stacked panes are usable from the keyboard.

## Phase 4 — Layouts and configuration — Planned

- [ ] KDL configuration supports imports, variables, global/project/session/
      window/pane scopes, keybindings, themes, hooks, plugins, and layouts.
- [ ] Validation reports file, line, and column; invalid reload leaves the
      running server healthy.
- [ ] `config show --effective`, `config get`, `config validate`, and
      generation work; CLI overrides apply per invocation.
- [ ] Layout engine supports predefined and user layouts, nested layouts,
      proportional and fixed sizes, tabs, pane initial commands, floating and
      stacked panes, responsive dimensions, templates, parameters, project
      layouts, runtime replacement, CLI loading, and serialization.
- [ ] Layout/config golden tests cover precedence and reload semantics.

## Phase 5 — CLI and automation — Partial

CLI grammar, discoverability, and shell integration (implemented):

- [x] Canonical command tree with documented, tested, completion-covered
      aliases and quick commands; no silent prefix inference.
- [x] Root help, no-argument success, nested help for every group and leaf,
      `help --all` generated reference, and `commands [--all]` catalog.
- [x] Global options accepted before/after subcommands with validation;
      consistent short flags; structured usage errors with suggestions/hints.
- [x] Human, JSON, and JSONL framework for operational commands (`doctor`,
      `commands`), structured JSON errors on stderr, and exit-code contract
      including `not_implemented` (9) for planned commands.
- [x] Bash, Zsh, Fish, and Nushell completions including aliases and options;
      generated roff man pages; TTY/`NO_COLOR`/`--color` and broken-pipe handling.
- [x] Planned commands explicitly marked in help/catalog and never report
      success while their runtime is missing.

Automation and operational commands (planned; blocked on runtime phases):

- [ ] Consistent target resolution at runtime, interactive prompts on TTY, and
      non-interactive automation without prompts for destructive operations.
- [ ] Batch execution, stdin commands, command chaining, command queue, and
      conditional execution.
- [ ] Format engine with variable expansion and conditionals; pane capture and
      redirect output; buffers and environment management.
- [ ] Hooks for session, window, pane, layout, attach/detach, focus, and
      environment events, with before/after phases, conditions, environment
      allowlist, bounded timeouts, and no deadlock under nested commands.
- [ ] Activity, silence, and content monitoring with bounded cost.
- [ ] Dynamic completion of live targets (sessions, windows, panes, buffers,
      config keys) against the running server.

## Phase 6 — Advanced functionality — Planned

- [ ] Session resurrection restores topology/layout/cwd/environment allowlist/
      scrollback explicitly, spawning fresh shells with a visible notice.
- [ ] Session groups, window groups, session switching, export/import
      round-trip, and disconnect recovery without duplicate panes or lost state.
- [ ] Multiple clients with read-only mode, per-client size policy, and
      consistent focus/state.
- [ ] Synchronize input across explicit pane/tab groups; marks work across
      windows/sessions; panes move across windows and sessions.
- [ ] Copy-mode search history and advanced status formats work.
- [ ] Adaptive layouts and responsive breakpoints behave per specification.

## Phase 7 — Plugin ecosystem — Planned

- [ ] `lugterm-sdk` enforces API major/minor compatibility and exposes typed,
      versioned host services.
- [ ] Out-of-process plugin host discovers configured plugins, negotiates
      capabilities, and rejects ungranted calls.
- [ ] Plugin lifecycle: start, event delivery, status bar widgets, navigation
      commands, session info, automation actions, reload, and shutdown.
- [ ] Plugin crashes and hangs are isolated with deadlines and crash-loop
      disable; server remains healthy.
- [ ] Example plugins, SDK documentation, and contract/end-to-end tests ship.

## Phase 8 — Production readiness — Planned

- [ ] Performance benchmarks and memory/frame-time budgets are documented and
      tracked; scrollback and many-pane loads stay within budget.
- [ ] Concurrency, recovery, reconnection, and fuzz tests run in CI (fuzz smoke
      scheduled); no panics, hangs, or unbounded allocations found.
- [ ] Windows named-pipe IPC and ConPTY pass protocol parity tests.
- [ ] Optional TCP transport is explicit opt-in and authenticated.
- [ ] `doctor` diagnoses binary, PTY, daemon, socket, config, and permissions;
      tracing/metrics/profiling and state/config/option inspection available.
- [ ] Packaging, install scripts, man pages, release automation, security
      review, and upgrade/migration tests complete.

## Cross-cutting quality gates

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- [ ] `cargo check --workspace --all-targets`
- [ ] `cargo test --workspace --all-targets`
- [ ] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps`
- [ ] No claims of unimplemented capabilities or compatibility with other
      multiplexers.
