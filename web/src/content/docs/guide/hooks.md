---
title: Hooks and automation
description: Run shell commands on session, window, and pane events, from configuration or at runtime.
---

Hooks run asynchronously on server events. They can be defined in `config.kdl`
or added at runtime with the CLI.

## Events

| Event | Emitted when |
|---|---|
| `session-created` | A session is created (including import) |
| `session-closed` | A session closes |
| `session-attached` | A client attaches to a session |
| `session-detached` | Attached clients detach from a session |
| `window-created` | A window is created |
| `window-closed` | A window closes |
| `pane-created` | A pane is spawned/created |
| `pane-closed` | A pane closes |

## Configure in KDL

```kdl
hooks {
    event "session-created" {
        run "notify-send lugterm \"$LUGTERM_SESSION\""
    }
    event "pane-closed" {
        run "echo closed $LUGTERM_PANE_ID >> /tmp/lugterm-panes.log"
    }
}
```

Event names and commands must be non-empty strings. Unknown event names are
ignored with no invocation; the parser validates the shape of the `hooks` block.

## Runtime hooks

```sh
lugterm hook list
lugterm hook add session-created --run "echo created >> ~/lugterm.log"
lugterm hook remove <ID>
lugterm hook test session-created
```

Runtime hooks are persisted in `<state_dir>/hooks.json` and merged with
configuration hooks when the server starts. `hook list` shows both sources with
their IDs. `hook test` runs matching hooks synchronously and prints their exit
status and captured output; normal event hooks run asynchronously with a timeout
(15 seconds per hook invocation).

Adding or removing runtime hooks while the server is running updates the active
hook set immediately as well as persisting it.

## Environment variables

Hook commands receive:

| Variable | Meaning |
|---|---|
| `LUGTERM_EVENT` | Event name |
| `LUGTERM_SESSION` | Session name (when in session context) |
| `LUGTERM_SESSION_ID` | Session stable ID |
| `LUGTERM_WINDOW` | Window name |
| `LUGTERM_WINDOW_INDEX` | Window index |
| `LUGTERM_WINDOW_ID` | Window stable ID |
| `LUGTERM_PANE` | Pane stable ID/context |
| `LUGTERM_PANE_ID` | Pane stable ID |

Hooks run through the configured shell (`shell` setting, `-lc`) with stdin,
stdout, and stderr redirected to null for asynchronous event hooks so they cannot
corrupt the terminal or CLI output. Failures and timeouts are logged.

## Limits

- Hook execution is fire-and-forget for events; inspect results with
  `hook test`.
- Only the eight events above are emitted.
- Runtime hooks persist; live processes and pane state do not. See
  [Persistence](/lugterm/advanced/persistence/).
- Configuration hooks reload on `lugterm server reload`.
