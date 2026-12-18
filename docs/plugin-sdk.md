# Plugin SDK

`crates/lugterm-sdk` is the versioned Rust boundary for future Lugterm plugins.
The plugin **host runtime does not exist yet**; no plugin loading, host services,
wire messages, or TUI integration are implemented.

## Implemented surface

| Module | Contents |
|---|---|
| `version` | `API_VERSION` (1.0), `ApiVersion` major/minor with compatibility checks (same major, host minor ≥ plugin minor) |
| `ids` | Strongly typed `SessionId`, `WindowId`, `PaneId` with textual forms `sN`, `wN`, `pN` and numeric serialization |
| `capability` | `Capability` declarations: state read/write, layouts, events, status bar, navigation, configuration, automation, logging |
| `metadata` | `PluginMetadata` with name/version/API version/requested capabilities and validation |
| `error` | `SdkError`: incompatible API, permission denied, not found, invalid input, unavailable, internal |

The crate depends only on `serde` (derive); no async runtime, OS APIs, or
internal Lugterm crates. Identifiers are shared with the engine
(`lugterm-layout`, `lugterm-engine`, `lugterm-runtime` depend on `lugterm-sdk`).

## Non-goals for now

- No plugin manifest/config parser or `plugins` KDL node (strict config rejects
  unknown nodes).
- No dynamic library loading, trait objects, or host event bus.
- No plugin commands or UI rendering.

## Planned runtime architecture

Decision: **out-of-process sidecar processes over stdio JSON-RPC**.

- Crash/memory isolation: a plugin failure cannot take down the server or TUI.
- No stable Rust ABI requirement; SDK stays small and synchronous.
- Host enforces declared capabilities, permissions, timeouts, and process-group
  cleanup.
- Plugins never participate in the byte/keystroke hot path.

Rejected alternatives: native dynamic libraries (ABI/crash/security risks) and
embedded WASM (large runtime/host surface without a concrete requirement yet).

When the host runtime is implemented, wire DTOs, lifecycle management, host
services, and integration tests belong in new runtime/app modules; the SDK crate
should remain transport-agnostic and additive within major version 1.
