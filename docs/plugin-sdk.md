# Plugin SDK

`lugterm-sdk` defines the public Rust API for Lugterm plugins. It is a separate
workspace crate so the plugin contract evolves independently from application
internals.

## Current status (Phase 0)

The SDK crate is established with transport-agnostic, versioned types:

| Item | Purpose |
|---|---|
| `API_VERSION`, `ApiVersion` | Semantic major/minor plugin API version and compatibility rules: same major, host minor ≥ plugin minor. |
| `SessionId`, `WindowId`, `PaneId` | Stable strongly typed identifiers shared with the application domain (`s3`, `w12`, `p0` textual form). |
| `Capability` | Declared permission areas: `state_read`, `state_write`, `layouts`, `events`, `status_bar`, `navigation`, `configuration`, `automation`, `logging`. |
| `PluginMetadata` | Name, version, API version, and requested capabilities with acceptance validation. |
| `SdkError` | Structured errors: incompatible API, permission denied, not found, invalid input, unavailable, internal. |

These types are tested in `lugterm-sdk`. The plugin runtime, traits, wire DTOs,
and host services are **not implemented yet** (Phase 7).

## Runtime decision (planned)

Plugins run as **out-of-process sidecar processes** communicating with the
Lugterm host over stdio JSON-RPC, managed by a Rust SDK.

Rationale:

- Rust has no stable ABI, so loading plugin dynamic libraries into the server
  is fragile and unsafe across compiler versions.
- Process isolation means a plugin crash, panic, or memory error cannot take
  down the session server.
- Capabilities can be enforced at the host boundary and negotiated at startup.
- No WASM runtime dependency is introduced without a concrete requirement; the
  same SDK contract could later be implemented on a WASM host.

Trade-off: serialization and call latency. Plugins stay on the control plane
(events, status widgets, navigation, automation) and never sit on the terminal
byte or keystroke path.

## Planned lifecycle

1. Configuration declares the plugin executable, arguments, environment, and
   granted capabilities. Plugins are not auto-discovered without configuration.
2. Host spawns the sidecar, performs an API/capability handshake, grants only
   declared capabilities, and negotiates event topics.
3. Host routes events and plugin actions; every action passes a capability
   check and enters the application engine as an input with deadlines and
   bounded queues.
4. Crashes restart with backoff until a crash-loop cutoff, then the plugin is
   disabled and an event is emitted.
5. Shutdown requests cooperation, then terminates the process group after a
   deadline.

API-level permissions are not OS sandboxing; a child running as the same user
retains filesystem and network access. An optional sandbox launcher can wrap
plugin commands later.

## Planned plugin-facing API

- `Plugin` trait (init, event handlers, action handlers, shutdown).
- Capability-scoped `Host` handle: query session/window/pane state, subscribe
  to events, contribute status bar items, register navigation commands, read
  configuration, run automation actions, emit structured logs.
- Stable wire DTOs independent of internal domain structures.
- `run_stdio()` transport entry point implemented by the SDK.
- SDK depends only on `std` and `serde`; plugins do not depend on Tokio,
  server internals, or IPC framing.

## Versioning policy

- Additive changes increment the minor version; breaking changes increment the
  major version.
- A plugin built for API `X.Y` is compatible with a host exposing the same
  major version and minor version ≥ `Y`.
- Incompatible handshakes fail with `SdkError::IncompatibleApi` and a clear
  host message.
- SDK changes require contract tests, a fixture plugin in the repository, and
  documentation updates.
