# Lugterm

Lugterm is a modern, keyboard-first terminal multiplexer written in Rust. It
combines persistent sessions, windows and panes, real PTY process execution,
scriptable CLI control, KDL configuration, and a Rust-native plugin SDK boundary.

## Status

The core multiplexer runtime and CLI are implemented and operational:

- Background server with Unix-socket IPC, versioned JSON framing, and
  auto-start from client commands.
- Real PTY panes running shells or commands, terminal emulation (VT escapes,
  SGR colors, alternate screen, scrollback, cursor and status responses),
  input forwarding, resize propagation, and cleanup of child process groups.
- Sessions (create/list/attach/detach/switch/rename/close/export/import/groups),
  windows (create/list/select/rename/close/reorder/move), and panes (split,
  close, focus, swap, move, zoom, resize, list, capture, send keys/text/stdin,
  hide, show, mark).
- Modern attach TUI with bordered pane cards, responsive contextual headers,
  focus indicators, OS-backed process/agent activity, a minimal customizable
  bottom status bar with a **navigable window list** (active/running markers,
  `max-windows` overflow, compact mode), transparent terminal-default
  background by default, theme presets with true-color/256/16/mono fallbacks,
  and live `server reload` of UI settings.
- Visible **leader mode** with pending/invalid/timeout/action feedback and
  configurable leader-prefix keybindings (`ui.keybindings`).
- Keyboard-first workspace management without the Manager: Session Select
  (`leader s`), Window Select (`leader w`), direct index switching
  (`leader 1-9`), resize mode (`leader r`), visual pane selection/swap
  (`leader v`), scrollback copy mode (`leader [`), command mode (`leader :`),
  Manager search (`leader /`), and shortcut help (`leader ?`, `Alt+Space ?`).
- Floating **Lugterm Manager** (leader `m`) remains an optional visual control
  center with Sessions/Windows/Panes/Actions sections, fuzzy search, prompts
  with validation, destructive confirmations, pane split/zoom/resize, window
  reorder, authoritative state synchronization, focus restoration, and graceful
  failure/shutdown/resize handling.
- Buffers, server lifecycle commands, hooks (config and runtime), and KDL
  configuration with validation and reload.
- CLI with standard Clap help, nested `--help`, short aliases/shortcuts,
  `--json` structured output, shell completions for Bash/Zsh/Fish/Nushell, and a
  `doctor` diagnostic command.
- `lugterm-sdk` crate boundary with versioned API foundation types.

Not yet implemented (documented in [ROADMAP.md](ROADMAP.md)): declarative KDL
layout files, configurable keys inside Manager/selector/copy/visual/resize
modes, which-key/command palette, copy-mode regex search and system clipboard,
floating panes, status format templates/refresh intervals, plugins runtime/host,
Windows named-pipe IPC and ConPTY, and automatic session resurrection across
server restarts.

## Relationship to tmux and Zellij

Lugterm is engineered independently. Product capabilities are informed by the
public workflows of tmux (sessions, CLI control, scripting) and Zellij (modern
TUI, declarative layouts roadmap, configurable keybindings roadmap, plugins
roadmap). No source code from either project is used or studied as an
implementation reference. tmux is used only as a black-box testing reference in
an isolated test environment; Lugterm never invokes tmux at runtime.

## Installation

Build from source with stable Rust (1.88 or newer):

```sh
git clone https://github.com/Ramon-Ariel-ET12/lugterm.git
cd lugterm
cargo build --release
./target/release/lugterm --help
```

Or install with Cargo:

```sh
cargo install --path .
```

## Quick start

```sh
# Diagnose environment
lugterm doctor

# Attach to a session, creating it if missing (alias: lugterm c dev)
lugterm connect dev

# Create a session explicitly (interactive attach happens on a TTY unless -d)
lugterm session new dev
lugterm new dev -d

# Manage sessions/windows/panes from another terminal
lugterm session list
lugterm ls
lugterm pane split -t dev --direction down --size 30%
lugterm split --direction right
lugterm pane send -t dev:1.1 "cargo test" --enter
lugterm pane capture -t dev:1.1 --scrollback --lines 200

# Manage the server
lugterm server start
lugterm status
lugterm server reload
lugterm server stop --yes

# Attach later
lugterm attach dev
```

Inside an attached session, `Alt+Space` (`leader "M-space"`, configurable in
`config.kdl`) is the default leader and its pending state is shown immediately
in the status bar as `LEADER`: `?` shortcut help, `m` Lugterm Manager,
`: ` command mode, `/` manager search, `s` session selector, `w` window
selector, `1`-`9` select window by index, `d` detach, `c` new window,
`n`/`p` next/prev window, `%`/`"` split right/down, `h/j/k/l` or arrows focus,
`o`/`;` next/last pane, `x` close pane, `z` toggle zoom, `r` resize mode,
`v` visual pane select/swap, `[` scrollback copy mode. The bottom status bar
lists the session's windows (`[active]`, `*` running, `+N` overflow) and can be
customized or compacted. By default Lugterm leaves the terminal background
transparent; configure an explicit theme background if you want one.

In the manager, use `Tab`/`Shift-Tab` or arrows to switch between Sessions,
Windows, Panes, and Actions; `↑`/`↓` moves; `Enter` activates; `/` starts fuzzy
search; `n` creates; `r` renames; `x` closes with confirmation; `Esc` closes.
See [docs/tui.md](docs/tui.md) for the manager and visual customization guide.

## CLI overview

Canonical commands and aliases:

| Domain | Canonical | Alias | Operations |
|---|---|---|---|
| Sessions | `session` | `s` | `new`, `list`, `attach`, `detach`, `switch`, `rename`, `close`, `export`, `import`, `group` |
| Windows | `window` | `w` | `new`, `list`, `select`, `rename`, `close`, `reorder`, `move` |
| Panes | `pane` | `p` | `split`, `close`, `focus`, `swap`, `move`, `zoom`, `resize`, `list`, `capture`, `send`, `hide`, `show`, `mark` |
| Buffers | `buffer` | `b` | `list`, `show`, `set`, `paste`, `delete` |
| Config | `config` | `cfg` | `path`, `show`, `get`, `validate` |
| Server | `server` | `srv` | `start`, `run`, `stop`, `restart`, `reload`, `status` |
| Hooks | `hook` | `hk` | `list`, `add`, `remove`, `test` |
| Status | `status` | `st` | Inspect server state |
| Doctor | `doctor` | `doc` | Diagnose environment |
| Completion | `completion` | `comp` | Shell completions |

Quick shortcuts: `connect`/`c` (attach existing or create+attach), `new`, `ls`,
`attach`/`a`, `detach`, `kill`, `split`.

Global options: `--config <PATH>`, `--socket <PATH>`, `--json`, `-v/--verbose`,
`-t/--target`, `-y/--yes`, `-h/--help`, `-V/--version`.

Running `lugterm` or `lugterm --help` shows root help; `lugterm <COMMAND> --help`
shows nested help. See [docs/cli.md](docs/cli.md) for the full command reference,
target syntax, JSON output, exit codes, completions, and examples.

## Configuration

`config.kdl` supports the implemented schema, including UI/theme/status/
manager/activity customization:

```kdl
leader "M-space"
shell "/bin/bash"
scrollback 10000
hooks {
    event "session-created" { run "notify-send lugterm \"$LUGTERM_SESSION\"" }
}
ui {
    border "rounded"
    header-fields "index" "title" "process" "state"
    status {
        position "bottom"
        max-windows 4
        compact #false
        left "mode" "session" "window-list"
        right "activity" "pane-count" "connection"
    }
    keybindings {
        manager "m"
        help "?"
        timeout-ms 1500
    }
    theme { preset "default" } // transparent terminal-default background
}
```

Validate with `lugterm config validate`; inspect with `lugterm config show` or
`lugterm config get <key>` (for example `ui.status.position`,
`ui.status.max-windows`, `ui.theme.background`, `ui.keybindings.manager`,
`ui.manager.width`). `lugterm server reload` applies UI and keybinding changes
live. See [docs/configuration.md](docs/configuration.md) and
[docs/tui.md](docs/tui.md). Declarative KDL layouts remain planned.

## Plugin SDK overview

`lugterm-sdk` defines the public Rust API boundary: `API_VERSION` /
`ApiVersion` compatibility, stable identifiers (`SessionId`, `WindowId`,
`PaneId`), capability declarations, plugin metadata validation, and structured
errors. The out-of-process plugin runtime is planned for a later phase; see
[docs/plugin-sdk.md](docs/plugin-sdk.md).

## Development

Requirements: stable Rust (1.88+), Git. The workspace contains `lugterm` and
`lugterm-sdk`. On Unix, `tmux` is optional and used only by black-box comparison
tests.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps
```

Tests include:

- Unit tests for terminal emulation, layout, config/UI, canvas/theme/ANSI,
  manager logic, renderer, activity, engine, protocol, and IPC.
- CLI help/alias/config/completion and `connect`/`c` tests.
- Native end-to-end tests with real PTYs, processes, server IPC, attach client,
  resizing, detach/reconnect, multiple clients, buffers/groups/hooks,
  export/import, config reload, and cleanup.
- Dedicated TUI/manager/help/modes/window-navigation/connect PTY tests
  (`tests/tui.rs`), deterministic UI snapshots (`tests/snapshots/`), and seeded
  model/PTY stress coverage.
- tmux comparison tests running in isolated sockets when `tmux` is installed.

See [docs/testing.md](docs/testing.md) and [CONTRIBUTING.md](CONTRIBUTING.md).

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — module layout, runtime model, IPC, and decisions.
- [ROADMAP.md](ROADMAP.md) — delivery phases and status.
- [docs/cli.md](docs/cli.md) — CLI reference.
- [docs/configuration.md](docs/configuration.md) — KDL configuration schema.
- [docs/testing.md](docs/testing.md) — test strategy and coverage.
- [docs/tui.md](docs/tui.md) — pane cards, status bar, themes, Lugterm Manager.
- [docs/plugin-sdk.md](docs/plugin-sdk.md) — SDK boundary status.
- [docs/acceptance-checklist.md](docs/acceptance-checklist.md) — phase acceptance criteria.
- [CONTRIBUTING.md](CONTRIBUTING.md) — development workflow and quality gates.
- [CHANGELOG.md](CHANGELOG.md) — notable changes.

## License

MIT — see [LICENSE](LICENSE).
