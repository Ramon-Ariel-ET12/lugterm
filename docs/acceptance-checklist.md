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

- [x] Window list in status bar with index/name, active emphasis/brackets,
  running marker, `max-windows` overflow (`+N`, active kept visible), compact
  index-only presentation, direct keyboard navigation (leader `n`/`p`, `1`-`9`,
  window selector), immediate updates for CLI/Manager mutations.
- [x] `connect`/`c` CLI command attaches existing or creates+attaches missing,
  defaults to active/new session, auto-starts server in its own process group,
  clear errors for invalid names/startup failures, help/completions/docs.
- [x] Visible leader mode (`LEADER` status + pending toast), immediate feedback
  for valid actions, unknown-key and timeout feedback, no shell forwarding.
- [x] Keyboard-first management without Manager: session selector
  (new/switch/rename/close), window selector (new/select/rename/close/reorder/
  move), direct window index switching, resize mode, visual pane selection/swap,
  copy mode, command mode, search shortcut, scrollable help reference.
- [x] Configurable leader-prefix keymap (`ui.keybindings`) with duplicate
  detection, timeout, and help generated from the active keymap.
- [x] Modal status/routing for actual modes: NORMAL, LEADER, COMMAND, VISUAL,
  COPY, RESIZE, SESSION SELECT, WINDOW SELECT, PROMPT, CONFIRM, SEARCH, MANAGER,
  HELP. Non-existent modes are not displayed.
- [x] Default transparent terminal background (terminal default colors + ANSI
  accents, no explicit full-screen background SGR); explicit theme backgrounds
  still paint; reverse video default preserved; theme/reload fallbacks.
- [x] Card-based pane borders (rounded/square/minimal/hidden), responsive
  headers with focus/title priority, truncation, marked/zoom badges.
- [x] Focused vs unfocused pane distinction via color, weight, and non-color
  symbols; compact borderless fallback for tiny panes.
- [x] Minimal bottom status bar (configurable top/hidden) with mode, session,
  window, pane count, activity, connection; configurable components/order/
  labels/icons/separator/colors; narrow-terminal drop behavior.
- [x] Mode indicators for actual modes (NORMAL/MANAGER/SEARCH/PROMPT/CONFIRM)
  with configurable labels and theme colors.
- [x] Theme presets (default/minimal/dark/light/high-contrast) and property
  overrides; truecolor/256/16/mono fallbacks; live config reload.
- [x] OS-backed process activity (idle/running/unknown) and configurable agent
  process rules, independent of rendering.
- [x] Floating Lugterm Manager: Sessions/Windows/Panes/Actions, fuzzy ranked
  search, keyboard navigation, prompts with validation, destructive
  confirmations, create/rename/close/switch/focus/split/zoom/resize/reorder,
  quick actions, empty/error states, compact fallback.
- [x] Manager authoritative state sync, stable selection recovery, focus
  ownership/restoration, no input forwarding while open, duplicate-key event
  protection, graceful server shutdown/process exit/stale-target failures.
- [x] Attach client raw-mode/alternate-screen restoration, resize propagation,
  multi-client smallest-size policy, prefix keybindings, configurable leader.
- [ ] Full widget framework/mouse support, configurable manager/modal
  keybindings beyond leader-prefix actions, which-key/command palette,
  copy-mode regex search/system clipboard, floating panes, status format
  templates/refresh intervals.

## Phase 4 — Layouts and configuration — Partial

- [x] KDL config parsing/validation with `file:line:column` diagnostics for
  `leader`, `shell`, `scrollback`, `hooks`, and `ui { ... }`.
- [x] `config path/show/get/validate`, `server reload` of hooks/leader/shell/
  scrollback and live UI settings (theme/status/borders/manager/activity).
- [x] Pane border/header customization, status components/labels/ordering,
  mode labels, symbols, manager geometry/border/backdrop, theme colors/presets.
- [ ] Declarative KDL layouts (tabs, floating/stacked panes, templates,
  parameters, project layouts), scoped options/imports/variables, configurable
  keybinding tables, status format templates/refresh intervals.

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
- [x] Process/agent activity inspection and floating manager with external
  state sync/failure handling.
- [x] Live window-list status/navigation and transparent default appearance.
- [ ] Synchronize input, silence/content monitoring and explicit agent
  waiting/busy integrations, advanced status formats, copy-mode search history,
  automatic resurrection, window groups.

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
- [x] Native PTY/runtime integration tests, TUI manager PTY tests, deterministic
  UI snapshots, and seeded stress tests.
- [x] tmux black-box comparison tests (when tmux is installed).
