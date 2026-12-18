---
title: Keybinding configuration
description: Configure the leader key, leader-prefix actions, timeout, and validation rules.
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

Configure the key pressed after the leader. Defaults mirror the shortcut table:

```kdl
ui {
    keybindings {
        manager "m"
        help "?"
        detach "d"
        new-window "c"
        next-window "n"
        previous-window "p"
        split-right "%"
        split-down "\""
        focus-left "h"
        focus-down "j"
        focus-up "k"
        focus-right "l"
        next-pane "o"
        last-pane ";"
        close-pane "x"
        zoom-pane "z"
        window-select "w"
        session-select "s"
        resize-pane "r"
        visual "v"
        copy "["
        command ":"
        search "/"
        timeout-ms 1500
    }
}
```

Rules:

- Each binding must be a single printable non-space character.
- Every effective binding across all 23 actions must be unique. An override
  cannot collide with another action's default key; duplicate nodes are also
  rejected.
- `timeout-ms` accepts 200–10000 ms (default 1500).
- Window index shortcuts `1`–`9` are fixed and not configurable.
- Keys inside selectors, prompts, command/copy/visual/resize modes, Manager, and
  help are fixed in this release.

## Feedback and expiry

Leader sequences show immediate status feedback:

1. Pressing the leader switches the status bar to `LEADER` and displays a
   pending hint toast.
2. Valid actions return to `NORMAL` immediately with optimistic action feedback,
   then completion or error feedback from the server.
3. Unknown keys show `Unknown leader key '<key>'` and are consumed, never sent to
   the shell.
4. Expiry after `timeout-ms` restores `NORMAL` with `Leader sequence timed out`.
5. Pressing the leader again while pending cancels with `Leader cancelled`.

The help overlay (`leader ?`) is generated from the active keymap and displays
the configured leader in readable form; `lugterm server reload` applies keymap
changes live.

## Inspecting values

```sh
lugterm config get ui.keybindings.manager
lugterm config get ui.keybindings.timeout-ms
lugterm config validate
```

## Planned

Configurable mode/manager keybinding tables beyond leader-prefix actions,
conflict detection across modal contexts, context conditions, command chaining,
which-key, and a command palette are planned but not implemented.

See [Keybindings and modes](/lugterm/guide/keybindings/) for the behavior of each
mode and the [Configuration reference](/lugterm/configuration/reference/) for the
full schema.
