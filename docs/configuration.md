# Configuration

Lugterm uses KDL for its configuration file (`config.kdl`). The default path is
`$XDG_CONFIG_HOME/lugterm/config.kdl` (falling back to
`~/.config/lugterm/config.kdl`); `--config PATH` selects another file.

## Implemented schema

The parser is strict: unknown nodes, duplicate scalar nodes, wrong argument
types, and invalid values are rejected with `file:line:column` diagnostics and
exit code `8`.

```kdl
// Leader key prefix for the attach client: C-<letter> or M-<letter>
leader "C-b"

// Shell used for new panes (defaults to $SHELL or /bin/sh)
shell "/bin/bash"

// Scrollback lines retained per pane (0..=1000000)
scrollback 10000

// Hooks run asynchronously on server events
hooks {
    event "session-created" {
        run "notify-send lugterm \"$LUGTERM_SESSION\""
    }
    event "pane-created" {
        run "echo pane > /tmp/lugterm-pane.log"
    }
}
```

Supported nodes:

| Node | Arguments | Notes |
|---|---|---|
| `leader` | one string | `C-<letter>` or `M-<letter>`; default `"C-b"` |
| `shell` | one string | non-empty; default `$SHELL` or `/bin/sh` |
| `scrollback` | one integer | `0..=1000000`; default `10000` |
| `hooks` | child `event "<name>" { run "<command>" }` nodes | event and command are non-empty strings |

Supported hook events: `session-created`, `session-closed`, `session-attached`,
`session-detached`, `window-created`, `window-closed`, `pane-created`,
`pane-closed`.

## Configuration commands

```sh
lugterm config path
lugterm config show [--effective]
lugterm config get leader|shell|scrollback|hooks
lugterm config validate [FILE]
```

`config show --json` outputs the effective configuration object.
`lugterm --config FILE config validate` (or `config validate FILE`) validates a
specific file. `lugterm server reload` re-reads the server's configuration file
and applies leader, shell, scrollback for subsequently created panes, and hooks
without terminating existing sessions.

## Paths

| Location | Override | XDG variable | Default |
|---|---|---|---|
| Config directory | `LUGTERM_CONFIG_DIR` | `XDG_CONFIG_HOME` | `~/.config/lugterm` |
| Data directory | `LUGTERM_DATA_DIR` | `XDG_DATA_HOME` | `~/.local/share/lugterm` |
| Cache directory | `LUGTERM_CACHE_DIR` | `XDG_CACHE_HOME` | `~/.cache/lugterm` |
| State directory | `LUGTERM_STATE_DIR` | `XDG_STATE_HOME` | `~/.local/state/lugterm` |
| Runtime directory | `LUGTERM_RUNTIME_DIR` | `XDG_RUNTIME_DIR` | `<state_dir>` |
| Control socket | `LUGTERM_SOCKET` | — | `<runtime_dir>/lugterm.sock` (Unix) |

Runtime hooks added with `lugterm hook add` are stored in
`<state_dir>/hooks.json` and merged with config hooks on server start.

## Planned configuration (not implemented yet)

The following capabilities remain roadmapped and are not parsed by the current
build: declarative KDL layouts (tabs, splits, floating/stacked panes,
parameters/templates), configurable keybindings beyond the attach leader key,
themes, status formats, project/session/window/pane config scopes, modular
imports/variables, and plugin declarations.
