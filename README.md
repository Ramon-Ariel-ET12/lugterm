# Lugterm

Lugterm is a modern, keyboard-first terminal multiplexer written in Rust. It
provides persistent sessions, windows, and panes backed by real PTY processes, a
scriptable CLI, a versioned server/client IPC architecture, strict KDL
configuration, a focused modern TUI, and a Rust-native plugin SDK boundary.

Lugterm is an independent implementation. It is informed by the public
workflows of tmux and Zellij, but it does not wrap, embed, or invoke either at
runtime. tmux is used only as an optional black-box reference in isolated
comparison tests.

## Status

Version **0.1.0** is currently built and installed from source; no tagged
binary release or crates.io package has been published yet. The core
multiplexer runtime, CLI, TUI/workspace modes, configuration, hooks, buffers,
groups, export/import, and tests are operational. Platform support and planned
features are tracked in the single authoritative matrix:
[`docs/status.md`](docs/status.md).

Highlights available now:

- Background Unix-socket server with versioned JSON IPC, auto-start, graceful
  shutdown, and PTY process-group cleanup.
- Sessions, windows, panes, layouts, zoom, resize, cursors, scrollback, hooks,
  buffers, groups, and session export/import.
- Card-based TUI with responsive headers, OS-backed activity/agent inspection,
  transparent terminal-default appearance, theme presets/overrides, and a
  live status bar with a navigable window list.
- Exactly five public interaction modes — `NORMAL`, `LEADER`, `SCROLL`,
  `VISUAL`, and `SEARCH` — with prompts, confirmations, selectors, command input,
  Manager, and Help as transient overlays. Visible leader mode (`Alt+Space`
  default) has no keybinding timeout and 39 configurable leader-prefix actions
  including repeatable directional grow/shrink; workspace management never
  requires separate pane/window/session/resize modes.
- Zellij-inspired `SCROLL` history browsing with preserved per-pane positions
  and new-output anchoring; tmux-style `VISUAL` text cursor, character/word/line
  selection, wrapped lines, Unicode, vi motions, and copy to the `copy` buffer;
  literal terminal `SEARCH` with query/results phases, highlighting, n/N,
  case/whole-word/wrap options, and state-preserving transitions.
- CLI with `connect`/`c` attach-or-create, canonical commands, aliases, nested
  help, JSON output, stable exit codes, shell completions, and `doctor`.
- Public documentation website in [`web/`](web/) (Astro + Starlight + Bun).

Not yet available: plugin host/runtime, declarative layout files, floating
panes, configurable non-prefix modal keys, which-key/command palette, mouse
support, automatic resurrection, Windows IPC/ConPTY, or remote TCP transport.

## Installation

Requirements: stable Rust 1.88+ and Git. Linux is the primary validated
platform; macOS is supported. Windows builds provide local commands only.

```sh
git clone https://github.com/Ramon-Ariel-ET12/lugterm.git
cd lugterm
cargo build --release -p lugterm
./target/release/lugterm doctor
# or install:
cargo install --path apps/lugterm
```

## Quick start

```sh
lugterm doctor
lugterm connect dev          # attach to dev, creating it if missing (alias: c)

# From another terminal
lugterm session list
lugterm window new logs -t dev
lugterm pane split -t dev --direction down --size 30%
lugterm pane capture -t dev:1.2 --scrollback --lines 100

# Inspect configuration
lugterm config path
lugterm config show
lugterm config validate

# Manage the server
lugterm server start
lugterm server reload
lugterm server stop --yes
```

Inside the attach client, <kbd>Alt</kbd>+<kbd>Space</kbd> (`leader "M-space"`)
is the default leader. Press it to see `LEADER` in the status bar, then:
`?` help, `m` Lugterm Manager, `d` detach, `c` new window, `n`/`p`/`b`
next/previous/last window, `1`–`9` select window, `<`/`>` move window,
`t` rename window, `&` close window, `%`/`"` split right/down, `h/j/k/l` focus,
`H/J/K/L` grow pane, `{`/`(`/`)`/`}` shrink pane from left/down/up/right,
`o/O/;` cycle panes, `M` move pane, `x` close pane (confirm), `z` zoom,
`r` transient resize prompt, `v` visual text selection, `[` scroll history,
`:` transient command prompt, `/` terminal scrollback search, `s` Session
Select, `w` Window Select. Manager search remains separate inside the Manager.
Pending leader state has no timeout: press `Esc` to cancel. In `SCROLL`: `j/k`,
`Ctrl+d/u`, `Ctrl+f/b`, `g/G`, `/` search, `v` visual, `Esc` exit preserving
position. In `VISUAL`: vi motions (`0/$ w/b/e g/G H/M/L f/F ;/, 1-9` counts,
`Ctrl+d/u/f/b`), `Space`/`v`/`V`/`W` character/line/word selection, `y` copy,
`c` clear, `/` search, `Esc` clear/exit. In `SEARCH`: type query, `Enter`
results, `n/N` matches, `c/w/r` case/whole-word/wrap, `/` new query, `Esc`
restore previous mode. The status bar lists windows (`[active]` with brackets,
`*` running, `+N` overflow) and keeps active names visible in tight widths. By
default Lugterm leaves the terminal background transparent.

## Repository layout

```text
apps/lugterm/           binary + CLI/attach/diagnostics composition + integration tests
crates/lugterm-sdk/     public plugin SDK foundation
crates/lugterm-terminal/ pure VT screen model
crates/lugterm-layout/  binary split tree, geometry, focus, resize
crates/lugterm-config/  strict KDL config, paths, UI/theme/keymap settings
crates/lugterm-protocol/ IPC/activity DTOs
crates/lugterm-engine/  authoritative state machine + activity inspection
crates/lugterm-runtime/ PTY/process, IPC framing, server, client
crates/lugterm-tui/     pure presentation: canvas, theme, renderer, Manager, modes
docs/                   internal engineering documentation
scripts/                developer validation (validate-release-tui.sh)
web/                    public documentation website (Astro/Starlight/Bun)
```

See [`docs/workspace.md`](docs/workspace.md) for crate responsibilities and the
dependency graph.

## Development

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets --all-features --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --all-features --locked
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps --locked
cargo test --workspace --doc --all-features --locked
```

Per-crate tests and focused suites:

```sh
cargo test -p lugterm-config
cargo test -p lugterm-tui
cargo test -p lugterm --test runtime
cargo test -p lugterm --test tui
cargo test -p lugterm --test snapshots
cargo test -p lugterm --test cli
```

Website (Bun 1.4.5; see [`web/README.md`](web/README.md)):

```sh
cd web
bun install --frozen-lockfile
bun run dev       # http://localhost:4321/lugterm/
bun run check
bun run build
bun run verify
bun run preview
```

Deployment uses `.github/workflows/pages.yml` to publish `web/dist` to GitHub
Pages at <https://ramon-ariel-et12.github.io/lugterm/>. Pages must be configured
with Source: GitHub Actions.

## Documentation

- Public user documentation: <https://ramon-ariel-et12.github.io/lugterm/> and
  [`web/`](web/)
- Internal engineering docs index: [`docs/README.md`](docs/README.md)
- Authoritative implementation status: [`docs/status.md`](docs/status.md)
- Change history: [`CHANGELOG.md`](CHANGELOG.md)
- Contributing: [`CONTRIBUTING.md`](CONTRIBUTING.md)

## License

MIT — see [`LICENSE`](LICENSE).
