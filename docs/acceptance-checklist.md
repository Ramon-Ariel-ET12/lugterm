# Feature Acceptance Checklist

Status reflects the current tree. A feature is complete only when implemented,
tested, formatted/linted, documented, and reviewed.

## Phase 0 — Foundation — Done

- [x] Cargo workspace with `lugterm` and `lugterm-sdk`.
- [x] Stable identifiers, typed errors/exit codes, logging, XDG path resolution.
- [x] Standard Clap CLI with nested help, aliases, global options, completions.
- [x] `doctor` diagnostics (human/JSON, read-only, config/socket overrides).
- [x] SDK boundary types with API versioning, capabilities, metadata, errors.
- [x] CI formatting, Clippy, check, tests, docs build.
- [x] Documentation distinguishes implemented and planned features.

## Phase 1 — Runtime foundation — Done

- [x] Server starts/stops, enforces single instance, removes socket on exit.
- [x] Versioned framed Unix-socket IPC with handshake, correlation, limits.
- [x] PTY spawn, shell/command execution, resize propagation (`SIGWINCH`),
  child exit reaping, process-group termination.
- [x] VT emulation: SGR/truecolor/256 color, cursor/erase/scroll, alternate
  screen, scrollback, Unicode width, status queries, mode tracking.
- [x] Input/output forwarding, terminal responses back to PTY, cleanup of
  processes on pane/window/session close and server shutdown.
- [x] Background server auto-start and foreground `server run`.

## Phase 2 — Core domain — Partial

- [x] Sessions: new/list/attach/detach/switch/rename/close, export/import,
  groups, stable IDs, target resolution by name/index/id.
- [x] Windows: new/list/select/rename/close/reorder/move between sessions.
- [x] Panes: split, close, focus (direction/next/prev/last), swap, move, zoom,
  resize, list, capture, send text/stdin/keys, hide/show, mark.
- [x] Last pane closes window; last window closes session; process exit cascade.
- [x] Named buffers: list/show/set/paste/delete.
- [x] Atomic-ish export/import of topology/cwd/commands with fresh spawn.
- [ ] Copy mode, vim selection, clipboard, incremental/regex search/history.
- [ ] Automatic session resurrection across server restarts.

## Phase 3 — TUI — Partial

- [x] Attach client renders pane content, status bar, window list, cursor.
- [x] Raw mode/alternate screen with restoration on detach/error.
- [x] Prefix keybindings (detach/window/split/focus/close/zoom), configurable
  leader key.
- [x] Terminal resize events propagate; multi-client smallest-size policy.
- [ ] Ratatui widgets/themes/borders/mouse/keybinding tables/which-key/command
  palette/copy-mode UI.

## Phase 4 — Layouts and configuration — Partial

- [x] KDL config parsing/validation with `file:line:column` diagnostics for
  `leader`, `shell`, `scrollback`, `hooks`.
- [x] `config path/show/get/validate`, `server reload` of config hooks/leader/
  shell.
- [ ] Declarative KDL layouts (tabs, floating/stacked panes, templates,
  parameters, project layouts), scoped options/imports/variables, keybinding
  and theme configuration.

## Phase 5 — CLI and automation — Partial

- [x] Canonical commands, aliases and shortcuts dispatching the same operations.
- [x] Global options before/after subcommands, nested `--help`, usage errors,
  `--` handling, conflict/validation checks.
- [x] JSON output, JSON errors on stderr, stable exit codes, prompt/`--yes`
  safety behavior in TTY, non-blocking non-interactive mode.
- [x] Shell completions for Bash/Zsh/Fish/Nushell; doctor; status.
- [x] Hooks list/add/remove/test; pane capture; buffers; stdin sending.
- [ ] Batch command execution/chaining, format engine, dynamic completions,
  event subscription streaming on a persistent control connection.

## Phase 6 — Advanced functionality — Partial

- [x] Session export/import, session groups, multi-client attach with resize
  policy, reconnect after detach, marked panes, hide/show/zoom.
- [ ] Synchronize input, activity/silence/content monitoring, advanced status
  formats, copy-mode search history, automatic resurrection, window groups.

## Phase 7 — Plugin ecosystem — Partial

- [x] SDK boundary types/versioning/capabilities/metadata/errors.
- [ ] Plugin runtime host (sidecar JSON-RPC), lifecycle, permissions, host
  services, status-bar/navigation/automation extensions, examples/tests.

## Phase 8 — Production readiness — Planned

- [ ] Benchmarks/performance tuning under load.
- [ ] Fuzz targets and scheduled fuzzing for config/IPC/terminal parsers.
- [ ] Windows named-pipe IPC and ConPTY parity.
- [ ] Optional TCP transport, packaging/install scripts, release automation,
  expanded diagnostics/metrics.

## Verification gates

- [x] `cargo fmt --all -- --check`
- [x] `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- [x] `cargo check --workspace --all-targets`
- [x] `cargo test --workspace --all-targets`
- [x] `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps`
- [x] Native PTY/runtime integration tests.
- [x] tmux black-box comparison tests (when tmux is installed).
