# Lugterm CLI

Lugterm uses a conventional, hierarchical Clap CLI. Clap is the single source of
truth for parsing, nested help, aliases, and shell completions. There is no
separate command registry or discovery command.

```text
lugterm [OPTIONS] <COMMAND> [SUBCOMMAND] [ARGS]
```

Running `lugterm` with no arguments prints root help and exits `0`; `--help` /
`-h` and nested `--help` use standard Clap help.

## Global options

| Option | Description |
|---|---|
| `--config <PATH>` | Configuration file override |
| `--socket <PATH>` | Server control socket override |
| `--json` | Emit machine-readable JSON output |
| `-v, --verbose...` | Increase diagnostic verbosity (`-v` debug, `-vv` trace; `LUGTERM_LOG` overrides) |
| `-t, --target <TARGET>` | Target session, window, pane, or group (repeatable) |
| `-y, --yes` | Skip interactive confirmation prompts |
| `-h, --help` | Print help |
| `-V, --version` | Print version |

Global options are accepted before or after subcommands. `--` ends option
parsing. Environment variables:

- `LUGTERM_LOG` — tracing filter override.
- `LUGTERM_SOCKET` / XDG overrides — path resolution (see `docs/configuration.md`).
- `LUGTERM_SESSION`, `LUGTERM_WINDOW`, `LUGTERM_PANE` — context variables set
  for processes spawned inside panes; used as default targets when `-t` is
  omitted.

## Commands and aliases

| Command | Aliases | Operations |
|---|---|---|
| `session` | `s` | `new`, `list` (`ls`), `attach` (`a`), `detach`, `switch` (`sw`), `rename` (`rn`), `close` (`rm`), `export`, `import`, `group add/remove/list/delete` |
| `window` | `w` | `new` (`n`), `list` (`ls`), `select` (`sel`), `rename` (`rn`), `close` (`rm`), `reorder`, `move` (`mv`) |
| `pane` | `p` | `split` (`sp`), `close` (`rm`), `focus` (`f`), `swap` (`sw`), `move` (`mv`), `zoom` (`z`), `resize` (`rs`), `list` (`ls`), `capture` (`cap`), `send`, `hide`, `show`, `mark` |
| `buffer` | `b` | `list` (`ls`), `show` (`cat`), `set`, `paste`, `delete` (`rm`) |
| `config` | `cfg` | `path`, `show`, `get`, `validate` |
| `server` | `srv` | `start`, `run`, `stop`, `restart`, `reload`, `status` |
| `hook` | `hk` | `list` (`ls`), `add`, `remove` (`rm`), `test` |
| `status` | `st` | Show server status |
| `doctor` | `doc` | Diagnose environment and installation |
| `completion` | `comp` | Generate `bash`, `zsh`, `fish`, or `nushell` completions |
| `connect` | `c` | Attach to an existing session, creating it first when missing |
| `new` | — | Shortcut for `session new` |
| `ls` | — | Shortcut for `session list` |
| `attach` | `a` | Shortcut for `session attach` |
| `detach` | — | Shortcut for `session detach` |
| `kill` | — | Shortcut for `session close` |
| `split` | — | Shortcut for `pane split` |

Shortcut commands and aliases dispatch the same operations as their canonical
commands. There is no automatic prefix abbreviation (`lugterm sess` is a usage
error; Clap suggests `session`).

## Command reference

### Sessions

```text
lugterm session new [NAME] [-d|--detach] [--cwd PATH] [--cmd COMMAND]
lugterm session list
lugterm session attach [SESSION]
lugterm session detach [SESSION]
lugterm session switch <SESSION>
lugterm session rename <NAME> [-t SESSION]
lugterm session close [SESSION...] [-t SESSION]
lugterm session export [-t SESSION] [--to FILE] [--scrollback]
lugterm session import [FILE|-] [--name NAME]
lugterm session group add <GROUP> <SESSION>...
lugterm session group remove <GROUP> <SESSION>...
lugterm session group list
lugterm session group delete <GROUP>
```

`session new` creates a session with one window and pane. On an interactive TTY
it attaches immediately unless `-d` is given; non-interactive calls print the
created session and return. Name conflicts with existing sessions are rejected.
`session close` closes the target session(s), terminating their processes.
`export` produces a JSON document (`format: "lugterm-v1"`); `import` reads from a
file or stdin and reconstructs the session topology (windows, layouts, panes,
cwd, commands) and spawns fresh processes.

### Windows

```text
lugterm window new [NAME] [-t SESSION] [--cwd PATH] [--cmd COMMAND] [--index N] [--no-focus]
lugterm window list [-t SESSION]
lugterm window select <TARGET|next|prev|last> [-t SESSION]
lugterm window rename <NAME> [-t WINDOW]
lugterm window close [WINDOW...] [-t WINDOW]
lugterm window reorder [-t WINDOW] (--index N | --before TARGET | --after TARGET)
lugterm window move [-t WINDOW] --to-session SESSION [--index N]
```

Window indices are 1-based. `window new` focuses the new window unless
`--no-focus`. Closing the last window closes its session.

### Panes

```text
lugterm pane split [-t TARGET] [--direction right|down|left|up] [--size N|N%] [--cwd PATH] [--cmd COMMAND] [--no-focus]
lugterm pane close [PANE...] [-t TARGET]
lugterm pane focus <left|right|up|down|next|prev|last> [-t PANE]
lugterm pane swap -t PANE --with TARGET
lugterm pane move -t PANE --to WINDOW [--index N] [--before TARGET] [--after TARGET]
lugterm pane zoom [-t PANE] [--on|--off]
lugterm pane resize -t PANE (--grow DIRECTION | --shrink DIRECTION) --by N|N%
lugterm pane list [-t TARGET] [--all]
lugterm pane capture [-t PANE] [--scrollback] [--lines N] [--to-buffer NAME] [--to FILE]
lugterm pane send [-t PANE] [TEXT...] [--stdin] [--enter] [--keys KEYS]
lugterm pane hide|show|mark [-t PANE]
```

Split directions are placement words (`right`, `down`, `left`, `up`), default
`right`. Sizes accept cells (`20`) or percent (`30%`). `pane send` sends literal
text, stdin (`--stdin`), or key notation (`--keys 'C-c'`, `Enter`, `Tab`, arrows,
etc.); `--enter` appends Enter. `pane capture` prints content to stdout unless
`--to FILE` or `--to-buffer NAME` is used. Closing the last pane closes its
window (and the session if it was the last window).

### Buffers

```text
lugterm buffer list
lugterm buffer show <NAME>
lugterm buffer set <NAME> [FILE|-]      # omitted or '-' reads stdin
lugterm buffer paste <NAME> [-t PANE] [--enter]
lugterm buffer delete <NAME>...
```

Buffers are named in-server text buffers with a maximum practical size bounded
by normal input handling; they live for the server's lifetime.

### Configuration

```text
lugterm config path
lugterm config show [--effective]
lugterm config get <leader|shell|scrollback|hooks|ui.*>
lugterm config validate [FILE]
```

`config validate` reports KDL syntax and semantic errors with `file:line:column`
and exits with code `8`. `config get` accepts top-level keys and dotted UI keys
such as `ui.status.position`, `ui.theme.preset`, and `ui.manager.width`. See
[docs/configuration.md](configuration.md) and [docs/tui.md](tui.md).

### Server and status

```text
lugterm server start          # background; idempotent if already running
lugterm server run            # foreground
lugterm server stop           # stops server and terminates sessions
lugterm server restart        # stop + start
lugterm server reload         # reload configuration without dropping sessions
lugterm server status
lugterm status
```

Commands other than `server` auto-start a background server when none is
running. `server status` and top-level `status` do not auto-start and exit `3`
when unavailable. `server start` and `server restart` print the server status
(JSON with `--json`). `server restart` terminates live sessions; `reload`
applies leader, shell, scrollback limit for new panes, config hooks, and live UI
theme/status/border/manager settings to the running server.

### Hooks

```text
lugterm hook list
lugterm hook add <EVENT> --run <COMMAND>
lugterm hook remove <ID>
lugterm hook test <EVENT>
```

Events emitted by the server: `session-created`, `session-closed`,
`session-attached`, `session-detached`, `window-created`, `window-closed`,
`pane-created`, `pane-closed`. Hooks run asynchronously through `/bin/sh`-style
shell invocation with `LUGTERM_EVENT`, `LUGTERM_SESSION`, `LUGTERM_SESSION_ID`,
`LUGTERM_WINDOW`, `LUGTERM_WINDOW_INDEX`, `LUGTERM_WINDOW_ID`, `LUGTERM_PANE`,
`LUGTERM_PANE_ID` environment variables. Runtime hooks added with `hook add`
persist in the state directory (`hooks.json`); config hooks come from
`config.kdl`. `hook test` runs matching hooks synchronously and prints exit code
and captured output.

### Attach client and keybindings

`lugterm attach [SESSION]` (or `session attach`) opens an interactive client on
the terminal; `lugterm connect [SESSION]` (alias `c`) attaches or creates first.
The leader key defaults to `Alt+Space` (`M-space`) and is configurable via
`leader "C-a"` in `config.kdl`; leader-prefix shortcuts are configurable under
`ui { keybindings { ... } }`. Pressing the leader immediately shows `LEADER` in
the status bar plus a pending hint; invalid keys and timeouts show feedback and
are never sent to the shell. Default leader actions:

| Keys after leader | Action |
|---|---|
| `?` | Open/close keyboard shortcut help |
| `m` | Open the Lugterm Manager |
| `:` | Enter command mode |
| `/` | Open the Manager in search mode |
| `s` | Session selector (switch, new, rename, close) |
| `w` | Window selector (switch, new, rename, close, reorder, move) |
| `1`-`9` | Select window by index |
| `d` | Detach (session keeps running) |
| `c` | New window |
| `n` / `p` | Next / previous window |
| `%` / `"` | Split right / split down |
| `h` `j` `k` `l` or arrows | Focus pane left/down/up/right |
| `o` / `;` | Next pane / previously focused pane |
| `x` | Close active pane |
| `z` | Toggle pane zoom |
| `r` | Enter resize mode (`h/j/k/l` or arrows grow, Shift/uppercase shrink, Enter/Esc exit) |
| `v` | Enter visual pane selection (`h/j/k/l` move, Enter focus, `s` swap, Esc cancel) |
| `[` | Enter copy/scrollback mode (`↑`/`↓`, PgUp/PgDn, Home/End, Space select, `y` copy to buffer `copy`, Esc exit) |

The status bar displays the session's window list (`[active]`, running `*`,
overflow `+N`, configurable `max-windows`/compact mode) and supports direct
navigation with leader `n`/`p`, `1`-`9`, or the window selector. By default the
TUI uses terminal default background/foreground and ANSI accents so terminal
transparency is preserved; configure an explicit theme background to paint one.
See [tui.md](tui.md) for all modes and customization.

While any modal mode (help, Manager, leader pending, command, visual, copy,
resize, selector, prompt, confirmation) owns input, no keys or paste are
forwarded to a pane. Normal input is forwarded to the active pane with terminal
resize propagation. The client uses the smallest attached client size for the
session. Detaching or closing the connection leaves the session and processes
running; reattaching resumes with the current screen and scrollback. Terminal
raw mode and alternate screen are restored on detach and on error.

## Targets

`-t/--target` accepts:

```text
TARGET  := [SESSION ":"] WINDOW ["." PANE]
SESSION := NAME | INDEX | "$"ID | "s"ID
WINDOW  := NAME | INDEX | "@"ID | "w"ID
PANE    := INDEX | "%"ID | "p"ID
```

Session names cannot be numeric-only or contain whitespace, control characters,
or `: . % @ $`. Window names cannot be numeric-only, contain control
characters/`:`/`.`, or start with `@`/`%`. Window and pane indices are 1-based
in layout order. `%N`/`pN`, `@N`/`wN`, `$N`/`sN` are stable server IDs. Malformed
or unknown targets fail before mutation. Session targets resolve to their active
window/pane; window targets resolve to their active pane.

## Output and automation

- Human output goes to stdout; diagnostics and errors go to stderr.
- `--json` prints the structured response data as JSON to stdout. Errors in
  JSON mode are one object on stderr:

  ```json
  {"error":{"code":"not_found","exit":1,"message":"session 'x' was not found"}}
  ```

  Stable codes include `not_found`, `conflict`, `invalid_input`, `config_error`,
  `unavailable`, `usage_error`, `io_error`, and `failed`.
- Exit codes: `0` success, `1` runtime/command failure (`not_found`, `conflict`,
  etc.), `2` usage error, `3` server unavailable, `8` configuration error.
- Piped output has no ANSI decorations; broken pipes are treated as success.
- Destructive commands (`session close`, `window close`, `pane close`,
  `server stop`, `server restart`) prompt for confirmation only on an
  interactive TTY; `-y/--yes` skips the prompt. Non-interactive execution never
  blocks waiting for input.

## Shell completions

```sh
mkdir -p ~/.local/share/bash-completion/completions
lugterm completion bash > ~/.local/share/bash-completion/completions/lugterm

mkdir -p ~/.zfunc
lugterm completion zsh > ~/.zfunc/_lugterm    # ensure fpath includes ~/.zfunc

mkdir -p ~/.config/fish/completions
lugterm completion fish > ~/.config/fish/completions/lugterm.fish

lugterm completion nushell > ~/.config/nushell/lugterm-completions.nu
```

Completions are generated from the same Clap definition as parsing and help.

## Examples

```sh
# Start a detached dev session and run commands inside it
lugterm session new dev -d
lugterm pane send -t dev "echo hello" --enter
lugterm pane capture -t dev

# Aliases and shortcuts
lugterm s new dev -d
lugterm new dev -d
lugterm ls
lugterm p split -t dev --direction down --size 30%
lugterm split --direction right
lugterm cfg validate
lugterm srv status

# Windows and panes
lugterm window new backend -t dev
lugterm window select prev -t dev
lugterm pane focus -t dev:1.2 left
lugterm pane resize -t dev:1.1 --grow right --by 10%
lugterm buffer set log < build.log
lugterm buffer paste log -t dev --enter

# Export / import and attach
lugterm session export -t dev --to dev.lugterm
lugterm session import dev.lugterm --name copy
lugterm attach dev
```
