---
title: Configuration reference
description: Complete KDL schema for runtime, hooks, UI, status, modes, symbols, manager, activity, keybindings, and theme.
---

## Complete example

```kdl
// Leader key: C-<letter>, M-<letter>, C-space, or M-space
leader "M-space"

// Shell used for new panes (defaults to $SHELL or /bin/sh)
shell "/bin/bash"

// Scrollback lines retained per pane (0..=1000000)
scrollback 10000

// Asynchronous hooks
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
        max-windows 8                // 1..=32 visible window entries
        compact #false               // index-only window list when #true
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
        scroll "SCROLL"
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
        last-window "b"
        close-window "&"
        rename-window "t"
        move-window-left "<"
        move-window-right ">"
        split-right "%"
        split-down "\""
        focus-left "h"
        focus-down "j"
        focus-up "k"
        focus-right "l"
        next-pane "o"
        previous-pane "O"
        last-pane ";"
        move-pane "M"
        grow-left "H"
        grow-down "J"
        grow-up "K"
        grow-right "L"
        close-pane "x"
        zoom-pane "z"
        window-select "w"
        session-select "s"
        resize-pane "r"
        visual "v"
        scroll "["
        command ":"
        search "/"
        shrink-left "{"
        shrink-down "("
        shrink-up ")"
        shrink-right "}"
        swap-pane "S"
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
| `ui` | child nodes below | visual system, status, manager, activity, keybindings, theme |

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

Pane cards reserve cells for border/header chrome so terminal content never draws
under it. Narrow panes preserve the focus indicator and title first, hide
optional metadata, and truncate long values with an ellipsis; tiny panes fall
back to borderless content.

### Activity and agent rules

| Node | Arguments | Notes |
|---|---|---|
| `activity { enabled <bool> }` | boolean | Disable process/activity inspection |
| `activity { agents { agent "<name>" "<process>" ... } }` | display name plus one or more exact process basenames | Replaces default rules |

Activity comes from OS process state and configured agent rules, independent of
rendering. On Linux: `/proc` foreground process group, process name/state.
Reported states are `IDLE`, `RUNNING`, and `UNKNOWN`; the model/renderer also
supports `EXITED`, `WAITING`, `BUSY`, and `ERROR` for future explicit
integrations. Lugterm never infers waiting from silence. Agent matching uses
exact basenames only. See [Activity](/lugterm/advanced/activity/).

### Status bar

| Node | Arguments | Default |
|---|---|---|
| `position` | `"bottom"`, `"top"`, or `"hidden"` | `"bottom"` |
| `max-windows` | integer 1..=32 | `8` |
| `compact` | boolean | `#false` |
| `left` / `center` / `right` | zero or more component names | see below |
| `separator` | one string | `"│"` |
| `labels { ... }` | known label keys | see example |

Components: `mode`, `session`, `window`, `window-list`, `pane`, `pane-count`,
`activity`, `connection`, `leader`. Defaults: left `mode session window-list`,
empty center, right `activity pane-count connection`.

The window list shows `index:name`, wraps the active window in `[brackets]`
with primary emphasis, appends the configured `window-running` marker (default
`*`) when a window has a running pane, keeps the active window visible, and
limits entries to `max-windows` with `+N` overflow counts. `compact #true` shows
indices only. The bar hides below 20 columns or 3 rows. With tight width, right
components drop first, then center, then non-mode left components; tabs receive
the flexible remainder, long inactive names ellipsize with Unicode width, and
the active window name is preserved ahead of truncation (its running marker may
drop first if needed).

### Modes and symbols

`modes` accepts `normal`, `leader`, `scroll`, `visual`, `search`, plus overlay
labels `manager`, `prompt`, `confirm`, `help`, `command`, `session-select`, and
`window-select`. Obsolete `copy` and `resize` labels are no longer accepted.

`symbols` accepts `focused`, `unfocused`, `selected`, `header-separator`,
`marked`, `zoomed`, `active`, and `inactive`.

### Keybindings

`keybindings` configures the single character pressed after the leader prefix.
Each value must be one printable non-space character; every effective binding
across all 39 actions must be unique. There is **no keybinding timeout**: a
pending leader waits until a valid action, `Esc`, invalid-key feedback, or a
second leader press. Legacy `timeout-ms` (integer `0`–`60000`) is accepted and
ignored for older configs; it has no effect and is omitted by `config show`.

Actions: `manager`, `help`, `detach`, `new-window`, `next-window`,
`previous-window`, `last-window`, `close-window`, `rename-window`,
`move-window-left`, `move-window-right`, `split-right`, `split-down`,
`focus-left`, `focus-down`, `focus-up`, `focus-right`, `next-pane`,
`previous-pane`, `last-pane`, `move-pane`, `grow-left`, `grow-down`, `grow-up`,
`grow-right`, `close-pane`, `zoom-pane`, `window-select`, `session-select`,
`resize-pane`, `visual`, `scroll`, `command`, `search`, `shrink-left`,
`shrink-down`, `shrink-up`, `shrink-right`, `swap-pane`. Legacy key name `copy` is accepted as
an alias for `scroll`. Window index shortcuts `1`–`9` are fixed, as are keys
inside SCROLL, VISUAL, SEARCH query input, transient prompts/selectors, the
Manager, and help.

### Floating manager and help

| Node | Arguments | Notes |
|---|---|---|
| `width` / `height` | integer 30..=100 | percentage of terminal; defaults 74 and 68 |
| `border` | border style | default `"rounded"` |
| `backdrop` | boolean | dim workspace outside panel; default `#true` |

### Theme

`theme "<preset>"` or `theme { preset "..."; ...overrides }` selects a palette
and optional color overrides. Presets: `default`, `minimal`, `dark`, `light`,
`high-contrast`. The default preset uses terminal-default foreground/background
and ANSI accents so no full-screen background is painted. See
[Themes and customization](/lugterm/configuration/themes/).

## Planned configuration

Not parsed by the current build (unknown nodes are rejected):

- Declarative KDL layout files (tabs, splits, floating/stacked panes,
  parameters/templates).
- Mode/manager keybinding tables beyond the configurable leader-prefix actions.
- Which-key or command palette settings.
- Status format templates and refresh intervals.
- Project/session/window/pane scopes, modular imports, and variables.
- Plugin declarations and configuration.

See [Support & status](/lugterm/introduction/status/).
