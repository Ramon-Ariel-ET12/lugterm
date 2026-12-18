# Changelog

All notable changes to Lugterm are documented here.

## [Unreleased]

### Changed

- The default attach leader key is now `Alt+Space` (`leader "M-space"`).
  `C-b` and other C-/M-letter or space leaders remain configurable.
- Simplified the CLI to standard Clap help and a single command definition.
  Removed the custom `commands`, `help` registry, `man`, planned-command
  machinery, and redundant global flags. Commands are now fully operational
  rather than marked planned.
- Global options are now `--config`, `--socket`, `--json`, `-v/--verbose`,
  `-t/--target`, and `-y/--yes`; all commands accept them before or after the
  subcommand.

### Added

- TUI usability, modal modes, window navigation, and terminal integration:
  - Status-bar window list with `index:name`, active brackets/emphasis,
    running-pane `*` marker, configurable `max-windows` (active kept visible
    with `+N` overflow), compact index-only mode, and direct keyboard navigation
    via leader `n`/`p`, leader `1`-`9`, and the Window Select overlay; updates
    from CLI, Manager, and keyboard mutations immediately.
  - `lugterm connect [SESSION]` / `lugterm c` attaches to an existing session or
    creates and attaches when missing, reuses the active/latest or generated
    default session when unnamed, auto-starts the server, and reports clear
    errors; JSON output, help, completions, and docs updated.
  - Visible leader mode (`LEADER` status + pending toast), optimistic valid-key
    feedback, unknown-key feedback, configurable timeout with expiry feedback,
    double-leader cancellation, and no forwarding of leader sequences to shells.
  - Configurable leader-prefix keybindings (`ui.keybindings`) with duplicate
    validation and `timeout-ms`; help overlay generated from the active keymap.
  - Keyboard-first workspace modes without the Manager: Session Select
    (`create/switch/rename/close`), Window Select (`create/select/rename/close/
    reorder/move`), Resize mode (grow/shrink), Visual pane selection (`Enter`
    focus, `s` swap), Copy/scrollback mode (`Space` selection, `y`/`Enter` copy
    to `copy` buffer), Command mode with parser/errors, and Manager search
    shortcut (`leader /`).
  - Status-bar mode coverage for `NORMAL`, `LEADER`, `COMMAND`, `VISUAL`,
    `SEARCH`, `COPY`, `RESIZE`, `SESSION SELECT`, `WINDOW SELECT`, `PROMPT`,
    `CONFIRM`, `MANAGER`, and `HELP` labels, all routed without input leaks.
  - Event-driven redraw refinements: unchanged manager poll responses do not
    redraw, optimistic action feedback, timeout/flash expiry redraws only when
    state changes.
  - Transparent default theme: terminal default foreground/background plus ANSI
    accents (no full-screen opaque background by default); explicit theme
    backgrounds still paint; terminal-native reverse video preserved.
  - Fixed background server auto-start to run in its own process group so a
    closing controlling terminal does not SIGHUP and kill the server.
  - Added PTY tests for connect, window-list navigation/overflow, leader
    feedback/timeout/custom bindings, visual/resize/command/copy/search,
    selectors, transparent/explicit backgrounds, and seeded mode-switch stress;
    new deterministic snapshots for the new overlays/modes.

- Modern TUI redesign and customizable visual system:
  - Card-based panes with rounded/square/minimal/hidden borders, responsive
    contextual headers (focus indicator, title priority, configurable fields,
    ellipsis truncation), marked/zoom badges, and compact borderless fallback.
  - Minimal bottom status bar (configurable top/hidden) with mode, session,
    window, activity, pane-count, connection, and leader components; configurable
    ordering, labels/icons, separator, colors, and narrow-terminal behavior.
  - Theme presets (default/minimal/dark/light/high-contrast), per-property color
    overrides, named/ANSI/hex colors, truecolor/256/16/mono fallbacks, and live
    reload via `server reload`.
  - OS-backed process activity (`IDLE`/`RUNNING`/`UNKNOWN` plus model support for
    exit/error/waiting/busy) and configurable exact-name agent rules.
  - Scrollable keyboard-shortcut help overlay opened with leader+`?`
    (`LUGTERM HELP`), listing workspace and manager shortcuts with the
    configured leader, scrollable on compact terminals, owning focus while open.
  - Floating **Lugterm Manager** (`prefix m`): Sessions, Windows, Panes, Actions;
    ranked fuzzy search; prompts with validation; close confirmations; session/
    window switching; pane focus/split/zoom/resize/close; window reordering;
    quick actions; authoritative polling and selection recovery; focus ownership
    and restoration; compact/tiny terminal fallbacks; error feedback.
  - Runtime protocol additions: `ManagerState`/`PaneSelect` requests, manager DTOs,
    pane activity/content-frame metadata, active window index, and snapshot UI
    configuration.
  - Config/CLI support for `ui { ... }` plus `config get ui.*` and validation
    diagnostics.
  - PTY manager test suite (`tests/tui.rs`), deterministic plain-text snapshots
    (`tests/snapshots.rs`), and seeded manager/render stress coverage.

- Full multiplexer runtime:
  - Async Unix-socket server with versioned framed JSON IPC, handshake,
    request correlation, snapshots, and graceful shutdown.
  - Background server auto-start, `server start/run/stop/restart/reload/status`.
  - PTY-backed panes using `portable-pty` with shell/command execution,
    reader/wait threads, resize propagation, process-group termination, and
    cleanup.
  - VT terminal model (`vte` + `unicode-width`): ANSI escapes, SGR/256/true
    color, alternate screen, scrollback, cursor/erase/scroll regions, titles,
    bracketed-paste/cursor-key modes, and DSR/DA responses.
  - Sessions (new/list/attach/detach/switch/rename/close/export/import/groups),
    windows (new/list/select/rename/close/reorder/move), panes (split/close/
    focus/swap/move/zoom/resize/list/capture/send text/stdin/keys/hide/show/
    mark), buffers (list/show/set/paste/delete).
  - Interactive attach client with card-based pane rendering, responsive status
    bar, configurable leader key, prefix keybindings including manager open,
    resize handling, multi-client smallest-size policy, detach/reconnect, and
    terminal raw-mode restoration.
  - KDL configuration (`leader`, `shell`, `scrollback`, hooks) with strict
    validation and line/column diagnostics, `config path/show/get/validate`,
    and `server reload`.
  - Hooks with config/runtime persistence, event environment variables,
    asynchronous execution, and `hook test`.
  - JSON responses and JSON errors on stderr, stable exit codes, interactive
    TTY confirmation with `--yes`, shell completions for Bash/Zsh/Fish/Nushell.
- Tests:
  - Native runtime integration tests using real PTYs to cover server lifecycle,
    sessions/windows/panes, process output/input, splitting/resizing, attach/
    detach/reconnect, multiple clients, buffers/groups/hooks, export/import,
    config reload, and process cleanup.
  - Black-box comparison tests against an isolated tmux server for
    session/window lifecycle and pane split/focus/resize/input/capture/close.
  - CLI help/alias/config/completion tests and unit tests for terminal, layout,
    config, engine, protocol, and IPC.

## 0.1.0 — Phase 0 foundation

- Initial workspace, SDK crate, diagnostics, path resolution, CLI framework,
  tests, CI, and documentation.
