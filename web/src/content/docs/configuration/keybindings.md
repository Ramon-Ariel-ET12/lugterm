---
title: Keybinding configuration
description: Configure the leader key and the 39 leader-prefix actions, with no keybinding timeout.
---

## Leader key

```kdl
leader "M-space"
```

Accepted values: `C-<letter>`, `M-<letter>`, `C-space`, or `M-space` (case
insensitive prefix, letter is ASCII alphanumeric). The default is `M-space`
(<kbd>Alt</kbd>+<kbd>Space</kbd>). Invalid values produce a clear error such as
`invalid leader 'bad' (expected e.g. "M-space")`.

## Leader-prefix bindings

Configure the single character pressed after the leader. Defaults:

```kdl
ui {
    keybindings {
        manager "m"
        help "?"
        detach "d"
        new-window "c"
        next-window "n"
        previous-window "p"
        last-window "b"
        close-window "&"
        rename-window "t"
        move-window-left "<"
        move-window-right ">"
        split-right "%"
        split-down "\""
        focus-left "h"
        focus-down "j"
        focus-up "k"
        focus-right "l"
        next-pane "o"
        previous-pane "O"
        last-pane ";"
        move-pane "M"
        grow-left "H"
        grow-down "J"
        grow-up "K"
        grow-right "L"
        close-pane "x"
        zoom-pane "z"
        window-select "w"
        session-select "s"
        resize-pane "r"
        visual "v"
        scroll "["
        command ":"
        search "/"
        shrink-left "{"
        shrink-down "("
        shrink-up ")"
        shrink-right "}"
        swap-pane "S"
    }
}
```

Rules:

- Each binding must be a single printable non-space character. Uppercase and
  shifted symbols are allowed; Ctrl/Alt-modified keys are never prefix actions.
- Every effective binding across all 39 actions must be unique. An override
  cannot collide with another action's default key; duplicate nodes are also
  rejected.
- Window index shortcuts `1`–`9` are fixed and not configurable.
- Legacy action name `copy` is accepted as an alias for `scroll`; `config show`
  emits `scroll`. `resize-pane` opens the transient resize prompt; repeatable
  direct resize uses the `grow-*` and `shrink-*` actions.
- Keys inside SCROLL, VISUAL, SEARCH query input, transient prompts/selectors,
  the Manager, and help are fixed in this release.
- **There is no keybinding timeout.** Pending leader state waits until a valid
  action, `Esc`, invalid-key feedback, or another leader press.
- `timeout-ms` is still accepted as an ignored compatibility node for older
  config files (integer `0`–`60000`); it has no effect and is omitted by
  `config show`. New configs should omit it.

## Feedback and cancellation

Pressing the leader switches the status bar to `LEADER` and displays a
persistent pending hint. A valid action returns to `NORMAL` immediately with
optimistic action feedback, then completion or error feedback from the server.
An unknown key shows `Unknown leader key '<key>'` and returns to `NORMAL` without
sending anything to the shell. `Esc` or pressing the leader again cancels with
`Leader cancelled`. Leader state never expires on a timer, so you can pause as
long as needed between the leader and the action key.

Escape handling for normal pane input is unchanged: crossterm continues to
decode terminal escape sequences and arrows, while a literal Escape in `NORMAL`
is forwarded to the active pane.

## Active targets and rapid input

Actions that operate on the active pane or window resolve that target on the
server when the request executes. This keeps rapid sequences such as
`leader l` then `leader z`, or switching windows then renaming, from acting on a
stale UI snapshot. Visual swaps/moves and selector confirmations target their
explicitly selected items.

## Inspecting values

```sh
lugterm config get ui.keybindings.manager
lugterm config get ui.keybindings.last-window
lugterm config validate
```

## Planned

Configurable mode/manager keybinding tables beyond leader-prefix actions,
conflict detection across modal contexts, context conditions, command chaining,
which-key, and a command palette are planned but not implemented.

See [Keybindings and modes](/lugterm/guide/keybindings/) for the behavior of each
mode and the [Configuration reference](/lugterm/configuration/reference/) for the
full schema.
