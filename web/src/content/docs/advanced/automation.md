---
title: Scripting and automation
description: Patterns for driving sessions, panes, windows, hooks, and JSON output from scripts.
---

Lugterm's CLI is designed for scripts as well as interactive use. Every command
uses the same server engine as the TUI, so automation and attached clients stay
consistent.

## Script safety checklist

- Use `set -euo pipefail` and check stable exit codes (`0` success, `1` command
  failure, `2` usage, `3` server unavailable, `8` config error).
- Use `--json` for machine-readable results; errors are a JSON object on stderr.
- Prefer stable IDs (`%3`, `@2`, `$1`) or explicit `SESSION:WINDOW.PANE` targets
  over layout positions that may move.
- Use `-y`/`--yes` for destructive actions in non-interactive scripts.
- Use `pane capture` or buffers to inspect output rather than parsing the TUI.
- Do not target the raw IPC socket from production scripts; use the CLI.

## CI-style session example

```bash
#!/usr/bin/env bash
set -euo pipefail

SESSION="ci-$$"
cleanup() {
  lugterm session close "$SESSION" --yes >/dev/null 2>&1 || true
}
trap cleanup EXIT

lugterm --json connect "$SESSION" >/dev/null
lugterm pane send -t "$SESSION" "cargo test" --enter

# Wait for a completion marker in the captured terminal output.
for _ in $(seq 1 120); do
  if lugterm pane capture -t "$SESSION" | grep -q "test result:"; then
    break
  fi
  sleep 1
done

lugterm pane capture -t "$SESSION" --lines 80
```

Notes:

- `connect --json` in a non-interactive context ensures the server and session
  exist and returns without opening the TUI.
- `pane capture` reflects the VT screen model (plus scrollback when requested).
- Pane processes that exit close their pane/window/session through the normal
  cascade; scripts targeting long-running shells should manage cleanup.

## Structured output

```sh
lugterm --json session list
lugterm --json window list -t dev
lugterm --json pane list -t dev
lugterm --json status
lugterm --json doctor
```

Successful commands print one JSON document to stdout. Failure objects:

```json
{"error":{"code":"not_found","exit":1,"message":"window 'logs' was not found"}}
```

Global options (`--json`, `--socket`, `--config`, `-t`, `-y`) work before or after
subcommands.

## Sending input and keys

```sh
lugterm pane send -t dev:1.1 "echo hello" --enter
lugterm pane send -t dev:1.1 --stdin < commands.txt
lugterm pane send -t dev:1.1 --keys "C-c"
lugterm pane send -t dev:1.1 --keys "Escape"
```

`--stdin` reads raw bytes/text from standard input. Key notation supports
modifiers and named keys; see `lugterm <COMMAND> --help` or test keys on a scratch
session.

## Buffers as data channels

```sh
lugterm pane capture -t dev:1.1 --to-buffer build-log
lugterm buffer show build-log > build.log
lugterm buffer set deploy-script < deploy.sh
lugterm buffer paste deploy-script -t dev:1.1 --enter
```

Buffers live for the server's lifetime and can be copied from TUI VISUAL
selection into the shared `copy` buffer.

## Hooks for event-driven automation

```sh
lugterm hook add session-created --run \
  'printf "%s\n" "$LUGTERM_SESSION" >> ~/lugterm-sessions.log'
```

Hooks receive context environment variables and run through the configured shell;
`lugterm hook test <event>` runs matching hooks synchronously for debugging. See
[Hooks](/lugterm/guide/hooks/).

## Testing and cleanup

Use a unique socket and state directory for isolated automation:

```sh
export LUGTERM_SOCKET="$(mktemp -u /tmp/lugterm-XXXX.sock)"
export LUGTERM_STATE_DIR="$(mktemp -d)"
lugterm --socket "$LUGTERM_SOCKET" server start
# ...
lugterm --socket "$LUGTERM_SOCKET" server stop --yes
```

This mirrors how Lugterm's own integration tests isolate servers and temporary
paths.
