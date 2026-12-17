# Changelog

All notable changes to Lugterm are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
semantic versioning once a stable release is published.

## [Unreleased]

### Added

- Cargo workspace with the `lugterm` application package and the
  `lugterm-sdk` plugin API crate.
- Stable typed identifiers (`SessionId`, `WindowId`, `PaneId`) with text,
  serde, and validation tests.
- XDG path resolution for configuration, data, cache, state, runtime, and
  control socket locations, with `LUGTERM_*` environment overrides and
  platform-aware defaults.
- `lugterm doctor` environment diagnostics with human-readable and JSON output,
  aggregated status, and non-destructive checks.
- `lugterm completion` scripts for Bash, Zsh, Fish, and Nushell.
- Structured application errors (`LugtermError`) with stable error codes and
  exit-code mapping, structured logging (`tracing`) to stderr, and `--verbose`.
- Plugin SDK foundation: `API_VERSION`, `ApiVersion` compatibility rules,
  `Capability` declarations, `PluginMetadata` validation, and `SdkError`.
- End-to-end CLI tests against the compiled binary with isolated environments.
- CI workflow covering formatting, Clippy, checks, tests, and documentation on
  Linux, macOS, and Windows.
- Initial documentation: README, architecture, roadmap, CLI design,
  configuration plan, testing strategy, plugin SDK overview, and acceptance
  checklist.

### Limitations

- Sessions, windows, panes, PTY runtime, terminal emulation, IPC server, TUI,
  KDL configuration, layouts, hooks, and plugin runtime are not implemented
  yet. They are planned in subsequent phases (see `ROADMAP.md`).
- Configuration and layout examples in the documentation are target designs
  and are not parsed by the current binary.
