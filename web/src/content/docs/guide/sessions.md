---
title: Sessions
description: Create, attach, switch, rename, group, export, and close persistent sessions.
---

A session is a named workspace containing ordered windows and their processes.
It keeps running after you detach or close your terminal.

## Create and attach

```sh
lugterm connect dev              # attach, creating dev if needed
lugterm session new dev -d       # create without attaching
lugterm session new dev          # create and attach on an interactive terminal
lugterm attach dev               # attach to an existing session
```

`session new` accepts `--cwd PATH` and `--cmd COMMAND` for the initial pane. On
a TTY it attaches unless `-d/--detach` is given; non-interactive calls create
the session and print a result. Session names cannot be numeric-only or contain
whitespace, control characters, or `: . % @ $`.

`connect` (alias `c`) reuses an existing session or creates it, starts the
server if needed, and with no name chooses the active/latest session (or creates
`main` if none exist).

## List and inspect

```sh
lugterm session list
lugterm --json session list
```

The list shows session IDs, names, window/pane counts, attached clients, active
state, and group membership.

## Switch attached clients

`session switch` moves clients attached to one session to another:

```sh
lugterm session switch production -t development
```

Inside the TUI, use the Session Select overlay (`leader s`) to switch the
currently attached client to another session.

## Detach

Detaching stops the interactive client but leaves the session and its processes
running:

```sh
lugterm detach dev
```

In the TUI, press leader `d`. Reattach later with `lugterm connect dev` or
`lugterm attach dev`. Multiple clients can attach at once; the server uses the
smallest attached client's content size.

## Rename and close

```sh
lugterm session rename staging -t dev
lugterm session close dev --yes
```

Without `-y`, destructive commands ask for confirmation on an interactive
terminal. Closing a session terminates its pane processes. Non-interactive
commands never block on a prompt.

In Session Select (`leader s`): `Enter` switches, `n` creates a session prompt,
`r` renames, and `x` asks for explicit confirmation before closing.

## Groups

Sessions can belong to named groups for organization:

```sh
lugterm session group add work dev staging
lugterm session group remove work staging
lugterm session group list
lugterm session group delete work
```

## Export and import

Export a session's topology as a JSON document (`format: "lugterm-v1"`):

```sh
lugterm session export -t dev --to dev.lugterm
lugterm session export -t dev --scrollback
```

Import reconstructs the windows, layout tree, pane metadata, and runs fresh
processes for each pane:

```sh
lugterm session import dev.lugterm --name copy
cat dev.lugterm | lugterm session import --name copy
```

Export/import is the supported way to transfer a workspace between server
restarts. Buffers and runtime hooks are not part of a session export. See
[Persistence, export, and import](/lugterm/advanced/persistence/).

## Limits

- Live sessions do not survive a server stop/restart; closing the server
  terminates all processes.
- Session groups live for the server's lifetime.
- Automatic session resurrection is planned, not implemented.
