---
title: Keyboard shortcut reference
description: Default leader actions, mode keys, selector keys, Manager keys, copy mode, and help controls.
---

The default leader is <kbd>Alt</kbd>+<kbd>Space</kbd> (`M-space`). The in-app help
overlay (`leader ?`) is generated from the active keymap and always reflects
configured bindings.

## After the leader

| Key | Action | Configurable |
|---|---|---|
| `?` | Open/close shortcut help | `help` |
| `m` | Open Lugterm Manager | `manager` |
| `d` | Detach | `detach` |
| `c` | New window | `new-window` |
| `n` / `p` / `b` | Next / previous / last window | `next-window` / `previous-window` / `last-window` |
| `1`–`9` | Select window by index | Fixed |
| `<` / `>` | Move active window left / right | `move-window-left` / `move-window-right` |
| `t` / `&` | Rename / close active window (confirm) | `rename-window` / `close-window` |
| `w` | Window Select overlay | `window-select` |
| `s` | Session Select overlay | `session-select` |
| `%` / `"` | Split pane right / down | `split-right` / `split-down` |
| `h` `j` `k` `l` | Focus pane left/down/up/right | `focus-left` etc. |
| `H` `J` `K` `L` | Grow active pane left/down/up/right | `grow-left` etc. |
| `o` / `O` / `;` | Next / previous / last focused pane | `next-pane` / `previous-pane` / `last-pane` |
| `M` | Move active pane to a window prompt | `move-pane` |
| `x` | Close active pane (confirm) | `close-pane` |
| `z` | Toggle pane zoom | `zoom-pane` |
| `r` | Enter resize mode | `resize-pane` |
| `v` | Enter visual pane selection | `visual` |
| `[` | Enter copy/scrollback mode | `copy` |
| `:` | Enter command mode | `command` |
| `/` | Open Manager in search mode | `search` |

There is **no keybinding timeout**. Pending leader state waits indefinitely
until a valid action, `Esc`, an invalid key, or another leader press. Pressing
the leader again cancels a pending sequence; `Esc` also cancels (`Leader
cancelled`). `timeout-ms` is accepted from older configs but ignored.

## Normal mode

- Printable keys, Enter, paste, and control sequences are forwarded to the active
  pane. Escape is forwarded literally; crossterm continues to decode terminal
  escape sequences and arrow keys.
- The attach client advertises terminal resize events to the server.
- The client restores raw mode and the alternate screen on detach, server close,
  or error.

## Leader mode

| Key | Result |
|---|---|
| Bound action key | Performs action; returns to `NORMAL` with feedback |
| Leader key | Cancels (`Leader cancelled`) |
| `Esc` | Cancels (`Leader cancelled`) |
| Any other key | `Unknown leader key '<key>'`; returns to `NORMAL`; not forwarded |
| No key | Stays pending; no timeout |

## Session Select (`leader s`)

| Key | Action |
|---|---|
| `↑` / `↓`, `Home` / `End` | Move selection |
| `Enter` | Switch attached client to selected session |
| `n` | Prompt for new session name |
| `r` | Prompt to rename selected session |
| `x` | Confirm closing selected session (`y`/`Enter` confirm, `n`/`Esc` cancel) |
| `Esc` | Close selector |

## Window Select (`leader w`)

| Key | Action |
|---|---|
| `↑` / `↓`, `Home` / `End` | Move selection |
| `Enter` | Select window |
| `n` | Prompt for new window name |
| `r` | Prompt to rename selected window |
| `x` | Confirm closing selected window |
| `[` / `]` | Reorder selected window earlier / later |
| `m` | Prompt for destination session and move window |
| `Esc` | Close selector |

## Prompts and confirmations

| Context | Keys |
|---|---|
| `PROMPT` | Type/paste text; `Enter` submit; `Esc` cancel back to selector/Manager; `Ctrl-U` clear input |
| `CONFIRM` | `y`/`Y`/`Enter` confirm; `n`/`N`/`Esc` cancel |

## Resize mode (`leader r`)

| Key | Action |
|---|---|
| Arrows or `h` `j` `k` `l` | Grow active pane 5% toward left/down/up/right along the nearest split boundary |
| Shift+arrows or uppercase `H` `J` `K` `L` | Shrink active pane 5% from that side |
| `Enter` / `Esc` | Exit resize mode |

Impossible directions (for example growing the rightmost pane right) show a
clear `cannot be resized further` feedback and keep the mode active. Direct
leader `H`/`J`/`K`/`L` performs one grow step without entering resize mode.

## Visual mode (`leader v`)

| Key | Action |
|---|---|
| Arrows or `h` `j` `k` `l` | Move the visible content-cell cursor; cross into the adjacent pane at content edges |
| `Tab` / `Shift-Tab` | Cycle selection in layout order (nested layouts included) |
| `Enter` | Focus selected pane and exit |
| `s` | Swap selected pane with the originally focused pane |
| `m` | Prompt to move selected pane to a window |
| `Esc` | Cancel and return to `NORMAL` |

The visual cursor is a visible selection marker at a content cell (never on
borders, headers, or the status bar) with the terminal cursor placed there while
the mode is active. It starts at the PTY cursor when valid, skips trailing
half-cells of double-width characters, and stays anchored to the same terminal
line while PTY output scrolls inside the visible viewport. A persistent hint
names the original and selected panes, e.g.
`VISUAL: 1:editor ↔ 2:tests · hjkl/arrows · Tab pane · s swap · Enter · m move · Esc cancel`.
Swaps and moves keep PIDs/terminal buffers alive; only layout order changes.

## Copy mode (`leader [`)

| Key | Action |
|---|---|
| `↑` / `↓` or `k` / `j` | Move cursor one line |
| `PageUp` / `PageDown` | Move one page |
| `Home` / `End` or `g` / `G` | Jump to top / bottom |
| `Space` | Set or clear line selection anchor |
| `y` / `Enter` / `c` | Copy current line or selected range to buffer `copy`, then exit |
| `Esc` / `q` | Exit without copying |

## Command mode (`leader :`)

`Enter` runs the command; parse errors remain inline; `Esc` cancels. Supported
commands are listed in [Keybindings and modes](/lugterm/guide/keybindings/#command-mode).

## Help overlay (`leader ?`)

| Key | Action |
|---|---|
| `↑` / `↓` or `k` / `j` | Scroll one line |
| `PageUp` / `PageDown` | Scroll one page |
| `Home` / `End` | Top / bottom |
| `Esc`, `q`, `?` | Close help |
| Leader then `?` | Toggle/close help |

## Lugterm Manager (`leader m`)

| Key | Action |
|---|---|
| `Tab` / `Shift-Tab`, `←` / `→` | Switch sections (Sessions, Windows, Panes, Actions) |
| `↑` / `↓`, `Home` / `End`, `PageUp` / `PageDown` | Move selection |
| `Enter` | Activate selected item / confirm where offered |
| `/` | Start search / filter |
| `n` | Create in the current section |
| `r` | Rename |
| `x` | Close with explicit confirmation |
| `[` / `]` | Reorder selected window |
| `s` / `d` | Split pane right / down |
| `z` | Toggle zoom |
| `+` / `-` | Resize pane by 5% |
| `Esc` | Cancel prompt/confirm, clear search, or close Manager |
| `Ctrl-U` | Clear prompt/search input |

Key release events are ignored. Paste is accepted only in active search or
prompt inputs; no input leaks to panes while the Manager is open.
