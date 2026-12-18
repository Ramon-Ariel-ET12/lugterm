---
title: Status bar
description: Configure position, components, window list behavior, labels, symbols, and responsive rules.
---

The status bar is a single-row bar, bottom-aligned by default. It displays the
active mode and a navigable window list on the left, and activity, pane count,
and connection state on the right.

```text
NORMAL │ development │ [1:editor*] 2:logs    1 running │ 2 panes │ ● connected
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
        max-windows 4                // 1..=32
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
- At most `max-windows` entries are shown. The active window stays visible while
  hidden windows collapse into `+N` counts before/after the visible slice.
- Navigate with leader `n` / `p`, leader `1`–`9`, or the Window Select overlay
  (`leader w`).
- Updates are event-driven from server snapshots: external CLI creation,
  rename, close, reorder, and move operations appear immediately.

## Responsive behavior

- The bar hides automatically below 20 columns or 3 rows.
- When horizontal space is tight, right-hand components are dropped first, then
  center, preserving the mode indicator as long as possible.
- At narrow widths, the active window and running marker remain visible in the
  window list rather than blindly clipping the active window out of view.
- The attach client advertises rows accounting for status visibility so terminal
  content never draws underneath the status row.

## Mode indicator

The left mode label is `NORMAL` by default and switches to `LEADER`, `COMMAND`,
`VISUAL`, `COPY`, `RESIZE`, `SEARCH`, `SESSION SELECT`, `WINDOW SELECT`,
`PROMPT`, `CONFIRM`, `MANAGER`, or `HELP` as appropriate. Every displayed label
is configurable under `ui.modes`; see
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
