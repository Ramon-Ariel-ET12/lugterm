---
title: Sessions CLI
description: Session creation, attach, connect, switch, rename, close, groups, and export/import.
---

```text
lugterm connect [SESSION] [--cwd PATH] [--cmd COMMAND]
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

Shortcuts: `lugterm new`, `lugterm ls`, `lugterm connect`/`c`,
`lugterm attach`/`a`, `lugterm detach`, `lugterm kill`.

## connect

`lugterm connect` (alias `c`) is the recommended attach-or-create command:

1. Ensures the server is running.
2. If `SESSION` is provided: attaches when it exists, otherwise creates it with
   optional `--cwd` and `--cmd`.
3. If no name is provided: reuses the active or latest session, or creates a new
   session (`main`) when none exist.
4. On an interactive terminal and without `--json`, opens the attach TUI.
5. In non-interactive or JSON mode, ensures the session exists and reports
   `created` or `ready`; it never tries to open a TUI into a pipe.

```sh
lugterm connect dev
lugterm c dev --cmd "cargo watch -x run"
lugterm --json connect
```

## session new

Creates a session with one window and pane. On an interactive TTY it attaches
immediately unless `-d`/`--detach` is given; non-interactive calls print the
created session and return. Name conflicts are rejected. `--cwd` sets the initial
directory; `--cmd` runs a command instead of the interactive shell.

```sh
lugterm session new dev -d
lugterm new dev -d --cwd ../app
```

## list, attach, detach, switch

`session list` shows each session's name, ID, active flag, window/pane counts,
attached client count, and group. `session attach` opens the TUI on a target
(defaults to the latest session). `session detach` detaches clients without
killing processes. `session switch` moves clients attached to the source context
(or `from` environment context) to `SESSION`.

```sh
lugterm ls
lugterm attach dev
lugterm detach dev
lugterm session switch production -t development
```

## rename and close

```sh
lugterm session rename staging -t dev
lugterm session close dev --yes
```

`session close` terminates all pane processes in the target session(s). On an
interactive terminal it asks for confirmation unless `-y`/`--yes` is passed.
Closing the last pane of the last window closes the session automatically.

## export and import

```text
lugterm session export [-t SESSION] [--to FILE] [--scrollback]
lugterm session import [FILE|-] [--name NAME]
```

Export writes JSON (`format: "lugterm-v1"`) containing the session topology:
window names/indices, layout trees, pane metadata (title, cwd, command, flags),
and optionally scrollback content. Without `--to`, the JSON is printed to
stdout. Import reads a file or stdin (omitted or `-`) and reconstructs the
topology with fresh processes.

```sh
lugterm session export -t dev --to dev.lugterm
lugterm session import dev.lugterm --name copy
```

See [Persistence, export, and import](/lugterm/advanced/persistence/).

## groups

Groups organize sessions and live for the server's lifetime:

```sh
lugterm session group add work dev staging
lugterm session group remove work staging
lugterm session group list
lugterm session group delete work
```

Group membership appears in `session list`/Manager metadata and can be targeted
with session target resolution where supported.
