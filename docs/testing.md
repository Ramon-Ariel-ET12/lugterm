# Testing and quality strategy

Lugterm tests real process, PTY, socket, and TUI behavior with isolated temporary
environments. No developer server state, tmux configuration, or network access
is used.

## Test architecture by layer

### Unit tests (inside `crates/*` and `apps/lugterm/src`)

Current tree: **210 unit tests** across packages:

| Package | Count | Focus |
|---|---:|---|
| `lugterm-terminal` | 11 | VT parsing, cursor/erase/scroll, scrollback, viewport top-line tracking across scroll/alt screen, structured history rows/revision/wrap flags, width-reflow of wrapped logical lines and wide characters, alt screen, SGR/ANSI rendering, DSR response, modes/title, resize |
| `lugterm-layout` | 13 | Splits, geometry, directional nested resize, adjacent-sibling exchange, same-orientation compensation, per-leaf minimum clamps and feasible narrow allocations, grow→shrink and alternating-cycle reversibility, geometry tiling invariants, focus navigation, swap/remove, size parsing |
| `lugterm-config` | 21 | Strict KDL parsing/validation, UI/theme/status/manager/activity, keybindings/conflicts, get/show round-trips, default transparent theme |
| `lugterm-protocol` | 2 | Request/response serialization round trips |
| `lugterm-engine` | 25 | Sessions/windows/panes, window selection/reorder/relative shift/contiguous close renumbering, directional resize/swap/move-same-and-cross-window with process/pane identity, resize round-trip/snapshot geometry consistency, viewport-top-line and PaneHistory/revision/wrapped-row snapshot propagation, seeded 250-step invariant stress, buffers, groups, hooks, export/import, cascade, targets, resize/reload, activity parsing/fallback rules, shell-descendant process-group inspection |
| `lugterm-runtime` | 4 | IPC framing round trip/limits, socket path override, concurrent pushed-frame/request-frame cancellation safety |
| `lugterm-tui` | 95 | Canvas/ANSI/theme fallback/transparency, shared geometry/status/border/header/tiny-canvas matrix, Unicode wide-cell cursor normalization, shared PaneDocument/text model (word/line motions, wrapped logical selection, literal/Unicode/whole-word search, 10k-row scrollback scaling and incremental prefix cache, match spans), renderer headers/status allocation/window tabs/overlays/compact layouts, scroll/visual/search document rendering and cursor/search highlights, 39-action keymap resolution, manager navigation/search/prompts/confirm/recovery, five public modes + transient contexts, leader no-timeout/direct grow-shrink/prompt, per-pane scroll persistence/new-output anchoring, visual motions/find/visible-line/page/selection/copy/search round-trip, search options/navigation/history/state preservation, active-confirm snapshot refresh, help coverage |
| `lugterm-sdk` | 19 | API version compatibility, IDs, capabilities, metadata, errors |
| `apps/lugterm` | 20 | App error/exit/JSON rendering, doctor checks, logging filters, leader parsing, normal key escape/control/arrow encoding |

Unit tests avoid implementation-only assertions where possible: they exercise
state transitions, rendered output invariants, parsing diagnostics, and protocol
shapes.

### Integration tests (`apps/lugterm/tests`)

Current tree: **76 integration tests** (Unix-gated where noted):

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
  external updates/running marker (Linux), no-timeout leader feedback/Escape/
  cancel/custom keymap, transparent vs explicit theme, five-mode PTY workflow
  (direct resize, transient command, SCROLL→SEARCH→SCROLL→NORMAL, VISUAL line
  copy, terminal search), session/window selectors, seeded mode/window stress.
- `snapshots.rs` (22): deterministic plain-text renderer snapshots stored in
  `apps/lugterm/tests/snapshots/*.txt`. Regenerate intentionally with
  `UPDATE_SNAPSHOTS=1 cargo test -p lugterm --test snapshots`.
- `tmux_compare.rs` (2, `#![cfg(unix)]`): optional black-box comparison against
  an installed `tmux` (isolated `TMUX_TMPDIR`, unique `-L`, `-f /dev/null`,
  base indices set to 1). Skips cleanly when tmux is absent. Production code
  never invokes tmux.
- `tmux_tui.rs` (10, `#![cfg(unix)]`): tmux-hosted black-box TUI workflows using
  `tmux_harness`: starts the real binary inside isolated detached tmux sessions,
  drives keys with `send-keys`, captures rendered frames plain and ANSI
  (`capture-pane -e`), reads host cursor metadata
  (`display-message` cursor_x/y/flag), resizes with `resize-window`, and
  cross-checks authoritative CLI JSON pane geometry/content rectangles. Covers
  SCROLL history top/bottom/line/new-output anchoring/search/repeat and
  per-pane position preservation; terminal SEARCH query/options/repeated
  matches/Unicode/wraparound/highlights/cursor/scroll navigation; VISUAL text
  cursor motions/word/line selection/copy/wrapped logical lines/Unicode wide
  cells/viewport auto-scroll/resize; semantic selection comparison against an
  isolated tmux Copy Mode reference (`select-line`/`select-word`); direct Leader
  grow/shrink exact reversibility, transient resize prompt, terminal-resize
  tiling, nested alternating resize cycles and external mutations; no-timeout
  leader/Escape/transient-overlay ownership/repeated leader actions; statusline
  Unicode/many windows; and VISUAL↔SEARCH selection preservation. Skips cleanly
  when tmux is unavailable.

### Test harness isolation

`apps/lugterm/tests/common/mod.rs` creates a unique temp root per test with
`config/`, `data/`, `state/`, `cache/`, `run/` directories and a unique socket,
clears the environment, sets `HOME`, `SHELL=/bin/sh`, `TERM`, temp XDG variables,
`LUGTERM_SOCKET`, and passes `--socket`. `TestEnv::drop` stops any live server
and removes the directory. PTY harnesses in runtime/TUI tests spawn the real
compiled binary in a real PTY, capture output, and restore/verify termios state.

## Platform gating

- `runtime.rs`, `tui.rs`, `tmux_compare.rs`, and `tmux_tui.rs` are Unix-only
  (`#![cfg(unix)]`); tmux-based suites additionally skip when tmux is absent.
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
- TUI/input modes: add to `tui.rs` with `AttachPty` and virtual screen or to
  `tmux_tui.rs` for rendered-terminal workflows via isolated tmux; test focus
  ownership, key routing, cancellation, resize, and interaction with external
  CLI mutations. Prefer event-based waits over fixed sleeps.
- Release validation: run `scripts/validate-release-tui.sh` after any Release
  build; it stops/restarts an isolated server, verifies its PID/executable, and
  runs the TUI suites with `LUGTERM_TEST_BIN`.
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
