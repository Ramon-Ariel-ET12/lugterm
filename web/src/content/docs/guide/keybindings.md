---
title: Keybindings and modes
description: The configurable leader keymap, modal input ownership, resize and visual modes, selectors, prompts, and command mode.
---

## Leader key and keymap

The leader defaults to <kbd>Alt</kbd>+<kbd>Space</kbd> (`M-space`). Configure it
with `leader "C-b"`, `leader "C-a"`, `leader "M-x"`, `leader "C-space"`, or
`leader "M-space"`.

After the leader, single-character actions default to:

| Action key | Action | Action key | Action |
|---|---|---|---|
| `m` | Lugterm Manager | `?` | Help overlay |
| `d` | Detach | `c` | New window |
| `n` / `p` | Next / previous window | `w` | Window Select |
| `s` | Session Select | `%` / `"` | Split right / down |
| `h` `j` `k` `l` | Focus left/down/up/right | `o` / `;` | Next / last pane |
| `x` | Close pane | `z` | Toggle zoom |
| `r` | Resize mode | `v` | Visual pane selection |
| `[` | Copy/scrollback mode | `:` | Command mode |
| `/` | Manager search | `1`–`9` | Select window by index |

All actions except `1`–`9` are configurable under `ui.keybindings`, including
`timeout-ms` (200–10000, default 1500). Duplicate effective bindings are rejected
with a diagnostic. See [Keybindings configuration](/lugterm/configuration/keybindings/).

### Leader feedback

Pressing the leader switches the status bar to `LEADER` and shows a pending
hint toast. A valid action returns to `NORMAL` immediately with optimistic
feedback, then completion or error feedback from the server. An invalid key
shows `Unknown leader key '…'`. A timeout shows `Leader sequence timed out`.
Pressing the leader again shows `Leader cancelled`. Leader keys never reach the
shell.

## Input ownership

While any modal mode is active, keys and paste are not forwarded to panes.
Non-input modes ignore Ctrl/Alt-modified keys so leader chords cannot leak.
Normal input is forwarded to the active pane with terminal response handling.
Closing a modal returns input to the server-authoritative active pane.

## Implemented modes

| Mode | Entered by | Valid input and exit |
|---|---|---|
| `NORMAL` | Startup, finishing/cancelling a mode | Input forwarded to active pane |
| `LEADER` | Leader key | Action key; `Esc`/leader cancels; invalid or timeout shows feedback and returns to `NORMAL` |
| `COMMAND` | Leader `:` | Type command; `Enter` runs; parse errors stay inline; `Esc` exits |
| `VISUAL` | Leader `v` | `h/j/k/l` or arrows move selection; `Enter` focuses; `s` swaps; `Esc` cancels |
| `COPY` | Leader `[` | Scrollback overlay; `Space` selects, `y`/`Enter`/`c` copies, `Esc`/`q` exits |
| `RESIZE` | Leader `r` | Arrows/`h/j/k/l` grow 5%; uppercase/Shift+arrows shrink; `Enter`/`Esc` exits |
| `SESSION SELECT` | Leader `s` | `Enter` switch; `n` new; `r` rename; `x` close confirm; `Esc` exits |
| `WINDOW SELECT` | Leader `w` | `Enter` switch; `n` new; `r` rename; `x` close confirm; `[`/`]` reorder; `m` move; `Esc` exits |
| `PROMPT` | Selector create/rename/move | Type text; `Enter` submit; `Esc` cancel; `Ctrl-U` clear; paste accepted |
| `CONFIRM` | Destructive selector/Manager action | `y`/`Y`/`Enter` confirm; `n`/`N`/`Esc` cancel |
| `MANAGER` | Leader `m` | Tab/arrows sections, list nav, actions; `Esc` clears/closes |
| `SEARCH` | Manager `/` or leader `/` | Type filter; `Enter` apply; `Esc` clear/exit |
| `HELP` | Leader `?` | `↑↓`/`j k`, PgUp/PgDn, Home/End scroll; `Esc`/`q`/`?`/leader+`?` closes |

`SCROLL` is represented by `COPY`; pane selection is represented by `VISUAL`.
`PLUGIN INTERACTION` is not implemented and is never displayed. Modes that do
not exist are not shown.

### Resize mode

Leader `r` targets the active pane. Each grow/shrink step changes the pane by
5% within the layout constraints. `Enter` or `Esc` returns to `NORMAL`.

### Visual mode

`VISUAL` highlights pane selection distinctly: the selected pane uses the
secondary border/header color, the status bar shows `VISUAL`, and a mode hint
appears. It works within the active window. `s` swaps the two panes in the
layout tree and exits.

### Session and Window selectors

Selectors are overlays listing authoritative sessions/windows from the latest
snapshot. `n` opens a `PROMPT` for a name; `r` prompts for rename; `x` opens a
`CONFIRM` before closing. Window Select also supports reorder (`[`/`]`) and move
(`m`, destination session prompt). Cancelling a prompt returns to the selector.

## Command mode

Leader `:` opens a command line. Supported commands:

```text
new-session [name]            rename-session <name>       close-session
session <target>
new-window [name]             next-window                 prev-window
window <index>                rename-window <name>        close-window
move-window <session> [index] reorder-window <index>
split [right|down] [size]     close-pane                  zoom [on|off]
resize <left|right|up|down> [size]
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
        split-right "%"
        timeout-ms 1500
    }
}
```

Only leader-prefix actions and timeout are configurable in this release. Keys
inside selectors, prompts, command/copy/visual/resize modes, the Manager, and
the help overlay are fixed. Window index shortcuts `1`–`9` are fixed. Planned:
configurable mode key tables beyond leader-prefix actions.

The help overlay (`leader ?`) is generated from the active keymap and shows the
configured leader in readable form (for example `Alt+Space`). See also the
[shortcut reference](/lugterm/reference/shortcuts/).
