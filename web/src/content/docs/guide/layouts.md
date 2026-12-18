---
title: Layouts & floating panes
description: How Lugterm arranges panes today, and which layout features are planned.
---

## Current layout model

Lugterm builds a **binary split tree** per window. Splitting a pane replaces its
leaf with a horizontal or vertical split node whose two children share the
available space proportionally. Splits, moves, swaps, zoom, and resizes mutate
that tree; resizing the terminal or window recalculates geometry.

Layout behavior:

- Directions are placement words: `right`, `down`, `left`, `up`.
- `--size` accepts cells or percentages. Sizes are proportional and recalculated
  when the outer rectangle changes.
- Pane geometry includes card borders and headers. The terminal content area is
  inset according to the configured `ui.border` style and header; small panes
  fall back to borderless content.
- Focus navigation finds the nearest pane in the requested geometric direction;
  `next` / `prev` use layout order, and `last` returns to the previously focused
  pane.
- Zoom temporarily expands the active pane to fill its window and restores the
  layout when toggled off.
- Hidden panes remain in state but are not rendered until shown.
- Layout trees are preserved in `session export` and reconstructed on
  `session import`.

### Creating layouts

Layouts are created interactively with splits, CLI commands, or the Manager:

```sh
lugterm session new dev -d
lugterm pane split -t dev --direction right --size 50%
lugterm pane split -t dev:1.2 --direction down --size 40%
lugterm window new logs -t dev
lugterm pane split -t dev:2 --direction right --size 35%
```

Rename windows and panes to make the workspace self-describing. Export the
topology when you want to recreate it later:

```sh
lugterm session export -t dev --to dev.layout.json
lugterm session import dev.layout.json --name dev-copy
```

## Planned: declarative layout files

Declarative KDL layout files (tabs, nested splits, parameters/templates, and
project layouts) are planned but **not implemented** in this release. The
current KDL parser rejects unknown root nodes rather than silently ignoring a
layout definition.

## Planned: floating panes

Floating and stacked panes are planned but **not implemented**. There is no
TUI toggle or CLI command for floating panes in this release.

## Related

- [Panes](/lugterm/guide/panes/)
- [Windows](/lugterm/guide/windows/)
- [Persistence, export, and import](/lugterm/advanced/persistence/)
- [Configuration](/lugterm/configuration/reference/)
