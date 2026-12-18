---
title: Plugins (planned)
description: The current SDK foundation, what is not available yet, and the planned sidecar runtime model.
---

:::caution[Not available in 0.1.0]
Lugterm does not yet have a plugin host runtime. Plugins cannot be loaded,
configured, or interacted with through the CLI or TUI in this release. This page
documents the existing SDK foundation and the planned direction so users are not
misled by the presence of the `lugterm-sdk` crate.
:::

## What exists today

The workspace contains `crates/lugterm-sdk`, a small Rust crate defining the
future public plugin boundary:

| Item | Purpose |
|---|---|
| `API_VERSION` / `ApiVersion` | Semantic major/minor API version and compatibility rules (same major, host minor ≥ plugin minor) |
| `SessionId`, `WindowId`, `PaneId` | Stable strongly typed identifiers shared with the engine (`s3`, `w12`, `p0` textual forms) |
| `Capability` | Declared permission areas: state read/write, layouts, events, status bar, navigation, configuration, automation, logging |
| `PluginMetadata` | Name, version, API version, and requested capabilities with validation |
| `SdkError` | Structured errors: incompatible API, permission denied, not found, invalid input, unavailable, internal |

These types are versioned and tested. There are **no plugin loading APIs, host
services, wire DTOs, lifecycle hooks into the TUI, or plugin commands** yet.

## Planned architecture

The planned plugin runtime uses **out-of-process sidecar processes** communicating
with the Lugterm host over stdio JSON-RPC:

- Crash and memory isolation: a buggy plugin cannot take down the multiplexer.
- No unstable Rust ABI or dynamic-library loading; SDK remains synchronous,
  small, and transport-agnostic.
- Enforceable capability checks, deadlines, and process-group cleanup by the
  host.
- Plugins never sit on the terminal byte/keystroke path.

Alternatives rejected during design: native dynamic libraries (ABI/crash risk)
and an embedded WASM runtime (large host surface without a concrete requirement
yet).

## Configuration today

There is no `plugins` configuration node. The strict parser rejects unknown
nodes, so plugin declarations cannot be added until the runtime exists.

Check the repository's authoritative status matrix for progress:
[`docs/status.md`](https://github.com/Ramon-Ariel-ET12/lugterm/blob/main/docs/status.md).
