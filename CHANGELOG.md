# Changelog

All notable changes to Lugterm are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
semantic versioning once a stable release is published.

## [Unreleased]

### Added

- Modernized CLI command framework built from a single Clap definition:
  - Canonical command groups `session`/`s`, `window`/`w`, `pane`/`p`,
    `buffer`/`b`, `config`/`cfg`, `server`/`srv`, `hook`/`hk`, `status`/`st`,
    `doctor`/`doc`, `completion`/`comp`, plus `commands`, `help`, and `man`.
  - Verb aliases (`s n`, `p sp`, `cfg validate`, ...) and quick commands
    (`new`, `ls`, `attach`/`a`, `detach`, `kill`, `split`).
  - Planned commands are registered with full argument/option validation and
    marked `Status: planned` in help; invoking them fails with a structured
    `not_implemented` error and exit code `9` until the runtime exists.
- Global options accepted before or after subcommands: `-t/--target`,
  `-o/--output`, `--json`, `-q/--quiet`, `-v/--verbose` (repeatable), `-y/--yes`,
  `-f/--force`, `--dry-run`, `--color`, `--config`, `--socket`, and validated
  `--timeout` values.
- New operational commands:
  - `commands [--all]` and `commands --json` / `-o jsonl`: command catalog with
    canonical paths, kinds, alias forms, summaries, and implementation status.
  - `help [COMMAND...]` and `help --all`: alias-aware command help and a
    generated complete command reference with arguments/options/defaults.
  - `man [COMMAND...]`: roff man pages generated from the Clap definition.
- Root help with organized implemented/planned/common-command sections, global
  options, examples, and discovery guidance. Running `lugterm` with no
  arguments now prints root help and exits `0`.
- Deterministic suggestions for unknown commands, subcommands, and options
  (`Did you mean:`), plus contextual `--help` hints for usage errors; JSON
  usage errors include `suggestions` and `hint`.
- Color policy: `--color auto|always|never`, `NO_COLOR`, `TERM=dumb`, TTY
  detection; ANSI styling for human output only and no color in JSON.
- Output handling: JSON/JSONL for `doctor` and `commands`, structured JSON
  errors on stderr, broken-pipe-safe stdout writes, rejection of machine output
  for human-only commands (`help`, `man`, `completion`).
- `doctor` now honors `--socket` and `--config` overrides (adding a
  `config_file` check) and supports `-o jsonl`.
- Completions for Bash, Zsh, Fish, and Nushell include aliases; Nushell alias
  extern blocks are generated from the command catalog.
- CLI tests covering root/no-arg help, every registered command's help,
  aliases, global options, suggestions, JSON/JSONL schemas, color/TTY
  behavior, completions, man pages, and planned-command failures.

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

- Sessions, windows, panes, buffers, configuration loading, server, hooks,
  status operations, PTY runtime, terminal emulation, IPC server, TUI, layouts,
  and plugin runtime are not implemented yet. Their CLI grammar is registered
  and returns exit code `9` (`not_implemented`) when invoked; they are planned
  in subsequent phases (see `ROADMAP.md`).
- `--target`, `--yes`, `--force`, `--dry-run`, and `--timeout` are parsed and
  validated globally but only take effect once the corresponding operations
  exist (except `--config`/`--socket` for `doctor`).
- Configuration and layout examples in the documentation are target designs
  and are not parsed by the current binary.
