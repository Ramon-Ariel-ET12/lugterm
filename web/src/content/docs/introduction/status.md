---
title: Support & status
description: Platform support, current release state, and where to find the authoritative implementation status.
---

Lugterm is currently at version **0.1.0**, built and installed from source.
There is no tagged GitHub release or crates.io publication yet.

The authoritative, detailed implementation matrix — including every implemented,
partial, planned, and unsupported subsystem — is maintained in the repository:

[**Read `docs/status.md`**](https://github.com/Ramon-Ariel-ET12/lugterm/blob/main/docs/status.md)

This page summarizes the practical support picture.

## Current release state

| Area | State | Notes |
|---|---|---|
| Core multiplexer runtime | Stable for source builds | Sessions, windows, panes, PTYs, IPC server/client, cleanup |
| CLI | Stable for source builds | Nested help, aliases, JSON output, completions, `doctor` |
| TUI and workspace modes | Stable for source builds | Cards, adaptive status bar, window list, leader feedback without timeouts, exactly five public modes (`NORMAL`, `LEADER`, `SCROLL`, `VISUAL`, `SEARCH`), transient selectors/prompts/confirmations/command/Manager/Help, tmux-style text selection with copy to buffer `copy`, terminal scrollback search with highlighting/options, direct repeatable grow/shrink resize |
| Configuration | Stable for source builds | Strict KDL v2, validation with locations, live reload of UI/keymap policy |
| Hooks and buffers | Stable for source builds | Config/runtime hooks, named text buffers, groups |
| Session export/import | Stable for source builds | JSON topology export/import; spawns fresh processes on import |
| Declarative layout files | Planned | Layouts currently created through splits and the CLI/UI |
| Floating panes | Planned | Not available in this release |
| Plugins | Planned | `lugterm-sdk` foundation exists; no host runtime yet |
| Automatic session resurrection | Planned | Use export/import or keep the server running |
| Configurable non-prefix modal keys | Planned | 39 leader-prefix actions are configurable; no keybinding timeout |

## Platform support

| Platform | Server / PTY / attach | Local CLI & config | Activity detection |
|---|---|---|---|
| Linux | Supported | Supported | `/proc` foreground process group, state, name, and configurable agent rules |
| macOS | Supported | Supported | Root-command heuristic (shell → `IDLE`, other root command → `RUNNING`); no foreground process group detection |
| Other Unix | Expected to build; not a CI target beyond macOS | Supported | Root-command heuristic |
| Windows | Not available (`unavailable` error for server/attach) | Supported for help, config, doctor, completions, and non-runtime commands | Not applicable |

Notes:

- Activity states `WAITING`, `BUSY`, `EXITED`, and `ERROR` exist in the data
  model/renderer for future explicit integrations; Lugterm does not infer
  waiting or busy from output silence.
- Linux is the primary validated platform. CI runs formatting, Clippy, checks,
  and tests on Linux, macOS, and Windows; PTY/attach integration tests run on
  Unix, and Linux-specific activity assertions are gated to Linux.
- Non-Unix targets deliberately compile without a fake runtime: server and
  attach operations return a clear `unavailable` error.

## Known limitations

- No mouse support, which-key, command palette, or plugin interaction UI.
- No mouse support is available; SCROLL, VISUAL text selection, and SEARCH are
  keyboard-only. VISUAL selects terminal text (character/word/logical-line);
  pane targeting, swap, and move are Leader actions/prompts.
- Floating panes and declarative KDL layout files are not implemented.
- Only the 39 leader-prefix action keys are configurable; keys inside SCROLL,
  VISUAL, SEARCH query input, transient prompts/selectors, Manager, and help are
  fixed. Legacy `timeout-ms` is accepted but ignored; leader state never times
  out.
- Terminal search is literal (no regex) and copied text goes to the server buffer
  named `copy`; no system clipboard integration is claimed. Rectangular visual
  selection is not implemented.
- Status information format templates and refresh intervals are not
  configurable; position, components, ordering, labels, window limit, compact
  mode, separator, and colors are.
- No automatic resurrection across server restarts.
- Raw IPC protocol version 1 is internal and may change; use the CLI for
  automation.

## Reporting issues

Report bugs and feature requests at
[github.com/Ramon-Ariel-ET12/lugterm/issues](https://github.com/Ramon-Ariel-ET12/lugterm/issues).
Please include your platform, how Lugterm was built, and the output of
`lugterm doctor --json` when relevant.
