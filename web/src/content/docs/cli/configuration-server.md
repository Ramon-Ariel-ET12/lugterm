---
title: Buffers, config, server, and hooks CLI
description: Command references for buffers, configuration inspection, server lifecycle, hooks, doctor, and status.
---

## Buffers

```text
lugterm buffer list
lugterm buffer show <NAME>
lugterm buffer set <NAME> [FILE|-]     # omitted or '-' reads stdin
lugterm buffer paste <NAME> [-t PANE] [--enter]
lugterm buffer delete <NAME>...
```

Buffers are named, server-lifetime text buffers. They are created by VISUAL selection copy (`copy`), `pane capture --to-buffer`,
`buffer set`, or the `BufferSet` RPC. They
do not survive a server restart.

Aliases: `buffer` = `b`, `list` = `ls`, `show` = `cat`, `delete` = `rm`.

```sh
lugterm buffer set log < build.log
lugterm buffer show log
lugterm buffer paste log -t dev:1.1 --enter
lugterm buffer delete log
```

## Configuration

```text
lugterm config path
lugterm config show [--effective]
lugterm config get <KEY>
lugterm config validate [FILE]
```

- `config path` prints the resolved file path (considering `--config` and XDG).
- `config show` prints effective configuration as KDL; `--json` prints JSON.
  `--effective` is accepted and matches the default behavior.
- `config get KEY` accepts `leader`, `shell`, `scrollback`, `hooks`, `ui`, and
  dotted UI keys such as `ui.status.position`, `ui.theme.preset`,
  `ui.manager.width`, `ui.keybindings.manager`, and `ui.keybindings.last-window`.
- `config validate [FILE]` validates syntax and values. Errors include
  `file:line:column` and exit with code `8`.

```sh
lugterm config get ui.status.max-windows
lugterm config get ui.theme.background
lugterm config validate ./config.kdl
```

See [Configuration](/lugterm/configuration/file/).

## Server and status

```text
lugterm server start
lugterm server run
lugterm server stop
lugterm server restart
lugterm server reload
lugterm server status
lugterm status
```

- `server start` starts a background server (idempotent if already running) and
  prints status. It spawns a detached child in its own process group.
- `server run` runs the server in the foreground on the selected socket.
- `server stop` stops the server and terminates all sessions and pane processes;
  it prompts unless `-y`/`--yes` is given.
- `server restart` stops and starts the server, terminating live sessions.
- `server reload` re-reads the configuration file and applies leader, shell,
  scrollback (for new panes), hooks, UI/theme/status/keybindings/activity
  settings, and pane content insets without dropping sessions.
- `server status` and top-level `status` inspect without auto-starting; they exit
  `3` when unavailable.

## Hooks

```text
lugterm hook list
lugterm hook add <EVENT> --run <COMMAND>
lugterm hook remove <ID>
lugterm hook test <EVENT>
```

Events: `session-created`, `session-closed`, `session-attached`,
`session-detached`, `window-created`, `window-closed`, `pane-created`,
`pane-closed`.

Runtime hooks persist in `<state_dir>/hooks.json` and merge with config hooks.
`hook test` runs hooks synchronously and prints exit code/captured output.

```sh
lugterm hook add session-created --run 'echo "$LUGTERM_SESSION" >> ~/lugterm.log'
lugterm hook test session-created
```

## Doctor and completion

```text
lugterm doctor [--json]
lugterm completion <bash|zsh|fish|nushell>
```

`doctor` performs read-only environment/config/path checks and prints a report;
it exits `1` if any check fails. `completion` prints a raw shell script from the
Clap definition.

## Examples

```sh
lugterm cfg validate
lugterm srv status
lugterm --json server reload
lugterm hook ls
lugterm st
```
