# CLI Design

> **Status.** Only `doctor` and `completion` are implemented today. Everything
> else in this document is the target CLI design for Phases 1–5 and is not yet
> accepted by the binary. Current behavior: `lugterm` without arguments prints
> help and exits `2`; `--json` and `--verbose` are global flags.

## Grammar

```text
lugterm [GLOBAL FLAGS] <domain> <verb> [POSITIONAL ARGS] [FLAGS]
```

Canonical domain commands use full names; short aliases are consistent and
completable. Subjects are selected with `-t/--target`. The same command
specification will generate help, man pages, completions, and schema tests.

Domain aliases: `s` session, `w` window, `p` pane, `b` buffer, `cfg` config,
`srv` server, `hk` hook, `doc` doctor, `st` status, `comp` completion.
Frequent top-level aliases: `new`, `attach`/`a`, `detach`, `ls`, `kill`,
`split`. Scripts use canonical forms; interactive use may accept unambiguous
prefixes with fixed conflict detection.

## Command tree (target)

| Canonical command | Aliases | Arguments and key flags |
|---|---|---|
| `session new [NAME]` | `new`, `s n` | `-d/--detach`, `--cwd PATH`, `--cmd CMD`; attaches on TTY unless detached |
| `session list` | `ls`, `s ls` | `--group NAME` |
| `session attach` | `attach`, `a` | `-t SESSION` (default latest) |
| `session detach [CLIENT]` | `detach` | Current client or explicit client id |
| `session switch` | `s sw` | `-t SESSION`; runs in attached client |
| `session rename NAME` | `s rn` | `-t SESSION` |
| `session close` | `kill`, `s rm` | Repeatable `-t`; disconnects attached clients |
| `session export` | `s export` | `-t SESSION`, `--to FILE`, `--scrollback`, `--format` |
| `session import [FILE\|-]` | `s import` | `--name NAME`, `--dry-run` |
| `session group add/remove/list/delete` | — | Named sets of sessions |
| `hook list/add/remove/test` | `hk` | Events such as `session-created`, `pane-created`; hook env includes `LUGTERM_EVENT`, `LUGTERM_SESSION` |
| `window new [NAME]` | `w n` | `-t SESSION`, `--cwd`, `--cmd`, `--index N`, `--no-focus` |
| `window list` | `w ls` | `-t SESSION` |
| `window select` | `w sel` | `-t TARGET`; keywords `next`, `prev`, `last` |
| `window rename NAME` | `w rn` | `-t` default active window |
| `window close` | `w rm` | Repeatable `-t`; closing the last window closes its session |
| `window reorder` | — | `--index N`, `--before T`, `--after T` |
| `window move` | `w mv` | `--to-session SESSION`, `--index N` |
| `pane split` | `split`, `p sp` | `--direction right\|down\|left\|up` (default `right`), `--size N\|N%`, `--cwd`, `--cmd`, `--no-focus` |
| `pane close` | `p rm` | Repeatable `-t`; last pane closes window |
| `pane focus DIRECTION` | `p f` | `left\|right\|up\|down\|next\|prev\|last` |
| `pane swap` | `p sw` | `-t` first pane, `--with TARGET` |
| `pane move` | `p mv` | `--to WINDOW`, `--index`/`--before`/`--after` |
| `pane zoom [--on\|--off]` | `p z` | Default toggles |
| `pane resize` | `p rs` | `--grow\|--shrink DIR --by N[%]` |
| `pane list` | `p ls` | `-t WINDOW`, `--all` |
| `pane capture` | `p cap` | `--scrollback`, `--lines N`, `--to-buffer NAME`, `--to FILE` |
| `pane send [TEXT...]` | `p send` | `--stdin`, `--enter`, `--keys`; literal text, no implicit Enter |
| `buffer list/show/set/paste/delete` | `b ls`, `b cat`, `b rm` | `paste` targets a pane |
| `config path/show/get/validate` | `cfg` | `show --effective`; `validate` reports line/column |
| `status` | `st` | Server state and focused context |
| `doctor` | `doc` | Environment and installation checks (implemented) |
| `server start/run/stop/restart/reload` | `srv` | `start` idempotent, `run` foreground, `reload` keeps sessions |
| `completion bash\|zsh\|fish\|nushell` | `comp` | Emits scripts (implemented) |
| `batch [--keep-going] [--dry-run] [FILE\|-]` | — | Sequential commands without the `lugterm` prefix |
| `help [COMMAND]` | — | Also `-h`/`--help`, `-V`/`--version` |

## Global flags (target)

| Flag | Meaning |
|---|---|
| `-t, --target TARGET` | Subject selection (repeatable for multi-target commands) |
| `-o, --output human\|json\|jsonl` | Output format; `--json` is shorthand for `-o json` |
| `-q, --quiet` | Suppress success chatter; data still printed |
| `-v, --verbose` | Diagnostics on stderr (implemented) |
| `-y, --yes` | Answer yes to confirmation prompts |
| `-f, --force` | Override safety checks |
| `--dry-run` | Validate and report intended effects without mutation |
| `--color auto\|always\|never` | Color control |
| `--socket PATH` | Control socket override (`LUGTERM_SOCKET`) |
| `--config PATH` | Config file override (`LUGTERM_CONFIG`) |
| `--timeout DURATION` | Server acknowledgement timeout |
| `-h, --help`, `-V, --version` | Help and version (implemented) |

Reserved short flags are never reused with a different meaning. Domain shorts
are limited to `-d` detach, `-D` direction, and `-s` size. `--` ends flag
parsing.

## Targeting

```text
TARGET  := [SESSION ":"] WINDOW ["." PANE]
SESSION := NAME | INDEX | "$" ID
WINDOW  := NAME | INDEX | "@" ID
PANE    := INDEX | "%" ID
```

- Indices are 1-based; IDs are stable for the server lifetime and printed by
  every output format.
- Session names may not contain `:`, be numeric-only, or start with `$`.
  Window names may not be numeric-only or start with `@`; `.` is escaped as
  `\.` when targeting by name.
- Resolution order: explicit `-t`; caller context from `LUGTERM_SESSION`,
  `LUGTERM_WINDOW`, `LUGTERM_PANE`; command-specific default; otherwise
  `E_NO_CONTEXT`. Ambiguous or malformed targets fail before any mutation.

## Output and errors

- **Human output:** stdout carries data only; on a TTY lists are aligned, when
  piped rows are tab-separated without decoration. Scalars print the raw value.
  Progress and prompts go to stderr.
- **JSON output (target):** one envelope on stdout, including failures:

  ```json
  {"schema_version":1,"ok":true,"data":{"items":[],"next":null}}
  {"schema_version":1,"ok":false,"error":{"code":"E_NOT_FOUND","message":"No window 9 in session dev","hint":"lugterm window list -t dev","exit":3}}
  ```

  Changes within a schema version are additive; fields are `snake_case`;
  timestamps are RFC 3339 UTC. Golden schema snapshots are tested in CI.
- **JSON output today:** `lugterm doctor --json` prints a report object;
  `LugtermError` failures with `--json` write a JSON error object to stderr.

### Exit codes

Current implementation uses `0` success, `1` failure, and `2` usage error.
The target contract extends this:

| Exit | Error code | Meaning |
|---|---|---|
| 0 | — | Success |
| 1 | `E_INTERNAL` | Unexpected internal or I/O failure |
| 2 | `E_USAGE`, `E_NO_CONTEXT`, `E_NOT_A_TTY` | Syntax, target, or context error |
| 3 | `E_NOT_FOUND` | Unknown session, window, pane, buffer, group, hook |
| 4 | `E_CONFLICT` | Name exists, invalid transition, confirmation required |
| 5 | `E_SERVER_UNAVAILABLE` | Server not running, stale socket, version mismatch |
| 6 | `E_TIMEOUT` | Operation not acknowledged in time |
| 7 | `E_PERMISSION` | Socket or config access denied |
| 8 | `E_CONFIG` | Invalid config or hook definition |
| 130 | `E_INTERRUPTED` | SIGINT; clean detach exits `0` |

## Batch and stdin (target)

- `lugterm batch` runs canonical commands without the `lugterm` prefix, one per
  line or semicolon-separated with shell-style quoting; `#` starts a comment.
- Execution is sequential and not atomic; it stops at the first failure and
  returns that command's exit code. `--keep-going` continues but returns the
  first failure's code. `-o jsonl` emits one result per command.
- Raw stdin is read by `pane send --stdin`, `buffer set NAME -`, and
  `session import -`.

## Example workflows (target)

```sh
# Create a detached dev session and build a layout through batch
lugterm new dev -d
lugterm batch -t dev - <<'EOF'
window new --name editor --cwd ~/src/api
pane split --direction down --size 30%
pane send --enter -- hx .
EOF
lugterm attach -t dev

# Script against JSON output
pane=$(lugterm -o json status | jq -r .data.focused.pane)
lugterm pane capture -t "$pane" --scrollback --lines 500 > build.log
lugterm pane resize -t "$pane" --grow right --by 10%

# Reorganize and close safely
lugterm window reorder -t dev:3 --index 1
lugterm pane move -t dev:1.%4 --to dev:3 --index 2
lugterm window close -t dev:4 --dry-run
lugterm window close -t dev:4 --yes

# Buffers and panes
printf 'cargo test' | lugterm pane send -t dev:api --stdin --enter
lugterm pane capture -t dev:api --scrollback --to-buffer log
lugterm buffer paste log -t dev:notes --enter
```

## UX risks tracked by design

1. **Implicit context selects the wrong pane:** strict resolution order,
   `E_NO_CONTEXT` instead of guessing, explicit IDs in JSON, `--dry-run`.
2. **Destructive or partial actions:** prompts only on TTY, non-TTY requires
   `--yes`, `--dry-run` lists affected targets, batch reports skipped/failed
   commands honestly.
3. **Split/resize direction ambiguity:** use placement words (`right`, `down`,
   `left`, `up`) and explicit grow/shrink edges; reserve `-h`/`-v` for help and
   version.
4. **Alias drift:** one declarative command table drives parsing, completions,
   help, and man pages; CI validates alias uniqueness.
5. **Server lifecycle skew:** distinct exit code for unavailable server,
   protocol handshake check, `doctor` diagnostics; auto-start only where
   explicit.
