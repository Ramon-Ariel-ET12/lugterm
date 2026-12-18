# Lugterm Interface

Lugterm's attach client is a keyboard-first, card-based terminal workspace with
a minimal customizable status bar, a visible leader mode, modal management
without requiring the Manager, and a first-class floating **Lugterm Manager**.

## Pane cards

Panes render as lightweight bordered cards by default:

```text
╭─ ● 1 · editor · hx · RUNNING ───────────╮
│ $ hx src/main.rs                        │
│                                         │
╰─────────────────────────────────────────╯
```

- `●` marks the focused pane; `○` marks unfocused panes. Focus also uses the
  focused border color, bold border weight, and primary header color.
- Header fields are configurable (`index`, `title`, `process`, `state`,
  `agent`, `cwd`, `marked`) and default to `index title process state`.
- Headers adapt to width: focus indicator and title are preserved first,
  optional metadata is dropped, long values/process names truncate with `…`,
  and tiny panes fall back to borderless content.
- Border styles: `rounded` (default), `square`, `minimal` (top rule), `hidden`.
- Marked panes show `◆`; zoomed panes show a `zoom` badge.

### Activity model

Process state comes from the OS (Linux `/proc`) and configured agent rules,
never from rendering code:

| State | Meaning |
|---|---|
| `IDLE` | Interactive shell is at its prompt |
| `RUNNING` | A foreground command or non-shell root process is running |
| `UNKNOWN` | Inspection unavailable or activity disabled |
| `EXITED` / `ERROR` | Process exit status known (model/header support; exiting panes close by default) |
| `WAITING` / `BUSY` | Reserved for explicit integrations; never guessed from silence |

Agent awareness matches exact process basenames against configurable rules
(defaults: Claude Code, Codex, Gemini CLI). Window entries in the status bar
also show a `*` marker (configurable `window-running`) when a window contains a
running pane.

## Status bar

The default status bar is one minimal bottom row:

```text
 NORMAL │ development │ [1:editor*] 2:logs    1 running │ 2 panes │ ● connected
```

- The left-most component is the interaction mode: `NORMAL`, `LEADER`,
  `COMMAND`, `VISUAL`, `SEARCH`, `COPY`, `RESIZE`, `SESSION SELECT`,
  `WINDOW SELECT`, `PROMPT`, `CONFIRM`, `MANAGER`, or `HELP` (labels and colors
  configurable).
- **Window navigation:** the window list defaults on the left and shows
  `index:name`, wraps the active window in `[brackets]` with primary emphasis,
  adds the running marker, limits entries to `status.max-windows` (default 4),
  keeps the active window visible, and shows `+N` counts for hidden windows.
  `status.compact #true` switches to index-only entries. Navigate with leader
  `n`/`p`, leader `1`-`9`, or the Window Select overlay (`leader w`).
- Default components: left `mode session window-list`; center empty; right
  `activity pane-count connection`. Available: `mode`, `session`, `window`,
  `window-list`, `pane`, `pane-count`, `activity`, `connection`, `leader`.
- Position: `bottom` (default), `top`, or `hidden`. The bar hides below 20
  columns or 3 rows; when narrow, right-hand components are dropped first while
  preserving the mode indicator.
- Labels/icons, separator, component ordering, window limit, compact mode, and
  colors are configurable. Window-list updates are event-driven from
  authoritative server snapshots, including external CLI mutations.

## Leader mode and feedback

Pressing the leader (`Alt+Space` / `M-space` by default) immediately switches
the status bar to `LEADER` and shows a `LEADER: waiting for key (? for help)`
toast. A valid shortcut returns to `NORMAL` immediately with action feedback
(optimistic pending toast, then completion or error from the server). An
unbound key clears leader mode, displays `Unknown leader key '<key>'`, and is
never forwarded to the shell. An unfinished sequence expires after
`keybindings.timeout-ms` (default 1500 ms), restores the prior mode, and shows
`Leader sequence timed out`. Pressing the leader again cancels the pending
sequence with `Leader cancelled`.

Shortcuts after the leader are configurable in `ui.keybindings` and listed in
the help overlay (`leader ?`):

| Action | Default key | Description |
|---|---|---|
| `manager` | `m` | Open Lugterm Manager |
| `help` | `?` | Keyboard shortcut help |
| `detach` | `d` | Detach (session keeps running) |
| `new-window` | `c` | Create window |
| `next-window` / `previous-window` | `n` / `p` | Switch windows |
| window index | `1`-`9` (fixed) | Select window by index |
| `window-select` | `w` | Window selector overlay |
| `session-select` | `s` | Session selector overlay |
| `split-right` / `split-down` | `%` / `"` | Split pane |
| `focus-left/down/up/right` | `h` `j` `k` `l` | Focus pane (arrows also work) |
| `next-pane` / `last-pane` | `o` / `;` | Cycle / return focus |
| `close-pane` / `zoom-pane` | `x` / `z` | Close / toggle zoom |
| `resize-pane` | `r` | Enter resize mode |
| `visual` | `v` | Enter pane visual mode |
| `copy` | `[` | Enter scrollback copy mode |
| `command` | `:` | Enter command mode |
| `search` | `/` | Open Manager in search mode |

## Keyboard-first management without the Manager

Every management workflow has a keyboard path (CLI equivalents remain in
[cli.md](cli.md)):

- **Sessions:** `leader s` opens Session Select: `↑`/`↓`/`Home`/`End` move;
  `Enter` switches the attached session; `n` creates a new session prompt; `r`
  renames the selected session; `x` asks for confirmation (`y`/`n`) before
  closing. `leader d` detaches. The Manager remains an optional visual overview.
- **Windows:** `leader c` creates; `leader n`/`p` switch; `leader 1`-`9` selects
  by index; `leader w` opens Window Select: `Enter` switches; `n` creates; `r`
  renames; `x` closes with confirmation; `[`/`]` reorder; `m` prompts for a
  destination session to move the window.
- **Panes:** leader `%`/`"` split; `h`/`j`/`k`/`l` or arrows focus; `o`/`;`
  next/last; `z` zoom; `x` close. `leader v` enters **VISUAL** pane selection:
  highlight another pane with `h`/`j`/`k`/`l` or arrows, `Enter` focuses it,
  `s` swaps it with the original pane, `Esc` cancels. `leader r` enters
  **RESIZE** mode: arrows or `h`/`j`/`k`/`l` grow the active pane by 5%,
  uppercase `H`/`J`/`K`/`L` or Shift+arrows shrink it, and `Enter`/`Esc` exit.
  Floating pane toggling is not implemented.
- **Command mode:** `leader :` opens a `:` input line supporting `new-session
  [name]`, `rename-session <name>`, `close-session`, `session <target>`,
  `new-window [name]`, `next-window`/`prev-window`, `window <index>`,
  `rename-window <name>`, `close-window`, `move-window <session> [index]`,
  `reorder-window <index>`, `split [right|down] [size]`, `close-pane`,
  `zoom [on|off]`, `resize <left|right|up|down> [size]`, `focus
  <left|right|up|down|next|prev|last>`, `next-pane`/`prev-pane`/`last-pane`,
  `swap <pane>`, `detach`, `manager`, `search`, `help`, `visual`, `copy`,
  `sessions`, and `windows`. Parse errors stay in command mode with inline
  error feedback; `Esc` cancels.
- **Copy/scrollback mode:** `leader [` captures the active pane's scrollback
  into a full overlay. `↑`/`↓` or `k`/`j`, `PageUp`/`PageDown`, `Home`/`End`
  (and `g`/`G`) move the cursor; `Space` sets/clears a line selection anchor;
  `y`/`Enter`/`c` copy the current line or selected range into the server
  buffer named `copy` and exit with feedback; `Esc`/`q` exits.
- **Search:** `leader /` opens the Lugterm Manager directly in `SEARCH` mode
  over sessions; type to fuzzy-filter, `Enter` applies, `Esc` clears search,
  `Esc` again closes the Manager.

## Modes and input routing

Every displayed mode is implemented and owns input until it exits:

| Mode | Entered by | Behavior / exit |
|---|---|---|
| `NORMAL` | startup, completing/cancelling a mode | Input forwarded to active pane |
| `LEADER` | leader key | Waits for binding/index; valid action runs, `Esc` cancels, invalid/timeout shows feedback and returns to `NORMAL` |
| `COMMAND` | leader `:` | Command line; `Enter` runs, parse error stays, `Esc` exits |
| `VISUAL` | leader `v` | Pane selection highlight; `Enter` focus, `s` swap, `Esc` cancel |
| `COPY` | leader `[` | Scrollback overlay; selection/copy as above; `Esc`/`q` exits |
| `RESIZE` | leader `r` | Grow/shrink active pane; `Enter`/`Esc` exits |
| `SESSION SELECT` | leader `s` | Session overlay; `Enter` switch, `n`/`r`/`x` manage, `Esc` exits |
| `WINDOW SELECT` | leader `w` | Window overlay; `Enter` switch, `n`/`r`/`x`/`[`/`]`/`m` manage, `Esc` exits |
| `PROMPT` | selector create/rename/move | Text input; `Enter` submit, `Esc` cancel back to selector, `Ctrl-U` clear, paste supported |
| `CONFIRM` | destructive selector action | `y`/`Y`/`Enter` confirm, `n`/`N`/`Esc` cancel; `Esc`/`q` exits overlay |
| `MANAGER` | leader `m` | Floating Manager sections; see below |
| `HELP` | leader `?` | Scrollable shortcut reference; `Esc`/`q`/`?` or leader+`?` closes |
| `SEARCH` | Manager `/` or leader `/` | Search input inside Manager; `Esc` clears/exits search |
| `PROMPT` / `CONFIRM` (Manager) | inside Manager | Same input/confirmation rules |

Keys/paste are never forwarded to a pane while a modal mode owns input; `Ctrl`
and `Alt`-modified keys are ignored by non-input modes so leader chords cannot
leak as content. `VISUAL` uses a distinct secondary border/header color, a
status `VISUAL` label, and a mode hint toast.

## Lugterm Manager

Press leader `m` to open the centered floating manager (optional visual control
center). It owns keyboard input until closed and preserves the workspace.

- **Sessions:** list/search/create (`n`)/rename (`r`)/switch (`Enter`)/close
  (`x` then `y`) with window/pane/running/attached/group metadata.
- **Windows:** list/create/select/rename/close/reorder (`[`/`]`).
- **Panes:** list with activity/process/agent/size/badges; `Enter` focus, `s`
  split right, `d` split down, `x` close confirm, `z` zoom, `+`/`-` resize.
- **Actions:** quick actions for New Session, New Window, Split Right/Down,
  Focus Next, Toggle Zoom, Rename Session, Close Pane, Refresh, Close Manager,
  searchable with fuzzy ranking.
- Navigation: `↑`/`↓`, `Home`/`End`, `PageUp`/`PageDown`; sections via `Tab`,
  `Shift-Tab`, `←`/`→`; `/` search; `Esc` clears filter then closes. Only
  key-press events trigger actions (repeat/release ignored).

Manager state synchronizes from authoritative `ManagerState` snapshots on open,
while open (150 ms), and after actions; selection follows stable IDs and
recovers when entities disappear. No state polling occurs while closed and
unchanged responses do not trigger redraws. External CLI mutations update both
the Manager and status bar through server-pushed snapshots. Closing restores
input to the server-authoritative active pane; opening does not mutate focus.

## Themes and terminal background inheritance

Presets: `default`, `minimal`, `dark`, `light`, `high-contrast`, with per-color
overrides. **The default and minimal presets do not paint a full-screen
background**: they use terminal default foreground/background and ANSI palette
colors for borders, modes, status/activity accents, and manager chrome. The
canvas only emits foreground/accent SGR codes, leaving terminal transparency,
blur, and background images intact. Terminal-native reverse video is preserved
when both colors are default. Explicit configured backgrounds (`theme { preset
"dark" }`, `background "#0b0f17"`, etc.) paint colors normally. Selection rows
and focused borders may use explicit accent colors; these are intentional UI
highlights, not a full-screen background.

True color is used when advertised; otherwise 256/16-color fallbacks and
monochrome attributes/symbols apply. `server reload` applies theme/UI changes
live and recomputes pane insets when border chrome changes.

## Current limitations

- No mouse support, which-key, command palette, or plugin interaction UI.
- Floating panes/stacked layouts are not implemented.
- `SCROLL` is presented as the `COPY` mode (scrollback navigation + line copy);
  `PANE SELECT` is presented as `VISUAL` pane selection; `PLUGIN INTERACTION`
  is not implemented. Modes that do not exist are never shown.
- Only leader-prefix action keys and timeout are configurable; keys inside
  selectors, copy/visual/resize/command modes, Manager, and help are fixed.
- Status bar information format templates and refresh intervals are not
  configurable; position, fields, ordering, labels/icons, window limit, compact
  mode, separator, and colors are.
- No copy-mode incremental/regex search or clipboard system integration; copied
  lines go to the server buffer named `copy`.
- Exited panes close per existing tmux-like cascade; `WAITING`/`BUSY` require
  future explicit integrations.
- Activity detection uses Linux `/proc`; other platforms fall back to
  `UNKNOWN`. Non-Unix builds lack server/attach runtime.
