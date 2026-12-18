# Testing and Quality Strategy

Lugterm tests real runtime behavior with isolated processes, PTYs, sockets, and
temporary directories. No network access or developer tmux/server state is used.

## Test suites

- **Unit tests (`src/**`)**: terminal emulation (text, cursor/clear, scrollback,
  alternate screen, colors/ANSI rendering, DSR response, modes/title, resize),
  layout split/geometry/focus/resize/swap, KDL config parsing/validation
  including UI/theme/status/manager/activity, canvas/ANSI/theme color fallback,
  manager navigation/search/selection recovery/prompts/confirmations/repeat-key
  handling, configurable keymap parsing/conflicts, workspace modes (leader,
  selectors, prompts, confirmations, command parser, visual, copy, resize),
  renderer headers/window-list status/overlays/compact layouts/transparent
  background, activity parsing and agent rules, engine operations (sessions, windows, panes, buffers, zoom,
  hide, export/import, groups, hooks), IPC framing, protocol round trips, error
  codes, paths, logging filters, and doctor rendering.
- **CLI tests (`tests/cli.rs`)**: no-argument help and exit 0, `--help`/`-h`,
  nested help, alias help equivalence, Clap usage errors and JSON usage errors,
  global option placement, doctor human/JSON, KDL config commands and error
  locations, completions for Bash/Zsh/Fish/Nushell, and `connect`/`c`
  attach-or-create non-interactive/error/help/completion coverage.
- **Native runtime tests (`tests/runtime.rs`, Unix)** run the compiled binary
  with an isolated environment and include:
  - server start/idempotency/auto-start/stop, socket/process cleanup;
  - session/window/pane CRUD, aliases, targeting by name/index/id;
  - real PTY process output, stdin/key/text sending, independent panes,
    process-exit cascade and last-pane/last-window/session cleanup;
  - split/focus/resize/swap/zoom/hide/show/mark/move and scrollback capture;
  - interactive attach through `portable-pty`: rendering, input forwarding,
    resize propagation, prefix detach, reattach to the same process, terminal
    raw-mode restoration, prefix window creation and splitting;
  - multiple attached clients with smallest-size policy and session switching;
  - CLI `session detach`, buffers, groups, hooks, export/import, config reload;
  - server restart and server shutdown killing child process groups.
- **TUI/manager PTY tests (`tests/tui.rs`, Unix)** run the real binary in a
  `portable-pty` terminal and replay rendered ANSI into a virtual screen. They
  cover pane cards/headers/status modes, OS-backed process/agent activity,
  manager focus ownership/restoration (external focus change, removed focused
  pane, no input forwarding), search/ranking/resize at compact sizes, manager
  create/rename/close/confirm/reorder/split/zoom/resize/focus actions, external
  CLI state sync and stale-target errors, server shutdown with manager open,
  process exit while open, repeated open/close stability, UI config reload,
  help overlay shortcuts/scrolling/focus ownership, long/Unicode names on small
  terminals; leader mode visibility/invalid/expired/valid feedback and custom
  keybindings; window-list rendering, active/running markers, leader index/
  next/previous navigation, external rename/create/close/reorder/move updates
  and overflow; visual pane focus/swap, resize grow/shrink, command execution
  and errors, copy-mode scrollback/selection/buffer copy, session/window
  selectors and prompts/confirmations; default transparent background and
  explicit theme colors with terminal restoration; `connect`/`c` PTY
  attach-or-create; seeded rapid mode/window-switching stress.
- **UI snapshot tests (`tests/snapshots.rs`, `tests/snapshots/*.txt`)** render
  deterministic plain-text frames for workspace cards, focused pane, minimal
  border/status, manager sessions/search/windows/panes/actions/prompt/confirm,
  empty state, compact terminal, error state, help overlay (normal/compact),
  window-list overflow, visual mode, leader mode, session/window selectors,
  command mode, and copy mode. Regenerate intentionally with
  `UPDATE_SNAPSHOTS=1 cargo test --test snapshots`.
- **Model stress tests** run seeded pseudorandom manager key/data/section
  sequences and random render sizes, asserting valid selection indices, unique
  IDs, bounded frame dimensions, and no panics.
- **tmux black-box comparisons (`tests/tmux_compare.rs`, Unix)**: when `tmux` is
  installed, executes tmux against an isolated `TMUX_TMPDIR` and `-L` socket
  with `-f /dev/null` and 1-based window/pane indices enabled. Compares
  user-visible behavior for session/window lifecycle and pane split, focus,
  resize, input, capture, and close. The tmux server is always killed in a Drop
  guard. Lugterm never invokes tmux in production code; if tmux is unavailable
  the test prints a skip note.
- **SDK tests (`lugterm-sdk`)**: identifier parsing/serde, API version
  compatibility, capability names/serde, metadata validation, error formatting.

## Determinism practices

- `TestEnv` creates a unique temp root with isolated `HOME`, XDG dirs, and
  socket, clears the environment, sets `SHELL=/bin/sh` and fixed `TERM`.
- Readiness and output are polled with bounded timeouts; no fixed sleeps are
  used for assertions.
- Attach tests run the client in a real `portable-pty` pair; output is collected
  by a reader thread into a shared buffer.
- Every server is stopped in `TestEnv::drop`; tmux servers are killed and temp
  dirs removed on drop.

## Required checks

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps
```

Run the runtime/tmux tests with `--test-threads=1` when debugging timing, though
they are designed to run in parallel with isolated sockets/processes.

## Definition of Done

- Behavior is tested at the lowest useful layer; runtime behavior has native
  end-to-end coverage rather than parser-only checks.
- Formatting, Clippy with `-D warnings`, check, tests, and docs build pass.
- Documentation matches the implemented CLI/runtime and clearly marks
  unimplemented roadmap features.
