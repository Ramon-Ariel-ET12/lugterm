---
title: Keybindings and modes
description: Five public interaction modes, the configurable leader keymap, direct resize actions, scroll/visual/search keys, and transient overlays.
---

## Five public interaction modes

Lugterm exposes exactly five public keyboard modes: `NORMAL`, `LEADER`,
`SCROLL`, `VISUAL`, and `SEARCH`. Everything else—command input, rename/move
prompts, close confirmations, Session/Window selectors, the Manager, and Help—is
a transient overlay layered over the current mode and does not add another
public mode.

| Mode | Entered by | Valid input and exit |
|---|---|---|
| `NORMAL` | Startup; finishing/cancelling a mode | Input forwarded to active pane (`Esc` forwarded literally); leader starts `LEADER` |
| `LEADER` | Leader key | Action key or alt shortcut; `Esc`/leader cancels; invalid key returns to `NORMAL` with feedback; never times out |
| `SCROLL` | Leader `[` | History navigation (`j/k`, `Ctrl+d/u`, `Ctrl+f/b`, `g/G`); `/`/`?` search; `v` visual; `Esc`/`q` exit preserving position |
| `VISUAL` | Leader `v` | Text cursor motions and selection (`Space`/`v`/`V`/`W`, `y`, `c`, `/`, `Esc`) |
| `SEARCH` | Leader `/` or `/`/`?` from SCROLL/VISUAL | Query editing then result navigation (`n/N`, `c/w/r`, scroll keys, `/`, `Esc`) |

Transient overlays are presentation/input contexts only:
- **Prompt** — rename/create/move/resize input bar; `Enter` submit, `Esc` cancel, `Ctrl-U` clear.
- **Confirm** — `y`/`Y`/`Enter` confirm, `n`/`N`/`Esc` cancel.
- **Session/Window Select** — lists authoritative sessions/windows; `n`, `r`, `x`, `[`/`]`, `m`, `Enter`, `Esc`.
- **Command** — leader `:` opens the transient command prompt; parse errors stay inline.
- **Manager** — leader `m`; has its own workspace-entity search (`/`) distinct from terminal `SEARCH`.
- **Help** — leader `?`; scrollable overlay closed with `Esc`/`q`/`?` or leader+`?`.

Ordinary input typed into an active overlay or text mode never reaches the pane.
Closing the overlay restores input ownership to the five-mode state machine.

## Leader key and keymap

The leader defaults to <kbd>Alt</kbd>+<kbd>Space</kbd> (`M-space`). Configure it
with `leader "C-b"`, `leader "C-a"`, `leader "M-x"`, `leader "C-space"`, or
`leader "M-space"`.

| Action key | Action | Action key | Action |
|---|---|---|---|
| `m` | Lugterm Manager | `?` | Help overlay |
| `d` | Detach | `c` | New window |
| `n` / `p` / `b` | Next / previous / last window | `w` | Window Select |
| `<` / `>` | Move active window left / right | `t` / `&` | Rename / close active window |
| `1`–`9` | Select window by index | `s` | Session Select |
| `%` / `"` | Split pane right / down | `M` | Move active pane to window |
| `h` `j` `k` `l` | Focus left / down / up / right | `H` `J` `K` `L` | Grow pane left / down / up / right |
| `{` `(` `)` `}` | Shrink pane from left / bottom / top / right | `S` | Prompt to swap active pane with target |
| `o` / `O` / `;` | Next / previous / last pane | `x` | Close active pane (confirm) |
| `z` | Toggle zoom | `r` | Open transient resize prompt |
| `v` | Visual text selection | `[` | Scroll history |
| `:` | Transient command prompt | `/` | Terminal scrollback search |

All actions except `1`–`9` are configurable under `ui.keybindings`. Duplicate
effective bindings are rejected with a diagnostic. Legacy configuration action
name `copy` is accepted as an alias for `scroll`; configuration `show` emits
`scroll`. See [Keybindings configuration](/lugterm/configuration/keybindings/).

### Leader feedback and no timeout

Pressing the leader switches the status bar to `LEADER` and shows a persistent
pending hint. A valid action returns to `NORMAL` immediately with optimistic
feedback, then completion or error feedback from the server. An invalid key
shows `Unknown leader key '…'`. `Esc` or pressing the leader again shows
`Leader cancelled`. There is **no keybinding timeout**: pending leader state is
not expired by a timer, so you can pause as long as needed. Leader keys never
reach the shell.

## Direct repeatable resize

Pane management and resizing use Leader directly; there is no separate `RESIZE`
public mode.

- Leader `H` / `J` / `K` / `L` grows the active pane toward left / down / up /
  right by 5%. Repeated presses repeat the operation in the same Leader flow.
- Leader `{` / `(` / `)` / `}` shrinks the active pane from its left / bottom /
  top / right edge by 5%.
- Leader `r` opens a transient resize prompt accepting `grow|shrink direction
  [N|N%]`, for example `shrink left 2` or `grow down 10%`.
- Resize moves the split boundary at the selected pane's pressed edge and
  exchanges exact cells with the adjacent boundary subtree. Growing then
  shrinking with the same amount restores exact geometry; nested
  same-orientation siblings keep their dimensions; feasible layouts keep every
  pane at least one cell. Pressing toward an unavailable outer boundary leaves
  geometry intact.
- CLI `pane resize` remains available for explicit/scripted sizing.

## SCROLL keys

| Key | Action |
|---|---|
| `j` / `k` or `↓` / `↑` | Line toward newer / older output |
| `Ctrl+d` / `Ctrl+u` | Half-page down / up |
| `Ctrl+f` / `Ctrl+b` or `PageDown`/`PageUp` | Full-page down / up |
| `g` / `G` (or `Home`/`End`) | Top of history / live bottom |
| `/` / `?` | Search forward / backward |
| `v` | Enter VISUAL at this scroll position |
| `n` / `N` | Repeat last search and jump to match |
| `Ctrl+c` | Reset to bottom and exit |
| `Esc` / `q` | Exit preserving the pane's scroll position |

## VISUAL keys

VISUAL selects terminal text, not panes. Pane focus, swap, move, and close are
Leader actions and prompts.

- Cursor: `h/j/k/l` or arrows, `0`/`$`, `w`/`b`/`e`, `g`/`G`, `H`/`M`/`L`,
  `Ctrl+f`/`Ctrl+b`, `Ctrl+d`/`Ctrl+u`; `f`/`F` followed by a character and
  `;`/`,` to repeat/reverse; numeric `1`–`9` prefix counts.
- Selection: `Space` toggles selection; `v` starts/changes character selection;
  `W` word selection; `V` logical-line selection; `Tab` cycles selection type.
- `y` or `Enter` copies the selection to buffer `copy` and exits VISUAL.
- `c` clears selection without leaving VISUAL; `/` or `?` enters SEARCH while
  preserving selection and viewport; `Esc` clears selection first, then exits VISUAL
  when no selection remains; `q` exits.
- The cursor is always a real selectable cell (never trailing half of a wide
  character, border, header, or status bar), auto-scrolls to stay visible, and
  is rendered independently of the PTY application cursor.

## SEARCH keys

Query editing (internal phase, still public `SEARCH`):
- Characters edit the query; `Backspace`, `Delete`, `←`/`→`, `Home`/`End` edit.
- `Enter` confirms to results; empty query with a previous search repeats it.
- `Esc` cancels back to the previous mode and restores its viewport.

Result navigation:
- `n` / `N` next / previous match.
- `c` toggle case sensitivity, `w` toggle whole-word matching, `r` toggle
  wraparound.
- `j`/`k`, `PageUp`/`PageDown`, `Ctrl+d/u/f/b`, `g`/`G` scroll while keeping
  the active search.
- `/` or `?` start a new query forward/backward; `Esc` returns to the previous
  mode preserving the result viewport (except VISUAL, which keeps its own
  selection/cursor viewport).

## Session and Window selectors

Selectors are transient overlays listing authoritative sessions/windows from the
latest snapshot. `n` opens a prompt for a name; `r` prompts for rename; `x` opens
a confirmation before closing. Window Select also supports reorder (`[`/`]`) and
move (`m`, destination session prompt). Cancelling a prompt returns to the
selector; the public status mode remains `NORMAL`.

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

## Command prompt

Leader `:` opens a transient command line (public mode remains `NORMAL`):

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
manager                       manager-search              search
search-backward               reload                      help
visual                        scroll                      sessions
windows
```

`search` / `search-backward` enter terminal SEARCH; `manager-search` opens the
Manager with workspace search focused. Parse or server errors remain inline and
do not close the command prompt. `Esc` cancels.

## Configuring keys

```kdl
ui {
    keybindings {
        manager "m"
        last-window "b"
        move-window-left "<"
        grow-right "L"
        shrink-left "{"
        swap-pane "S"
        scroll "["
    }
}
```

39 leader-prefix actions are configurable in this release. There is no keybinding
timeout; legacy `timeout-ms` is accepted and ignored. Keys inside SCROLL, VISUAL,
SEARCH query input, transient prompts/selectors, the Manager, and the Help
overlay are fixed. Window index shortcuts `1`–`9` are fixed. Mode labels under
`ui.modes` now include `scroll`; obsolete `copy`/`resize` mode labels are gone.

The help overlay (`leader ?`) is generated from the active keymap and shows the
configured leader in readable form (for example `Alt+Space`). See also the
[shortcut reference](/lugterm/reference/shortcuts/).
