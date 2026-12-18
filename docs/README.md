# Lugterm internal documentation

This directory is the engineering documentation for developers working on the
Lugterm source code. It explains the workspace, crate boundaries, runtime
internals, state machine, testing strategy, and key decisions.

Public user documentation (installation, CLI, configuration, TUI guides,
releases, compatibility) lives in the documentation website under
[`../web/`](../web/). Implementation status is maintained in a single place:
[`status.md`](status.md).

## Reading order

1. [Workspace and crates](workspace.md) — repository layout, crate
   responsibilities, dependency direction, and Cargo conventions.
2. [Architecture](architecture.md) — layer boundaries, runtime actor model, and
   end-to-end data/event flow.
3. [Runtime internals](runtime.md) — server lifecycle, IPC transport, PTY
   management, client auto-start, errors, and platform behavior.
4. [Engine, config, and presentation internals](internals.md) — authoritative
   state, layout/geometry, terminal model, configuration parser, and TUI state
   machines/input routing.
5. [Protocol](protocol.md) — versioning, framing, message families, snapshots,
   and compatibility policy.
6. [Plugin SDK](plugin-sdk.md) — the implemented SDK foundation and the planned
   out-of-process runtime.
7. [Testing](testing.md) — test architecture, suites, isolation, platform
   gating, and quality gates.
8. [Development](development.md) — local workflows for Rust and the website,
   contribution flow, and style constraints.
9. [Decisions](decisions.md) — architecture decision records and their
   consequences.
10. [Status](status.md) — the authoritative implemented/partial/planned/
    unsupported matrix and platform support.

## Scope boundary

- `docs/` describes how the source works and how to change it.
- `web/` describes how to install, configure, and use released/current behavior.
- `CHANGELOG.md` records history.
- Public pages link to `docs/status.md` instead of maintaining competing status
  lists.

## Quick verification commands

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked
cargo test --workspace --doc --all-features --locked
```

See [Development](development.md) for per-crate and website commands.
