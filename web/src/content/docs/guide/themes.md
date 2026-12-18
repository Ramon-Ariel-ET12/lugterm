---
title: Themes and customization
description: Transparent terminal-default appearance, presets, color overrides, and live reload.
---

Lugterm's default appearance is built to feel native to the terminal you already
use. By default it does **not** paint an opaque full-screen background: it uses
your terminal's default foreground and background and ANSI palette accents.
Terminal transparency, blur, and background images remain visible.

## Presets

| Preset | Behavior |
|---|---|
| `default` | Terminal-default foreground/background with ANSI accent colors; transparent background |
| `minimal` | Like default with lower-chrome accents and an inverted selection palette |
| `dark` | Explicit blue-gray dark palette |
| `light` | Explicit light palette for light terminals |
| `high-contrast` | Maximum-contrast explicit palette |

Select a preset with either form:

```kdl
ui {
    theme "dark"
}
```

or:

```kdl
ui {
    theme {
        preset "default"
        primary "ansi:4"
    }
}
```

## Color syntax

Color values accept:

- `default` — terminal default color (preserves transparency for backgrounds)
- `ansi:N` — ANSI palette index `0`–`255`
- `#rrggbb` — 24-bit RGB
- Named colors: `black`, `red`, `green`, `yellow`, `blue`, `magenta`/`purple`,
  `cyan`, `white`, `gray`/`grey`/`bright-black`, and `bright-red` through
  `bright-white`

## Overridable properties

```text
background, foreground, primary, secondary, muted, border,
border-focused, border-unfocused, status-background, status-foreground,
mode-normal, mode-manager, mode-search, mode-prompt, mode-confirm,
error, warning, running, idle, waiting,
selection-background, selection-foreground,
panel-background, panel-foreground, panel-border
```

Example: keep transparency while changing accents and borders:

```kdl
ui {
    theme {
        preset "default"
        background "default"
        foreground "default"
        primary "#5eead4"
        secondary "#a78bfa"
        border "#334155"
        border-focused "#5eead4"
        border-unfocused "#334155"
        running "#4ade80"
        idle "#5eead4"
    }
}
```

## True color and fallbacks

The renderer uses true color when the terminal advertises it (`COLORTERM`,
kitty, alacritty, wezterm, foot, ghostty, and similar), falls back to 256-color
or 16-color palettes for other `TERM` values, and uses attributes/symbols
(including terminal-native reverse video) for `TERM=dumb` or `NO_COLOR`.

Terminal-native reverse video is preserved when both foreground and background
are `default`; explicit colors are swapped normally.

## Terminal background inheritance

Lugterm cannot inherit arbitrary terminal-specific opacity, blur, or background
image settings through a portable terminal API. The correct default is therefore
to leave background cells unspecified and emit no background SGR for normal
workspace, status, and panel cells. Explicit backgrounds (`dark`, `light`,
`high-contrast`, or `background "#0b0f17"`) paint configured colors.

## Pane cards, symbols, and header fields

```kdl
ui {
    border "rounded"            // rounded | square | minimal | hidden
    header #true
    header-fields "index" "title" "process" "state"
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
}
```

Header fields: `index`, `title`, `process`, `state`, `agent`, `cwd`, `marked`.
Headers adapt to pane width, preserving the focus indicator and title first,
dropping optional fields, and truncating long values with `…`. Marked panes show
`◆`; zoomed panes show the configured zoom text. Tiny panes fall back to
borderless content.

## Mode labels

All implemented modes have configurable labels under `ui.modes`: `normal`,
`manager`, `search`, `prompt`, `confirm`, `help`, `leader`, `command`, `visual`,
`copy`, `resize`, `session-select`, and `window-select`.

## Live reload

`lugterm server reload` re-reads the config file and applies theme, status,
mode labels, symbols, borders, manager geometry, activity rules, hooks, and
leader keybindings to the running server without dropping sessions. Attached
clients receive the updated UI configuration in snapshots; border changes
recompute pane content insets and PTY sizes.

Inspect effective values with `lugterm config show` or individual keys such as
`lugterm config get ui.theme.background`. See
[Configuration reference](/lugterm/configuration/reference/).
