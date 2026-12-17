# Lugterm

Lugterm is a modern, keyboard-first terminal multiplexer written in Rust. It
combines the operational capabilities of traditional terminal multiplexers —
persistent sessions, windows, panes, scripting, and external control — with a
polished keyboard-driven interface, declarative KDL layouts, and a Rust-native
plugin SDK.

> **Status: Phase 0 (foundation).** The workspace, CLI skeleton, diagnostics,
> path resolution, SDK boundary, tests, and CI are implemented. Session, PTY,
> IPC, TUI, layout, and plugin runtime features are planned and tracked in
> [ROADMAP.md](ROADMAP.md). See [Implemented vs planned](#implemented-vs-planned)
> before relying on any capability.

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
| `lugterm doctor` (human and JSON) | Implemented |
| `lugterm completion bash\|zsh\|fish\|nushell` | Implemented |
| Structured errors, exit codes, tracing setup | Implemented |
| Plugin API foundation (version, capabilities, metadata, errors) | Implemented (types only) |
| CLI command groups for sessions/windows/panes/config/server | Planned (Phase 5, CLI grammar specified in [docs/cli.md](docs/cli.md)) |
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

## Quick start (Phase 0)

```sh
lugterm --version
lugterm doctor            # human-readable environment check
lugterm doctor --json     # machine-readable report
lugterm completion bash > /tmp/lugterm.bash
lugterm completion zsh  > /tmp/_lugterm
lugterm completion fish > /tmp/lugterm.fish
lugterm completion nushell > /tmp/lugterm.nu
```

`doctor` inspects the resolved configuration, data, cache, state, and socket
paths, reports whether a server socket is present, and checks terminal
environment variables. It never creates directories or modifies files. It exits
`0` for `ok` or `warn` and `1` for a failed check.

## CLI overview

Implemented now:

```sh
lugterm doctor
lugterm completion <bash|zsh|fish|nushell>
lugterm --json <command>     # JSON output or JSON errors on stderr
lugterm -v <command>         # verbose diagnostics on stderr (LUGTERM_LOG also honored)
```

The planned command grammar follows the pattern
`lugterm <domain> <verb> [arguments] [flags]`:

```sh
lugterm session new dev
lugterm session list
lugterm session attach dev
lugterm attach dev          # short alias
lugterm window new backend
lugterm pane split --direction down --size 30%
lugterm pane capture -t dev:api --scrollback --lines 500
lugterm batch -t dev - < commands.txt
lugterm -o json status
```

The full target command tree, aliases, targeting syntax, output schema, and
exit-code contract are documented in [docs/cli.md](docs/cli.md). Commands other
than `doctor` and `completion` are not yet implemented.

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
- [docs/cli.md](docs/cli.md) — CLI grammar, aliases, targeting, output, and exit codes.
- [docs/configuration.md](docs/configuration.md) — planned KDL configuration and layouts.
- [docs/testing.md](docs/testing.md) — test strategy, harness, and CI gates.
- [docs/plugin-sdk.md](docs/plugin-sdk.md) — SDK status, versioning, capabilities, and runtime plan.
- [docs/acceptance-checklist.md](docs/acceptance-checklist.md) — phase-by-phase acceptance criteria.
- [CONTRIBUTING.md](CONTRIBUTING.md) — development workflow and quality gates.
- [CHANGELOG.md](CHANGELOG.md) — notable changes.

## License

MIT — see [LICENSE](LICENSE).
