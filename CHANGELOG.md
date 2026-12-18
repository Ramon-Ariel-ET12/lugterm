# Changelog

All notable changes to Lugterm are documented here.

## [Unreleased]

### Changed

- Simplified the CLI to standard Clap help and a single command definition.
  Removed the custom `commands`, `help` registry, `man`, planned-command
  machinery, and redundant global flags. Commands are now fully operational
  rather than marked planned.
- Global options are now `--config`, `--socket`, `--json`, `-v/--verbose`,
  `-t/--target`, and `-y/--yes`; all commands accept them before or after the
  subcommand.

### Added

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
  - Interactive attach client with pane rendering, status bar, configurable
    leader key, prefix keybindings, resize handling, multi-client smallest-size
    policy, detach/reconnect, and terminal raw-mode restoration.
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
