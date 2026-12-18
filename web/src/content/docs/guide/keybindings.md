---
title: Keybindings and modes
description: The configurable leader keymap, modal input ownership, resize and visual modes, selectors, prompts, and command mode.
---

## Leader key and keymap

The leader defaults to <kbd>Alt</kbd>+<kbd>Space</kbd> (`M-space`). Configure it
with `leader "C-b"`, `leader "C-a"`, `leader "M-x"`, `leader "C-space"`, or
`leader "M-space"`.

The hierarchy is grouped by domain: windows (create, next/previous/last,
direct index, reorder, rename, close), panes (split, directional focus, cycle,
move, grow, close, zoom), and workspace modes. Lowercase `h/j/k/l` focuses panes;
uppercase `H/J/K/L` directly grows the active pane toward that edge.

| Action key | Action | Action key | Action |
|---|---|---|---|
| `m` | Lugterm Manager | `?` | Help overlay |
| `d` | Detach | `c` | New window |
| `n` / `p` / `b` | Next / previous / last window | `w` | Window Select |
| `<` / `>` | Move active window left / right | `t` / `&` | Rename / close active window |
| `1`–`9` | Select window by index | `s` | Session Select |
| `%` / `"` | Split pane right / down | `M` | Move active pane to window |
| `h` `j` `k` `l` | Focus left / down / up / right | `H` `J` `K` `L` | Grow pane left / down / up / right |
| `o` / `O` / `;` | Next / previous / last pane | `x` | Close active pane (confirm) |
| `z` | Toggle zoom | `r` | Resize mode |
| `v` | Visual pane selection | `[` | Copy/scrollback mode |
| `:` | Command mode | `/` | Manager search |

All actions except `1`–`9` are configurable under `ui.keybindings`. Duplicate
effective bindings are rejected with a diagnostic. See
[Keybindings configuration](/lugterm/configuration/keybindings/).

### Leader feedback and no timeout

Pressing the leader switches the status bar to `LEADER` and shows a persistent
pending hint. A valid action returns to `NORMAL` immediately with optimistic
feedback, then completion or error feedback from the server. An invalid key
shows `Unknown leader key '…'`. `Esc` or pressing the leader again shows
`Leader cancelled`. There is **no keybinding timeout**: pending leader state is
not expired by a timer, so you can pause as long as needed. Leader keys never
reach the shell.

## Input ownership

While any modal mode is active, keys and paste are not forwarded to panes.
Non-input modes ignore Ctrl/Alt-modified keys so leader chords cannot leak.
Normal input is forwarded to the active pane with terminal sequence encoding
preserved (Escape, control bytes, application cursor arrows). Closing a modal
returns input to the server-authoritative active pane.

## Implemented modes

| Mode | Entered by | Valid input and exit |
|---|---|---|
| `NORMAL` | Startup, finishing/cancelling a mode | Input forwarded to active pane (`Esc` forwarded literally) |
| `LEADER` | Leader key | Action key; `Esc`/leader cancels; invalid key returns to `NORMAL` with feedback; never times out |
| `COMMAND` | Leader `:` | Type command; `Enter` runs; parse errors stay inline; `Esc` exits |
| `VISUAL` | Leader `v` | `h/j/k/l`/arrows move the visible cell cursor (crossing into the adjacent pane at content edges); `Tab`/`Shift-Tab` cycle panes; `Enter` focuses; `s` swaps with original; `m` prompts to move selected pane; `Esc` cancels |
| `COPY` | Leader `[` | Scrollback overlay; `Space` selects, `y`/`Enter`/`c` copies, `Esc`/`q` exits |
| `RESIZE` | Leader `r` | Arrows/`h/j/k/l` grow 5% toward that direction; uppercase/Shift+arrows shrink 5% from that side; `Enter`/`Esc` exits |
| `SESSION SELECT` | Leader `s` | `Enter` switch; `n` new; `r` rename; `x` close confirm; `Esc` exits |
| `WINDOW SELECT` | Leader `w` | `Enter` switch; `n` new; `r` rename; `x` close confirm; `[`/`]` reorder; `m` move; `Esc` exits |
| `PROMPT` | Selector/rename/move prompts | Type text; `Enter` submit; `Esc` cancel; `Ctrl-U` clear; paste accepted |
| `CONFIRM` | Close pane/window/session | `y`/`Y`/`Enter` confirm; `n`/`N`/`Esc` cancel |
| `MANAGER` | Leader `m` | Tab/arrows sections, list nav, actions; `Esc` clears/closes |
| `SEARCH` | Manager `/` or leader `/` | Type filter; `Enter` apply; `Esc` clear/exit |
| `HELP` | Leader `?` | `↑↓`/`j k`, PgUp/PgDn, Home/End scroll; `Esc`/`q`/`?`/leader+`?` closes |

`SCROLL` is represented by `COPY`; pane selection is represented by `VISUAL`.
`PLUGIN INTERACTION` is not implemented and is never displayed.

### Directional resize

Resize moves the split boundary at the selected pane's pressed edge; it does not
blindly adjust the first horizontal split or ignore left/right/up/down.

- Leader `H` `J` `K` `L` grows the active pane toward left/down/up/right by 5%
  without entering a mode.
- In `RESIZE` mode (`leader r`), arrows or `h/j/k/l` grow toward that direction;
  uppercase `H/J/K/L` or Shift+arrows shrink from that side. Literal uppercase
  input and physical Shift input decode consistently. Pressing toward a boundary
  that does not exist shows a clear error and leaves geometry intact.
- Grow and shrink exchange exact cells with the adjacent boundary subtree, so
  growing and then shrinking with the same amount restores the original
  geometry. Nested same-orientation siblings keep their dimensions, every pane
  keeps at least one cell, and nested layouts preserve their tree shape. Zoom
  is unaffected.

### Visual mode

`VISUAL` highlights the selected pane in the secondary color, shows a visible
selection cursor at a content cell inside that pane (bold/underline plus the
selection colors, with the terminal cursor placed on the same cell), and shows
a persistent hint naming the original and selected panes, for example:

```text
VISUAL: 1:editor ↔ 2:tests · hjkl/arrows · Tab pane · s swap · Enter · m move · Esc cancel
```

- Visual mode starts at the active pane's PTY cursor cell when valid, otherwise
  at a safe cell inside the visible content viewport. The PTY application cursor
  and the visual cursor are independent: the visual marker is visible even when
  the application hides its cursor, and leaving visual mode restores the normal
  cursor behavior.
- Arrows or `h/j/k/l` move one content cell. At a pane content edge, movement
  crosses into the adjacent pane covering that row/column; without a neighbor
  the cursor stays clamped and reports the impossible direction. Borders, pane
  headers, the status bar (top, bottom, or hidden), and clipped regions are
  never selectable. Double-width characters are stepped as one cell and the
  cursor never lands on a trailing half-cell.
- `Tab` / `Shift-Tab` cycle layout order, including nested layouts.
- Scrolling PTY output shifts the viewport while the cursor stays anchored to
  the same absolute terminal line and clamped to visible content. Visual mode
  is viewport-local; scrollback text selection remains in copy mode (`leader [`).
- Terminal resize, layout resize, and zoom/unzoom changes re-clamp the cursor
  into the updated content viewport without leaving the mode.
- `Enter` focuses the selected pane and exits visual mode.
- `s` swaps the originally focused pane with the selected pane; pane processes,
  terminal buffers, and stable IDs remain alive, only layout positions change.
- `m` prompts for a destination window and moves the selected pane there (or
  repositions it within the same window beside the active anchor), keeping the
  process alive.
- `Esc` cancels without changing focus or layout. A single-pane window can enter
  visual mode but refuses a self-swap with clear feedback. If a pane closes while
  visual mode is active, selection resets to the authoritative active pane or
  exits with feedback.

### Session and Window selectors

Selectors are overlays listing authoritative sessions/windows from the latest
snapshot. `n` opens a `PROMPT` for a name; `r` prompts for rename; `x` opens a
`CONFIRM` before closing. Window Select also supports reorder (`[`/`]`) and move
(`m`, destination session prompt). Cancelling a prompt returns to the selector.

## Window management shortcuts

- Leader `c` creates a window; `n`/`p` cycle; `b` returns to the previously active
  window; `1`–`9` select directly by index.
- Leader `<` / `>` reorders the active window left/right (resolved server-side;
  moving past the edge reports `already first`/`already last`).
- Leader `t` renames the active window with a prompt; `&` asks for confirmation
  before closing it and its panes.
- Leader `x` closes the active pane only after explicit confirmation.
- Window indices are renumbered contiguously `1..=N` after close, reorder, and
  move; closing the active window selects the next window (or previous if it was
  last).

## Command mode

Leader `:` opens a command line. Supported commands:

```text
new-session [name]            rename-session <name>       close-session
session <target>
new-window [name]             next-window                 prev-window
last-window                   window <index>              rename-window <name>
close-window                  move-window <session> [index]
reorder-window <index>        move-window-left            move-window-right
split [right|down|left|up] [size]   close-pane              move-pane <window>
zoom [on|off]                 resize|grow <direction> [size]   shrink <direction> [size]
focus <left|right|up|down|next|prev|last>
next-pane                     prev-pane                   last-pane
swap <pane>                   detach
manager                       search                      help
visual                        copy                        sessions
windows
```

Command mode shares the same operations as the CLI and Manager; parse or server
errors remain inline and do not exit the mode. `Esc` cancels.

## Configuring keys

```kdl
ui {
    keybindings {
        manager "m"
        last-window "b"
        move-window-left "<"
        grow-right "L"
    }
}
```

Only the 34 leader-prefix actions are configurable in this release. There is no
keybinding timeout; legacy `timeout-ms` is accepted and ignored. Keys inside
selectors, prompts, command/copy/visual/resize modes, the Manager, and the help
overlay are fixed. Window index shortcuts `1`–`9` are fixed. Planned:
configurable mode key tables beyond leader-prefix actions.

The help overlay (`leader ?`) is generated from the active keymap and shows the
configured leader in readable form (for example `Alt+Space`). See also the
[shortcut reference](/lugterm/reference/shortcuts/).
