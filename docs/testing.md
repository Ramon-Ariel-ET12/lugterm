# Testing and quality strategy

Lugterm tests real process, PTY, socket, and TUI behavior with isolated temporary
environments. No developer server state, tmux configuration, or network access
is used.

## Test architecture by layer

### Unit tests (inside `crates/*` and `apps/lugterm/src`)

Current tree: **164 unit tests** across packages:

| Package | Count | Focus |
|---|---:|---|
| `lugterm-terminal` | 8 | VT parsing, cursor/erase/scroll, scrollback, alt screen, SGR/ANSI rendering, DSR response, modes/title, resize |
| `lugterm-layout` | 6 | Splits, geometry, focus navigation, resize/swap/remove, size parsing |
| `lugterm-config` | 21 | Strict KDL parsing/validation, UI/theme/status/manager/activity, keybindings/conflicts, get/show round-trips, default transparent theme |
| `lugterm-protocol` | 2 | Request/response serialization round trips |
| `lugterm-engine` | 17 | Sessions/windows/panes, buffers, groups, hooks, export/import, cascade, targets, resize/reload, activity parsing/fallback rules, shell-descendant process-group inspection |
| `lugterm-runtime` | 3 | IPC framing round trip/limits, socket path override |
| `lugterm-tui` | 69 | Canvas/ANSI/theme fallback/transparency, renderer headers/window list/overlays/compact layouts, keymap, manager navigation/search/prompts/confirm/recovery, workspace modes (leader, selectors, commands, visual, copy, resize), help |
| `lugterm-sdk` | 19 | API version compatibility, IDs, capabilities, metadata, errors |
| `apps/lugterm` | 19 | App error/exit/JSON rendering, doctor checks, logging filters |

Unit tests avoid implementation-only assertions where possible: they exercise
state transitions, rendered output invariants, parsing diagnostics, and protocol
shapes.

### Integration tests (`apps/lugterm/tests`)

Current tree: **66 integration tests** (Unix-gated where noted):

- `cli.rs` (12): no-arg help/exit 0, `--help`/`-h`, nested help, alias help
  equivalence, Clap usage and JSON errors, global option placement (Unix),
  doctor human/JSON, KDL config validate/get/show and UI settings, completions
  for four shells, `connect` help/alias/completion, non-interactive
  connect/create/reuse/default/validation (Unix), server-start failure clarity.
- `runtime.rs` (10, `#![cfg(unix)]`): real PTYs/processes/sockets. Server
  lifecycle/auto-start/cleanup, spawn/output/input/termination, session/window/
  pane operations, attach input/resize/detach/reattach and termios restore,
  detach/reconnect, buffers/groups/hooks/export/import/config reload, server
  shutdown kills child groups/removes socket, multiple clients smallest-size and
  session switch, send stdin/keys/scrollback capture, server restart.
- `tui.rs` (20, `#![cfg(unix)]`): PTY-driven attach client. Visual cards/status/
  raw-mode restore (activity assertions Linux-only), configurable agent
  detection/no false labels, Manager focus ownership/restoration, external focus
  changes/removed focus, search/resize, actions/external sync/stale errors/
  failures, shutdown and repeated open/close, live UI config reload, seeded
  rapid interaction/external mutation stress, process exit while open, long/
  Unicode names in small terminals, help overlay focus ownership, attached
  session closure, `connect` PTY attach-or-create, window-list navigation/
  external updates/running marker (Linux), leader feedback/timeout/cancel/custom
  keymap, transparent vs explicit theme, visual/resize/command/copy/search,
  session/window selectors, seeded mode/window stress.
- `snapshots.rs` (22): deterministic plain-text renderer snapshots stored in
  `apps/lugterm/tests/snapshots/*.txt`. Regenerate intentionally with
  `UPDATE_SNAPSHOTS=1 cargo test -p lugterm --test snapshots`.
- `tmux_compare.rs` (2, `#![cfg(unix)]`): optional black-box comparison against
  an installed `tmux` (isolated `TMUX_TMPDIR`, unique `-L`, `-f /dev/null`,
  base indices set to 1). Skips cleanly when tmux is absent. Production code
  never invokes tmux.

### Test harness isolation

`apps/lugterm/tests/common/mod.rs` creates a unique temp root per test with
`config/`, `data/`, `state/`, `cache/`, `run/` directories and a unique socket,
clears the environment, sets `HOME`, `SHELL=/bin/sh`, `TERM`, temp XDG variables,
`LUGTERM_SOCKET`, and passes `--socket`. `TestEnv::drop` stops any live server
and removes the directory. PTY harnesses in runtime/TUI tests spawn the real
compiled binary in a real PTY, capture output, and restore/verify termios state.

## Platform gating

- `runtime.rs`, `tui.rs`, `tmux_compare.rs` are Unix-only (`#![cfg(unix)]`).
- CLI tests requiring a real server are `#[cfg(unix)]`; help/config/doctor/
  completion tests run everywhere.
- Activity assertions requiring Linux `/proc` foreground detection are guarded
  with `cfg(target_os = "linux")` or `cfg!(target_os = "linux")`; visual tests on
  other Unix platforms exercise the root-command fallback and skip Linux-only
  running-marker assertions.
- CI runs `cargo check` and `cargo test` on Ubuntu, macOS, and Windows. Windows
  builds compile local commands and stubs; runtime integration tests are skipped
  by cfg.
- Cross-target checks were verified locally with `--target
  x86_64-pc-windows-gnu` and `x86_64-apple-darwin`; MSRV check with Rust 1.88
  also passes.

## Adding tests

- Pure logic: unit tests beside the module, using `#![cfg_attr(test, allow(
  clippy::unwrap_used, clippy::expect_used))]` at crate root and avoiding
  production `unwrap`/`expect`.
- CLI behavior: add to `apps/lugterm/tests/cli.rs` with `TestEnv`; assert exit
  status, stdout/stderr, and JSON shape. Mark Unix-only tests explicitly.
- Runtime/IPC/PTY: add to `runtime.rs` using `TestEnv` and real PTYs; verify
  cleanup and explicit timeouts (`wait_until`).
- TUI/input modes: add to `tui.rs` with `AttachPty` and virtual screen; test
  focus ownership, key routing, resize, and interaction with external CLI
  mutations. Prefer event-based waits over fixed sleeps.
- Deterministic layouts: add snapshot test/fixture and regenerate snapshots.
- Stress/concurrency: use seeded loops with external CLI mutations and resize
  events; keep runtime bounded (<10 s) and deterministic.
- Website: run `bun run check`, `bun run build`, `bun run verify` in `web/`.

## Required quality gates

Run from the repository root:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked
cargo test --workspace --doc --all-features --locked
```

Website gates (from `web/`):

```sh
bun install --frozen-lockfile
bun run check
bun run build
bun run verify
```

CI mirrors these gates plus a web job; deployment is handled separately by the
Pages workflow (see [Development](development.md)).
