---
title: Targets, JSON output, and exit codes
description: How targets resolve, how structured output behaves, and how scripts should handle exit codes.
---

## Targets

`-t` / `--target` selects sessions, windows, panes, or groups. Commands that
mutate a specific entity resolve targets before applying changes; malformed or
unknown targets fail without side effects.

```text
TARGET  := [SESSION ":"] WINDOW ["." PANE]
SESSION := NAME | INDEX | "$"ID | "s"ID
WINDOW  := NAME | INDEX | "@"ID | "w"ID
PANE    := INDEX | "%"ID | "p"ID
```

Examples:

```text
dev                 session
dev:2               session dev, window 2
dev:logs            session dev, window named logs
dev:2.3             session dev, window 2, pane 3
%4                  pane by stable ID
@7                  window by stable ID
$2                  session by stable ID
```

Rules:

- Window and pane indices are 1-based in layout order.
- `%N`/`pN`, `@N`/`wN`, `$N`/`sN` are stable server IDs.
- Session targets resolve to their active window/pane; window targets resolve to
  their active pane. A bare window or pane target applies to the default context.
- Session names cannot be numeric-only or contain whitespace, control
  characters, or `: . % @ $`.
- Window names cannot be numeric-only, contain control characters/`:`/`.`, or
  start with `@`/`%`.
- Without `-t`, CLI commands use `LUGTERM_PANE` / `LUGTERM_SESSION` when present
  (variables set inside spawned panes), or fall back to the active/latest context
  expected by the command.
- `--target` is repeatable for commands that accept target lists.

## JSON output

Add `--json` before or after a subcommand:

```sh
lugterm --json session list
lugterm session list --json
```

Success responses are JSON on stdout. Human diagnostics and logs go to stderr.

Errors in JSON mode are a single object on stderr:

```json
{"error":{"code":"not_found","exit":1,"message":"session 'x' was not found"}}
```

Optional `hint` may be present. Stable error codes include `not_found`,
`conflict`, `invalid_input`, `config_error`, `unavailable`, `usage_error`,
`io_error`, and `failed`; remote server errors preserve their code. Clap usage
errors also emit JSON to stderr when `--json` appears before `--`.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Success (also help/version output) |
| `1` | Command/runtime failure (`not_found`, `conflict`, failed operation, failed doctor check) |
| `2` | Invalid CLI usage (also Clap usage errors) |
| `3` | Server unavailable, unreachable, or runtime unsupported on this platform |
| `8` | Invalid configuration syntax or values |

## Confirmation behavior

Destructive commands (`session close`, `window close`, `pane close`,
`server stop`, `server restart`) ask for confirmation only when running
interactively on a terminal. `-y`/`--yes` skips the prompt. Non-interactive
execution never blocks waiting for input.

## Piped output

Piped output contains no ANSI decoration. A closed pipe (for example piping
`session list` into `head`) is treated as success instead of a crash.

## Logging

`-v` enables debug logs and `-vv` trace logs on stderr. `LUGTERM_LOG` accepts a
`tracing` filter and overrides verbosity. Logs never go to stdout, keeping JSON
and human output parseable.

## Automation example

```sh
#!/usr/bin/env bash
set -euo pipefail

lugterm --json connect work >/dev/null
lugterm --json window new logs -t work >/dev/null
lugterm pane send -t work:logs.1 "tail -f /var/log/app.log" --enter
if ! lugterm pane capture -t work:logs.1 | grep -q "ready"; then
  echo "app not ready" >&2
  exit 1
fi
```

See [Scripting and automation](/lugterm/advanced/automation/) for larger
patterns.
