# Lugterm

Lugterm is a modern, keyboard-first terminal multiplexer written in Rust. It
combines the operational capabilities of traditional terminal multiplexers —
persistent sessions, windows, panes, scripting, and external control — with a
polished keyboard-driven interface, declarative KDL layouts, and a Rust-native
plugin SDK.

> **Status: Phase 0 (foundation) with a modernized CLI.** The workspace,
> command-line framework, help/discovery system, completions, man pages,
> diagnostics, path resolution, SDK boundary, tests, and CI are implemented.
> Session, PTY, IPC, TUI, layout, and plugin runtime features are planned and
> tracked in [ROADMAP.md](ROADMAP.md). See
> [Implemented vs planned](#implemented-vs-planned) before relying on any
> capability; registered planned commands fail explicitly with exit code 9
> instead of pretending to work.

## Why Lugterm

Terminal multiplexers are powerful but often split into two extremes: mature
tools with scripting and persistence but dated interfaces, or modern tools with
pleasant UX but less emphasis on CLI automation. Lugterm is built around three
principles of equal weight:

1. **A polished, keyboard-first terminal experience.**
2. **A powerful, intuitive, automation-friendly CLI.**
3. **A clean, extensible architecture.**

Lugterm is engineered independently. Product capabilities are informed by the
publicly known workflows of tmux (sessions, CLI control, scripting, persistence)
and Zellij (modern TUI, KDL layouts, modal keybindings, floating and stacked
panes, plugins). No source code from either project is used or studied as an
implementation reference.

## Design goals

- **One authoritative model.** The background server owns live state; the TUI
  and CLI are clients that share one application command layer.
- **CLI-first automation.** Hierarchical canonical commands with consistent
  short aliases, predictable targets, JSON output, stable exit codes, batch
  execution, and shell completions.
- **Terminal correctness.** PTY lifecycle, VT emulation, Unicode, true color,
  mouse reporting, and interactive TUI application compatibility are treated
  as core responsibilities.
- **Declarative configuration and layouts.** KDL configuration with modular
  imports, scoped options, strict validation, and expressive nested layouts.
- **Rust-native extensibility.** A dedicated `lugterm-sdk` crate defines a
  versioned, capability-scoped plugin boundary that does not depend on unstable
  Rust ABIs.
- **Minimal, justified dependencies.** Prefer standard library and internal
  modules; keep the dependency surface small and audited.

## Implemented vs planned

| Area | Status |
|---|---|
| Workspace (`lugterm` + `lugterm-sdk`), CI, docs | Implemented |
| Stable identifiers (`SessionId`, `WindowId`, `PaneId`) | Implemented |
| XDG path resolution with `LUGTERM_*` overrides | Implemented |
| `lugterm doctor` (human, JSON, JSONL; `--config`/`--socket` overrides) | Implemented |
| `lugterm completion bash\|zsh\|fish\|nushell` (canonical commands, aliases, options) | Implemented |
| `lugterm commands [--all] [--json\|--output jsonl]` command discovery | Implemented |
| `lugterm help [COMMAND...]` and `lugterm help --all` reference | Implemented |
| `lugterm man [COMMAND...]` roff man pages | Implemented |
| Root/nested help, alias system, global options, suggestions, color/TTY/broken-pipe handling | Implemented |
| Structured errors, exit codes, tracing setup | Implemented |
| Plugin API foundation (version, capabilities, metadata, errors) | Implemented (types only) |
| Session/window/pane/buffer/config/server/hook/status commands | Registered and parsed; planned — invoke returns exit 9 `not_implemented` |
| Server, IPC, PTY runtime, terminal emulation | Planned (Phase 1) |
| Core session/window/pane domain and persistence | Planned (Phase 2) |
| Ratatui TUI, keybinding system, which-key | Planned (Phase 3) |
| KDL config and layout engine | Planned (Phase 4) |
| Hooks, automation, monitoring, copy mode | Planned (Phases 5–6) |
| Plugin runtime and host integration | Planned (Phase 7) |
| Windows IPC/ConPTY, packaging, hardening | Planned (Phase 8) |

## Installation

Build from source with a stable Rust toolchain (1.88 or newer):

```sh
git clone https://github.com/Ramon-Ariel-ET12/lugterm.git
cd lugterm
cargo build --release
./target/release/lugterm --help
```

Install into Cargo's binary directory:

```sh
cargo install --path .
```

## Quick start

```sh
lugterm                   # root help, organized by implemented/planned commands
lugterm help --all        # complete generated command reference
lugterm --version
lugterm doctor            # human-readable environment check
lugterm doctor --json     # machine-readable report (or -o jsonl)
lugterm commands --all --json   # command catalog for scripts
lugterm man pane split > lugterm-pane-split.1
lugterm completion bash > ~/.local/share/bash-completion/completions/lugterm
lugterm completion zsh  > ~/.zfunc/_lugterm
lugterm completion fish > ~/.config/fish/completions/lugterm.fish
lugterm completion nushell > lugterm.nu
```

`doctor` inspects the resolved configuration, data, cache, state, and socket
paths, reports whether a server socket is present, and checks terminal
environment variables. `--config` and `--socket` override the corresponding
paths for its checks. It never creates directories or modifies files. It exits
`0` for `ok` or `warn` and `1` for a failed check.

## CLI overview

Operational commands:

```sh
lugterm doctor [--json|-o jsonl] [--config PATH] [--socket PATH]
lugterm completion <bash|zsh|fish|nushell>
lugterm commands [--all] [--json|-o jsonl]
lugterm help [COMMAND...]          # lugterm help --all for full reference
lugterm man [COMMAND...]           # roff man page on stdout
```

Global options accepted before or after commands:

```text
-t, --target <TARGET>    -o, --output <FORMAT>    --json
-q, --quiet              -v, --verbose (repeat)   -y, --yes
-f, --force              --dry-run                --color <auto|always|never>
--config <PATH>          --socket <PATH>          --timeout <TIME>
```

The command contract follows `lugterm <domain> <verb> [arguments] [options]`
with consistent short aliases:

```sh
lugterm session new dev     # canonical
lugterm new dev             # quick command
lugterm s n dev             # domain + verb aliases
lugterm session list
lugterm ls
lugterm pane split --direction down --size 30%
lugterm split --direction down
lugterm pane resize --grow right --by 10%
lugterm config validate
lugterm server status
```

Short forms dispatch the same canonical operation. Commands for sessions,
windows, panes, buffers, config, server, hooks, and status are registered and
validate their arguments, but the runtime that performs them is not implemented
yet: invoking them exits with code `9` and a clear `not_implemented` error
(JSON error on stderr with `--json`). Help, completion contracts, and man pages
are fully generated for these commands and mark them as planned.

Unknown commands and options produce deterministic suggestions, and `lugterm`
without arguments prints help and exits `0`. See [docs/cli.md](docs/cli.md) for
the full command tree, aliases, options, output schemas, exit codes, target
syntax, completion installation, and automation behavior.

## Configuration and layout examples (planned)

Lugterm will use KDL as its primary configuration format. The following
examples describe the planned syntax; **they are not parsed yet**:

```kdl
// ~/.config/lugterm/config.kdl (planned)
leader "C-a"

keybindings {
    mode "normal" {
        bind "h" { pane focus left }
        bind "l" { pane focus right }
        bind "s" { pane split --direction down }
        bind "z" { pane zoom }
    }
}

status {
    left "{session} : {window}"
    right "{time}"
}

theme name="catppuccin-mocha"
```

```kdl
// dev.kdl (planned)
layout name="dev" {
    tab name="editor" {
        pane size="60%" command="hx ."
        pane size="30%" {
            split direction="down" {
                pane command="cargo test"
                pane command="cargo watch -x check"
            }
        }
        pane size="10%" { stack }
    }
    tab name="logs" {
        pane command="journalctl -f"
    }
}
```

See [docs/configuration.md](docs/configuration.md) for the current design
sketch and [ROADMAP.md](ROADMAP.md) for delivery phases.

## Plugin SDK overview

`lugterm-sdk` is a separate crate that defines the public Rust API for plugins.
Phase 0 establishes its foundation:

- `ApiVersion` and `API_VERSION` with major/minor compatibility rules.
- Stable identifiers (`SessionId`, `WindowId`, `PaneId`).
- Capability declarations (`state_read`, `status_bar`, `events`, ...).
- `PluginMetadata` validation against a host API version.
- Structured `SdkError` values.

The planned runtime uses an out-of-process plugin host (sidecar process over
stdio JSON-RPC) so plugins are crash-isolated, versioned independently, and not
tied to Rust's unstable ABI. The protocol is deferred to Phase 7; see
[docs/plugin-sdk.md](docs/plugin-sdk.md).

## Development

Requirements: stable Rust (1.88+), Git. The workspace contains the application
package `lugterm` and the `lugterm-sdk` crate.

```sh
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --all-features --no-deps
```

See [CONTRIBUTING.md](CONTRIBUTING.md), [ARCHITECTURE.md](ARCHITECTURE.md),
and [docs/testing.md](docs/testing.md).

## Testing

Unit tests live beside modules; end-to-end CLI tests live in `tests/cli.rs` and
run the compiled binary with a cleared environment for determinism. Run
`cargo test --workspace --all-targets`. CI runs formatting, Clippy, checks,
tests, and documentation on Linux, macOS, and Windows.

## Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — module boundaries, concurrency, IPC, and plugin runtime decisions.
- [ROADMAP.md](ROADMAP.md) — phased delivery plan and status.
- [docs/cli.md](docs/cli.md) — CLI reference: status, grammar, aliases, global options, output, exit codes, target syntax, completions, and man pages.
- [docs/configuration.md](docs/configuration.md) — planned KDL configuration and layouts.
- [docs/testing.md](docs/testing.md) — test strategy, harness, and CI gates.
- [docs/plugin-sdk.md](docs/plugin-sdk.md) — SDK status, versioning, capabilities, and runtime plan.
- [docs/acceptance-checklist.md](docs/acceptance-checklist.md) — phase-by-phase acceptance criteria.
- [CONTRIBUTING.md](CONTRIBUTING.md) — development workflow and quality gates.
- [CHANGELOG.md](CHANGELOG.md) — notable changes.

## License

MIT — see [LICENSE](LICENSE).
