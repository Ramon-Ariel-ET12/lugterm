# Changelog

All notable changes to Lugterm are documented here.

## [Unreleased]

### Changed (five-mode interaction architecture)
- Consolidated public keyboard interaction into exactly five modes: `NORMAL`,
  `LEADER`, `SCROLL`, `VISUAL`, and `SEARCH`. Prompts, confirmations, selectors,
  command input, Manager, and Help are transient overlays and no longer appear as
  public modes. `COPY` and `RESIZE` modes and the pane-targeting visual mode were
  removed.
- Replaced scrollback COPY with Zellij-inspired SCROLL: authoritative
  `PaneHistory` retrieval, line/half/full-page and top/bottom navigation,
  per-pane preserved positions, new-output anchoring (no forced jump to bottom),
  explicit bottom reset, and transitions to search/visual. Terminal model now
  tracks wrap metadata and content revisions and reflows main-screen history on
  width changes.
- Redefined VISUAL as tmux-style terminal text selection: explicit
  `TextCursor`/`TextSelection` model, vi motions (arrows/hjkl, `0/$`, `w/b/e`,
  `g/G`, `H/M/L`, `f/F` with `;/,`, numeric repeats, `Ctrl+d/u/f/b`),
  character/word/line selection, wrapped logical lines, Unicode wide-cell
  safety, viewport auto-scroll, independent selection/cursor/search rendering,
  copy to buffer `copy`, and Esc clear/exit.
- Added terminal SEARCH (separate from Manager workspace search): query editing
  and result navigation phases, forward/backward entry, n/N, case-sensitivity,
  whole-word and wraparound toggles, live highlighting, Unicode/wrapped output,
  shared document cache invalidated by revision with incremental prefix
  filtering, repeat-last-search, and state-preserving transitions.
- Consolidated pane/window/session management through LEADER and transient
  prompts. Added configurable `shrink-left/down/up/right` and `swap-pane` leader
  actions, a transient resize prompt for legacy `resize-pane`, and a command
  prompt `reload` action; keymap actions are now 39 (`copy` accepted as a legacy
  alias for `scroll`). Mode labels now cover the five modes and omit obsolete
  COPY/RESIZE labels.
- Added `PaneHistory` request/response, `HistoryLine`, snapshot `revision`,
  `scrollback_len` and `total_lines`, and shared `lugterm-tui::text` document
  model. Attach client fetches/refreshes history on revision changes.
- Updated help overlay, snapshots, internal docs, public website docs, tmux TUI
  harness (including tmux Copy Mode selection comparison), and Release
  validation script for the five-mode workflows.

### Visual cursor, geometry boundaries, and bidirectional resize fixes

#### Added

- Shared TUI geometry model (`lugterm-tui::geometry`) for workspace, screen,
  content-local, and viewport coordinates: status bar top/bottom/hidden and
  small-terminal visibility, pane card/content clipping, Unicode-wide cell
  normalization, directional cell movement, cursor placement, and content hit
  testing.
- Real visible visual cursor: `VisualState` now carries content-local
  `CellPos` and an absolute viewport line anchor; entry prefers the valid PTY
  cursor cell, arrows/`h/j/k/l` move cell-by-cell and cross to adjacent panes at
  content boundaries, and the renderer draws a selection-styled marker cell
  while positioning the terminal cursor there independently of the PTY
  application cursor. Normal-mode cursor behavior is restored on exit.
- Terminal `viewport_top_line` tracking (including alt-screen save/restore) and
  snapshot field so visual cursors follow the same terminal line across
  full-screen scrolls while remain clamped to visible viewport content.
- `PaneInfo` outer/content geometry and `PaneView` content geometry plus
  `viewport_top_line` for deterministic rendering and test observability.
- Comprehensive tmux/PTY/unit coverage: visual cursor visibility/coordinates,
  status/border/header matrix, narrow/short terminals, wide characters,
  scrolling/scrollback, nested pane transitions, zoom, physical Shift keys,
  all four directional grow/shrink pairs, nested adjacent-sibling exchange,
  minimum widths, repeated alternating stress, and Release validation against a
  freshly restarted isolated server.

#### Fixed

- Visual mode no longer lacks a cursor or allows selection outside pane content:
  the cursor is normalized and clamped to content bounds, never lands on pane
  borders, headers, status rows, clipped regions, or trailing halves of
  double-width characters, and recalculates after layout, zoom, and terminal
  resizes.
- Resize now moves the split boundary at the target edge with a cell-exact
  delta and compensating nested same-orientation ratios, so growing and then
  shrinking restores exact geometry and unrelated sibling panes are not
  proportionally distorted. Leaf minima are enforced per subtree (feasible
  narrow layouts never collapse a pane to zero), failed mutations roll back,
  and uppercase/literal and physical Shift+key/arrow inputs decode consistently.
- Server client connections now read request frames on a dedicated task so
  concurrent snapshot pushes cannot cancel a partially-read frame and
  desynchronize/close the connection during rapid keyboard/modal bursts.
- Last-window selection always resolves on the server instead of trusting a
  possibly stale client snapshot's window count.
- TUI/integration tests now synchronize resize-redraw frames before sending
  subsequent keys, eliminating resize/key races in PTY and tmux harnesses.

### Keyboard UX, workspace management, and integration hardening

#### Added

- Coherent 34-action leader keymap: direct window last/rename/reorder/close
  (`b`, `t`, `<`/`>`, `&`), pane previous/move (`O`, `M`), and direct directional
  pane growth (`H`/`J`/`K`/`L`); all configurable under `ui.keybindings` with
  duplicate validation and help overlay entries.
- Directional pane resize: grow expands the active pane toward the pressed edge
  and shrink contracts from that edge, choosing the nearest matching boundary in
  nested layouts; impossible boundaries report clear feedback without mutation.
- Visual mode enhancements: persistent swap-target/help hint, Tab/Shift-Tab
  layout-order cycling, move-selected-pane prompt, single-pane safeguards, and
  selection preservation across terminal resize snapshots.
- Same-window pane repositioning in `pane_move` alongside cross-window moves,
  preserving pane IDs, terminal buffers, and running processes.
- Contiguous window renumbering on close/reorder/shift/move and next/previous
  active-window selection when closing the active window.
- `Request::WindowShift` for server-resolved relative window reordering and
  `WindowShift` workspace action; active pane/window actions resolve targets
  server-side so rapid sequences cannot act on stale snapshots.
- Tmux-driven TUI integration suite (`apps/lugterm/tests/tmux_tui.rs`) using an
  isolated tmux server as a black-box terminal harness: pane lifecycle, visual
  swap/move process liveness, directional/nested resize and terminal resize,
  window workflows, no-timeout/escape/rapid keys, statusline widths/long/Unicode/
  many windows, and mixed stress.
- Isolated Release validation script (`scripts/validate-release-tui.sh`): builds
  Release, stops the previous isolated validation server and verifies exit,
  starts the fresh binary, verifies `/proc/<pid>/exe` (with fallback), drives a
  tmux-hosted workflow against that server, and runs TUI suites with
  `LUGTERM_TEST_BIN`.

#### Changed

- Removed the leader/keybinding timeout entirely. Pending leader state persists
  until a valid action, Escape cancellation, invalid-key feedback, or another
  leader press. Legacy `timeout-ms` is accepted as an ignored compatibility node;
  terminal escape-sequence decoding remains in crossterm.
- Close-pane (leader `x`) and close-window (leader `&`) now require explicit
  confirmation from normal mode.
- Status bar redesign: removed outer padding, added a flexible allocation solver
  (right badges drop first, then center, then non-mode left; fair tab budget),
  active tab name priority (running marker drops before name truncation),
  Unicode-aware ellipsis truncation for inactive tabs, `+N` overflow, and default
  `status.max-windows = 8`.
- Attach input reader survives transient poll/read errors instead of silently
  killing keyboard input.

#### Fixed

- Resizing now respects left/right/up/down boundaries and nested layouts instead
  of ignoring direction; geometry clamps to at least one cell per side.
- Rapid active-pane/window operations (zoom, resize, grow, close, rename, move,
  relative reorder) no longer target stale pane/window IDs captured from a
  previous client snapshot.
- Status bar no longer discards the whole window list before shrinking low-
  priority right-hand badges, and no longer truncates active tab names early.

#### Testing

- New engine/layout/workspace/render unit tests for directional resize geometry
  invariants, visual lifecycle, window reordering/renumbering, pane move/swap
  identity, statusline allocation, and normal key encoding.
- New tmux-driven black-box tests and Release server restart/identity validation.

### Added

- Public documentation platform and release infrastructure:
  - New Astro 7 + Starlight 0.43 documentation website under `web/`, managed
    with Bun 1.4.5 (`bun.lock`), with accessible dark/light theme, Pagefind
    search, responsive layout, real TUI snapshot previews, CLI/configuration/
    user guides, compatibility notes, and release/status pages.
  - `web/scripts/verify-dist.mjs` validates generated pages, base-path links,
    assets, Pagefind output, 404 page, and accessibility basics after builds.
  - GitHub Actions workflow `.github/workflows/pages.yml` builds and deploys
    `web/dist` to GitHub Pages at `/lugterm` using the official Pages Actions
    on pushes to `main` and manual `workflow_dispatch`.
  - CI now includes a website job (pinned Bun, frozen install, Astro check,
    production build, artifact verification) alongside the cross-platform Rust
    format, Clippy, check, test, and rustdoc jobs.
  - Teakit `@teakit/astra` was evaluated and not adopted: it is distributed via
    the private Yiplex registry with required credentials, requires Node 26.12+
    and Astro >=7.2, and is not a Starlight integration; the site uses a custom
    accessible Starlight theme instead so clean-checkout builds work.
- Layered Rust workspace architecture:
  - Split the root monolith into `apps/lugterm` (binary + CLI/attach/diagnostics
    composition) and reusable crates: `lugterm-sdk`, `lugterm-terminal`,
    `lugterm-layout`, `lugterm-config`, `lugterm-protocol`, `lugterm-engine`,
    `lugterm-runtime`, and `lugterm-tui`.
  - Centralized dependency versions, package metadata, and lint policy in the
    workspace manifest; added typed `ConfigError` and `RuntimeError` with
    app-level `LugtermError` conversions and preserved exit codes/JSON errors.
  - Moved serializable `ActivityState`/`ProcessActivity` types into
    `lugterm-protocol` (activity inspection stays in `lugterm-engine`), removing
    the TUI's dependency on engine code; `lugterm-tui` has no runtime/IPC/tokio
    dependency and `lugterm-runtime` has no CLI/TUI dependency.
  - Reworked non-Linux activity fallback to report `IDLE` for shell root
    commands and match configured agents against non-shell root commands.
  - Platform-gated Unix/Linux integration and activity tests so CI passes on
    Linux, macOS, and Windows; verified cross-target checks for
    `x86_64-pc-windows-gnu` and `x86_64-apple-darwin`, plus MSRV 1.88 check.
  - Rebuilt `docs/` as internal engineering documentation (workspace/crates,
    architecture, runtime, internals, protocol, plugin SDK, testing,
    development, decisions, authoritative status) and rewrote root README and
    CONTRIBUTING concisely; removed obsolete root and duplicate user-manual
    docs (`ARCHITECTURE.md`, `ROADMAP.md`, old `docs/` files).

### Changed

- The default attach leader key is now `Alt+Space` (`leader "M-space"`).
  `C-b` and other C-/M-letter or space leaders remain configurable.
- Simplified the CLI to standard Clap help and a single command definition.
  Removed the custom `commands`, `help` registry, `man`, planned-command
  machinery, and redundant global flags. Commands are now fully operational
  rather than marked planned.
- Global options are now `--config`, `--socket`, `--json`, `-v/--verbose`,
  `-t/--target`, and `-y/--yes`; all commands accept them before or after the
  subcommand.

### Added

- TUI usability, modal modes, window navigation, and terminal integration:
  - Status-bar window list with `index:name`, active brackets/emphasis,
    running-pane `*` marker, configurable `max-windows` (active kept visible
    with `+N` overflow), compact index-only mode, and direct keyboard navigation
    via leader `n`/`p`, leader `1`-`9`, and the Window Select overlay; updates
    from CLI, Manager, and keyboard mutations immediately.
  - `lugterm connect [SESSION]` / `lugterm c` attaches to an existing session or
    creates and attaches when missing, reuses the active/latest or generated
    default session when unnamed, auto-starts the server, and reports clear
    errors; JSON output, help, completions, and docs updated.
  - Visible leader mode (`LEADER` status + pending toast), optimistic valid-key
    feedback, unknown-key feedback, configurable timeout with expiry feedback,
    double-leader cancellation, and no forwarding of leader sequences to shells.
  - Configurable leader-prefix keybindings (`ui.keybindings`) with duplicate
    validation and `timeout-ms`; help overlay generated from the active keymap.
  - Keyboard-first workspace modes without the Manager: Session Select
    (`create/switch/rename/close`), Window Select (`create/select/rename/close/
    reorder/move`), Resize mode (grow/shrink), Visual pane selection (`Enter`
    focus, `s` swap), Copy/scrollback mode (`Space` selection, `y`/`Enter` copy
    to `copy` buffer), Command mode with parser/errors, and Manager search
    shortcut (`leader /`).
  - Status-bar mode coverage for `NORMAL`, `LEADER`, `COMMAND`, `VISUAL`,
    `SEARCH`, `COPY`, `RESIZE`, `SESSION SELECT`, `WINDOW SELECT`, `PROMPT`,
    `CONFIRM`, `MANAGER`, and `HELP` labels, all routed without input leaks.
  - Event-driven redraw refinements: unchanged manager poll responses do not
    redraw, optimistic action feedback, timeout/flash expiry redraws only when
    state changes.
  - Transparent default theme: terminal default foreground/background plus ANSI
    accents (no full-screen opaque background by default); explicit theme
    backgrounds still paint; terminal-native reverse video preserved.
  - Fixed background server auto-start to run in its own process group so a
    closing controlling terminal does not SIGHUP and kill the server.
  - Added PTY tests for connect, window-list navigation/overflow, leader
    feedback/timeout/custom bindings, visual/resize/command/copy/search,
    selectors, transparent/explicit backgrounds, and seeded mode-switch stress;
    new deterministic snapshots for the new overlays/modes.

- Modern TUI redesign and customizable visual system:
  - Card-based panes with rounded/square/minimal/hidden borders, responsive
    contextual headers (focus indicator, title priority, configurable fields,
    ellipsis truncation), marked/zoom badges, and compact borderless fallback.
  - Minimal bottom status bar (configurable top/hidden) with mode, session,
    window, activity, pane-count, connection, and leader components; configurable
    ordering, labels/icons, separator, colors, and narrow-terminal behavior.
  - Theme presets (default/minimal/dark/light/high-contrast), per-property color
    overrides, named/ANSI/hex colors, truecolor/256/16/mono fallbacks, and live
    reload via `server reload`.
  - OS-backed process activity (`IDLE`/`RUNNING`/`UNKNOWN` plus model support for
    exit/error/waiting/busy) and configurable exact-name agent rules.
  - Scrollable keyboard-shortcut help overlay opened with leader+`?`
    (`LUGTERM HELP`), listing workspace and manager shortcuts with the
    configured leader, scrollable on compact terminals, owning focus while open.
  - Floating **Lugterm Manager** (`prefix m`): Sessions, Windows, Panes, Actions;
    ranked fuzzy search; prompts with validation; close confirmations; session/
    window switching; pane focus/split/zoom/resize/close; window reordering;
    quick actions; authoritative polling and selection recovery; focus ownership
    and restoration; compact/tiny terminal fallbacks; error feedback.
  - Runtime protocol additions: `ManagerState`/`PaneSelect` requests, manager DTOs,
    pane activity/content-frame metadata, active window index, and snapshot UI
    configuration.
  - Config/CLI support for `ui { ... }` plus `config get ui.*` and validation
    diagnostics.
  - PTY manager test suite (`tests/tui.rs`), deterministic plain-text snapshots
    (`tests/snapshots.rs`), and seeded manager/render stress coverage.

- Full multiplexer runtime:
  - Async Unix-socket server with versioned framed JSON IPC, handshake,
    request correlation, snapshots, and graceful shutdown.
  - Background server auto-start, `server start/run/stop/restart/reload/status`.
  - PTY-backed panes using `portable-pty` with shell/command execution,
    reader/wait threads, resize propagation, process-group termination, and
    cleanup.
  - VT terminal model (`vte` + `unicode-width`): ANSI escapes, SGR/256/true
    color, alternate screen, scrollback, cursor/erase/scroll regions, titles,
    bracketed-paste/cursor-key modes, and DSR/DA responses.
  - Sessions (new/list/attach/detach/switch/rename/close/export/import/groups),
    windows (new/list/select/rename/close/reorder/move), panes (split/close/
    focus/swap/move/zoom/resize/list/capture/send text/stdin/keys/hide/show/
    mark), buffers (list/show/set/paste/delete).
  - Interactive attach client with card-based pane rendering, responsive status
    bar, configurable leader key, prefix keybindings including manager open,
    resize handling, multi-client smallest-size policy, detach/reconnect, and
    terminal raw-mode restoration.
  - KDL configuration (`leader`, `shell`, `scrollback`, hooks) with strict
    validation and line/column diagnostics, `config path/show/get/validate`,
    and `server reload`.
  - Hooks with config/runtime persistence, event environment variables,
    asynchronous execution, and `hook test`.
  - JSON responses and JSON errors on stderr, stable exit codes, interactive
    TTY confirmation with `--yes`, shell completions for Bash/Zsh/Fish/Nushell.
- Tests:
  - Native runtime integration tests using real PTYs to cover server lifecycle,
    sessions/windows/panes, process output/input, splitting/resizing, attach/
    detach/reconnect, multiple clients, buffers/groups/hooks, export/import,
    config reload, and process cleanup.
  - Black-box comparison tests against an isolated tmux server for
    session/window lifecycle and pane split/focus/resize/input/capture/close.
  - CLI help/alias/config/completion tests and unit tests for terminal, layout,
    config, engine, protocol, and IPC.

## 0.1.0 — Phase 0 foundation

- Initial workspace, SDK crate, diagnostics, path resolution, CLI framework,
  tests, CI, and documentation.
