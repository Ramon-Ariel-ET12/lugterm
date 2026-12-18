# Lugterm CLI

> **Implementation status.** The CLI grammar, aliases, global options, help
> system, suggestion engine, completions, man pages, and command discovery are
> implemented. The commands that invoke application functionality are
> currently:
>
> - `doctor`, `completion`, `commands`, `help`, `man` — **operational**
> - `session`, `window`, `pane`, `buffer`, `config`, `server`, `hook`, `status`
>   and the quick commands — **registered, planned, not operational**; they
>   validate arguments and exit with code `9` (`not_implemented`) explaining
>   that the missing runtime is not implemented yet.
>
> Help and command listings derive from the same Clap definition, so the
> command tree, aliases, options, completions, and man pages stay in sync. Do
> not interpret a registered planned command as working functionality.

## Grammar

```text
lugterm [GLOBAL OPTIONS] <domain> <verb> [arguments] [options]
lugterm [GLOBAL OPTIONS] <quick-command> [arguments] [options]
lugterm [GLOBAL OPTIONS] <standalone-command> [arguments] [options]
```

Examples:

```sh
lugterm session new dev
lugterm session list
lugterm session attach dev
lugterm window new backend
lugterm pane split --direction right
lugterm pane resize --grow right --by 10%
lugterm config validate
lugterm server status
```

Short forms execute the same canonical operation through the same handler path:

```sh
lugterm new dev
lugterm ls
lugterm a dev
lugterm s n dev
lugterm s ls
lugterm w n backend
lugterm p sp --direction right
lugterm split --direction down
lugterm cfg validate
lugterm srv status
```

There is no automatic prefix inference: abbreviations are rejected (for
example `lugterm sess` is an error with a suggestion), so scripts rely on
stable canonical commands or explicit documented aliases.

## Implementation status

### Operational commands

| Command | Aliases | Description |
|---|---|---|
| `doctor` | `doc` | Diagnose environment and installation. Read-only; never creates directories. |
| `completion <SHELL>` | `comp` | Generate completions for `bash`, `zsh`, `fish`, or `nushell`. |
| `commands [--all]` | — | List registered commands. Without `--all`, only implemented commands. |
| `help [COMMAND...]` | — | Display root help or help for a command path; `--all` prints the complete reference. |
| `man [COMMAND...]` | — | Generate a roff man page from the same Clap definition. |

`doctor` checks version, config/data/cache/state directories, the control
socket, and terminal environment variables. `--config` and `--socket` override
the corresponding paths for doctor's checks (`config_file` is added to the
report when `--config` is present).

### Planned commands (registered contract, exit code 9)

These commands parse and validate arguments and options but do not execute yet:
`session`, `window`, `pane`, `buffer`, `config`, `server`, `hook`, `status`,
and the quick commands `new`, `ls`, `attach`/`a`, `detach`, `kill`, `split`.
Invoking one reports the canonical command and missing subsystem, for example:

```text
$ lugterm pane split --direction down
error: 'pane split' is planned but not available in this build: the session runtime is not implemented yet
hint: run 'lugterm commands --all' to inspect implemented and planned commands
$ echo $?
9
```

`--help` works for every registered command without invoking it, and every
planned help page ends with a `Status: planned` / `Not operational` banner.
`lugterm commands --all --json` exposes `status`, `kind`, `path`, `aliases`,
and `summary` for every command.

## Command tree and aliases

Domain aliases:

| Domain | Canonical | Alias |
|---|---|---|
| Sessions | `session` | `s` |
| Windows | `window` | `w` |
| Panes | `pane` | `p` |
| Buffers | `buffer` | `b` |
| Configuration | `config` | `cfg` |
| Server | `server` | `srv` |
| Hooks | `hook` | `hk` |
| Status | `status` | `st` |
| Diagnostics | `doctor` | `doc` |
| Completion | `completion` | `comp` |

Quick commands (top-level shortcuts for canonical operations):

| Quick command | Alias | Canonical target |
|---|---|---|
| `new [NAME]` | — | `session new` |
| `ls` | — | `session list` |
| `attach [SESSION]` | `a` | `session attach` |
| `detach [CLIENT]` | — | `session detach` |
| `kill [SESSION]...` | — | `session close` |
| `split [OPTIONS]` | — | `pane split` |

Canonical operations and subcommand aliases:

| Canonical command | Aliases | Key arguments and options |
|---|---|---|
| `session new [NAME]` | `new`, `n` | `-d/--detach`, `--cwd <PATH>`, `--cmd <COMMAND>` |
| `session list` | `ls` | `--group <GROUP>` |
| `session attach [SESSION]` | `attach`, `a` | positional session or `-t` |
| `session detach [CLIENT]` | `detach` | positional client id |
| `session switch [SESSION]` | `sw` | positional session or `-t` |
| `session rename <NAME>` | `rn` | `-t` target |
| `session close [SESSION]...` | `kill`, `rm` | positional sessions or repeatable `-t` |
| `session export` | — | `--to <FILE>`, `--scrollback`, `--format <FORMAT>` (default `lugterm-v1`) |
| `session import [FILE]` | — | `--name <NAME>` |
| `session group add <NAME> [SESSION]...` | — | group membership |
| `session group remove <NAME> [SESSION]...` | — | group membership |
| `session group list` | — | — |
| `session group delete <NAME>` | — | — |
| `window new [NAME]` | `n` | `--cwd <PATH>`, `--cmd <COMMAND>`, `--index <N>`, `--no-focus` |
| `window list` | `ls` | `-t SESSION` |
| `window select <TARGET>` | `sel` | target or `next`, `prev`, `last` |
| `window rename <NAME>` | `rn` | `-t` target |
| `window close [WINDOW]...` | `rm` | repeatable `-t` |
| `window reorder` | — | exactly one of `--index <N>`, `--before <TARGET>`, `--after <TARGET>` |
| `window move` | `mv` | `--to-session <SESSION>`, `--index <N>` |
| `pane split` | `split`, `sp` | `-D/--direction right\|down\|left\|up` (default `right`), `-s/--size N\|N%`, `--cwd`, `--cmd`, `--no-focus` |
| `pane close [PANE]...` | `rm` | repeatable `-t` |
| `pane focus <DIRECTION>` | `f` | `left\|right\|up\|down\|next\|prev\|last` |
| `pane swap` | `sw` | `--with <TARGET>` |
| `pane move` | `mv` | `--to <WINDOW>`, `--index`, `--before`, `--after` |
| `pane zoom` | `z` | `--on` or `--off` (toggle when omitted) |
| `pane resize` | `rs` | one of `--grow <DIRECTION>` / `--shrink <DIRECTION>`, plus `--by <AMOUNT>` |
| `pane list` | `ls` | `--all` |
| `pane capture` | `cap` | `--scrollback`, `--lines <N>`, `--to-buffer <NAME>`, `--to <FILE>` |
| `pane send [TEXT]...` | — | `--stdin`, `--enter`, `--keys <KEYS>` |
| `pane hide`, `pane show`, `pane mark` | — | pane target via `-t` |
| `buffer list` | `ls` | — |
| `buffer show <NAME>` | `cat` | — |
| `buffer set <NAME> [FILE]` | — | source file or `-` for stdin |
| `buffer paste <NAME>` | — | `-t` pane, `--enter` |
| `buffer delete <NAME>...` | `rm` | one or more names |
| `config path` | — | — |
| `config show` | — | `--effective` |
| `config get <KEY>` | — | dot-separated key |
| `config validate [FILE]` | — | file or resolved config |
| `server start`, `run`, `stop`, `restart`, `reload`, `status` | — | lifecycle operations |
| `hook list` | `ls` | — |
| `hook add <EVENT> --run <COMMAND>` | — | event name and command |
| `hook remove <ID>` | `rm` | hook id |
| `hook test <EVENT>` | — | event name |
| `status` | `st` | — |

Canonical lifecycle verbs: `close` for sessions/windows/panes (they terminate
attached views), `delete` for buffers (removes stored content), and `remove`
for hooks (removes a definition). `rm` is a subcommand alias for close/delete/
remove, and `kill` is a top-level shortcut for `session close`.

Use `lugterm help --all` for the generated complete reference with every
argument, default, and possible value. `lugterm help <COMMAND...>` resolves
aliases and prints command-specific help with aliases, examples, and status.

## Global options

Global options are accepted before or after the subcommand. `--json` conflicts
with `--output`; use one or the other.

| Option | Description | Notes |
|---|---|---|
| `-t, --target <TARGET>` | Select a session, window, pane, or other target (repeatable) | Parsed and collected globally; applied by planned commands when implemented |
| `-o, --output <FORMAT>` | `human`, `json`, or `jsonl` | Supported by `doctor` and `commands`; rejected for `help`, `man`, and `completion` |
| `--json` | Shorthand for `--output json` | Conflicts with `-o/--output` |
| `-q, --quiet` | Suppress informational diagnostics and logging | Data output is still printed; selects `error` log level; takes precedence over `-v` unless `LUGTERM_LOG` is set explicitly |
| `-v, --verbose` | Increase diagnostic logging on stderr | Repeatable: `-v` debug, `-vv` trace; `LUGTERM_LOG` overrides |
| `-y, --yes` | Skip confirmation prompts | For destructive operations in later phases |
| `-f, --force` | Override applicable safety checks | For operations that document it |
| `--dry-run` | Preview an operation without executing it | For operations that support preview |
| `--color <WHEN>` | `auto`, `always`, or `never` | Controls ANSI styling of human data output (`doctor`, `commands`); help, man, completion, and errors are plain; respects `NO_COLOR` and `TERM=dumb` in `auto`; `always` overrides both |
| `--config <PATH>` | Override the configuration file path | Used by `doctor` (`config_file` check); future config loading |
| `--socket <PATH>` | Override the server control socket path | Used by `doctor`'s socket check; future server/client operations |
| `--timeout <TIME>` | Operation timeout | Validated formats: `500ms`, `5s`, `2m`, `1h`; must be greater than zero; applied to server operations when implemented |
| `-h, --help` | Display help | `lugterm <COMMAND> --help` shows command-specific help |
| `-V, --version` | Print version | — |

Environment variables:

- `LUGTERM_LOG` — tracing filter (for example `debug` or `lugterm=trace`).
- `NO_COLOR` — any non-empty value disables automatic color.
- `TERM=dumb` — disables automatic color.
- Path overrides (`LUGTERM_CONFIG_DIR`, `LUGTERM_DATA_DIR`, `LUGTERM_CACHE_DIR`,
  `LUGTERM_STATE_DIR`, `LUGTERM_RUNTIME_DIR`, `LUGTERM_SOCKET`) are documented in
  `docs/configuration.md`.

Short flag policy: `-h` is always help, `-v` is always verbose, `-t` target,
`-o` output, `-q` quiet, `-y` yes, `-f` force. Domain-specific short flags are
limited to `-d` (detach), `-D` (direction), and `-s` (size). `--` ends option
parsing.

## Help and discoverability

- `lugterm` with no arguments prints root help and exits `0`.
- `lugterm --help` / `-h` print the same root help and exit `0`.
- `lugterm help` prints root help; `lugterm help <COMMAND...>` prints help for
  a command (aliases resolve to the canonical help).
- `lugterm help --all` prints the generated complete command reference with all
  commands, aliases, arguments, options, defaults, possible values, and status.
  `--all` cannot be combined with a command path.
- `lugterm <COMMAND> --help` works for every registered command, including
  planned ones, and includes usage, arguments, options, aliases, status, and
  examples.
- `lugterm commands` lists implemented commands; `--all` includes planned
  commands; `--json` / `-o jsonl` provide machine-readable catalogs.
- Unknown commands, subcommands, and options produce deterministic suggestions:

  ```text
  $ lugterm attch
  error: unrecognized subcommand 'attch'
  ...
  Did you mean:
    lugterm attach
    lugterm session attach
  ```

  Suggestions require a typo-distance match or a prefix match; complete
  prefixes are never auto-executed. Missing required arguments and usage errors
  point to `lugterm <resolved command> --help` for examples.

## Output and automation

- **Data goes to stdout.** Diagnostics, progress, and errors go to stderr.
- **Human output** uses aligned tables (`commands`), status indicators
  (`doctor`), and color only when enabled. Piped output has no ANSI codes.
- **Doctor JSON** retains its original shape:

  ```json
  {
    "version": "0.1.0",
    "status": "warn",
    "checks": [{"name": "version", "status": "ok", "detail": "..."}]
  }
  ```

- **Doctor JSONL** (`doctor -o jsonl`) emits one envelope per check:

  ```json
  {"schema_version":1,"ok":true,"data":{"name":"version","status":"ok","detail":"..."}}
  ```

- **Commands JSON** uses a versioned envelope:

  ```json
  {
    "schema_version": 1,
    "ok": true,
    "data": {
      "commands": [
        {"path":"doctor","kind":"command","aliases":["doc"],"status":"implemented","summary":"..."}
      ]
    }
  }
  ```

- **JSONL** (`commands -o jsonl`) emits one envelope per line with the command
  entry in `data`.
- **Errors with JSON output** are written to stderr as one object:

  ```json
  {"error":{"code":"not_implemented","message":"...","exit":9,"hint":"..."}}
  ```

  Usage errors use `code: "usage_error"`, include `suggestions` and `hint`.
- **Broken pipes** (for example `lugterm completion bash | head -n 1`) are
  treated as success instead of a panic or I/O error.
- `--quiet` suppresses informational diagnostics; data still prints. `--verbose`
  increases stderr logging verbosity; logs never contaminate stdout.
- `--output json`/`jsonl` is rejected for `help`, `man`, and `completion`
  (human-only commands), and `--json` without a command is rejected with a
  usage error, so machine output is never silently human text.
- `--color` styles human data output (`doctor`, `commands`) only. Help, man
  pages, completion scripts, and error messages are rendered deterministically
  as plain text; piped output never contains ANSI codes.
- Help for an alias (`lugterm new --help`, `lugterm s n --help`) displays the
  canonical `Usage:` line and includes an `Aliases:` line listing all forms.
- `-v`/`-vv` emit debug/trace logging to stderr (`dispatching command`, ...);
  `--quiet` raises the default filter to `error` and wins over `-v`, unless
  `LUGTERM_LOG` is explicitly set.

### Exit codes and error codes

| Exit | Error code | Meaning |
|---|---|---|
| 0 | — | Success (including `lugterm` with no arguments) |
| 1 | `io_error`, `invalid_input`, `failed`, `serialization_error` | Runtime or diagnostic failure (for example a failed doctor check) |
| 2 | `usage_error` | Invalid syntax, option, value, missing argument, unknown command, or unsupported option combination |
| 9 | `not_implemented` | Command is registered and parsed correctly, but its application runtime is not implemented yet |
| 3–8 | reserved | Additional operational codes (server unavailable, not found, conflict, timeout, permission, config) will be assigned as those subsystems land |

## Target syntax

For planned commands, targets are accepted explicitly with `-t/--target`
(repeatable) or through documented positional session/window/pane arguments.
The target syntax below is the registered contract for the session runtime:

```text
TARGET  := [SESSION ":"] WINDOW ["." PANE]
SESSION := NAME | INDEX | "$" ID
WINDOW  := NAME | INDEX | "@" ID
PANE    := INDEX | "%" ID
```

Indices are 1-based. IDs (`$3`, `@7`, `%12`) are stable for the server lifetime.
Unknown or malformed targets must fail with an actionable error before any
mutation once target resolution is implemented. `-t` values are currently
parsed and collected globally; `doctor` and `commands` do not use them.

## Safety

- Closing sessions/windows/panes and deleting buffers or hooks are destructive
  operations. Once operational they follow one policy: interactive confirmation
  on a TTY, `--yes` for non-interactive automation, `--force` only for
  documented overrides, and `--dry-run` where supported.
- Non-interactive runs must never block waiting for confirmation.
- Ambiguous targets must return a context error rather than guessing.
- Currently all planned commands fail before touching any state, so no
  destructive action is possible; `--yes`, `--force`, and `--dry-run` are
  accepted globally and reserved for those operations. `doctor` and `commands`
  are read-only.

## Shell completions

```sh
# Bash (user completions directory, exact path varies by distro)
mkdir -p ~/.local/share/bash-completion/completions
lugterm completion bash > ~/.local/share/bash-completion/completions/lugterm

# Zsh
mkdir -p ~/.zfunc
lugterm completion zsh > ~/.zfunc/_lugterm
# ensure 'fpath+=~/.zfunc' and 'autoload -Uz compinit && compinit' are in ~/.zshrc

# Fish
mkdir -p ~/.config/fish/completions
lugterm completion fish > ~/.config/fish/completions/lugterm.fish

# Nushell
lugterm completion nushell | save -f ~/.config/nushell/lugterm-completions.nu
# then: source ~/.config/nushell/lugterm-completions.nu
```

Completions are generated from the same Clap definition and include canonical
commands, aliases, nested subcommands, options, and enumerated values. For
Nushell, alias extern definitions are generated for all alias forms so alias
invocations receive the same flag/value completion.

## Man pages

```sh
lugterm man > lugterm.1
lugterm man pane split > lugterm-pane-split.1
man ./lugterm.1
```

Man pages are generated from the Clap definition, resolve aliases to the
canonical command, include all options/defaults/possible values, and label
planned commands as not operational in their description/status sections.

## Command-quick examples (current build)

```sh
# Diagnostics and JSON output
lugterm doctor --json
lugterm doctor -o jsonl
lugterm doctor --socket /tmp/lugterm.sock --config ./config.kdl
lugterm doc --color never

# Discovery
lugterm
lugterm help --all
lugterm help pane split
lugterm commands --all --json
lugterm commands --all -o jsonl

# Completions and man pages
lugterm completion bash > ~/.local/share/bash-completion/completions/lugterm
lugterm man pane split > lugterm-pane-split.1
```

## Planned command workflows (not operational yet)

```sh
lugterm new dev -d
lugterm s n dev
lugterm ls
lugterm a dev
lugterm window new backend -t dev
lugterm w n backend -t dev
lugterm p sp --direction down --size 30%
lugterm split --direction down
lugterm pane resize --grow right --by 10%
lugterm --json status
lugterm config validate
lugterm server restart
```

These use the same parser and canonical handler contract as the future runtime;
today each fails with exit code `9` and a `not_implemented` explanation.
