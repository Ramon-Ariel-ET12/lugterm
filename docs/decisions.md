# Architecture decision records

Concise records of decisions that shape the repository. Each entry lists
context, decision, and consequences.

## ADR-001 — Layered workspace with apps and crates

**Context:** The original tree was one root package with presentation, engine,
runtime, config, protocol, and tests mixed under `src/`/`tests/`.

**Decision:** Use `apps/lugterm` as a thin composition layer (CLI, attach loop,
diagnostics, errors) and split reusable responsibilities into
`crates/lugterm-{sdk,terminal,layout,config,protocol,engine,runtime,tui}`.
Dependencies flow inward; no runtime/TUI dependency cycles.

**Consequences:** Explicit boundaries make invariants enforceable and allow
faster/isolated compilation and reuse. Small crates add manifest boilerplate;
workspace dependency/package inheritance keeps it manageable.

## ADR-002 — Authoritative engine with pure effects

**Context:** Multiplexer state, PTY I/O, and UI updates interact heavily.

**Decision:** `lugterm-engine` owns all workspace state and returns
`(ResponseData, Vec<Effect>)`. `lugterm-runtime` executes effects and injects
PTY events back. Config/protocol/layout/terminal crates remain free of OS side
effects.

**Consequences:** Engine logic is deterministic and unit-testable; server code
handles resource failures and timing. All interfaces (CLI, TUI, Manager) share
one application layer with no duplicated business logic.

## ADR-003 — Custom cell-canvas TUI

**Context:** A widget framework would add a large dependency and constrain
compact/transparent rendering behavior.

**Decision:** Implement a small cell-buffer canvas (`lugterm-tui`) with Unicode
width handling, SGR serialization, theme capability fallback, responsive
header/status/overlay rendering, and deterministic plain-text test rendering.

**Consequences:** Full control over compact layouts, transparent backgrounds,
and deterministic snapshots; we own renderer correctness and accessibility
details ourselves.

## ADR-004 — Transparent terminal-default appearance by default

**Context:** Terminals vary in background color, transparency, blur, and images;
painting a background breaks native appearance.

**Decision:** Default/minimal themes use `default` fg/bg plus ANSI accents and
emit no background SGR for ordinary cells. Explicit presets/overrides paint
colors. Reverse video is preserved when both colors are default.

**Consequences:** The multiplexer blends with the user's terminal by default.
Lugterm cannot inherit arbitrary terminal opacity/blur/image settings through a
portable API, so leaving them untouched is the only cross-terminal solution.

## ADR-005 — Default leader `M-space` and visible leader mode

**Context:** Leader chords need discoverability and must never leak to shells.

**Decision:** Default leader is `Alt+Space` (`M-space`); pressing it shows a
`LEADER` status label and persistent pending hint. Pending leader state has no
application-level timeout: it waits until a valid action, explicit `Esc`
cancellation, invalid-key feedback, or another leader press. The prefix map
exposes configurable actions in `ui.keybindings` (34 initially; 39 after ADR-015); the legacy `timeout-ms`
node is accepted and ignored for configuration compatibility.

**Consequences:** Users never wait for arbitrary expiry and can pause after the
leader as long as needed. crossterm remains responsible for decoding terminal
escape sequences, so removing the leader timeout does not break Escape or arrow
key handling. Keys inside modes/Manager remain fixed in this release.

## ADR-012 — Coherent keyboard hierarchy, directional resize, and statusline allocation

> **Status update:** modes/keys here were later consolidated by ADR-015 into
> five public modes; repeatable direct grow/shrink and the transient resize prompt
> replaced the resize public mode.

**Context:** The earlier keymap lacked direct access to several window and pane
operations, resizing ignored direction, visual mode feedback was transient, and
the status bar discarded whole tab lists before shrinking badges. Rapid key
sequences could also send stale explicit pane/window targets from client
snapshots.

**Decision:**

- Organize leader actions by domain: window creation/navigation/order/rename/
  close (`c`, `n`/`p`/`b`, `1`–`9`, `<`/`>`, `&`, `t`, `w`), pane focus/cycle/
  move/grow (`h`/`j`/`k`/`l`, `o`/`O`/`;`, `M`, `H`/`J`/`K`/`L`), pane close
  with confirmation (`x`), split (`%`/`"`), resize mode (`r`), visual (`v`),
  scroll (`[`; formerly copy), command (`:`), search (`/`), manager (`m`), help (`?`), detach
  (`d`). Lowercase focus vs uppercase direct grow mirrors the resize-mode
  lowercase grow / uppercase shrink convention.
- Layout resize moves the nearest target-edge boundary in the pressed
  direction; grow expands toward that direction, shrink contracts from it.
  Impossible boundaries return a clear error without mutating geometry. (See
  ADR-014 for the cell-exact adjacent-exchange algorithm that supersedes the
  initial ratio-only adjustment.)
- Visual mode (initial pane-targeting release; extended by ADR-014) supports
  arrows/`h/j/k/l` and `Tab`/`Shift-Tab`, shows a persistent hint naming both
  original and selected panes, swaps (`s`), moves (`m` to a window prompt),
  focuses (`Enter`), and cancels (`Esc`).
- Close pane/window direct actions always confirm. Window indices are contiguous
  after close/reorder/shift/move, closing the active window prefers the next
  window then the previous one.
- Active pane/window actions without an explicit visual/selector target use
  server-resolved session targets; `WindowShift` handles relative reordering
  server-side. Explicit targets remain for confirmed selector operations and
  visual selections.
- Status bar uses a flexible solver: right badges drop first, then center, then
  non-mode left components; a fair share is reserved for tabs; active tab name is
  preserved (running marker may drop first); inactive names ellipsize with
  Unicode width; overflow is summarized with `+N`. Default `max-windows` is 8,
  outer padding is removed, and tabs are navigation-first.

**Consequences:** Operations are easier to discover and remember, resizing is
predictable in nested layouts, visual swaps/moves preserve live processes, and
rapid input cannot easily act on stale pane/window identities. Mode-internal
keys remain fixed in this release.

## ADR-013 — Tmux-driven TUI harness and isolated Release validation

**Context:** PTY unit harnesses are useful but do not exercise rendered
terminal output through an external terminal multiplexer. Release binaries can
also be confused with an older running server, invalidating manual validation.

**Decision:** Keep tmux only as an isolated black-box terminal harness
(`TMUX_TMPDIR`, unique `-L`, `-f /dev/null`): `apps/lugterm/tests/tmux_tui.rs`
launches the real binary inside detached tmux sessions, drives keys with
`send-keys`, inspects frames with `capture-pane`, resizes with `resize-window`,
and verifies authoritative CLI state alongside rendered output. Production code
never invokes tmux.

`scripts/validate-release-tui.sh` builds Release, stops any prior server on a
dedicated isolated validation socket and verifies exit, starts the fresh
Release binary, verifies `/proc/<pid>/exe` (with a limited fallback elsewhere),
runs a tmux-hosted attach workflow against that exact server, runs the full TUI
suites with `LUGTERM_TEST_BIN`, then stops the server and verifies exit. It
never uses the user's default socket, XDG state, or tmux server.

**Consequences:** Interaction regressions are reproducible at both engine and
rendered-terminal levels, and Release validation cannot silently test an old
running server. tmux and python3 are optional developer/test tools; tmux tests
skip when tmux is unavailable.

## ADR-006 — Linux `/proc` activity with portable fallback

**Context:** Terminal output silence is not a reliable activity signal.

**Decision:** Inspect OS process state: Linux `/proc` foreground process groups
and configured exact agent basenames; non-Linux Unix falls back to root-command
heuristics (shell → idle, other root → running with basename agent matching).
`WAITING`/`BUSY` are never inferred.

**Consequences:** Reliable foreground/agent detection on Linux without unsafe
APIs; other platforms have coarser accuracy and never fake foreground state.
Tests gate Linux-specific assertions accordingly.

## ADR-007 — Unix domain sockets with length-prefixed JSON IPC

**Context:** Clients and server need simple, debuggable, versioned local IPC.

**Decision:** Use a Unix socket with user-only permissions, single-instance
checking, exact-version Hello/Welcome handshake, 4-byte big-endian length +
JSON frames (16 MiB cap), correlated requests, and pushed snapshot updates.
Non-Unix builds provide stubs returning `unavailable`.

**Consequences:** Easy debugging and cross-language tooling; Unix only for
server/attach. Named-pipe IPC/ConPTY and authenticated TCP remain planned. Raw
IPC is internal, stable CLI JSON is the automation contract.

## ADR-008 — Persistence: export/import instead of fake resurrection

**Context:** PTY processes cannot be resumed after the server process exits.

**Decision:** Keep live sessions alive across client detach by keeping the
server running; provide `session export`/`import` (`lugterm-v1` JSON) for
topology transfer with fresh processes. Runtime hooks persist in
`<state_dir>/hooks.json`; buffers/groups are server-lifetime.

**Consequences:** Honest semantics and no false promise of process resurrection.
Automatic session resurrection remains planned.

## ADR-009 — Out-of-process plugin sidecar design (planned)

**Context:** Native Rust dynamic libraries lack a stable ABI and can crash the
multiplexer; WASM adds a large host surface.

**Decision:** Keep `lugterm-sdk` as a small transport-agnostic crate; plan a
stdio JSON-RPC sidecar model with capability checks and process cleanup.
Plugins stay off the keystroke path. No host runtime is implemented yet.

**Consequences:** Safe evolution path; plugin features are explicitly marked
planned until implemented.

## ADR-010 — Public site stack: Astro, Starlight, Bun; custom accessible theme

**Context:** Public user documentation must be separate from internal docs,
build reproducibly with Bun, support search/dark-light/responsive layouts, and
deploy to repository-path GitHub Pages (`/lugterm`). The task requested "Astra";
compatibility needed verification before adoption.

**Investigation:** The only matching "Astra" package is Teakit `@teakit/astra`
0.2.2, served from the private Yiplex registry with required credentials and
Node ≥26.12/Astro ≥7.2; it is an Astro element library, not a Starlight
integration, and is not publicly installable. No public Starlight "Astra" theme
exists in npm/GitHub searches. Adding it would break clean-checkout builds.

**Decision:** Build `/web` with Astro 7.5.2, `@astrojs/starlight` 0.43.3, MDX,
and Bun 1.4.5; use Starlight's built-in search, nav, dark/light themes, and a
custom accessible CSS theme plus semantic native components. Do not add a
non-installable/fake "Astra" dependency; if Teakit Astra access is later
provided, it can be integrated behind a clean theme seam.

**Consequences:** Reproducible public builds and honest reporting of the Astra
limitation. GitHub Pages base `/lugterm` is configured and validated by
`web/scripts/verify-dist.mjs`; deployment uses the official Pages Actions and
requires Pages source to be set to GitHub Actions.

## ADR-011 — CI matrix with platform-gated tests

**Context:** CI failed previously when Linux-only activity assertions and
server-dependent CLI tests ran on macOS/Windows.

**Decision:** Keep compile checks and unit/local tests across Ubuntu/macOS/
Windows; gate Unix runtime/attach tests with `#![cfg(unix)]`, gate Linux `/proc`
activity assertions, and keep help/config/doctor/completion tests portable. Add
a website job with Bun gates.

**Consequences:** The matrix reflects real platform capabilities without
suppressing failures.

## ADR-014 — Visible viewport-local visual cursor and cell-exact bidirectional resize

> **Status update:** the visual pane-selection cursor described here was
> superseded by **ADR-015** (VISUAL is now tmux-style terminal text selection).
> The cell-exact directional resize algorithm and per-leaf minimum constraints
> remain in effect; direct repeatable Leader grow/shrink actions expose resize
> without a separate public mode.

**Context:** Visual mode highlighted a pane border and displayed a hint but had
no visible cursor, so users could not tell where selection was inside the pane
and selection boundaries did not model pane geometry. Resize adjusted an
ancestor ratio directly: nested same-orientation layouts distorted unrelated
siblings, leaf minima were not enforced per subtree, and repeated/opposite
operations were not reliably reversible.

**Decision:**

- Introduce one shared `lugterm-tui::geometry` coordinate model with explicit
  workspace, screen, content-local, and viewport-top-line spaces. Pane card,
  pane content background, status bar (top/bottom/hidden), border/header chrome,
  tiny canvases, Unicode wide cells, and visual cursor placement all derive from
  the same clipping helpers used by the renderer.
- Visual state owns a pane-content-local cell (`column`, `row`), the original
  and selected pane IDs, and an absolute terminal line anchor. Entry prefers the
  valid PTY cursor cell and otherwise clamps to a safe visible content cell.
  Movement uses arrows or `h/j/k/l`, steps over double-width glyphs without
  landing on trailing half-cells, clamps at content edges, and crosses into the
  adjacent pane covering the current row/column only at a boundary. `Tab` /
  `Shift-Tab` cycle pane selection. Swap (`s`) / move (`m`) / focus (`Enter`) /
  cancel (`Esc`) keep their existing semantics. Mouse input is not implemented.
- Renderer draws a selection-styled cursor cell (bold/underline plus selection
  colors; reverse in mono) and sets the terminal cursor to the same screen cell
  while visual mode is active. PTY cursor visibility remains independent: normal
  mode restores the application cursor (or hides it when the application did).
- The terminal exposes `viewport_top_line`, incremented on full-screen scrolls
  and saved/restored across alternate-screen transitions. Snapshots carry it so
  visual cursors follow the same terminal line as output scrolls; clamping keeps
  the cursor inside the visible viewport, and no scrollback line indexing is
  mixed into visual state. Text scrollback selection remains in COPY mode.
- Resize locates the split whose boundary is the target's pressed edge, applies a
  deterministic cell delta (cells or rounded percent of the boundary parent),
  clamps it by the sibling subtree's per-leaf minimum and the target's minimum,
  then compensates nested same-orientation splits so only the target and the
  adjacent boundary subtree exchange cells. Operations are transactional
  (geometry is restored if any step fails). Layout allocation also clamps split
  dimensions to subtree minimums so feasible narrow terminals never collapse a
  pane to zero.
- Resize key decoding accepts lowercase grow, uppercase/Shift+letter shrink, and
  arrow grow/shrink with Shift modifiers; literal uppercase and physical
  Shift+key events resolve consistently. No new configurable key surface is
  introduced in this change.

**Consequences:** Visual mode provides a real visible, bounded cursor with
predictable pane transitions and scroll tracking while preserving existing
swap/move/focus workflows. Grow/shrink pairs are exact inverses in cells,
adjacent siblings exchange dimensions symmetrically, and all panes remain
positive and tiled in feasible layouts. Very small terminals where the physical
minimum exceeds the canvas cannot display every leaf and continue to degrade to
the existing ratio fallback.

## ADR-015 — Five public modes: NORMAL, LEADER, SCROLL, VISUAL, SEARCH

**Context:** Lugterm had accumulated separate public modes for command input,
visual pane selection, copy overlay, resize, session/window selectors, prompts,
and confirmations. That fragmented the interaction model and made visual mode a
pane-border selector rather than usable terminal text selection. Reference
behavior was studied from Zellij (Scroll/Search modes: viewport scrolling,
search result stepping, options and mode transitions) and tmux Copy Mode
(`window-copy.c`/tmux.1: backing screen + viewport offset, selection anchor and
endpoints, character/word/line selection, wrapped-line handling, character/word
navigation, search marks, copy buffer semantics). No reference source code was
copied; behavior was reimplemented on Lugterm's own architecture.

**Decision:**

- Public workspace keyboard modes are exactly `WorkspaceMode::{Normal, Leader,
  Scroll, Visual, Search}`. Prompts, confirmations, command input, session/window
  selectors, Manager, and Help remain transient UI contexts that do not change
  the public mode. Manager search (workspace entities) is distinct from terminal
  SEARCH (pane history).
- Add `lugterm-tui::text::PaneDocument` as the shared authoritative document for
  SCROLL, VISUAL, and SEARCH. The protocol gains `Request::PaneHistory` /
  `ResponseData::PaneHistory` plus `HistoryLine { text, ansi, wrapped }` and
  snapshot fields `revision`, `scrollback_len`, and `total_lines`. The terminal
  model tracks row wrap flags and explicit used cells, exposes structured
  history/revision, and reflows main-screen history on width changes. TUI caches
  a document per pane and requests refreshes when the terminal revision changes.
- SCROLL browses absolute retained history (j/k, Ctrl+d/u, Ctrl+f/b, g/G, Esc
  preserving position), keeps each pane's viewport position separately, anchors
  content against new PTY output while scrolled, restores on re-entry, and allows
  explicit bottom reset (`G`, Ctrl+c). Exit to NORMAL preserves the scrolled
  viewport until explicit reset. Incoming output does not silently jump to live
  bottom.
- VISUAL is tmux-style text selection over the shared document: `TextCursor { pane,
  absolute line, column, preferred column }`, `TextSelection { anchor, endpoint,
  kind }` for character/word/line selection, vi motions (`h/j/k/l`, arrows, 0/$,
  w/b/e, g/G, H/M/L, f/F with ;/,, Ctrl+f/b/d/u, numeric counts), clipped
  viewport-relative rendering, cursor auto-scroll, wide Unicode normalization,
  wrapped logical-line selection, and copy to the existing server buffer `copy`.
  Esc clears an active selection first and exits VISUAL when none remains.
- SEARCH is terminal scrollback search with internal Query/Results phases:
  literal forward/backward search, live incremental highlights, n/N navigation,
  case-sensitivity/whole-word/wraparound toggles, Unicode and wrapped-line
  support, cache keyed by document revision with prefix-extension filtering
  (full rescan on option/revision changes), repeat-last-search, and viewport
  navigation while results remain active. Origin (Normal/Scroll/Visual) restores
  the appropriate viewport/selection on exit/cancel.
- Consolidate pane/window/session management, selectors, command input, Manager,
  Help, and resize under LEADER/transient prompts. Add configurable `shrink-left/
  down/up/right` actions (default `{`, `(`, `)`, `}`) alongside existing
  repeatable `grow-*` actions, plus `swap-pane` opening a transient target prompt
  so pane swapping remains reachable after VISUAL became text selection. The
  legacy `resize-pane` action opens a transient resize prompt instead of a
  persistent resize mode, and the command prompt gains `reload` for live
  configuration reload. Configurable leader actions increase from 34 to 39
  (`copy` is accepted as a legacy alias for `scroll`).

**Consequences:** Five coherent public modes replace the previous fragmented
mode list; scroll/visual/search share one authoritative text model and geometry,
text selection is real and copyable, and workspace management remains reachable
through Leader and transient prompts. Visual selection is terminal text, not
pane targeting; pane swap/move/focus are Leader/prompt operations. Known limits:
no mouse, no regex or rectangular selection, copy writes only to the server
`copy` buffer (no claimed system clipboard), and scrollback reflow is main-screen
width reflow with wide-character preservation rather than full terminal
logical-line reconstruction for every escape sequence.

## ADR-016 — Cancellation-safe server request reading

**Context:** Rapid stress input intermittently disconnected the attach client.
The server connection loop selected `ipc::read_frame` directly against
outbound snapshot pushes; when a push became ready mid-frame, `read_frame` was
cancelled after consuming part of a request frame, desynchronizing framing and
closing the connection.

**Decision:** Run inbound request framing in a dedicated task feeding an
unbounded channel, while the connection loop only selects between complete
frames, actor replies, and outgoing pushes. The task is aborted on disconnect.
A runtime regression test sends many requests while unsolicited pushes are
written concurrently and asserts every correlated response arrives.

**Consequences:** Client connections stay reliable under rapid input/modal
resize bursts with concurrent snapshot traffic; request ordering remains serial
per connection.
