---
title: Windows
description: Create, navigate, rename, reorder, move, and close windows in a session.
---

A window belongs to one session and owns a pane layout. Window indices are
1-based. The active window's panes are rendered in the workspace; other windows
keep running in the background.

## Create and select

```sh
lugterm window new backend -t dev
lugterm window new backend -t dev --cwd ../backend --cmd "cargo run"
lugterm window list -t dev
lugterm window select 2 -t dev
lugterm window select next -t dev
```

`window new` accepts `--index N` to request a specific 1-based index and
`--no-focus` to leave focus on the current window.

Inside the TUI:

- Leader `c` creates a new window.
- Leader `n` / `p` selects the next / previous window; `b` returns to the previously active window.
- Leader `1`–`9` selects a window by index.
- Leader `<` / `>` moves the active window left / right in the window order.
- Leader `t` renames the active window; leader `&` closes it after confirmation.
- Leader `w` opens the Window Select overlay.

## Window list in the status bar

The status bar includes a live window list by default:

```text
[1:editor*] 2:logs +1
```

- Active window: wrapped in `[brackets]` with primary emphasis.
- Running activity: configured marker (`*` by default) when the window contains
  a pane with running activity.
- Overflow: at most `status.max-windows` entries are shown (default 8); the
  active window stays visible and hidden counts appear as `+N`.
- In tight space, right-hand status badges drop before window tabs; long
  inactive names are ellipsized while the active window keeps its full name
  whenever possible.
- `status.compact #true` shows indices only.

The list updates from authoritative server snapshots, so external CLI changes
appear immediately.

## Rename, reorder, and move

```sh
lugterm window rename logs -t dev:2
lugterm window reorder -t dev:3 --index 1
lugterm window reorder -t dev:3 --before dev:2
lugterm window reorder -t dev:1 --after dev:4
lugterm window move -t dev:3 --to-session staging --index 2
```

Window names cannot be numeric-only, contain control characters, `:` or `.`, or
start with `@` or `%`.

In Window Select (`leader w`), `[` / `]` reorder and `m` prompts for a
destination session. In normal mode, leader `<` / `>` shifts the active window
left/right and `t` opens the rename prompt. The Manager supports selection,
rename, close, reorder, and open/create workflows from its Windows section.

Window indices are always contiguous `1..=N` after close, reorder, and move.

## Close

```sh
lugterm window close dev:2 --yes
lugterm window close -t dev --yes
```

Closing a window terminates its pane processes. Closing the last window closes
its session. Leader `&` and the Window Select overlay require confirmation
(`y`/`Enter` confirm, `n`/`Esc` cancel). Closing the active window selects the
next window (or the previous one if it was last).

## Window CLI summary

| Operation | Command | Alias |
|---|---|---|
| Create | `window new` | `w n` |
| List | `window list` | `w ls` |
| Select | `window select` | `w sel` |
| Rename | `window rename` | `w rn` |
| Close | `window close` | `w rm` |
| Reorder | `window reorder` | — |
| Move to session | `window move` | `w mv` |

See the [CLI reference](/lugterm/cli/windows-panes/) for flags and targets.
