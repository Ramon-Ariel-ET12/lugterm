# Lugterm Interface

Lugterm's attach client is a keyboard-first, card-based terminal workspace with
a minimal bottom status bar and a first-class floating **Lugterm Manager**.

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
- Headers adapt to width: the focus indicator and pane title are preserved
  first, optional metadata is dropped, and long values/process names are
  truncated with `…`. Very small panes fall back to borderless content.
- Border styles: `rounded` (default), `square`, `minimal` (top rule only), and
  `hidden` (no chrome; content uses the full rectangle).
- Marked panes show `◆`; zoomed panes show a `zoom` badge.

### Activity model

Process state comes from the OS (Linux `/proc`) and configured agent rules,
never from rendering code:

| State | Meaning |
|---|---|
| `IDLE` | Interactive shell is at its prompt |
| `RUNNING` | A foreground command or non-shell root process is running |
| `UNKNOWN` | Inspection is unavailable or activity is disabled |
| `EXITED` / `ERROR` | Process exit status known (model/header support; exiting panes close by default) |
| `WAITING` / `BUSY` | Reserved for explicit integrations; not guessed from silence |

Agent awareness matches exact process basenames against configurable rules
(defaults: Claude Code, Codex, Gemini CLI) and displays the matched agent in
pane headers (when the `agent` field is enabled) and in manager details. It
does not claim protocol-level integration or label quiet processes as waiting.

## Status bar

The default status bar sits at the bottom, uses one row, and stays minimal:

```text
 NORMAL │ development │ 1:editor              1 running │ 2 panes │ ● connected
```

- The left-most component is the interaction mode: `NORMAL`, `MANAGER`,
  `SEARCH`, `PROMPT`, `CONFIRM`, or `HELP` (labels and colors configurable).
- Default components: left `mode session window`; center empty; right
  `activity pane-count connection`.
- Available components: `mode`, `session`, `window`, `window-list`, `pane`,
  `pane-count`, `activity`, `connection`, `leader`.
- Position: `bottom` (default), `top`, or `hidden`. On very small terminals the
  bar hides automatically; when narrow, right-hand components are dropped first
  while keeping the mode indicator readable.
- Labels/icons, separator, component ordering, and all colors are configurable.

## Themes

Presets: `default`, `minimal`, `dark`, `light`, and `high-contrast`, with
per-property color overrides (`background`, `foreground`, `primary`,
`secondary`, `muted`, `border*`, status colors, mode colors, state colors,
selection colors, and panel colors). Colors accept `#rrggbb`, `ansi:N`,
`default`, or named colors.

Rendering detects true color (`COLORTERM`, modern terminals), falls back to
256/16-color palettes for other `TERM` values, and uses attributes plus symbols
in monochrome mode (`TERM=dumb` or `NO_COLOR`). Pane terminal output preserves
application colors while mapping default foreground/background to the theme.

## Keyboard shortcut help

Press the leader key then `?` (`Alt+Space ?` by default) to open the **LUGTERM
HELP** overlay. It lists the current leader's workspace shortcuts and the
Lugterm Manager keys, and shows the configured prefix (`Alt+Space` by default).
While help is open it owns keyboard input; nothing is forwarded to the shell.
`↑`/`↓` or `j`/`k`, `PageUp`/`PageDown`, and `Home`/`End` scroll the list
(when needed on small terminals). `Esc`, `q`, `?`, or leader+`?` closes help
and restores input to the active pane. `Ctrl`/`Alt`-modified keys other than
the leader toggle are ignored so they do not scroll or leak.

## Lugterm Manager

Press the leader key (`Alt+Space`, configured as `M-space`, by default) then `m` to open the centered
floating manager. It overlays the workspace, keeps the status bar visible, and
owns keyboard input until closed.

### Sections

- **Sessions** — search, create (`n`), rename (`r`), switch (`Enter`), close
  (`x` then `y`), with window/pane counts, attached clients, and group metadata.
- **Windows** — list windows of the selected session, create (`n`), select
  (`Enter`), rename (`r`), close (`x` then `y`), and reorder (`[` / `]`).
- **Panes** — list panes of the selected window with title, index, activity
  state, foreground process/agent, size, and badges. `Enter` focuses a pane,
  `s` splits right, `d` splits down, `x` closes with confirmation, `z` toggles
  zoom, and `+` / `-` grow or shrink on the horizontal boundary by 5%.
- **Actions** — quick actions: New Session, New Window, Split Pane Right, Split
  Pane Down, Focus Next Pane, Toggle Pane Zoom, Rename Session, Close Pane,
  Refresh State, and Close Manager. Search filters actions as well.

All actions send the same IPC requests and engine operations used by the CLI;
the manager contains no duplicate session/window/pane business logic.

### Interaction

| Context | Keys |
|---|---|
| Navigation | `↑`/`↓`, `Home`/`End`, `PageUp`/`PageDown` |
| Sections | `Tab`, `Shift-Tab`, `←`, `→` |
| Activate | `Enter` |
| Search | `/` to focus; type to fuzzy-filter and rank matches; `Enter` applies filter; `Esc` clears filter; `Ctrl-U` clears and leaves search |
| Prompts | Type, arrows/Home/End, `Backspace`/`Delete`, `Ctrl-U` clear, `Ctrl-A`/`Ctrl-E` home/end, `Enter` submit, `Esc` cancel |
| Confirmations | `y`/`Y`/`Enter` confirm, `n`/`N`/`Esc` cancel |
| Close manager | `Esc` (clears an active filter first if present) |
| Help overlay | Leader then `?` to open/close; `↑`/`↓`, `PgUp`/`PgDn`, `Home`/`End` scroll; `Esc`/`q`/`?` close |

Only key-press events trigger actions; key repeat/release events do not
duplicate destructive operations. While the manager is open, no keys or pasted
text are forwarded to the pane. Closing restores input ownership to the
authoritative active pane on the server—including after an external CLI focus
or session change or after a previously focused pane was removed. Opening and
canceling the manager does not change focus.

State synchronization uses an authoritative `manager_state` request on open,
every 150 ms while open, and after actions/snapshot changes. Selection follows
stable entity IDs and recovers to the current/active entity or nearest valid
index when an entity disappears; empty lists and stale targets show deliberate
empty/error states instead of panicking.

## Configuration

See [configuration.md](configuration.md) for the complete `ui { ... }` schema.
Validate changes with `lugterm config validate`; apply them to a running server
with `lugterm server reload`.

## Current limitations

- No Visual/Copy mode, mouse support, which-key, or command palette yet; the
  status bar only shows modes that actually exist (including `HELP`).
- Manager shortcuts are fixed; only the leader key is configurable until the
  planned keybinding table architecture lands.
- Status bar information format templates and refresh intervals are not
  configurable yet; component ordering, labels, separators, and colors are.
- Panes whose process exits are removed (and cascade-close windows/sessions)
  rather than remaining in an exited state.
- Manager state polling and activity inspection use OS process data; on
  non-Linux Unix and non-Unix builds activity may be `UNKNOWN`.
