# Contributing to Lugterm

Read [`docs/README.md`](docs/README.md) for the internal engineering guide and
[`docs/workspace.md`](docs/workspace.md) for crate ownership/dependency rules
before making structural changes.

## Ground rules

- Preserve the independent implementation: do not inspect, copy, or wrap tmux or
  Zellij source code. tmux may be used only as a black-box comparison in isolated
  tests; production code must never invoke it.
- Keep presentation out of engine/config/protocol crates and do not introduce
  dependency cycles. Shared behavior belongs in libraries, not the binary entry
  point.
- No `unsafe` (workspace-forbidden) and no production `unwrap`/`expect`/`todo`/
  `dbg!` (workspace Clippy denies). Do not suppress warnings or hide failing
  tests.
- Keep documentation truthful: public behavior in `web/`, internal architecture
  in `docs/`, and implementation status only in [`docs/status.md`](docs/status.md).
- Use the configured Git identity; never commit with a placeholder identity.

## Quality gates

Run before committing:

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked
cargo test --workspace --doc --all-features --locked
```

Website changes (`web/`):

```sh
cd web
bun install --frozen-lockfile
bun run check
bun run build
bun run verify
```

See [`docs/development.md`](docs/development.md) for focused test commands,
snapshot regeneration, website workflows, and CI/deployment details.

## Changes and tests

- Add tests at the owning layer: unit tests in crates, CLI tests for user
  commands, runtime PTY/IPC tests for process/socket behavior, TUI PTY tests for
  input/mode/focus/rendering behavior, and deterministic snapshots for layout
  changes. Mark Unix-only or Linux-only assertions explicitly with `cfg`.
- Update docs alongside behavior changes. Do not claim unimplemented behavior as
  available; mark planned/partial features honestly.
- Use conventional commit prefixes (`feat:`, `fix:`, `refactor:`, `docs:`,
  `test:`, `chore:`). Keep commits focused.
- Do not force-push or reset unrelated work. Verify the working tree and remote
  state before pushing.
