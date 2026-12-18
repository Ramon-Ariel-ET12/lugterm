# Configuration

Lugterm uses KDL v2 for its configuration file (`config.kdl`). The default path
is `$XDG_CONFIG_HOME/lugterm/config.kdl` (falling back to
`~/.config/lugterm/config.kdl`); `--config PATH` selects another file.

The parser is strict: unknown nodes, duplicate scalar nodes, wrong argument
types, and invalid values are rejected with `file:line:column` diagnostics and
exit code `8`. KDL v2 booleans are written `#true` and `#false` (the quoted
strings `"true"` and `"false"` are also accepted for convenience).

## Complete example

```kdl
// Leader key prefix for the attach client: C-<letter>, M-<letter>, or C-/M-space
leader "M-space"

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
        run "echo pane >> /tmp/lugterm-pane.log"
    }
}

// Interface, theme, status bar, activity, and floating manager
ui {
    border "rounded"                 // rounded | square | minimal | hidden
    header #true
    header-fields "index" "title" "process" "state"

    activity {
        enabled #true
        agents {
            agent "Claude Code" "claude" "claude-code"
            agent "Codex" "codex"
            agent "Gemini CLI" "gemini"
        }
    }

    status {
        position "bottom"            // bottom | top | hidden
        left "mode" "session" "window"
        center
        right "activity" "pane-count" "connection"
        separator "│"
        labels {
            connected "● connected"
            disconnected "○ disconnected"
            pane "pane"
            panes "panes"
            running "running"
            idle "idle"
            waiting "waiting"
            error "error"
            exited "exited"
        }
    }

    modes {
        normal "NORMAL"
        manager "MANAGER"
        search "SEARCH"
        prompt "PROMPT"
        confirm "CONFIRM"
        help "HELP"
    }

    symbols {
        focused "●"
        unfocused "○"
        selected "▸"
        header-separator " · "
        marked "◆"
        zoomed "zoom"
        active "●"
        inactive "○"
    }

    manager {
        width 74                     // 30..=100 percent
        height 68                    // 30..=100 percent
        border "rounded"
        backdrop #true
    }

    theme {
        preset "default"             // default | minimal | dark | light | high-contrast
        primary "#7aa2f7"
        border-focused "#7aa2f7"
    }
}
```

## Top-level nodes

| Node | Arguments | Notes |
|---|---|---|
| `leader` | one string | `C-<letter>`, `M-<letter>`, `C-space`, or `M-space` (Alt+Space); default `"M-space"` |
| `shell` | one string | non-empty; default `$SHELL` or `/bin/sh` |
| `scrollback` | one integer | `0..=1000000`; default `10000` |
| `hooks` | child `event "<name>" { run "<command>" }` nodes | event and command must be non-empty strings |
| `ui` | child nodes below | visual system, status bar, manager, activity, theme |

Supported hook events: `session-created`, `session-closed`, `session-attached`,
`session-detached`, `window-created`, `window-closed`, `pane-created`,
`pane-closed`.

## `ui` nodes

### Pane cards

| Node | Arguments | Default |
|---|---|---|
| `border` | `"rounded"`, `"square"`, `"minimal"`, or `"hidden"` | `"rounded"` |
| `header` | boolean | `#true` |
| `header-fields` | zero or more of `"index"`, `"title"`, `"process"`, `"state"`, `"agent"`, `"cwd"`, `"marked"` | `"index" "title" "process" "state"` |

Pane cards reserve one cell for the border and header so terminal content is
never drawn under chrome. Narrow panes fall back to borderless content; headers
always preserve the focus indicator and title first, hide optional metadata, and
truncate long process names with an ellipsis.

### Activity and agent rules

| Node | Arguments | Notes |
|---|---|---|
| `activity { enabled <bool> }` | boolean | disable process/activity inspection |
| `activity { agents { agent "<name>" "<process>" ... } }` | display name plus one or more exact process basenames | replaces the default rules |

Activity is detected from OS process state (Linux `/proc`: foreground process
group, process name, state) and is independent of rendering. States reported
are `IDLE` (interactive shell at prompt), `RUNNING` (foreground command), and
`UNKNOWN` when inspection is unavailable; the model also supports `EXITED`,
`WAITING`, `BUSY`, and `ERROR` for future explicit integrations. Lugterm does
not infer "waiting for input" from silence or process names. Agent awareness
uses only configured exact process-name rules; no agent-specific protocol is
claimed.

### Status bar

| Node | Arguments | Default |
|---|---|---|
| `position` | `"bottom"`, `"top"`, or `"hidden"` | `"bottom"` |
| `left` / `center` / `right` | zero or more component names | see below |
| `separator` | one string | `"│"` |
| `labels { ... }` | known label keys | see example above |

Status components: `mode`, `session`, `window`, `window-list`, `pane`,
`pane-count`, `activity`, `connection`, `leader`. Defaults are left
`mode session window`, empty center, and right `activity pane-count connection`.
The bar is hidden automatically on terminals smaller than 20 columns or 3 rows.
When space is insufficient, components are dropped from the right first while
preserving the mode indicator.

### Modes and symbols

`modes` accepts `normal`, `manager`, `search`, `prompt`, `confirm`, and `help` labels.
`symbols` accepts `focused`, `unfocused`, `selected`, `header-separator`,
`marked`, `zoomed`, `active`, and `inactive`. Symbols are also used as
non-color state indicators.

### Floating manager

| Node | Arguments | Notes |
|---|---|---|
| `width` / `height` | integer 30..=100 | percentage of the terminal; defaults 74 and 68 |
| `border` | border style | default `"rounded"` |
| `backdrop` | boolean | dims workspace outside the panel; default `#true` |

On small terminals the manager switches to a compact full-content-area layout
and finally to a minimal title/selection fallback.

### Theme

`theme "<preset>"` or `theme { preset "..."; ...overrides }` selects a palette.
Presets: `default`, `minimal`, `dark`, `light`, `high-contrast`.

Colors accept `#rrggbb`, `ansi:N` (0..=255), `default`, or named colors:
`black`, `red`, `green`, `yellow`, `blue`, `magenta`/`purple`, `cyan`, `white`,
`gray`/`grey`/`bright-black`, and `bright-red` through `bright-white`.

Overridable properties:

`background`, `foreground`, `primary`, `secondary`, `muted`, `border`,
`border-focused`, `border-unfocused`, `status-background`, `status-foreground`,
`mode-normal`, `mode-manager`, `mode-search`, `mode-prompt`, `mode-confirm`,
`error`, `warning`, `running`, `idle`, `waiting`, `selection-background`,
`selection-foreground`, `panel-background`, `panel-foreground`,
`panel-border`.

Rendering uses true color when the terminal advertises it (`COLORTERM`,
kitty/alacritty/wezterm/foot/ghostty, etc.), falls back to 256-color or 16-color
palettes for other `TERM` values, and to monochrome attributes/symbols for
`TERM=dumb` or `NO_COLOR`.

## Configuration commands

```sh
lugterm config path
lugterm config show [--effective]
lugterm config get KEY
lugterm config validate [FILE]
```

`config get` accepts top-level keys (`leader`, `shell`, `scrollback`, `hooks`),
`ui`, and dotted UI keys such as `ui.status.position`, `ui.theme.preset`,
`ui.theme.primary`, `ui.manager.width`, `ui.activity.enabled`, and
`ui.symbols.focused`. `config show --json` outputs the effective configuration
object.

`lugterm --config FILE config validate` (or `config validate FILE`) validates a
specific file. `lugterm server reload` re-reads the server's configuration file
and applies leader, shell, scrollback for new panes, hooks, and the UI
configuration including theme, borders, status bar, manager settings, and
activity rules. Existing sessions keep their processes; pane content areas are
resized when border insets change.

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

The following remain roadmapped and are not parsed by the current build:
declarative KDL layouts (tabs, splits, floating/stacked panes,
parameters/templates), configurable modal keybinding tables beyond the leader
key, status information format templates and refresh intervals, which-key /
command palette, project/session/window/pane config scopes, modular
imports/variables, and plugin declarations.
