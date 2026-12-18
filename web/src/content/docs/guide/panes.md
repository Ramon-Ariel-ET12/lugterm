---
title: Panes
description: Split, focus, move, swap, resize, zoom, capture, hide, and close PTY panes.
---

Each pane runs a real PTY process and owns a VT terminal screen with scrollback.
Panes form a binary split layout inside their window.

## Split

```sh
lugterm pane split -t dev --direction down --size 30%
lugterm pane split -t dev --direction right --cwd ../app --cmd "npm test"
lugterm split --direction right          # shortcut for the active pane
```

`--direction` accepts `right` (default), `down`, `left`, or `up`. `--size`
accepts cells (`20`) or a percentage (`30%`). `--no-focus` keeps focus on the
original pane.

Inside the TUI, leader `%` splits right and leader `"` splits down. New panes
receive `cwd` and `cmd` flags when spawned.

## Focus

```sh
lugterm pane focus left -t dev:1.2
lugterm pane focus next
lugterm pane focus last
```

Directions: `left`, `right`, `up`, `down`, `next`, `prev`, `last`. In the TUI,
leader `h` `j` `k` `l` focus a pane, `o` focuses the next pane, `O` focuses the
previous pane, and `;` returns to the previously focused pane.

## Move and swap

```sh
lugterm pane swap -t dev:1.1 --with dev:1.2
lugterm pane move -t dev:1.2 --to dev:2 --before dev:2.1
```

`--with` names another pane. `pane move` accepts `--to WINDOW`, an optional
`--index`, and optional `--before` / `--after` anchors. Moving to the same
window repositions the pane beside the window's active anchor (or the explicit
before/after anchor), preserving its pane ID, terminal buffer, and process.
Leader `M` opens a prompt to move the active pane to a destination window.

Visual mode (`leader v`) shows a visible cell cursor inside the selected pane's
content viewport, highlights the pane, and displays a persistent hint naming the
original and selected panes. Arrows or `h/j/k/l` move the cursor by cell inside
the pane and cross into the adjacent pane covering that row/column at pane
content edges; borders, headers, and the status bar are excluded, and the cursor
stays anchored to its terminal line when pane output scrolls. `Tab` /
`Shift-Tab` cycle layout order, `Enter` focuses the selected pane, `s` swaps it
with the originally focused pane, `m` prompts to move the selected pane to a
window, and `Esc` cancels. Swaps and moves keep running processes and stable pane
IDs intact; only layout positions change.

## Zoom and resize

```sh
lugterm pane zoom -t dev:1.1
lugterm pane zoom --off
lugterm pane resize -t dev:1.1 --grow right --by 10%
lugterm pane resize -t dev:1.1 --shrink down --by 4
```

Resize accepts `--grow DIRECTION` or `--shrink DIRECTION` with `--by` in cells or
percent, moving the split boundary at the pane edge in that direction. Grow and
shrink exchange exact cells with the adjacent boundary subtree, so a grow step
followed by the matching shrink step restores the original sizes; nested
same-orientation siblings keep their dimensions, feasible narrow layouts keep at
least one cell per pane, and grow/shrink is clamped at minimum dimensions. In
the TUI, leader `z` toggles zoom; leader `H`/`J`/`K`/`L` grows the active pane one
5% step toward left/down/up/right directly; leader `r` enters **RESIZE** mode
where arrows or `h/j/k/l` grow toward that direction and uppercase `H/J/K/L` or
Shift+arrows shrink from that side. Literal uppercase and physical Shift input
behave consistently. Impossible boundaries show clear feedback without changing
geometry. `Enter` or `Esc` exits resize mode.

## Capture and send input

```sh
lugterm pane capture -t dev:1.1
lugterm pane capture -t dev:1.1 --scrollback --lines 200
lugterm pane capture -t dev:1.1 --to-buffer log
lugterm pane capture -t dev:1.1 --to capture.txt

lugterm pane send -t dev:1.1 "cargo test" --enter
lugterm pane send -t dev:1.1 --stdin < script.txt
lugterm pane send -t dev:1.1 --keys "C-c"
```

`pane send` accepts literal text, stdin, or key notation (for example `C-c`,
`Enter`, `Tab`, arrow keys). `--enter` appends Enter after literal text.

## Hide, show, and mark

```sh
lugterm pane hide -t dev:1.2
lugterm pane show -t dev:1.2
lugterm pane mark -t dev:1.1
```

A hidden pane stays alive without being rendered in the layout; show restores
it. Marked panes display the configured mark indicator (`◆` by default) in
their header. Marking is reference metadata and does not move or close panes.

## Close

```sh
lugterm pane close -t dev:1.2 --yes
lugterm pane close dev:1.2 dev:1.3 --yes
```

Closing the last pane closes its window, and closing the last window closes its
session. PTY processes are terminated with process-group cleanup. In the TUI,
leader `x` asks for confirmation before closing the active pane (`y`/`Enter`
confirm, `n`/`Esc` cancel); the Manager also requires confirmation. Command mode
`close-pane` closes the active pane directly.

## Content insets and small panes

Pane card borders and headers reserve cells so terminal output never draws under
chrome. PTY/terminal dimensions match the inner content rectangle; CLI
`pane list` reports outer card geometry. Narrow panes keep the focus indicator
and title first, drop optional metadata, and truncate long values with `…`;
very small panes fall back to borderless content.

## Limits

- Resize crops or pads the terminal screen; full scrollback reflow is not
  implemented.
- Floating panes are planned, not implemented.
- `pane capture` reads the terminal model; use it for automation rather than
  screen scraping.
