---
title: Scrollback and copy mode
description: Navigate pane scrollback, select lines, copy into a server buffer, and paste it elsewhere.
---

`COPY` mode is Lugterm's scrollback viewer and line-copy interface. It captures
the active pane's terminal content (including configured scrollback) into an
overlay, lets you select text by line, and copies the selection into the
server's named buffer `copy`. Visual mode's cell cursor is viewport-local and
does not replace scrollback selection; use COPY mode for scrollback lines.

## Enter

Press leader `[` in the attach client. Lugterm requests the active pane's
scrollback from the server and opens the `COPY` overlay when it arrives.

If the pane closes before the capture returns, the overlay closes cleanly with a
failure notice rather than keeping stale data.

## Navigate and select

| Key | Action |
|---|---|
| `↑` / `↓` or `k` / `j` | Move cursor one line |
| `PageUp` / `PageDown` | Move one page |
| `Home` / `End` or `g` / `G` | Jump to top / bottom |
| `Space` | Set or clear the selection anchor |
| `y` / `Enter` / `c` | Copy the current line or anchored range to buffer `copy` and exit |
| `Esc` / `q` | Exit without copying |

When no anchor is set, copying takes the current line. When an anchor is set,
the range between the anchor and cursor is copied in order. Copy completion and
errors appear as a toast.

## Use the copied text

The copied text is stored in the server buffer named `copy`. Buffers persist for
the server's lifetime and can be read or pasted from the CLI:

```sh
lugterm buffer show copy
lugterm buffer paste copy -t dev:1.1 --enter
lugterm buffer set log < build.log
lugterm buffer paste log -t dev:1.1
lugterm buffer list
lugterm buffer delete copy
```

`pane capture` is the non-interactive alternative for larger automation tasks:

```sh
lugterm pane capture -t dev:1.1 --scrollback --lines 200
lugterm pane capture -t dev:1.1 --to-buffer log
```

## Limits

- Copy mode does not have incremental search, regex search, or history yet.
- System clipboard integration (OSC 52 or native clipboard tools) is not
  implemented; copies go to the server buffer `copy`.
- Scrollback length is bounded by `scrollback` in `config.kdl` (default 10000
  lines per pane).
- Screen content during capture reflects the pane's VT screen model; alternate
  screen and scrollback are handled by the terminal state.
