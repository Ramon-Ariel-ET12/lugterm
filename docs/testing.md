# Testing and Quality Strategy

Testing is part of implementation, not a final phase. Every behavior change
needs a test at the lowest layer that can fail; a few real end-to-end paths
verify the whole stack.

## Current tests (Phase 0 + CLI modernization)

- Unit tests beside modules: identifiers and parsing (`lugterm-sdk`), API
  version compatibility, capability names and serde, plugin metadata
  validation, SDK errors, path resolution/overrides, doctor check aggregation
  and colored/JSONL rendering, CLI parsing, global options, alias resolution,
  catalog/alias uniqueness, command help rendering, suggestions, output format
  and color policy, broken-pipe handling, and logging filters.
- End-to-end CLI tests in `tests/cli.rs` (55 tests): root/no-arg/`--help`/`help`
  behavior, `help --all`, help for every registered command dynamically derived
  from `commands --all --json`, alias-equivalent help, help scoping for
  `--help`/`-h` before later tokens, nested group and leaf help, suggestions for
  unknown commands/options, JSON and JSONL schemas, stdout/stderr separation,
  JSON mode detection with `--` and short clusters, `--config`/`--socket`
  doctor overrides (including missing HOME), global option placement and
  validation, `--` handling, color/TTY/`NO_COLOR`/`TERM=dumb` behavior,
  verbose/quiet logging behavior, completions and aliases for all four shells
  (including every alias extern for Nushell), man pages for every registered
  command and retained examples, broken-pipe success, planned-command
  `not_implemented` errors, and human-only output rejection.

Run:

```sh
cargo test --workspace --all-targets
```

## Strategy by layer (planned phases)

- **Unit:** pure helpers and state machines — identifiers, dimensions, layout
  arithmetic, input decoding, protocol DTOs. Property tests for invariants such
  as non-overlapping layout rectangles.
- **Domain:** pane/session/window lifecycle, focus, split/close/resize, target
  resolution, layout invariants, command validation, deterministic error codes.
  Assert observable state, not private fields.
- **Config/layout parser:** fixtures for defaults, unknown keys, invalid
  values, duplicate IDs, impossible sizes, and diagnostics with line/column.
  Snapshot resolved configuration and diagnostics; test parser/formatter
  idempotence.
- **IPC protocol:** codec tests for full frames, byte-at-a-time input, multiple
  frames per read, truncated length prefixes, oversized frames, invalid UTF-8,
  malformed payloads, unknown message types, and missing fields. Version
  negotiation in both directions, stable error codes, request correlation,
  cancellation, and disconnects mid-frame/mid-request. Keep golden wire
  fixtures.
- **PTY integration:** allocate a real pseudo-terminal, set explicit dimensions,
  and drive the master without an interactive terminal. Cover prompt output,
  binary bytes, large output without deadlock, resize/`SIGWINCH`, Ctrl-C/Ctrl-D,
  EOF handling, child exit, and terminal restoration.
- **Terminal compatibility:** raw byte fixtures asserting the resulting screen
  model (grid text, cursor, attributes, scrollback, title, modes): SGR,
  cursor movement, erase/scroll regions, alternate screen (`1049`), mouse
  modes (`1000/1002/1003/1006` + SGR), bracketed paste (`2004`), focus
  (`1004`), OSC titles/hyperlinks/clipboard policy (`0/2/8/52`), DCS/APC,
  malformed/truncated sequences, combining/wide Unicode, and REP. Use semantic
  assertions and curated screen snapshots.
- **CLI against a real server:** start the binary in an isolated runtime
  directory, wait for a readiness handshake, then assert exit status, stdout,
  stderr, socket state, and shutdown. Never auto-start against a real user
  socket in tests.
- **Aliases and completions:** table-test alias equivalence and conflicts;
  snapshot generated completion scripts (normalizing version/path noise).
- **Concurrency and reconnection:** attach/detach storms, input and resize
  storms, server restart, reconnect backoff and resync without duplicated
  output or lost input. Use barriers and authoritative-state waits, not sleeps.
- **Fuzzing:** targets for KDL config, layout parsing, IPC frame decoding, and
  terminal escape parsing; assert no panic, hang, or unbounded allocation; fuzz
  arbitrary chunk boundaries for IPC; seed corpora from fixtures.
- **Plugin SDK:** manifest/capability validation, version negotiation,
  lifecycle, error returns, teardown with a mock host; fixture plugin end-to-end;
  malformed plugins, version mismatch, crashes, and cleanup.

## Deterministic harness practices

- Every test uses a unique `TempDir`; pass explicit `HOME`, `XDG_*`, and
  `LUGTERM_*` overrides to child processes. Never mutate process-global env in
  parallel tests.
- Place sockets in short temporary runtime directories; one socket per test.
- Wait for protocol readiness or state, not fixed delays; wrap waits in bounded
  helpers with clear failure output.
- Start servers in their own process group and kill/reap the group on drop.
  Close PTY masters. Redirect child output to bounded files, printed on failure.
- Pin `TERM`, `COLORTERM`, locale, timezone, and terminal dimensions. Disable
  network, telemetry, or update checks in tests.
- Fixture layout: `tests/common/mod.rs` for guards/helpers,
  `tests/fixtures/{config,layouts,ipc,term,plugins}/`, and `tests/snapshots/`.
  Keep fixtures small and named by behavior.

## CI gates

`.github/workflows/ci.yml` runs on pushes to `main` and pull requests:

| Job | Command |
|---|---|
| Format | `cargo fmt --all -- --check` |
| Clippy | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Check | `cargo check --workspace --all-targets --all-features --locked` |
| Test | `cargo test --workspace --all-targets --all-features --locked` on Linux, macOS, Windows |
| Docs | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked` |

Later phases add dependency auditing (`cargo-deny`), doctests, and a scheduled
fuzz smoke job (nightly, non-blocking for unrelated PRs). CI uses debug builds
for PR tests, caches Cargo artifacts, runs jobs concurrently, and avoids broad
OS/feature matrices.

## Definition of Done

- Implementation follows the architecture with no unnecessary abstractions,
  dead code, or duplicated business logic.
- Appropriate tests exist and pass; bug fixes include a regression test.
- `cargo fmt --check`, Clippy with `-D warnings`, `cargo check`, tests, and
  docs build pass.
- Documentation and changelog are updated; known limitations are documented.
- Tests pass from a clean environment with no network, leaked children, or
  unstable environment assumptions.

## Failure modes to guard against

1. Time-based waits, shared sockets, and leaked child processes.
2. Mock-heavy tests that never cross real socket, process, or PTY boundaries.
3. Brittle snapshots of raw escape bytes or logs instead of screen/state
   semantics.
4. Happy-path-only IPC tests without version skew, partial frames, limits, or
   malformed payloads.
5. Ambient environment leakage (real HOME/XDG, locale, timezone).
6. Untested exit paths: server crashes, reconnect races, child exits, plugin
   failures, and broken feature combinations.
