---
title: Activity detection and agents
description: How pane activity states and coding-agent labels are derived from OS process data and configuration.
---

Activity information appears in pane headers, the status bar, the window list
running marker, and the Manager's pane list. It is computed from OS process data
and configured exact process-name rules — never from output silence or rendering
heuristics.

## States

| State | Meaning |
|---|---|
| `RUNNING` | Foreground command or non-shell root process is active |
| `IDLE` | Interactive shell is at its prompt |
| `UNKNOWN` | Activity inspection unavailable or process could not be inspected |
| `EXITED` | Process exited successfully (model/renderer support) |
| `ERROR` | Process failed or exited non-zero (model/renderer support) |
| `WAITING` | Reserved for explicit integrations; never inferred |
| `BUSY` | Reserved for explicit integrations; never inferred |

Exiting panes are closed by the normal pane/window/session cascade, so `EXITED`
and `ERROR` are primarily header/manager detail support rather than lingering
panes.

## Linux implementation

On Linux, the engine reads `/proc/<pid>/stat` and process information:

- The pane root process's state is checked; zombie/exited roots report exited.
- The foreground process group (`tpgid`) is compared with the pane process
  group; the foreground command's name is inspected.
- Non-interactive shells often keep their child command in the same process
  group (`sh -lc "command"`). In that case Lugterm inspects descendants in the
  shell's group and reports a non-shell child as `RUNNING`.
- If the root process is a shell with no distinct foreground command group or
  non-shell descendant (including a nested shell at its prompt), the pane is
  `IDLE`; otherwise it is `RUNNING` with the foreground process name.
- Shell detection recognizes common shells (`sh`, `bash`, `zsh`, `fish`, `dash`,
  `ksh`, `mksh`, `tcsh`, `csh`, `nu`, `nushell`, `ash`, `busybox`, and variants).

## Other platforms

On non-Linux Unix builds, activity uses the pane/root command as a fallback:

- Shell root commands report `IDLE`.
- Other root commands report `RUNNING`, with the basename as process name.
- Agent rules match against that root command basename.
- Foreground process-group changes inside a shell cannot be detected, so a
  command running inside an interactive shell remains `IDLE` until the pane
  itself runs a non-shell command.

Non-Unix builds do not provide the server/PTY runtime, so activity inspection is
not applicable there.

## Agent rules

Agent labels match **exact process basenames** against configured rules. Defaults:

| Display label | Matching process basenames |
|---|---|
| `Claude Code` | `claude`, `claude-code` |
| `Codex` | `codex` |
| `Gemini CLI` | `gemini` |

Configure or replace rules:

```kdl
ui {
    activity {
        enabled #true
        agents {
            agent "Claude Code" "claude" "claude-code"
            agent "Custom Agent" "my-agent"
        }
    }
}
```

Supplying an `agents` block replaces the default rule list. Matching is exact and
case-insensitive on the basename; partial names like `claude-extra` do not match.
Add `agent` to `ui.header-fields` to show the matched label in pane headers; the
Manager always includes it in pane details when present.

## Disabling inspection

```kdl
ui {
    activity { enabled #false }
}
```

Disabling returns default/empty activity (`UNKNOWN` labels) without reading OS
process state. Hooks and snapshots still work normally.

## Limits

- Linux foreground detection is the only true process-group inspection; other
  Unix platforms use the fallback above.
- No explicit agent protocol integrations exist yet, so `WAITING`/`BUSY` are
  never inferred.
- Activity refreshes as snapshots are built from authoritative pane state; it is
  not a per-process event stream.
