---
title: Concepts
description: Sessions, windows, panes, the background server, the leader key, and the five public interaction modes.
---

Lugterm has a small set of core concepts. Understanding them makes the rest of
the documentation predictable.

## Server and client

A background server owns all live state: sessions, windows, panes, terminals,
scrollback, buffers, groups, and hooks. It listens on a Unix domain socket
(`$XDG_RUNTIME_DIR/lugterm/lugterm.sock` by default, or the path given with
`--socket` / `LUGTERM_SOCKET`).

Two kinds of clients talk to that server:

- **The CLI** sends one request, prints the result, and exits.
- **The attach client (TUI)** attaches to a session and receives live
  snapshots until you detach or the session closes.

Most commands auto-start a background server when one is not running. Status
commands do not.

## Sessions

A **session** is a named workspace with its own ordered list of windows. It
survives detaching and reattaching; its processes keep running. Sessions can be
grouped, renamed, exported as JSON, and imported again.

```sh
lugterm connect dev       # attach to dev, creating it if needed
lugterm session list
lugterm session close dev --yes
```

Closing the last pane closes its window; closing the last window closes its
session.

## Windows

Each session contains one or more **windows**, numbered from 1. Only the active
window is drawn at a time, but every window keeps its own layout and running
panes. Windows have names, can be reordered or moved between sessions, and stay
in sync across the CLI, the status-bar window list, and the UI.

The status bar shows the window list by default, for example
`[1:editor*] 2:logs`: brackets mark the active window and `*` marks a window
with a running foreground process. Window indices stay contiguous after close,
reorder, and move.

## Panes

A **window** contains one or more **panes** arranged in a binary split tree.
Each pane has its own PTY process and terminal screen. Panes can be split, moved,
swapped, zoomed, resized, hidden and shown, marked, captured, or fed input from
the CLI. Pane indices are 1-based in layout order; stable IDs look like `%3`.

A single pane can be temporarily zoomed to fill its window. Floating panes are
planned but not implemented; see [Layouts](/lugterm/guide/layouts/).

## The leader key

Inside the attach client, all workspace management starts with the **leader
key**. The default is <kbd>Alt</kbd>+<kbd>Space</kbd> (`M-space` in
configuration). It is configurable:

```kdl
leader "C-a"
```

Pressing the leader immediately switches the status bar to `LEADER` and shows a
pending hint. A valid key performs the action; an unknown key shows feedback and
returns to `NORMAL`; `Esc` or pressing the leader again cancels. Pending leader
state never expires on a timer. Leader sequences are never forwarded to the
shell.

## Exactly five public interaction modes

The attach client exposes exactly five public keyboard modes:

1. **NORMAL** — ordinary input is forwarded to the active PTY; the leader key
   starts workspace management.
2. **LEADER** — waits for a configured workspace shortcut. All pane, window,
   session, resize, selector, Manager, Help, and command operations live here or
   in transient prompts opened from here.
3. **SCROLL** — browses the focused pane's terminal history without changing the
   PTY process. Scroll position is preserved per pane when leaving and restored
   on re-entry; new output does not force the viewport back to the bottom.
4. **VISUAL** — tmux-style terminal text selection over the shared terminal
   history document, with a visible cursor, vi motions, character/word/line
   selection, wrapped-line and Unicode handling, and copy to buffer `copy`.
5. **SEARCH** — terminal scrollback search over the focused pane, with query
   editing and result navigation phases, live highlighting, n/N navigation, and
   case-sensitivity, whole-word, and wraparound options.

Prompts, confirmation bars, Session/Window selectors, command input, the
floating Lugterm Manager, and the Help overlay are **transient UI contexts**
layered over these five modes. They do not introduce extra public keyboard
modes. Manager search (workspace entities) is separate from terminal `SEARCH`
(pane output and scrollback).

`PLUGIN INTERACTION` is not implemented and is never displayed. See
[Keybindings and modes](/lugterm/guide/keybindings/).

## CLI and TUI share one application layer

The CLI, attach client, Lugterm Manager, and workspace shortcuts all issue
requests to the same server-side engine. That means:

- Renaming a window from another terminal updates the attached status bar,
  Manager, and Window Select overlay immediately.
- Destructive actions validate the same targets and return the same errors.
- There is no separate state kept by the CLI that can drift from the server.
- SCROLL, VISUAL, and SEARCH read the authoritative pane history through the
  shared protocol and do not replace server state with captured text overlays.

## Output model

Human output goes to stdout and diagnostics to stderr. Add `--json` to any
command for machine-readable output; errors are emitted as a single JSON object
on stderr. Exit codes are stable: `0` success, `1` command failure, `2` usage
error, `3` server unavailable, and `8` configuration error.
