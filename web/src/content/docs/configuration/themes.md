---
title: Theme configuration
description: Presets, per-property color overrides, transparency, and color capability fallbacks.
---

## Transparent default

The `default` preset (and `minimal`) uses `default` for foreground and background
and ANSI palette indices for accents. Lugterm emits no full-screen background
SGR for normal workspace, status, and panel cells, so terminal transparency,
blur, and background images remain visible. Terminal-native reverse video is
preserved when both colors are `default`.

Explicit backgrounds paint normally: `theme "dark"`, `theme "light"`,
`theme "high-contrast"`, or `background "#rrggbb"`.

## Presets

| Preset | Palette character |
|---|---|
| `default` | Terminal default fg/bg + ANSI accents (blue primary, purple secondary); transparent |
| `minimal` | Terminal default fg/bg + restrained ANSI accents; inverted selection |
| `dark` | Explicit dark blue-gray with blue/purple accents |
| `light` | Explicit light background with dark text and blue/purple accents |
| `high-contrast` | Black/white base with cyan/yellow accents for maximum contrast |

```kdl
ui {
    theme "dark"
}
```

or with overrides:

```kdl
ui {
    theme {
        preset "default"
        background "default"
        foreground "default"
        primary "#5eead4"
        border-focused "#5eead4"
    }
}
```

## Color values

| Form | Example | Meaning |
|---|---|---|
| Terminal default | `default` | Leave color unspecified (inherit terminal) |
| ANSI palette | `ansi:4`, `ansi:208` | ANSI index 0–255 |
| RGB | `#5eead4` | 24-bit true color |
| Named | `cyan`, `bright-black`, `purple` | Standard named colors |

Named colors: `black`, `red`, `green`, `yellow`, `blue`, `magenta`/`purple`,
`cyan`, `white`, `gray`/`grey`/`bright-black`, `bright-red`, `bright-green`,
`bright-yellow`, `bright-blue`, `bright-magenta`, `bright-cyan`, and
`bright-white`.

## Overridable properties

| Property | Controls |
|---|---|
| `background`, `foreground` | Base canvas colors |
| `primary`, `secondary` | Accents, focus, visual mode |
| `muted` | Secondary metadata |
| `border`, `border-focused`, `border-unfocused` | Pane/manager borders |
| `status-background`, `status-foreground` | Status bar colors |
| `mode-normal`, `mode-manager`, `mode-search`, `mode-prompt`, `mode-confirm` | Mode indicators |
| `error`, `warning`, `running`, `idle`, `waiting` | State colors |
| `selection-background`, `selection-foreground` | List/selection rows |
| `panel-background`, `panel-foreground`, `panel-border` | Floating panels (Manager/help) |

## Terminal color capability

Lugterm detects color capability from `COLORTERM`, `TERM`, and `NO_COLOR`:

- True color (24-bit) when advertised (`COLORTERM=truecolor`, kitty, alacritty,
  wezterm, foot, ghostty, and similar).
- 256-color fallback for 256-color terminals.
- 16-color fallback for basic ANSI terminals.
- Monochrome attributes and symbols for `TERM=dumb` or `NO_COLOR`.

## Live reload

```sh
lugterm config validate
lugterm server reload
```

Theme and UI changes apply to attached clients immediately; border/inset changes
also resize pane content areas and PTYs. Invalid configuration rejects the
reload and keeps the previous theme.

See the full [Configuration reference](/lugterm/configuration/reference/) and
[Themes and customization](/lugterm/guide/themes/).
