# Contributing to Lugterm

Lugterm is a Rust terminal multiplexer built independently. Contributions are
welcome.

## Ground rules

- **Independent engineering.** Do not inspect, clone, or copy source code from
  tmux, Zellij, or any other multiplexer. Product capabilities and public
  documentation are fine references; source code is not.
- **Stable Rust only.** Do not introduce nightly-only features.
- **Keep dependencies minimal.** A new dependency needs a concrete
  justification in its pull request and, when relevant, a note in
  [ARCHITECTURE.md](ARCHITECTURE.md).
- **No fake functionality.** Do not expose commands or APIs that are not
  implemented and tested. Update the status tables in `README.md` and
  `ROADMAP.md` when capabilities change.
- **Single source of truth.** Domain rules belong in the domain/application
  layer, not in the CLI or TUI. IPC transports messages and contains no
  business logic.
- **No `unwrap()` / `expect()` in production paths.** Use structured errors
  with context. Tests may allow them locally with `#![allow(...)]`.
- **No `unsafe`.** The workspace forbids it; if a future platform boundary
  requires it, document and justify it explicitly.

## Development setup

1. Install stable Rust (1.88 or newer) and Git.
2. Build and test:

   ```sh
   cargo build --workspace
   cargo test --workspace --all-targets
   ```

3. Run the binary:

   ```sh
   cargo run -- doctor
   cargo run -- completion bash
   ```

## Required checks

Every change must pass:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check --workspace --all-targets
cargo test --workspace --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps
```

Do not suppress warnings or ignore failing tests to make CI green. Fix the
cause or document a known limitation in an issue.

## Testing expectations

- Add behavioral tests at the lowest layer that can fail.
- Add integration tests in `tests/` for CLI behavior against the real binary.
- Use deterministic fixtures: isolated `HOME`/XDG directories, explicit socket
  paths, fixed terminal dimensions, and bounded timeouts. Never rely on a real
  interactive terminal or fixed sleeps.
- Clean up child processes and temporary directories; a failed test must not
  leak servers or PTYs.
- Bug fixes include a regression test that failed before the fix.
- Parser, protocol, configuration, and terminal-emulation changes include
  malformed-input coverage and, where available, fuzz corpus updates.

## Code style

- `rustfmt` defaults; run `cargo fmt --all`.
- Keep functions focused; avoid premature abstractions.
- Use strong newtypes for identifiers and domain states.
- Prefer explicit ownership and message passing over shared mutable state.
- Document public items and non-obvious decisions; avoid commentary noise.
- Keep CLI and TUI on the shared application command layer.

## Commit messages

Use conventional prefixes:

```text
feat: add session creation command
fix: handle stale control socket
refactor: split layout solver from renderer
test: cover IPC partial frames
docs: document keybinding modes
chore: update CI cache
ci: add fuzz smoke job
```

Use the repository's configured Git identity; do not pass placeholder
author/committer identities.

## Pull requests

- Describe what changed, why, and what was tested.
- Include the commands you ran and their results.
- Note partially implemented features and known limitations explicitly.
- Update documentation and the changelog for user-visible changes.
- Keep `main` coherent and buildable.
