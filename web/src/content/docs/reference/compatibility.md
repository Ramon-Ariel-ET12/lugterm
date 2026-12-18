---
title: Compatibility
description: Platform support, terminal requirements, config and data formats, and compatibility policy.
---

## Platform support

| Platform | Build | Server / PTY / attach | Activity |
|---|---|---|---|
| Linux (x86_64/aarch64) | Supported; primary validated platform | Supported | `/proc` foreground process groups, state, names, agent basenames |
| macOS | Supported | Supported | Root-command fallback heuristic; no foreground process-group detection |
| Other Unix | Expected to build | Expected, not CI-validated beyond macOS | Root-command fallback |
| Windows | Compiles (`cargo check` in CI) | Unavailable — returns `unavailable` (exit `3`) | Not applicable |

Non-Unix builds still provide local commands: help, config inspection/validation,
doctor, completions, and argument validation. Runtime operations (server,
session/window/pane/buffer/hook automation, attach TUI) return a clear
`unavailable` error rather than pretending to work. Windows named-pipe IPC and
ConPTY support are planned.

## Terminal requirements

- Attach requires an interactive terminal supporting raw mode and alternate
  screen (most Unix terminals and terminal emulators).
- Unicode box-drawing and symbol support is recommended for the card-based UI;
  minimal/hidden borders and configurable symbols are available for constrained
  terminals.
- True color is optional; 256-color, 16-color, and monochrome fallbacks are
  automatic based on `COLORTERM`, `TERM`, and `NO_COLOR`.
- Terminal resize is dynamic; width resize reflows main-screen history and
  visible rows with wide-character preservation, while alternate-screen resize
  clamps to the new grid.
- The attach client does not enable mouse reporting. SCROLL, VISUAL, and SEARCH
  are keyboard-only; visual/search rendering respects status bar (top/bottom/
  hidden), pane borders, headers, narrow/short terminals, and Unicode wide-cell
  boundaries.

## Configuration compatibility

- Configuration is strict KDL v2. Unknown nodes, duplicates, wrong types, and
  invalid values are errors with `file:line:column`. New optional nodes are
  additive; removing or renaming nodes is treated as a breaking change and noted
  in release notes.
- Booleans use `#true`/`#false` (quoted `"true"`/`"false"` accepted).
- `ui.keybindings` allows overriding the 39 leader-prefix actions; duplicate
  effective bindings are rejected. Legacy action name `copy` maps to `scroll`,
  and `scroll` replaces `copy` in emitted configuration. There is no keybinding
  timeout; legacy `timeout-ms` is accepted and ignored for older configurations.
- `ui.modes` labels cover the five public modes plus overlay labels; obsolete
  `copy` and `resize` mode labels are no longer accepted.

## Data formats

- **Session export/import** uses `format: "lugterm-v1"` JSON. Import accepts the
  v1 document structure; unknown/invalid fields fail with a diagnostic. Export
  contains topology and optional scrollback, not running process memory.
- **Buffers and groups** live only for the server's lifetime.
- **Runtime hooks** persist as JSON in `<state_dir>/hooks.json`, separate from
  `config.kdl`.
- **IPC wire protocol** is versioned (`PROTOCOL_VERSION = 1`) and checked during
  the handshake; it is an internal interface and not guaranteed stable for
  third-party clients. Use the CLI for automation.

## tmux and Zellij independence

Lugterm is an independent implementation. It does not wrap, embed, or invoke
tmux or Zellij at runtime. tmux is optional and used solely as a black-box
behavioral comparison and an isolated terminal test harness (`tmux_tui.rs`,
`validate-release-tui.sh`) when installed. No source code from either project is
used as a reference.

## Current compatibility caveats

- Automatic session resurrection across server restarts is not implemented.
- Plugins are not supported as a runtime feature in 0.1.0; only the `lugterm-sdk`
  foundation crate exists.
- Declarative layout files, floating panes, configurable non-prefix modal keys,
  status format templates, mouse support, regex/rectangular search/selection,
  and system clipboard integration are planned, not available.

For the authoritative feature status matrix, see
[`docs/status.md`](https://github.com/Ramon-Ariel-ET12/lugterm/blob/main/docs/status.md).
