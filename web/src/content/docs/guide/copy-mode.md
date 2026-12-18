---
title: Scrollback, Visual selection, and Search
description: Browse pane history in SCROLL, select text in VISUAL, search scrollback in SEARCH, and copy content into a server buffer.
---

Lugterm provides three separate public modes for terminal history and text:
`SCROLL`, `VISUAL`, and `SEARCH`. All three operate on the focused pane's
authoritative terminal history (configured scrollback plus visible screen rows)
and share one cached text document. Manager search is a different feature used
to filter sessions, windows, panes, and actions inside the Lugterm Manager.

## SCROLL — browse history

Press leader `[` to enter `SCROLL`. The focused pane's viewport moves over
retained history without writing to the PTY process.

| Key | Action |
|---|---|
| `j` / `↓` | Scroll one line toward newer output |
| `k` / `↑` | Scroll one line toward older output |
| `Ctrl+d` / `Ctrl+u` | Half-page down / up |
| `Ctrl+f` / `Ctrl+b` or `PageDown` / `PageUp` | Full-page down / up |
| `g` / `Home` | Top of retained history |
| `G` / `End` | Live bottom |
| `/` or `?` | Enter terminal `SEARCH` forward / backward |
| `v` | Transition to `VISUAL` at the current scroll position |
| `n` / `N` | Repeat last search forward / backward and jump to a match |
| `Ctrl+c` | Reset to live bottom and leave SCROLL |
| `Esc` or `q` | Leave SCROLL preserving the current scroll position |

Scroll positions are stored per pane. New PTY output appends below the viewport
without forcing a jump to the bottom while you are browsing old output. Leaving
SCROLL (even to `NORMAL`) keeps the pane scrolled; returning to SCROLL restores
that pane's position, and switching panes never reuses another pane's scroll
state. Use `G` (or `Ctrl+c` in SCROLL) to return to live output explicitly.

## VISUAL — tmux-style text selection

Press leader `v` to enter `VISUAL`. VISUAL selects terminal content, not panes;
pane management stays in Leader actions and prompts. A visible text cursor is
rendered over the terminal content independently of the application's PTY
cursor, with a persistent hint showing line/column and selection state.

### Motions

| Keys | Action |
|---|---|
| `h` / `j` / `k` / `l` or arrows | Move cursor cell; vertical moves preserve preferred column |
| `0` / `$` | Start / last character of the line |
| `w` / `b` / `e` | Next word / previous word / word end (tmux-like word separators) |
| `g` / `G` | First / last line of retained history |
| `H` / `M` / `L` | Top / middle / bottom visible line |
| `f`/`F` then character | Find character forward / backward on the line |
| `;` / `,` | Repeat last character find forward / backward |
| `Ctrl+f` / `Ctrl+b` | Page down / up |
| `Ctrl+d` / `Ctrl+u` | Half-page down / up |
| `1`–`9` numeric prefix | Repeat count for motions (for example `2w`, `3j`) |

The cursor always lands on a real character cell, steps over double-width
Unicode characters without stopping on a trailing half-cell, clamps at content
boundaries, and auto-scrolls the viewport when approaching its edges.

### Selection and copy

| Keys | Action |
|---|---|
| `Space` | Start selection with current type, or clear an active selection |
| `v` | Start/change to character selection |
| `W` | Start/change to word selection |
| `V` | Start/change to logical-line selection |
| `Tab` | Cycle selection type (character → word → line) |
| `y` or `Enter` | Copy selection to server buffer `copy` and exit VISUAL |
| `c` | Clear selection without leaving VISUAL |
| `/` or `?` | Enter SEARCH while preserving selection and viewport |
| `Esc` | Clear an active selection; with no selection exit VISUAL |
| `q` | Exit VISUAL |

Character selection includes the endpoint cell (vi style). Word selection uses
tmux-like word boundaries and expands over the selected words. Line selection
selects complete logical lines, joining soft-wrapped terminal rows without
inserting spurious newlines. Selection rendering covers only terminal content
cells—never borders, headers, or the status bar.

### Use the copied text

Copied text is stored in the server buffer named `copy`. Buffers persist for the
server's lifetime and can be read or pasted from the CLI:

```sh
lugterm buffer show copy
lugterm buffer paste copy -t dev:1.1 --enter
lugterm buffer set log < build.log
lugterm buffer paste log -t dev:1.1
lugterm buffer list
lugterm buffer delete copy
```

System clipboard integration (OSC 52 or native tools) is not implemented; copy
goes only to the server buffer `copy`.

## SEARCH — terminal scrollback search

Press leader `/` (or `/` from SCROLL/VISUAL, or `?` for backward entry).
SEARCH is distinct from Manager search. It has two internal phases that are both
part of the single public `SEARCH` mode:

- **Query editing** — type characters; `Backspace`/`Delete`, `←`/`→`, `Home`/
  `End` edit; matches update live; `Enter` confirms; `Esc` cancels back to the
  previous mode without moving the original viewport. With an empty query,
  `Enter` repeats the last confirmed search if one exists.
- **Result navigation** — `n`/`N` next/previous match; `c` toggles case
  sensitivity; `w` toggles whole-word matching; `r` toggles wraparound; `j`/`k`,
  `PageUp`/`PageDown`, `Ctrl+d`/`u`/`f`/`b`, `g`/`G` retain scrolling abilities;
  `/` or `?` starts a new query forward/backward; `Esc` returns to the previous
  mode.

All visible matches are highlighted, with the active match styled distinctly
and kept visible as you navigate. Search handles Unicode text and matches across
wrapped terminal rows by scanning logical lines. Results are cached by terminal
content revision and extended incrementally when typing a longer prefix (full
rescan on option changes, backspace, or new output invalidation).

Transitions preserve context:

- `NORMAL → SCROLL → SEARCH → SCROLL → NORMAL`: confirmed search result
  navigation keeps the resulting scroll viewport when returning to SCROLL;
  cancelling query editing restores the original scroll viewport.
- `NORMAL → VISUAL → SEARCH → VISUAL`: selection, cursor, and visual viewport are
  preserved.
- SEARCH entered from NORMAL exits to NORMAL while preserving the resulting
  scrolled viewport of the focused pane.

## Limits

- Literal search only: regex search is not implemented.
- No mouse support; all scrolling, selection, and search is keyboard-driven.
- Visual selection supports characters, words, and logical lines; rectangular
  block selection is not implemented.
- Scrollback length is bounded by `scrollback` in `config.kdl` (default 10000
  lines per pane). Terminal history reflows on width resize for the main screen
  with wide-character preservation.
- Alternate-screen applications use their visible grid; shell scrollback remains
  the retained main-screen history.
