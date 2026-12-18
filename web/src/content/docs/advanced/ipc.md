---
title: IPC and external control
description: How CLI and TUI clients talk to the server, and what is stable for external automation.
---

## Use the CLI for external control

Lugterm's public automation interface is the **CLI**. Every CLI command is a
client of the same server engine that the TUI uses, so scripts get the same
validation, errors, target resolution, and live state updates.

```sh
lugterm --json pane list -t dev
lugterm --json window new logs -t dev
lugterm --json server status
```

## How the transport works

The server listens on a Unix domain socket:

- Default path: `$XDG_RUNTIME_DIR/lugterm/lugterm.sock`, falling back to the
  state directory; override with `LUGTERM_SOCKET` or `--socket PATH`.
- Socket directory permissions are restricted to the user (`0700` when created
  under the runtime path) and the socket is `0600` where the platform supports
  it.
- The server refuses to start if another live server answers on the socket;
  stale sockets are replaced only when no server responds.
- Messages are length-prefixed JSON: a 4-byte big-endian length followed by a
  UTF-8 JSON payload, with a 16 MiB frame cap.
- Connections begin with a `Hello`/`Welcome` handshake carrying protocol version
  `1`, then exchange correlated `Request`/`Response` frames. Attached clients
  receive server-pushed `Update` snapshots and `Closed` notifications.

## What is stable

| Interface | Stability |
|---|---|
| CLI commands, aliases, JSON output fields, exit codes | Public interface for automation; additive changes preferred within 0.1.x |
| `lugterm-sdk` Rust types | Versioned plugin boundary foundation; no runtime yet |
| Wire protocol message shapes and version 1 | Internal; may change between releases |
| Socket path and framing | Documented for tooling integration, not a compatibility promise |

External tools that need to inspect or drive Lugterm should prefer the CLI or
the Rust library crates rather than speaking raw protocol frames.

## Live updates

Attached clients receive snapshots when a session becomes dirty (PTY output,
state mutations, resizes, reloads, client changes). This is why CLI mutations
appear immediately in the TUI's pane cards, status-bar window list, selectors,
and Manager without polling.

Snapshots include session/window/pane summaries, window IDs and running counts,
active window index, pane content rectangles and activity, leader key, and the
serialized UI configuration. Servers coalesce updates on a short tick and send
only for dirty sessions.

## Server lifecycle

`lugterm server start` launches a detached background server in its own process
group so it survives the auto-starting terminal closing. Logs go to
`<state_dir>/server.log`. `server run` stays in the foreground. `server stop`
terminates child process groups, removes the socket, and exits; `server restart`
does stop plus start and therefore terminates live sessions.

See the internal developer documentation for the complete protocol and runtime
design. For user automation, continue with
[Scripting and automation](/lugterm/advanced/automation/).
