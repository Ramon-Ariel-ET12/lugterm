---
title: Lugterm Manager
description: The optional floating control center for sessions, windows, panes, and quick actions.
---

The **Lugterm Manager** is an optional floating control center opened with
leader `m`. It gives a visual overview of the workspace while keeping every
operation available from the keyboard without opening the Manager.

The Manager owns keyboard input while open. Opening it does not change the
server-authoritative active pane; closing it restores input to that pane.

## Layout

The Manager is centered over a dimmed workspace and sized from configuration
(`ui.manager.width` and `height`, default 74% × 68%). It contains four sections:

- **Sessions** — switch, create, rename, close; shows window/pane/running/
  attached/group metadata.
- **Windows** — list, select, create, rename, close, reorder.
- **Panes** — list with activity, process, agent, size, and badges; focus, split,
  close, zoom, resize.
- **Actions** — quick actions (new session, new window, split right/down, focus
  next, toggle zoom, rename session, close pane, refresh, close manager).

On narrow terminals the Manager switches to a compact full-content layout.

## Navigation and keys

| Key | Action |
|---|---|
| `Tab` / `Shift-Tab` or `←` / `→` | Switch sections |
| `↑` / `↓`, `Home` / `End`, `PageUp` / `PageDown` | Move selection |
| `Enter` | Activate the selected item |
| `/` | Search / fuzzy filter |
| `n` | Create in the current section |
| `r` | Rename |
| `x` | Close (requires explicit `y` confirmation or `Enter` to confirm) |
| `[` / `]` | Reorder the selected window |
| `s` / `d` | Split the selected/active pane right / down (Panes) |
| `z` | Zoom the selected pane |
| `+` / `-` | Grow / shrink the selected pane by 5% |
| `Esc` | Cancel prompt/confirm, clear search, or close the Manager |
| `Ctrl-U` | Clear prompt/search input |

Key repeat and release events are ignored; only key presses trigger actions.
Paste is routed only to the active search or prompt input.

## Search

Search performs ranked, case-insensitive fuzzy matching over the current
section's fields. While typing, selection moves to the best match; clearing the
search restores the previous selection where possible. Leader `/` opens the
Manager directly in Search mode.

## State synchronization

The Manager is backed by authoritative server data:

- `ManagerState` is requested when the Manager opens, while it is open (150 ms),
  and after actions.
- There is no state polling while the Manager is closed.
- Unchanged poll responses do not trigger redraws.
- Selection follows stable IDs and recovers to the active/current item or the
  nearest valid row when entities disappear.
- External CLI mutations appear through server-pushed snapshots and refreshed
  Manager state.
- Errors from actions (for example a session disappeared while confirming) are
  shown inline and stale targets are not applied blindly.

## Prompts and confirmations

Create, rename, and move actions open a transient prompt bar with validation and
inline errors. Destructive actions open a transient confirmation bar;
confirmation requires an explicit `y` (or `Enter` where offered) and `n` / `Esc`
cancels. Neither changes the public five-mode status. Prompt text
handles Unicode and long values safely; `Ctrl-U` clears the input.

## Manager configuration

```kdl
ui {
    manager {
        width 74
        height 68
        border "rounded"   // rounded | square | minimal | hidden
        backdrop #true
    }
}
```

`lugterm server reload` applies Manager appearance changes to attached clients
live. See [Themes and customization](/lugterm/guide/themes/).
