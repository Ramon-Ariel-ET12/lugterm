---
title: Releases and release notes
description: Release state, what is included in the current source snapshot, and where to track changes.
---

## Release state

Lugterm is at **0.1.0** as a source-build project. There are currently **no
tagged GitHub releases and no published binary installers or crates.io
packages**. Install from the current `main` branch as described in
[Installation](/lugterm/getting-started/installation/).

These documentation pages describe the current `main` source build. If you are
reading a future release, check that release's notes for behavior changes.

## 0.1.0 — current source snapshot

### Highlights

- **Runtime foundation:** background Unix-socket server with versioned framed
  JSON IPC, single-instance socket handling, auto-start from client commands, and
  graceful shutdown that terminates pane process groups.
- **Real terminals:** PTY-backed panes with a VT screen model (cursor/erase/
  scroll regions, SGR/256/true-color, alternate screen, scrollback, titles,
  bracketed paste and cursor-key modes, status queries), input forwarding, resize
  propagation, and cleanup.
- **Workspace model:** sessions (create/list/attach/detach/switch/rename/close/
  export/import/groups), windows (create/list/select/rename/close/reorder/move),
  panes (split/close/focus/swap/move/zoom/resize/list/capture/send/hide/show/
  mark), buffers, hooks, and server lifecycle commands.
- **Modern TUI:** rounded pane cards and responsive headers, OS-backed activity
  with configurable agent rules, transparent terminal-default appearance with
  theme presets and color overrides, responsive single-row status bar with a
  flexible tab allocator (active priority, ellipsis/Unicode width, `+N`
  overflow, compact mode, default `max-windows 8`).
- **Keyboard-first modes:** exactly five public modes — `NORMAL`, `LEADER`,
  `SCROLL`, `VISUAL`, and `SEARCH`. Visible leader mode has persistent feedback
  and no keybinding timeout (Escape or a repeated leader cancels), with 39
  configurable leader-prefix actions including direct repeatable growth and
  shrink. SCROLL browses authoritative per-pane history with preserved
  positions and new-output anchoring; VISUAL provides tmux-style text cursor and
  character/word/line selection with wrapped lines, Unicode, vi motions, and
  copy to buffer `copy`; SEARCH provides literal terminal scrollback search with
  highlighting, n/N navigation, case/whole-word/wrap options, and state-
  preserving transitions. Selectors, prompts, confirmations, command input,
  Manager (workspace-entity search), and Help are transient overlays rather than
  public modes.
- **Lugterm Manager:** optional floating control center with Sessions, Windows,
  Panes, and Actions sections, ranked fuzzy search, authoritative state sync,
  selection recovery, and focus ownership/restoration.
- **CLI:** `connect`/`c` attach-or-create, canonical command tree with aliases
  and shortcuts, global options, nested help, JSON output and stderr errors,
  stable exit codes, shell completions for Bash/Zsh/Fish/Nushell, and `doctor`.
- **Configuration:** strict KDL v2 parsing with `file:line:column` diagnostics,
  XDG paths, UI/theme/status/manager/activity/keybinding settings, and live
  `server reload`.
- **Plugin SDK foundation:** `lugterm-sdk` crate with versioned identifiers,
  capabilities, metadata, and errors. Runtime host not yet implemented.
- **Repository platform:** layered Rust workspace (`apps/` + `crates/`),
  internal engineering documentation, public documentation site with Astro,
  Starlight, and Bun, CI, and GitHub Pages deployment workflow.

### Not included in 0.1.0

- Plugin host/runtime, plugin UI, or plugin configuration.
- Declarative KDL layout files, floating/stacked panes, or tabs.
- Configurable non-prefix modal/Manager keybinding tables, which-key, or
  command palette.
- Automatic session resurrection across server restarts.
- Mouse support, status format templates/refresh intervals, regex/rectangular
  visual search/selection, or system clipboard integration.
- Windows named-pipe IPC/ConPTY or authenticated TCP transport.

### Breaking changes

This is the first documented source snapshot, so there are no earlier tagged
releases to migrate from. If you used pre-0.1 development commits, note:

- The CLI uses standard Clap help and the canonical command tree; old custom
  discovery/planned-command commands no longer exist.
- The default leader is `M-space` (<kbd>Alt</kbd>+<kbd>Space</kbd>).
- The default configuration position uses the transparent terminal-default
  theme; configure `theme "dark"`/`"light"` or explicit colors if you want an
  opaque background.

## Full changelog

The complete historical record is in
[`CHANGELOG.md`](https://github.com/Ramon-Ariel-ET12/lugterm/blob/main/CHANGELOG.md).

## Release policy

- Versioning follows semantic versioning once tagged releases begin.
- Configuration schema changes are additive where possible; unknown nodes are
  rejected strictly, so new nodes appear only when implemented.
- Session export/import documents are versioned (`lugterm-v1`); import validates
  the format before mutating state.
- The raw IPC protocol is internal and may change between releases; automate with
  the CLI.
