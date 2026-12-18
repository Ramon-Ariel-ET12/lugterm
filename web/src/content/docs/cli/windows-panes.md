---
title: Windows and panes CLI
description: Commands for creating, navigating, transforming, capturing, and controlling windows and panes.
---

## Windows

```text
lugterm window new [NAME] [-t SESSION] [--cwd PATH] [--cmd COMMAND] [--index N] [--no-focus]
lugterm window list [-t SESSION]
lugterm window select <TARGET|next|prev|last> [-t SESSION]
lugterm window rename <NAME> [-t WINDOW]
lugterm window close [WINDOW...] [-t WINDOW]
lugterm window reorder [-t WINDOW] (--index N | --before TARGET | --after TARGET)
lugterm window move [-t WINDOW] --to-session SESSION [--index N]
```

- Window indices are 1-based in session order.
- `window new` focuses the new window unless `--no-focus` is passed; `--index`
  requests a specific 1-based slot.
- `window select` accepts a target or `next` / `prev` / `last`.
- `window reorder` requires exactly one of `--index`, `--before`, or `--after`.
- `window move` transfers the window's panes/layout to another session.
- Closing the last window closes its session.

Aliases: `window` = `w`, `new` = `n`, `list` = `ls`, `select` = `sel`,
`rename` = `rn`, `close` = `rm`, `move` = `mv`.

## Panes

```text
lugterm pane split [-t TARGET] [--direction right|down|left|up] [--size N|N%] [--cwd PATH] [--cmd COMMAND] [--no-focus]
lugterm pane close [PANE...] [-t TARGET]
lugterm pane focus <left|right|up|down|next|prev|last> [-t PANE]
lugterm pane swap -t PANE --with TARGET
lugterm pane move -t PANE --to WINDOW [--index N] [--before TARGET] [--after TARGET]
lugterm pane zoom [-t PANE] [--on|--off]
lugterm pane resize -t PANE (--grow DIRECTION | --shrink DIRECTION) --by N|N%
lugterm pane list [-t TARGET] [--all]
lugterm pane capture [-t PANE] [--scrollback] [--lines N] [--to-buffer NAME] [--to FILE]
lugterm pane send [-t PANE] [TEXT...] [--stdin] [--enter] [--keys KEYS]
lugterm pane hide|show|mark [-t PANE]
```

Details:

- **Split directions** are placement words: `right` (default), `down`, `left`,
  `up`. `--size` accepts cells (`20`) or percent (`30%`). Splitting creates a new
  PTY pane; `--no-focus` leaves focus unchanged.
- **Focus** accepts directions plus `next`, `prev`, `last`. `pane list` reports
  outer card geometry; `--all` lists panes across all sessions.
- **Swap** exchanges two panes' positions in the layout. `--with` names the other
  pane.
- **Move** moves a pane to another window using `--to WINDOW`, optionally with
  `--index`, `--before`, or `--after`.
- **Zoom** toggles the active pane to fill its window when neither `--on` nor
  `--off` is given.
- **Resize** requires `--by` plus exactly one of `--grow` or `--shrink`.
  Directions are `left`, `right`, `up`, `down`. `--by` accepts cells or percent.
- **Capture** prints terminal content to stdout by default. `--scrollback`
  includes scrollback; `--lines N` limits to the last N lines; `--to-buffer NAME`
  stores in a named server buffer; `--to FILE` writes a file.
- **Send** requires one of literal `TEXT...`, `--stdin`, or `--keys KEYS`.
  `--enter` appends Enter after text. Key notation includes `C-c`, `Enter`, `Tab`,
  arrows, and similar tokens.
- **Hide/show** keep a pane alive without rendering it / restore it. **Mark**
  toggles reference metadata shown in pane headers.
- Closing the last pane closes its window, and the last window closes its session.

Aliases: `pane` = `p`, `split` = `sp`, `close` = `rm`, `focus` = `f`,
`swap` = `sw`, `move` = `mv`, `zoom` = `z`, `resize` = `rs`, `list` = `ls`,
`capture` = `cap`. The top-level shortcut `split` maps to `pane split`.

## Examples

```sh
lugterm session new dev -d
lugterm pane split -t dev --direction down --size 30%
lugterm window new logs -t dev
lugterm pane send -t dev:2.1 "tail -f app.log" --enter
lugterm pane capture -t dev:2.1 --scrollback --lines 100
lugterm pane resize -t dev:1.1 --grow right --by 10%
lugterm pane swap -t dev:1.1 --with dev:1.2
lugterm pane zoom -t dev:1.1 --on
lugterm pane close -t dev:1.2 --yes
```

See [Targets, JSON output, and exit codes](/lugterm/cli/targets-output/) for
target syntax.
