---
title: Status bar
description: Configure position, components, window list behavior, labels, symbols, and responsive rules.
---

The status bar is a single-row bar, bottom-aligned by default. It displays the
active mode and a navigable window list on the left, and activity, pane count,
and connection state on the right.

```text
NORMAL │ development │ [1:editor*] 2:logs 1 running │ 2 panes │ ● connected
```

## Components

Available component tokens:

| Token | Displays |
|---|---|
| `mode` | Current interaction mode label |
| `session` | Session name |
| `window` | Active window index and name |
| `window-list` | Compact navigable list of windows |
| `pane` | Active pane index and title |
| `pane-count` | Visible pane count |
| `activity` | Running / error / waiting summary |
| `connection` | Connected or disconnected indicator |
| `leader` | Configured leader key (for example `Alt+Space`) |

Default layout:

- `left`: `mode session window-list`
- `center`: empty
- `right`: `activity pane-count connection`

Configure position (`bottom`, `top`, `hidden`), ordering, labels, separator, and
window-list behavior:

```kdl
ui {
    status {
        position "bottom"            // bottom | top | hidden
        max-windows 8                // 1..=32; default 8
        compact #false               // index-only window list
        left "mode" "session" "window-list"
        center
        right "activity" "pane-count" "connection"
        separator "│"
        labels {
            connected "● connected"
            disconnected "○ disconnected"
            pane "pane"
            panes "panes"
            running "running"
            idle "idle"
            waiting "waiting"
            error "error"
            exited "exited"
            window-running "*"
        }
    }
}
```

## Window list navigation

The window list is a functional navigation element:

- Entries show `index:name`; compact mode shows just `index`.
- The active window is wrapped in `[brackets]` with primary emphasis.
- A window with running activity gets the configured marker (`*` by default).
  If space is extremely tight, the active window's marker is dropped before its
  name is truncated.
- At most `max-windows` entries are shown (default 8). The active window always
  stays visible; omitted windows collapse into `+N` counts before/after the
  visible slice.
- Navigate with leader `n` / `p` / `b`, leader `<` / `>`, leader `1`–`9`, or the
  Window Select overlay (`leader w`).
- Updates are event-driven from server snapshots: external CLI creation,
  rename, close, reorder, and move operations appear immediately.

## Responsive behavior

- The bar hides automatically below 20 columns or 3 rows.
- There is no outer left/right margin padding; the bar uses the full width.
- When horizontal space is tight, right-hand components drop first (from the
  right), then center components, then non-mode left components. Mode stays
  visible as long as the bar is shown.
- Window tabs receive the flexible remainder with a fair baseline share. The
  active window name is preserved first; long inactive names are truncated with
  an ellipsis using Unicode display width; overflow is summarized with `+N`.
  This avoids discarding the whole window list just to keep low-priority badges.
- At narrow widths, the active window remains represented in the window list
  rather than blindly clipping it out of view.
- Unicode window and session names are measured by display cells so layout and
  truncation do not corrupt wide characters.
- The attach client advertises rows accounting for status visibility so terminal
  content never draws underneath the status row.

## Mode indicator

The left mode label shows one of the five public modes: `NORMAL`, `LEADER`,
`SCROLL`, `VISUAL`, or `SEARCH`. Prompts, confirmations, selectors, command
input, Manager, and Help are transient overlays that keep the underlying public
mode visible. Labels are configurable under `ui.modes`; see
[Configuration reference](/lugterm/configuration/reference/).

## Activity semantics

- `RUNNING`: a foreground command (or non-shell root process) is active.
- `IDLE`: the interactive shell is at its prompt.
- `UNKNOWN`: activity inspection is unavailable or the pane could not be
  inspected.
- `WAITING`, `BUSY`, `EXITED`, and `ERROR` exist in the model for future explicit
  integrations; exiting panes are closed by the normal cascade.

On Linux, detection uses `/proc` foreground process groups and configured agent
rules. Other Unix systems use a simpler root-command fallback. See
[Activity detection and agents](/lugterm/advanced/activity/).

## Live reload

Changing status settings and running `lugterm server reload` updates attached
clients live, including borders/insets that affect pane content areas.

## Limits

- Status information format templates and refresh intervals are not
  configurable in this release.
- The status bar is not mouse-clickable; navigation is keyboard and CLI-driven.
