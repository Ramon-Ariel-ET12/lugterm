---
title: Your first session
description: Create or attach to a session with one command, run commands inside it, detach, and reattach.
---

The quickest path is the `connect` command (alias `c`). It starts the server if
needed, attaches to the named session when it exists, and creates it first when
it does not.

```sh
lugterm connect dev
```

On an interactive terminal you are now attached to a shell inside session `dev`.
Detach at any time with the leader key followed by `d`
(<kbd>Alt</kbd>+<kbd>Space</kbd>, then `d`). The session and its processes keep
running in the background.

Reattach later with either form:

```sh
lugterm connect dev
lugterm attach dev
```

`connect` with no name reuses the active or latest session, or creates a new
session named `main` when none exist.

## Running commands remotely

From another terminal, target the session with `-t`:

```sh
lugterm session list
lugterm window new backend -t dev
lugterm pane split -t dev --direction down --size 30%
lugterm pane send -t dev:1.2 "cargo test" --enter
lugterm pane capture -t dev:1.2 --scrollback --lines 200
```

Scripts can use `--json` and rely on stable exit codes; see
[Targets, JSON output, and exit codes](/lugterm/cli/targets-output/).

## Non-interactive creation

When you only need a session to exist, pass `-d` / `--detach`:

```sh
lugterm session new dev -d
```

`connect` in a non-interactive context (piped stdout or `--json`) ensures the
session exists and reports what it did without trying to open the TUI:

```sh
lugterm --json connect dev
```

## Clean up

```sh
lugterm session close dev --yes
lugterm server stop --yes
```

`--yes` skips confirmations for destructive commands. Closing a session
terminates its pane processes; stopping the server terminates all sessions and
removes the socket. Live sessions survive detaching, but not a server restart.
Use [export/import](/lugterm/advanced/persistence/) if you need to preserve a
session topology.

## A quick detour: configuration

Inspect the resolved configuration path and defaults:

```sh
lugterm config path
lugterm config show
lugterm config validate
```

Configuration is optional and uses KDL v2. See
[Configuration](/lugterm/configuration/file/). Next, learn the
[navigation basics](/lugterm/getting-started/navigation/).
