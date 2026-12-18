# Development workflows

## Prerequisites

- Stable Rust **1.88 or newer** (workspace `rust-version = "1.88"`, edition
  2024).
- Git.
- **Bun 1.4.5** for the public documentation website in `web/` (matches CI;
  `web/package.json` also declares `packageManager`).
- Optional: `tmux` for black-box comparison and tmux-driven TUI tests (skipped
  when absent), plus `python3` for the Release validation script.
- Unix-like OS for server/PTY/attach development; Linux is the primary validated
  platform, macOS supported. Windows builds are check-tested and provide local
  commands only.

## Build and run

```sh
# Debug binary for the application package
cargo build -p lugterm
./target/debug/lugterm --help

# Release binary
cargo build --release -p lugterm
./target/release/lugterm doctor

# Install into Cargo's bin directory
cargo install --path apps/lugterm
```

Useful run commands:

```sh
lugterm connect dev
lugterm doctor
lugterm config show
lugterm server start
lugterm server stop --yes
```

## Workspace commands

```sh
# All workspace targets
cargo check --workspace --all-targets --all-features --locked
cargo test --workspace --all-targets --all-features --locked

# Specific package / test suite
cargo test -p lugterm-config
cargo test -p lugterm-tui
cargo test -p lugterm --test runtime
cargo test -p lugterm --test tui
cargo test -p lugterm --test tmux_tui
cargo test -p lugterm --test snapshots
cargo test -p lugterm --test cli
cargo test -p lugterm-sdk

# Regenerate deterministic TUI snapshots after an intentional UI change
UPDATE_SNAPSHOTS=1 cargo test -p lugterm --test snapshots
```

Note: integration tests for the binary use `CARGO_BIN_EXE_lugterm` by default and
live in `apps/lugterm/tests/`. Set `LUGTERM_TEST_BIN=/absolute/path/to/lugterm` to
run the PTY/TUI/tmux harnesses against a Release binary without rebuilding test
helpers.

## Release validation and tmux harness

After building a Release binary, an already-running server still executes the
old binary. Use the isolated validation script (never point it at your default
server):

```sh
scripts/validate-release-tui.sh
```

It performs the explicit procedure:

1. `cargo build --release -p lugterm --locked`.
2. Stop any prior server listening on the dedicated validation socket under
   `${TMPDIR:-/tmp}/lugterm-release-validation-$(id -u)`, and verify its PID
   exited.
3. Start a fresh Release server there with isolated XDG/HOME/socket values.
4. Verify the server PID and executable path (`/proc/<pid>/exe` on Linux).
5. Launch a real `tmux`-hosted attach client, drive splits/focus/zoom, exercise
   SCROLL → SEARCH → SCROLL → NORMAL and VISUAL cursor movement, verify
   grow→shrink exact width reversibility through direct Leader actions,
   rename/reorder a window with `send-keys`, check `capture-pane` output and
   authoritative CLI state, and detach.
6. Run `LUGTERM_TEST_BIN=target/release/lugterm cargo test -p lugterm --test tui
   --test tmux_tui --locked` (including all five-mode, scrollback, visual
   selection, search, resize regression, tmux Copy Mode comparison, and stress
   tests).
7. Gracefully stop the validation server, verify exit, and clean up.

Repeat the script after every new Release build/fix. The tmux-driven suite
(`tmux_tui.rs`) uses an isolated `TMUX_TMPDIR`, unique socket name, and
`-f /dev/null`; it never reads the user's tmux config or touches unrelated
tmux servers, and skips cleanly when tmux is unavailable.

## Formatting, lints, and docs

```sh
cargo fmt --all
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked
cargo test --workspace --doc --all-features --locked
```

The workspace forbids `unsafe_code` and denies Clippy `dbg_macro`, `todo`,
`unwrap_used`, and `expect_used`. Do not suppress warnings or weaken lints to
work around a failure; fix the cause or document an invariant in production code
and keep test-only allowances local to tests.

## Website (`web/`)

Public user documentation is an Astro + Starlight site managed with Bun. It must
stay self-contained under `web/` and not duplicate internal `docs/`.

```sh
cd web
bun install --frozen-lockfile
bun run dev          # local preview at /lugterm/
bun run check        # astro check (Astro/TypeScript)
bun run build        # production build into dist/
bun run verify       # validates output files, base path, links, assets, Pagefind
bun run preview      # serve dist/
```

The site targets `https://ramon-ariel-et12.github.io/lugterm/` (`base:
/lugterm`, `site: https://ramon-ariel-et12.github.io`). Override with
`BASE_PATH`/`SITE_URL` for local experiments; pages use explicit `/lugterm/`
links and `verify` checks they stay under the base path. Do not add npm/pnpm/yarn
lockfiles; `bun.lock` is authoritative.

### Deployment workflow

`.github/workflows/pages.yml` builds `web/` on pushes to `main` and manual
`workflow_dispatch`, then deploys `web/dist` with the official GitHub Pages
Actions (`configure-pages`, `upload-pages-artifact`, `deploy-pages`). Repository
Pages must be enabled with **Source: GitHub Actions**; without that setting the
deploy job fails and cannot create the site (see the workflow/report for the
exact manual action). `.nojekyll` is included in `web/public`.

`web/` uses Astro, Starlight, MDX, and Bun. The Teakit `@teakit/astra` package is
served from the private Yiplex registry (requires credentials), is not published
publicly, and is not a Starlight integration; it is therefore not a dependency.
The site uses a local accessible Starlight theme in `web/src/styles/custom.css`
and semantic native components instead.

## CI

`.github/workflows/ci.yml` runs:

- Rust format, Clippy (all targets/features, locked, `-D warnings`).
- Rust check and test matrix on Ubuntu, macOS, Windows (`--all-targets
  --all-features --locked`).
- Rust doc build with `RUSTDOCFLAGS=-D warnings` and doctests.
- Website job on Ubuntu: Bun 1.4.5, `bun install --frozen-lockfile`, `bun run
  check`, `bun run build`, `bun run verify`.

`.github/workflows/pages.yml` handles deployment to GitHub Pages (contents read,
pages write, id-token write; `github-pages` environment).

## Contribution flow

1. Make focused changes in the owning crate/app; keep presentation out of
   engine/config/protocol crates and avoid cycles.
2. Add or update tests at the appropriate layer (unit, CLI, runtime PTY, TUI
   PTY, snapshots) and update docs (`docs/` for internals, `web/` for user
   behavior, `docs/status.md` for status, `CHANGELOG.md` for notable changes).
3. Run the full quality gates and website gates locally.
4. Use conventional commit prefixes (`feat:`, `fix:`, `refactor:`, `docs:`,
   `chore:`, `test:`); use the configured repository Git identity and never a
   placeholder identity.
5. Do not inspect tmux or Zellij source code. tmux may only be used as a
   black-box test reference; Lugterm must remain independent.

See [Testing](testing.md) and [Workspace](workspace.md) for structure details.
