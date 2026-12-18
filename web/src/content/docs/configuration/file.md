---
title: Configuration file
description: Locations, KDL v2 syntax, strict validation, inspection commands, and live reload.
---

Lugterm uses **KDL v2** for its configuration file. The default path is
`$XDG_CONFIG_HOME/lugterm/config.kdl` (falling back to
`~/.config/lugterm/config.kdl`). Use `--config PATH` to select another file.

A missing default file means defaults apply; an explicitly passed missing file is
an error.

## Strict validation

The parser is strict:

- Unknown nodes and keys are rejected.
- Duplicate scalar nodes are rejected.
- Wrong argument types/counts and invalid values are rejected.
- Duplicate effective keybindings are rejected.
- Errors include `file:line:column` and exit with code `8`.

KDL v2 booleans are written `#true` and `#false`; quoted `"true"`/`"false"` are
also accepted.

## Inspect and validate

```sh
lugterm config path
lugterm config show
lugterm config show --json
lugterm config get ui.status.max-windows
lugterm config get ui.theme.background
lugterm config validate
lugterm config validate ./custom.kdl
```

`config get` accepts top-level keys (`leader`, `shell`, `scrollback`, `hooks`),
`ui`, and dotted UI keys. `config show` outputs valid KDL you can use as a
starting point.

## Paths and overrides

| Purpose | Environment override | XDG variable | Default |
|---|---|---|---|
| Config directory | `LUGTERM_CONFIG_DIR` | `XDG_CONFIG_HOME` | `~/.config/lugterm` |
| Data directory | `LUGTERM_DATA_DIR` | `XDG_DATA_HOME` | `~/.local/share/lugterm` |
| Cache directory | `LUGTERM_CACHE_DIR` | `XDG_CACHE_HOME` | `~/.cache/lugterm` |
| State directory | `LUGTERM_STATE_DIR` | `XDG_STATE_HOME` | `~/.local/state/lugterm` |
| Runtime directory | `LUGTERM_RUNTIME_DIR` | `XDG_RUNTIME_DIR` | `<state_dir>` |
| Control socket | `LUGTERM_SOCKET` | — | `<runtime_dir>/lugterm.sock` (Unix) |

Empty environment values are treated as unset. `LUGTERM_*_DIR` overrides take
precedence over the corresponding XDG variable, which takes precedence over the
home-directory default.

Runtime hooks added with `lugterm hook add` are persisted as
`<state_dir>/hooks.json`. The auto-started server log is written to
`<state_dir>/server.log`.

## Live reload

```sh
lugterm server reload
```

`reload` re-reads the config file and applies changes to the running server
without dropping sessions:

- Leader key, shell and scrollback (used by new panes), config hooks.
- UI theme, status bar, mode labels, symbols, pane border/header/activity rules,
  manager appearance, and configurable leader-prefix keybindings.
- Pane content insets recompute, resizing PTYs when border chrome changes.
- Attached clients receive the new UI configuration in snapshots and redraw
  live.

Invalid configuration rejects the reload with a diagnostic and keeps the
running server on its previous configuration.

## Minimal example

```kdl
leader "M-space"
shell "/bin/bash"
scrollback 10000

ui {
    status {
        position "bottom"
        max-windows 8
        compact #false
        left "mode" "session" "window-list"
        right "activity" "pane-count" "connection"
    }
    keybindings {
        manager "m"
        help "?"
        last-window "b"
        move-window-left "<"
        grow-right "L"
    }
    theme {
        preset "default"
    }
}
```

See [Configuration reference](/lugterm/configuration/reference/) for every node,
[Themes](/lugterm/configuration/themes/) for color customization, and
[Keybindings](/lugterm/configuration/keybindings/) for binding options.
