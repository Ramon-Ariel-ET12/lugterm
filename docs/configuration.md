# Configuration

Lugterm uses KDL v2 for its configuration file (`config.kdl`). The default path
is `$XDG_CONFIG_HOME/lugterm/config.kdl` (falling back to
`~/.config/lugterm/config.kdl`); `--config PATH` selects another file.

The parser is strict: unknown nodes, duplicate scalar nodes, wrong argument
types, invalid values, and duplicate keybindings are rejected with
`file:line:column` diagnostics and exit code `8`. KDL v2 booleans are written
`#true` and `#false` (quoted `"true"`/`"false"` are also accepted).

## Complete example

```kdl
// Leader key prefix for the attach client: C-<letter>, M-<letter>, C-space, or M-space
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
}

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
        max-windows 4                // 1..=32 visible window entries
        compact #false               // index-only window list when true
        left "mode" "session" "window-list"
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
            window-running "*"
        }
    }

    modes {
        normal "NORMAL"
        manager "MANAGER"
        search "SEARCH"
        prompt "PROMPT"
        confirm "CONFIRM"
        help "HELP"
        leader "LEADER"
        command "COMMAND"
        visual "VISUAL"
        copy "COPY"
        resize "RESIZE"
        session-select "SESSION SELECT"
        window-select "WINDOW SELECT"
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

    keybindings {
        manager "m"
        help "?"
        detach "d"
        new-window "c"
        next-window "n"
        previous-window "p"
        split-right "%"
        split-down "\""
        focus-left "h"
        focus-down "j"
        focus-up "k"
        focus-right "l"
        next-pane "o"
        last-pane ";"
        close-pane "x"
        zoom-pane "z"
        window-select "w"
        session-select "s"
        resize-pane "r"
        visual "v"
        copy "["
        command ":"
        search "/"
        timeout-ms 1500              // 200..=10000 ms
    }

    theme {
        preset "default"             // default | minimal | dark | light | high-contrast
        primary "ansi:4"
    }
}
```

## Top-level nodes

| Node | Arguments | Notes |
|---|---|---|
| `leader` | one string | `C-<letter>`, `M-<letter>`, `C-space`, or `M-space`; default `"M-space"` (Alt+Space) |
| `shell` | one string | non-empty; default `$SHELL` or `/bin/sh` |
| `scrollback` | one integer | `0..=1000000`; default `10000` |
| `hooks` | child `event "<name>" { run "<command>" }` nodes | event and command are non-empty strings |
| `ui` | child nodes below | visual system, status bar, manager, keybindings, activity, theme |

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

Pane cards reserve cells for the border/header so terminal content never draws
under chrome. Narrow panes preserve the focus indicator and title first, hide
optional metadata, and truncate long process names with an ellipsis; tiny panes
fall back to borderless content.

### Activity and agent rules

| Node | Arguments | Notes |
|---|---|---|
| `activity { enabled <bool> }` | boolean | disable process/activity inspection |
| `activity { agents { agent "<name>" "<process>" ... } }` | display name plus one or more exact process basenames | replaces default rules |

Activity comes from OS process state (Linux `/proc`: foreground process group,
process name, state) and is independent of rendering. Reported states are
`IDLE`, `RUNNING`, and `UNKNOWN`; the model/renderer also supports `EXITED`,
`WAITING`, `BUSY`, and `ERROR` for future explicit integrations. Lugterm does
not infer waiting from silence. Agent awareness uses configured exact
process-name rules only.

### Status bar

| Node | Arguments | Default |
|---|---|---|
| `position` | `"bottom"`, `"top"`, or `"hidden"` | `"bottom"` |
| `max-windows` | integer 1..=32 | `4` |
| `compact` | boolean | `#false` |
| `left` / `center` / `right` | zero or more component names | see below |
| `separator` | one string | `"│"` |
| `labels { ... }` | known label keys | see example above |

Status components: `mode`, `session`, `window`, `window-list`, `pane`,
`pane-count`, `activity`, `connection`, `leader`. Defaults are left
`mode session window-list`, empty center, and right
`activity pane-count connection`.

The window list shows `index:name` entries, wraps the active window in
`[brackets]` with primary emphasis, appends the configured `window-running`
marker (default `*`) when a window has a running foreground process, and keeps
the active window visible while showing at most `max-windows` entries with
`+N` overflow counts. With `compact #true` entries show indices only. The bar
hides automatically below 20 columns or 3 rows; when narrow, right-hand
components drop first while preserving the mode indicator.

### Modes and symbols

`modes` accepts `normal`, `manager`, `search`, `prompt`, `confirm`, `help`,
`leader`, `command`, `visual`, `copy`, `resize`, `session-select`, and
`window-select` labels. `symbols` accepts `focused`, `unfocused`, `selected`,
`header-separator`, `marked`, `zoomed`, `active`, and `inactive`.

### Keybindings

`keybindings` configures the single-character key pressed after the leader
prefix. Every value must be one printable non-space character; every effective
binding across all actions must be unique (duplicate defaults or overrides are
rejected). `timeout-ms` (200..=10000, default 1500) controls how long a pending
leader sequence waits before expiring with feedback.

Actions: `manager`, `help`, `detach`, `new-window`, `next-window`,
`previous-window`, `split-right`, `split-down`, `focus-left`, `focus-down`,
`focus-up`, `focus-right`, `next-pane`, `last-pane`, `close-pane`, `zoom-pane`,
`window-select`, `session-select`, `resize-pane`, `visual`, `copy`, `command`,
`search`. Window index shortcuts `1`-`9` after the leader are fixed, as are the
documented keys inside selectors, prompts, command/copy/visual/resize modes, the
Manager, and the help overlay.

### Floating manager and help

| Node | Arguments | Notes |
|---|---|---|
| `width` / `height` | integer 30..=100 | percentage of terminal; defaults 74 and 68 |
| `border` | border style | default `"rounded"` |
| `backdrop` | boolean | dims workspace outside panel; default `#true` |

### Theme

`theme "<preset>"` or `theme { preset "..."; ...overrides }` selects a palette.
Presets: `default`, `minimal`, `dark`, `light`, `high-contrast`.

**Transparent default:** the `default` (and `minimal`) presets use terminal
default foreground/background (`default`) plus terminal palette ANSI colors for
accents, borders, modes, status states, and activity indicators. Lugterm does
not paint an opaque full-screen background by default, so terminal transparency,
blur, and background images remain visible. Explicit backgrounds (for example
`theme "dark"`, `theme "light"`, `theme "high-contrast"`, or
`theme { background "#0b0f17" }`) paint the configured colors. Lugterm cannot
inherit arbitrary terminal-specific opacity/blur/image settings through a
universal API, so the correct default is to leave backgrounds unspecified.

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
kitty/alacritty/wezterm/foot/ghostty, etc.), falls back to 256/16-color palettes
for other `TERM` values, and uses attributes/symbols (including terminal-native
reverse video) for `TERM=dumb` or `NO_COLOR`.

## Configuration commands

```sh
lugterm config path
lugterm config show [--effective]
lugterm config get KEY
lugterm config validate [FILE]
```

`config get` accepts top-level keys (`leader`, `shell`, `scrollback`, `hooks`),
`ui`, and dotted UI keys such as `ui.status.position`, `ui.status.max-windows`,
`ui.status.compact`, `ui.status.labels.window-running`, `ui.theme.preset`,
`ui.theme.background`, `ui.modes.visual`, `ui.manager.width`,
`ui.keybindings.manager`, and `ui.keybindings.timeout-ms`.

`lugterm server reload` re-reads the server configuration and applies leader,
shell, scrollback for new panes, hooks, keybindings, modes, status bar,
borders, manager settings, activity rules, and theme without dropping sessions.
Existing pane content areas resize when border insets change.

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

Still roadmapped and not parsed by the current build: declarative KDL layouts
(tabs, splits, floating/stacked panes, parameters/templates), configurable
mode/manager keybinding tables beyond leader-prefix actions, which-key/command
palette, status information format templates and refresh intervals,
project/session/window/pane config scopes, modular imports/variables, and
plugin declarations.
