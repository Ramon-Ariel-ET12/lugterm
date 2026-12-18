---
title: CLI overview
description: Invocation model, global options, commands, aliases, shortcuts, and completions.
---

Lugterm uses a hierarchical Clap CLI. The same definition drives parsing,
nested help, aliases, and shell completions.

```text
lugterm [OPTIONS] <COMMAND> [SUBCOMMAND] [ARGS]
```

Running `lugterm` with no arguments prints root help and exits `0`; `--help` /
`-h` and nested `--help` use standard Clap help.

## Global options

Global options are accepted before or after subcommands.

| Option | Description |
|---|---|
| `--config <PATH>` | Configuration file override |
| `--socket <PATH>` | Server control socket override |
| `--json` | Emit machine-readable JSON output |
| `-v, --verbose...` | Increase verbosity (`-v` debug, `-vv` trace; `LUGTERM_LOG` overrides) |
| `-t, --target <TARGET>` | Target session, window, pane, or group (repeatable) |
| `-y, --yes` | Skip interactive confirmation prompts |
| `-h, --help` | Print help |
| `-V, --version` | Print version |

Environment variables:

- `LUGTERM_LOG` — tracing filter override.
- `LUGTERM_SOCKET` and XDG overrides — path resolution; see
  [Configuration file](/lugterm/configuration/file/).
- `LUGTERM_SESSION`, `LUGTERM_WINDOW`, `LUGTERM_PANE` — context variables set
  for processes spawned inside panes and used as default targets when `-t` is
  omitted.

## Commands and aliases

| Command | Aliases | Operations |
|---|---|---|
| `session` | `s` | `new` (`n`), `list` (`ls`), `attach` (`a`), `detach`, `switch` (`sw`), `rename` (`rn`), `close` (`rm`), `export`, `import`, `group add/remove/list/delete` |
| `window` | `w` | `new` (`n`), `list` (`ls`), `select` (`sel`), `rename` (`rn`), `close` (`rm`), `reorder`, `move` (`mv`) |
| `pane` | `p` | `split` (`sp`), `close` (`rm`), `focus` (`f`), `swap` (`sw`), `move` (`mv`), `zoom` (`z`), `resize` (`rs`), `list` (`ls`), `capture` (`cap`), `send`, `hide`, `show`, `mark` |
| `buffer` | `b` | `list` (`ls`), `show` (`cat`), `set`, `paste`, `delete` (`rm`) |
| `config` | `cfg` | `path`, `show`, `get`, `validate` |
| `server` | `srv` | `start`, `run`, `stop`, `restart`, `reload`, `status` |
| `hook` | `hk` | `list` (`ls`), `add`, `remove` (`rm`), `test` |
| `status` | `st` | Show server status |
| `doctor` | `doc` | Diagnose environment and installation |
| `completion` | `comp` | Generate `bash`, `zsh`, `fish`, or `nushell` completions |
| `connect` | `c` | Attach an existing session, creating it first when missing |
| `new` | — | Shortcut for `session new` |
| `ls` | — | Shortcut for `session list` |
| `attach` | `a` | Shortcut for `session attach` |
| `detach` | — | Shortcut for `session detach` |
| `kill` | — | Shortcut for `session close` |
| `split` | — | Shortcut for `pane split` |

Shortcut commands and aliases dispatch the same operations as their canonical
commands. There is no automatic prefix abbreviation (`lugterm sess` is a usage
error; Clap suggests `session`).

## Server auto-start

Most commands that need the server auto-start a background server if none is
running (for example `session new`, `ls`, `connect`, `window`, `pane`, `hook`).
Exceptions:

- `server status` and top-level `status` never auto-start and exit `3` when the
  server is unavailable.
- `doctor` and `config` commands are local and never start a server.
- `server stop` and `server restart` stop or replace an existing server.

The background server runs in its own process group, logs to
`<state_dir>/server.log`, and survives the terminal that auto-started it closing.

## Shell completions

```sh
lugterm completion bash
lugterm completion zsh
lugterm completion fish
lugterm completion nushell
```

See [Installation](/lugterm/getting-started/installation/) for setup commands.

## Next

- [Sessions CLI](/lugterm/cli/sessions/)
- [Windows and panes CLI](/lugterm/cli/windows-panes/)
- [Buffers, config, server, and hooks CLI](/lugterm/cli/configuration-server/)
- [Targets, JSON output, and exit codes](/lugterm/cli/targets-output/)
