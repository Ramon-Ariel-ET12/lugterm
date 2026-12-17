# Configuration and Layouts (Design)

> **Status: planned.** Lugterm does not parse KDL configuration or layouts yet.
> Phase 0 only resolves paths (see below). The syntax shown here is the target
> design for Phase 4 and may change before implementation.

## Paths implemented today

`config::paths::LugtermPaths` resolves:

| Location | Override | XDG variable | Default |
|---|---|---|---|
| Config directory | `LUGTERM_CONFIG_DIR` | `XDG_CONFIG_HOME` | `~/.config/lugterm` |
| Data directory | `LUGTERM_DATA_DIR` | `XDG_DATA_HOME` | `~/.local/share/lugterm` |
| Cache directory | `LUGTERM_CACHE_DIR` | `XDG_CACHE_HOME` | `~/.cache/lugterm` |
| State directory | `LUGTERM_STATE_DIR` | `XDG_STATE_HOME` | `~/.local/state/lugterm` |
| Runtime directory | `LUGTERM_RUNTIME_DIR` | `XDG_RUNTIME_DIR` | `<state_dir>` |
| Control socket | `LUGTERM_SOCKET` | — | `<runtime_dir>/lugterm.sock` (Unix) |

Empty environment values are treated as unset. On Windows, the default control
endpoint is the named pipe `\\.\pipe\lugterm`.

## Target configuration model (planned)

- **Format:** KDL, main file `config.kdl` in the config directory.
- **Modularity:** imports, user variables, and project-specific configuration.
- **Scopes:** global, project, session, window, and pane options with an
  explicit documented merge order.
- **Validation:** strict validation with file/line/column diagnostics.
- **Reload:** runtime reload applies safe keys and rejects invalid
  configuration without disrupting the running server.
- **Inspection:** `config show --effective`, `config get KEY`, `config
  validate`, and generated defaults.
- **Overrides:** CLI flags override file values for the invocation.

### Example (target syntax, not yet parsed)

```kdl
leader "C-a"

keybindings {
    mode "normal" {
        bind "h" { pane focus left }
        bind "l" { pane focus right }
        bind "k" { pane focus up }
        bind "j" { pane focus down }
        bind "s" { pane split --direction down }
        bind "z" { pane zoom }
        bind "c" { session new }
    }
    mode "copy" {
        bind "v" { selection toggle }
        bind "/" { search start }
    }
}

status {
    left "{session} : {window.name}"
    right "{time}"
}

theme name="catppuccin-mocha"

hooks {
    event "session-created" {
        run "notify-send lugterm {session.name}"
    }
}
```

### Layout example (target syntax, not yet parsed)

```kdl
layout name="dev" {
    tab name="editor" {
        pane size="60%" command="hx ."
        pane size="40%" {
            split direction="down" {
                pane size="70%" command="cargo test"
                pane size="30%" command="cargo watch -x check"
            }
        }
    }
    tab name="logs" {
        pane command="journalctl -f"
    }
    tab name="scratch" {
        pane { stack }
    }
}
```

Target layout capabilities: predefined and user layouts, nested layouts,
proportional and fixed dimensions, tabs, initial pane commands, floating and
stacked panes, responsive sizing based on terminal dimensions, parameterized
templates, runtime replacement, loading through the CLI, and export/serialize.

## Open questions to resolve in Phase 4

- Exact merge precedence between project, session, window, and pane scopes.
- Which keys are reload-safe versus restart-required.
- Parameter syntax for templates and project-specific layout selection.
- How hook environment variables and conditions are declared.
