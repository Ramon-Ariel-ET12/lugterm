---
title: Installation
description: Build Lugterm from source with stable Rust and verify your environment.
---

## Requirements

- Stable Rust **1.88 or newer** (edition 2024).
- Git.
- A Unix-like system for the server and attach client: Linux is the primary
  validated platform; macOS is supported. Windows builds currently provide
  local CLI/config/doctor commands only.
- Optional: `tmux` is used only as a black-box reference by the test suite when
  available. Lugterm never invokes tmux at runtime.

No tagged binary releases are published yet. Install from the current source.

## Build from source

```sh
git clone https://github.com/Ramon-Ariel-ET12/lugterm.git
cd lugterm
cargo build --release -p lugterm
./target/release/lugterm --help
```

The workspace separates the binary (`apps/lugterm`) from reusable crates under
`crates/`. To install the binary into Cargo's bin directory:

```sh
cargo install --path apps/lugterm
```

## Verify the installation

Run the built-in diagnostics:

```sh
lugterm doctor
lugterm doctor --json
```

`doctor` checks paths, configuration, socket location/state, helper availability,
and tool versions without changing state. It exits `0` when checks pass, `1` when
a check fails.

## Shell completions

Completions are generated from the same Clap definition as `--help`:

```sh
# Bash
mkdir -p ~/.local/share/bash-completion/completions
lugterm completion bash > ~/.local/share/bash-completion/completions/lugterm

# Zsh
mkdir -p ~/.zfunc
lugterm completion zsh > ~/.zfunc/_lugterm

# Fish
mkdir -p ~/.config/fish/completions
lugterm completion fish > ~/.config/fish/completions/lugterm.fish

# Nushell
lugterm completion nushell > ~/.config/nushell/lugterm-completions.nu
```

For Zsh, make sure `~/.zfunc` is in your `fpath` before `compinit`.

## Where files live

| Purpose | Path | Override |
|---|---|---|
| Configuration | `$XDG_CONFIG_HOME/lugterm/config.kdl` | `--config`, `LUGTERM_CONFIG_DIR` |
| State (including runtime hooks and server log) | `$XDG_STATE_HOME/lugterm` | `LUGTERM_STATE_DIR` |
| Runtime socket directory | `$XDG_RUNTIME_DIR/lugterm` | `LUGTERM_RUNTIME_DIR` |
| Control socket | `<runtime dir>/lugterm.sock` | `--socket`, `LUGTERM_SOCKET` |
| Data / cache | `$XDG_DATA_HOME/lugterm`, `$XDG_CACHE_HOME/lugterm` | `LUGTERM_DATA_DIR`, `LUGTERM_CACHE_DIR` |

Lugterm does not require a configuration file; defaults apply when none exists.
Next: [start your first session](/lugterm/getting-started/first-session/).
