---
title: Navigation basics
description: Leader mode, windows, panes, the status bar, and the essential keyboard workflows.
---

Lugterm's attach client is keyboard-first. The default leader key is
<kbd>Alt</kbd>+<kbd>Space</kbd> (`M-space`); you can change it with
`leader "C-a"` or another supported key in `config.kdl`.

## The leader key is visible

Press the leader once. The status bar switches to `LEADER` and a toast appears:

```text
LEADER: waiting for key (? for help)
```

Now press one of the leader shortcuts. A valid action returns to `NORMAL`
immediately with feedback; an unknown key shows `Unknown leader key '…'` and is
never forwarded to the shell; an unfinished sequence times out after
`keybindings.timeout-ms` (default 1500 ms). Pressing the leader again cancels
the pending sequence.

Press leader `?` at any time for a scrollable shortcut reference generated from
your active keymap.

## Essential shortcuts

| Keys after leader | Action |
|---|---|
| `?` | Keyboard shortcut help |
| `m` | Open the Lugterm Manager |
| `d` | Detach from the session |
| `c` | Create a new window |
| `n` / `p` | Next / previous window |
| `1`–`9` | Select a window by index |
| `w` | Window selector (switch, create, rename, close, reorder, move) |
| `s` | Session selector (switch, create, rename, close) |
| `%` / `"` | Split pane right / down |
| `h` `j` `k` `l` or arrows | Focus pane left / down / up / right |
| `o` / `;` | Next pane / previously focused pane |
| `x` | Close the active pane |
| `z` | Toggle pane zoom |
| `r` | Enter resize mode |
| `v` | Enter visual pane selection and swap |
| `[` | Enter copy/scrollback mode |
| `:` | Enter command mode |
| `/` | Open the Manager in search mode |

Normal input is forwarded to the active pane. While a modal mode is active,
keys and paste are not forwarded.

## The status bar

The default status bar is a single bottom row:

```text
NORMAL │ development │ [1:editor*] 2:logs    1 running │ 2 panes │ ● connected
```

- The mode indicator comes first (`NORMAL`, `LEADER`, `MANAGER`, `VISUAL`, …).
- The window list shows `index:name`. The active window is wrapped in brackets;
  a running foreground process adds `*`; overflow beyond `status.max-windows`
  is summarized as `+N`.
- Right-hand components summarize activity, pane count, and connection state.

The bar hides automatically on very small terminals and drops right-hand
components first when space is tight. Position, components, labels, window
limit, compact mode, separator, and colors are configurable; see
[Status bar](/lugterm/guide/status-bar/).

## Navigating windows from the keyboard

- Leader `n` / `p` cycles windows.
- Leader `1`–`9` selects a window by index.
- Leader `w` opens Window Select for named navigation and management.
- Click-free status bar updates come from the server: creating, renaming,
  closing, reordering, or moving a window from another terminal updates the
  list immediately.

## Managing without the Manager

Everything in the floating Manager also has a keyboard path: Session Select,
Window Select, prompts, confirmations, splits, zoom, resize, visual selection,
copy mode, and command mode. The Manager remains an optional visual overview and
opens with leader `m`. See [Lugterm Manager](/lugterm/guide/manager/) and
[Keybindings and modes](/lugterm/guide/keybindings/).

## Next steps

- [Sessions](/lugterm/guide/sessions/)
- [Windows](/lugterm/guide/windows/)
- [Panes](/lugterm/guide/panes/)
- [Keyboard shortcut reference](/lugterm/reference/shortcuts/)
