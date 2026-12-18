---
title: Keyboard shortcut reference
description: Default leader actions, five public modes, SCROLL/VISUAL/SEARCH keys, transient overlays, Manager, and help controls.
---

The default leader is <kbd>Alt</kbd>+<kbd>Space</kbd> (`M-space`). The in-app help
overlay (`leader ?`) is generated from the active keymap and always reflects
configured bindings. Public keyboard modes are exactly `NORMAL`, `LEADER`,
`SCROLL`, `VISUAL`, and `SEARCH`; other contexts below are transient overlays.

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
| `{` `(` `)` `}` | Shrink active pane from left/bottom/top/right edge | `shrink-left` etc. |
| `o` / `O` / `;` | Next / previous / last focused pane | `next-pane` / `previous-pane` / `last-pane` |
| `M` | Move active pane to a window prompt | `move-pane` |
| `S` | Prompt to swap active pane with target | `swap-pane` |
| `x` | Close active pane (confirm) | `close-pane` |
| `z` | Toggle pane zoom | `zoom-pane` |
| `r` | Open transient resize prompt | `resize-pane` |
| `v` | Enter VISUAL text selection | `visual` |
| `[` | Enter SCROLL history browsing | `scroll` (legacy alias `copy`) |
| `:` | Open transient command prompt | `command` |
| `/` | Enter terminal scrollback SEARCH | `search` |

There is **no keybinding timeout**. Pending leader state waits indefinitely
until a valid action, `Esc`, an invalid key, or another leader press. Pressing
the leader again cancels; `Esc` also cancels (`Leader cancelled`). `timeout-ms`
is accepted from older configs but ignored.

## NORMAL mode

Printable keys, Enter, paste, and control sequences are forwarded to the active
pane. Escape is forwarded literally; crossterm continues to decode terminal
escape sequences and arrow keys. Terminal resize events are advertised to the
server. Raw mode and the alternate screen are restored on detach, server close,
or error.

## LEADER mode

| Key | Result |
|---|---|
| Bound action key | Performs action; returns to `NORMAL` with feedback |
| Leader key | Cancels (`Leader cancelled`) |
| `Esc` | Cancels (`Leader cancelled`) |
| Any other key | `Unknown leader key '<key>'`; returns to `NORMAL`; not forwarded |
| No key | Stays pending; no timeout |

## SCROLL (`leader [`)

| Key | Action |
|---|---|
| `j` / `k`, `↓` / `↑` | One line toward newer / older output |
| `Ctrl+d` / `Ctrl+u` | Half page down / up |
| `Ctrl+f` / `Ctrl+b`, `PageDown` / `PageUp` | Full page down / up |
| `g` / `Home`, `G` / `End` | Top of retained history / live bottom |
| `/` or `?` | Enter terminal SEARCH forward / backward |
| `v` | Enter VISUAL at current scroll position |
| `n` / `N` | Repeat last search forward / backward |
| `Ctrl+c` | Reset to live bottom and leave |
| `Esc` / `q` | Leave SCROLL preserving scroll position |

## VISUAL (`leader v`)

VISUAL selects terminal text, not panes. Pane management stays in Leader actions
and prompts.

| Key | Action |
|---|---|
| `h`/`j`/`k`/`l` or arrows | Move text cursor cell; vertical moves preserve preferred column |
| `0` / `$` | Start / last character of line |
| `w` / `b` / `e` | Next word / previous word / word end |
| `g` / `G` | Start / end of retained history |
| `H` / `M` / `L` | Top / middle / bottom visible line |
| `f`/`F` + char, `;` / `,` | Find character forward/back; repeat / reverse |
| `Ctrl+f`/`b`, `Ctrl+d`/`u` | Page up/down; half-page up/down |
| `1`–`9` prefix | Repeat count for motions |
| `Space` | Start selection with current type, or clear |
| `v` / `W` / `V` | Character / word / logical-line selection |
| `Tab` | Cycle selection type |
| `y` or `Enter` | Copy selection to buffer `copy` and exit VISUAL |
| `c` | Clear selection without leaving VISUAL |
| `/` or `?` | Enter SEARCH preserving selection and viewport |
| `Esc` | Clear active selection; exit VISUAL when no selection |
| `q` | Exit VISUAL |

The cursor is always a real character cell (wide Unicode trailing cells are
skipped), never lands on border/header/status chrome, is rendered independently
of the PTY application cursor, and auto-scrolls to stay visible. Copy writes
only to the server buffer `copy`; no system clipboard is claimed.

## SEARCH (`leader /`, or `/`/`?` from SCROLL/VISUAL)

| Context | Keys |
|---|---|
| Query editing | Characters edit; `Backspace`/`Delete`, `←`/`→`, `Home`/`End`; `Enter` confirms (empty repeats last search); `Esc` cancels to previous mode |
| Result navigation | `n` / `N` next/previous match; `c` case sensitivity; `w` whole word; `r` wraparound |
| Result scrolling | `j`/`k`, `PageUp`/`PageDown`, `Ctrl+d/u/f/b`, `g`/`G` keep search active |
| New query / exit | `/` or `?` new forward/backward query; `Esc` returns to previous mode preserving viewport/state |

All visible matches are highlighted, with the active match styled distinctly and
kept in view. Terminal SEARCH is separate from Manager workspace search.

## Session Select (`leader s`) — transient overlay

| Key | Action |
|---|---|
| `↑` / `↓`, `Home` / `End` | Move selection |
| `Enter` | Switch attached client to selected session |
| `n` | Prompt for new session name |
| `r` | Prompt to rename selected session |
| `x` | Confirm closing selected session |
| `Esc` | Close selector |

## Window Select (`leader w`) — transient overlay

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

## Transient prompt and confirm bars

| Context | Keys |
|---|---|
| Prompt (including resize prompt) | Type/paste text; `Enter` submit; `Esc` cancel back to previous overlay/mode; `Ctrl-U` clear |
| Confirm | `y`/`Y`/`Enter` confirm; `n`/`N`/`Esc` cancel |

Resize prompt accepts `grow|shrink direction [N|N%]` (for example `shrink left
2` or `grow down 10%`). The public status mode remains `NORMAL`.

## Command prompt (`leader :`) — transient

`Enter` runs the command; parse errors remain inline; `Esc` cancels. `search` /
`search-backward` enter terminal SEARCH; `manager-search` opens the Manager with
workspace search focused. See
[Keybindings and modes](/lugterm/guide/keybindings/#command-prompt).

## Help overlay (`leader ?`) — transient

| Key | Action |
|---|---|
| `↑` / `↓` or `k` / `j` | Scroll one line |
| `PageUp` / `PageDown` | Scroll one page |
| `Home` / `End` | Top / bottom |
| `Esc`, `q`, `?` | Close help |
| Leader then `?` | Toggle/close help |

## Lugterm Manager (`leader m`) — transient overlay

Manager search filters workspace entities (sessions, windows, panes, actions)
and is unrelated to terminal SEARCH.

| Key | Action |
|---|---|
| `Tab` / `Shift-Tab`, `←` / `→` | Switch sections (Sessions, Windows, Panes, Actions) |
| `↑` / `↓`, `Home` / `End`, `PageUp` / `PageDown` | Move selection |
| `Enter` | Activate selected item / confirm where offered |
| `/` | Start workspace search / filter |
| `n` | Create in current section |
| `r` | Rename |
| `x` | Close with explicit confirmation |
| `[` / `]` | Reorder selected window |
| `s` / `d` | Split pane right / down |
| `z` | Toggle zoom |
| `+` / `-` | Resize pane by 5% |
| `Esc` | Cancel prompt/confirm, clear search, or close Manager |
| `Ctrl-U` | Clear prompt/search input |

Key release events are ignored. Paste is accepted only in active input/search
fields; no input leaks to panes while an overlay is open.
