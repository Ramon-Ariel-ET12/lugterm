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
| `n` / `p` | Next / previous window | `next-window` / `previous-window` |
| `1`–`9` | Select window by index | Fixed |
| `w` | Window Select overlay | `window-select` |
| `s` | Session Select overlay | `session-select` |
| `%` / `"` | Split pane right / down | `split-right` / `split-down` |
| `h` `j` `k` `l` | Focus pane left/down/up/right | `focus-left` etc. |
| `o` / `;` | Next pane / last focused pane | `next-pane` / `last-pane` |
| `x` | Close active pane | `close-pane` |
| `z` | Toggle pane zoom | `zoom-pane` |
| `r` | Enter resize mode | `resize-pane` |
| `v` | Enter visual pane selection | `visual` |
| `[` | Enter copy/scrollback mode | `copy` |
| `:` | Enter command mode | `command` |
| `/` | Open Manager in search mode | `search` |

Pressing the leader again cancels a pending sequence. `Esc` also cancels it.
Sequences expire after `ui.keybindings.timeout-ms` (default 1500 ms).

## Normal mode

- Printable keys, Enter, paste, and control sequences are forwarded to the active
  pane.
- The attach client advertises terminal resize events to the server.
- The client restores raw mode and the alternate screen on detach, server close,
  or error.

## Leader mode

| Key | Result |
|---|---|
| Bound action key | Performs action; returns to `NORMAL` with feedback |
| Leader key | Cancels (`Leader cancelled`) |
| `Esc` | Cancels |
| Any other key | `Unknown leader key '<key>'`; returns to `NORMAL`; not forwarded |

## Session Select (`leader s`)

| Key | Action |
|---|---|
| `↑` / `↓`, `Home` / `End`, `PageUp` / `PageDown` | Move selection |
| `Enter` | Switch attached client to selected session |
| `n` | Prompt for new session name |
| `r` | Prompt to rename selected session |
| `x` | Confirm closing selected session (`y`/`Enter` confirm, `n`/`Esc` cancel) |
| `Esc` | Close selector |

## Window Select (`leader w`)

| Key | Action |
|---|---|
| `↑` / `↓`, `Home` / `End`, `PageUp` / `PageDown` | Move selection |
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
| Arrows or `h` `j` `k` `l` | Grow active pane 5% toward left/down/up/right |
| Shift+arrows or uppercase `H` `J` `K` `L` | Shrink active pane 5% |
| `Enter` / `Esc` | Exit resize mode |

## Visual mode (`leader v`)

| Key | Action |
|---|---|
| Arrows or `h` `j` `k` `l` | Move visual selection within the active window |
| `Enter` | Focus selected pane |
| `s` | Swap selected pane with originally focused pane |
| `Esc` | Cancel and return to `NORMAL` |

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

Key repeat and key release events are ignored. Paste is accepted only in active
search or prompt inputs; no input leaks to panes while the Manager is open.
