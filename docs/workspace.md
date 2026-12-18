# Workspace and crates

Lugterm is a Cargo workspace with one application package and eight library
crates. The workspace root has no package; it owns shared metadata, centralized
dependency versions, lint configuration, and the member list.

## Directory layout

```text
lugterm/
├── Cargo.toml                  workspace metadata, deps, lints
├── Cargo.lock                  committed lockfile
├── apps/
│   └── lugterm/                binary + application presentation layer
│       ├── src/{main,lib,attach,error,logging}.rs
│       ├── src/cli/{args,mod}.rs
│       ├── src/diagnostics/{mod,doctor}.rs
│       └── tests/              CLI, runtime, TUI, snapshot, tmux comparison tests
├── crates/
│   ├── lugterm-sdk/            public plugin API foundation
│   ├── lugterm-terminal/       pure VT screen model
│   ├── lugterm-layout/         binary split tree, geometry, focus, resize
│   ├── lugterm-config/         KDL schema, paths, UI/theme/keybinding settings
│   ├── lugterm-protocol/       versioned IPC and activity DTOs
│   ├── lugterm-engine/         authoritative state machine + activity inspection
│   ├── lugterm-runtime/        PTY, framing, Unix server, client
│   └── lugterm-tui/            pure TUI renderer, themes, Manager, modes
├── docs/                       internal engineering documentation (this directory)
├── scripts/                    developer validation (validate-release-tui.sh)
└── web/                        public documentation site (Astro/Starlight/Bun)
```

## Crate responsibilities

### `apps/lugterm` (`lugterm` package, lib + `lugterm` binary)

Application composition and presentation only:

- `src/main.rs` is a thin binary entry point: it parses arguments with Clap,
  emits JSON or human errors, initializes logging, and maps `LugtermError` to
  process exit codes.
- `src/lib.rs` re-exports dependency crates used by app modules and app modules
  `cli`, `diagnostics`, `error`, `logging`, plus `attach` on Unix (non-Unix stub
  returns `unavailable`). It holds `VERSION`.
- `src/cli/args.rs` defines the Clap command tree, aliases, flags, and global
  options. `src/cli/mod.rs` dispatches commands, formats human/JSON results, and
  maps app errors.
- `src/attach.rs` is the interactive attach event loop and composition of
  runtime client calls, TUI state machines, and renderer output.
- `src/diagnostics/doctor.rs` performs read-only environment checks.
- `src/error.rs` defines the user-facing `LugtermError`, exit-code mapping,
  `render_error`, and conversions from `ConfigError` and `RuntimeError`.
- Integration tests live in `tests/`; snapshots live in `tests/snapshots/`.

### `crates/lugterm-sdk`

Public plugin boundary types: semantic API version (`API_VERSION`, `ApiVersion`),
stable IDs (`SessionId`, `WindowId`, `PaneId`), capability declarations,
`PluginMetadata`, and `SdkError`. No host runtime exists yet (see
[plugin-sdk.md](plugin-sdk.md)).

### `crates/lugterm-terminal`

Pure VT screen model built on `vte` and `unicode-width`. Handles cursor/erase/
scroll regions, SGR colors, alternate screen, scrollback, titles, bracketed
paste, application cursor keys, status responses, visible viewport top-line
tracking across full-screen scrolls/alternate screens, row wrap flags,
monotonic content revisions, structured history rows (`HistoryRow`), and
main-screen scrollback reflow on width changes (preserving wrapped logical lines
and wide-character pairing). No runtime, UI, or config dependencies.

### `crates/lugterm-layout`

Binary split layout tree and geometry (`Rect`, `LayoutNode`, split/resize/swap/
remove, directional focus, pane-size parsing). Depends only on `lugterm-sdk` and
`serde`. Resize adjusts the split at the pressed target edge with a cell-exact
delta, preserves nested same-orientation siblings, enforces per-leaf minimum
dimensions (including in narrow feasible final layouts), and is transactional
so failures never mutate geometry.

### `crates/lugterm-config`

Strict KDL v2 configuration (`leader`, `shell`, `scrollback`, `hooks`, `ui`
pane/activity/status/modes/symbols/manager/keybindings/theme settings), XDG path
resolution (`paths`), and typed `ConfigError`. Parsing reports
`file:line:column` diagnostics. No runtime/TUI dependency.

### `crates/lugterm-protocol`

Serializable data types shared by clients and server: `ClientMessage`,
`ServerMessage`, `Request`, `ResponseData`, `RpcResult`, `RpcError`, snapshots
and summaries, plus `ActivityState`/`ProcessActivity`. `Request::PaneHistory`
returns authoritative `PaneHistory` (`HistoryLine` rows with plain text, ANSI
styling, and wrap flags, scrollback length, base/live viewport lines, raw PTY
cursor, and content revision). Snapshots expose outer and content pane geometry,
PTY cursor state, `viewport_top_line`, `revision`, `scrollback_len`, and
`total_lines`; `PaneInfo` carries matching geometry. Depends on
`lugterm-config` (UI config embedded in snapshots) and `lugterm-layout` (wire
directions/sizes). Performs no I/O.

### `crates/lugterm-engine`

Authoritative application state and pure state transitions:

- `engine.rs`: sessions, windows, panes, layout trees, terminal screens,
  buffers, groups, hooks, export/import, target resolution, and `Effect`
  production. It never touches PTYs, processes, sockets, or timers.
- `activity.rs`: OS process activity inspection into `ProcessActivity` (Linux
  `/proc`; root-command fallback elsewhere). Types live in `lugterm-protocol`
  and are re-exported here.

### `crates/lugterm-runtime`

Infrastructure that turns effects and protocol messages into real OS work:

- `pty.rs`: `portable-pty` allocation, process spawn, reader/wait threads,
  resize, process-group termination.
- `ipc.rs`: length-prefixed JSON framing.
- `server.rs` (Unix): accept loop, connection tasks, PTY event loop, snapshot
  tick, hooks execution, shutdown, `resolve_socket_path`.
- `client.rs` (Unix): handshake, request/response, status queries, detached
  server spawning, config helper.
- `error.rs`: typed `RuntimeError`.
- Non-Unix builds provide `server`/`client` stubs returning `unavailable` and a
  `resolve_socket_path` helper for CLI validation.

### `crates/lugterm-tui`

Pure presentation layer with no I/O, runtime, or tokio dependency:

- `canvas.rs`: Unicode cell buffer and ANSI frame output.
- `ansi.rs`: parses server-rendered ANSI lines into canvas cells.
- `geometry.rs`: shared workspace/screen/content-local coordinate model,
  status top/bottom/hidden layout, pane card/content clipping, wide-cell
  normalization, cursor cell movement/placement, and content hit testing.
- `theme.rs`: preset/override palette resolution and color-capability fallback
  (truecolor/256/16/mono); preserves terminal-default transparency.
- `text.rs`: shared `PaneDocument` (authoritative history cache), `TextPos`,
  `TextCursor`, `TextSelection`/`SelectionType`, `RowSpan`, `SearchMatch`,
  `SearchOptions`, tmux-style word/line/cursor motions, wrapped logical-line
  handling, selection extraction, literal search, and incremental prefix
  filtering.
- `keymap.rs`: configurable 39-action leader-prefix `Keymap`/`PrefixAction`
  (34 prior actions plus four direct shrink actions) with no keybinding timeout.
- `manager.rs`: pure Lugterm Manager state machine, fuzzy workspace search,
  prompts, confirmations, selection recovery.
- `workspace.rs`: the five public modes (`Normal`, `Leader`, `Scroll`,
  `Visual`, `Search`) plus transient overlays (`Prompt`, `Confirm`, selectors,
  command input). Owns shared per-pane documents/view memory, scroll-position
  persistence, visual selection, terminal search query/results phases, leader
  action dispatch (including direct resize and transient resize prompt), and
  snapshot reconciliation.
- `help.rs`: scrollable shortcut overlay generated from the active keymap.
- `render.rs`: composes pane cards, scrolled history viewports, selection and
  search highlights, independent cursor markers, persistent mode hints, adaptive
  status bar/window list (flexible tab budget, active priority, ellipsis/Unicode,
  `+N` overflow), overlays/input bars, flash toasts, Manager and help.

## Dependency graph

```text
lugterm-sdk ──> lugterm-layout ──┐
lugterm-terminal ────────────────┼──> lugterm-protocol ──> lugterm-engine
lugterm-config ──────────────────┘                            │
       │                                                     ▼
       ├──────> lugterm-tui                         lugterm-runtime
       │             │                                     │
       └─────────────┴──────────────> apps/lugterm <───────┘
```

Explicit edges:

- `lugterm-layout -> lugterm-sdk`, `serde`
- `lugterm-protocol -> lugterm-config`, `lugterm-layout`, `serde`
- `lugterm-engine -> lugterm-config`, `lugterm-layout`, `lugterm-protocol`,
  `lugterm-sdk`, `lugterm-terminal`, `serde`, `serde_json`, `tracing`
- `lugterm-runtime -> lugterm-config`, `lugterm-protocol`, `lugterm-sdk`,
  `portable-pty`, `serde`, `serde_json`, `thiserror`, `tokio`; plus
  `lugterm-engine`, `nix`, `tracing` on Unix only
- `lugterm-tui -> lugterm-config`, `lugterm-layout`, `lugterm-protocol`,
  `lugterm-sdk`, `lugterm-terminal`, `crossterm`, `unicode-width`
- `apps/lugterm -> clap`, `clap_complete`, `clap_complete_nushell`, `crossterm`,
  `serde`, `serde_json`, `thiserror`, `tokio`, `tracing`,
  `tracing-subscriber`, and the internal config/layout/protocol/runtime/sdk/tui
  crates

Rules to preserve:

- No cycles.
- `lugterm-runtime` must not depend on CLI/TUI or the app package.
- `lugterm-tui` must not depend on runtime, server, IPC client, tokio, or
  portable-pty.
- Domain/config/protocol crates must not depend on the app or presentation.
- The application binary contains composition/presentation only; shared
  behavior lives in libraries.

## Workspace conventions

- **Edition/version**: edition 2024, rust-version 1.88, version 0.1.0, MIT.
- **Shared metadata**: version, edition, rust-version, license, repository, and
  authors are inherited via `*.workspace = true`. Each package carries its own
  `description`.
- **Central dependencies**: third-party and internal versions live in
  `[workspace.dependencies]`; member manifests use `{ workspace = true }`.
- **Lint policy**: `unsafe_code = "forbid"` workspace-wide; Clippy denies
  `dbg_macro`, `todo`, `unwrap_used`, and `expect_used`. Tests opt into
  `unwrap`/`expect` locally with `#![cfg_attr(test, allow(...))]` or file-level
  allows in integration tests; production code must not add broad allows.
- **Features**: no crate currently defines optional features. Platform-specific
  dependencies use `[target.'cfg(unix)'.dependencies]` (nix, engine/tracing for
  runtime) rather than Cargo features so non-Unix builds compile cleanly.
- **Docs**: public crate items are documented; `RUSTDOCFLAGS="-D warnings"
  cargo doc --workspace --all-features --no-deps` is part of CI.

## Adding a module or crate

- Prefer adding a module inside the owning crate when it does not create a new
  dependency edge. If a new crate is justified, add it under `crates/` (or an
  app under `apps/`), inherit workspace package fields and lints, centralize its
  dependency versions in the root `Cargo.toml`, and document its responsibility
  and edges here and in [architecture.md](architecture.md).
- Keep presentation types out of engine/config/protocol crates.
- Add behavior tests in the owning crate and end-to-end PTY/CLI tests under
  `apps/lugterm/tests/` when an observable workflow changes.
