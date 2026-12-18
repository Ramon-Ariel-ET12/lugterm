---
title: Persistence, export, and import
description: What survives detach, what does not survive server restart, and how to transfer session topology.
---

## What persists

| State | Lifetime |
|---|---|
| Sessions, windows, panes, layout trees, PTY processes, terminal screens | Server lifetime; survives detaching and reattaching clients |
| Buffers (including VISUAL selection's `copy`) | Server lifetime |
| Session groups | Server lifetime |
| Runtime hooks (`hook add`) | Persisted to `<state_dir>/hooks.json`; reloaded on server start |
| Config hooks and all configuration | `config.kdl` on disk; reloaded on start/reload |
| Runtime hooks file | Persists across server restarts |

## What does not persist automatically

Stopping or restarting the server terminates all pane processes and clears live
sessions, buffers, groups, and terminal screens. Lugterm does **not** currently
resurrect sessions automatically after a restart.

Keeping detached sessions alive works by keeping the server running (detach with
leader `d` or `lugterm detach`). Closing your terminal does not stop an
auto-started server because it runs in its own process group.

## Export topology

Export a session as a versioned JSON document:

```sh
lugterm session export -t dev --to dev.lugterm
lugterm session export -t dev --scrollback --to dev-with-output.lugterm
lugterm session export -t dev | jq .
```

The document (`format: "lugterm-v1"`) contains:

- Session name (and optional override on import).
- Windows with names, indices, and layout trees.
- Panes with title, cwd, command, hidden/marked flags, and scrollback when
  requested.

It does not include running process memory, buffers, groups, or hooks.

## Import topology

```sh
lugterm session import dev.lugterm --name dev-restored
cat dev.lugterm | lugterm session import --name dev-restored
```

Import reconstructs sessions/windows/panes with the saved layout and metadata,
then spawns fresh processes for each pane (using saved cwd/command or the
configured shell). `--scrollback` content is restored into terminal scrollback.

## Planned

Automatic session resurrection across server restarts is planned but not
implemented. Until then, keep the server alive for long-lived work or use
export/import to recreate topology.

## Related

- [Sessions](/lugterm/guide/sessions/)
- [Layouts](/lugterm/guide/layouts/)
- [Hooks](/lugterm/guide/hooks/)
- [Sessions CLI](/lugterm/cli/sessions/)
