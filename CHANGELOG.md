# Changelog

All notable changes to this project are documented here. The format is based
on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow semantic versioning.

## [Unreleased]

## [0.2.2] - 2026-11-29

### Fixed

- `Enter` between an empty `{}`, `()` or `[]` now moves the closer to its own
  line at the opener's indentation, keeps the cursor on the blank inner line,
  preserves surrounding text and nested pairs, and remains one undo step. It
  respects `auto_indent` and `auto_close_pairs`.
- Quotes now open pairs at word boundaries, including before existing text,
  after a completed word, after whitespace and before punctuation. Apostrophes
  between two word characters are still left alone, so contractions such as
  `don't` are not split. Closing-quote skipping, empty-pair deletion and undo
  still work.
- The reverse-video cursor overlay preserves complete Unicode grapheme clusters,
  including decomposed accents and combining marks, while keeping wide glyphs,
  tabs, empty lines, EOL and horizontal scrolling correct.
- Terminal cleanup no longer requests a default cursor shape; it only shows the
  real cursor again, resets colors, leaves the alternate screen and disables
  bracketed paste and raw mode. A partial initialization failure is rolled back.
- The Arch package metadata is prepared so the release tag, archive version,
  checksum and source URL all agree.

## [0.2.1] - 2026-11-28

### Added

- Typed `(`, `[`, `{`, `"` and `'` now insert matching pairs, step over an
  existing closer and delete empty pairs with `Backspace`.
- Indentation now follows the current line's tab/space style, adds a level after
  `{`, `(` or `[`, and dedents before a closer on a blank indented line.
- `editing.auto_close_pairs` controls pair insertion; `auto_indent` now defaults
  to enabled.

### Changed

- The logical cursor is always drawn as a reverse-video block, including on
  empty lines, at EOL and while horizontally scrolled. The real terminal cursor
  is hidden while editing and restored to the user's shape on cleanup.

## [0.2.0] - 2026-11-28

### Added

- Built-in `:help` / `:h` quick-reference overlay and a discoverable first-run
  hint.
- Current architecture documentation in `docs/ARCHITECTURE.md`.

### Changed

- `make dist` now creates deterministic archives, so published checksums and
  the Arch package pin remain stable across CI rebuilds.

### Fixed

- `make user-install` now honors its target-specific `PREFIX` and installs to
  `~/.local/bin` as documented.
- Dot repeat now invalidates edit highlighting and clears the `n`/`N` search
  continuation after a repeated mutation.
- Prompt insertion, deletion and cursor motion treat grapheme clusters as
  single characters.
- Oversized counts saturate instead of overflowing, and line-wise motions and
  operators clamp to the document end.
- Relative `XDG_CONFIG_HOME` and `HOME` values are ignored, so configuration is
  not loaded from an unintended working directory.
- Status lines, messages and prompts now escape control characters, so
  filenames or command text cannot inject terminal sequences. Long prompts
  scroll horizontally and all dynamic rows are truncated by display cells.
- Cursor placement, tab expansion and viewport scrolling now share one
  tab-aware display-column calculation; bare carriage returns render as `^M`.
- Backups now preserve non-UTF-8 filename bytes and are written through a
  private temporary file, so existing `name~` symlinks and hard links cannot be
  followed or truncated.
- Atomic saves to new paths now keep the temporary file at `0600` until its
  contents are complete, then apply the umask-derived final mode.
- Configuration loading now distinguishes missing files from filesystem and
  parse errors; unreadable configs are reported instead of silently ignored.
- Atomic saves now write and flush the complete temp file before applying the
  original mode, preserving special bits and avoiding partially written data
  with permissive permissions. Failed writes and renames remove temp files.
- Command-line and Save As paths now retain their original `OsString` bytes,
  so non-UTF-8 Linux filenames are no longer corrupted.
- Bracketed paste is now mode-aware: prompts receive text without editing the
  document, Normal mode follows `p` semantics, and Visual mode replaces the
  selection. Insert-mode pastes remain one undoable change.
- Atomic saves now restore existing file permissions explicitly, so a
  restrictive umask can no longer strip them. New files remain umask-derived.
- Prompt cursor placement no longer includes the document gutter and is
  clamped safely at width boundaries.
- Vertical delete/change/yank operators now follow display columns, matching
  cursor motion on lines with wide Unicode characters.
- `editing.default_line_ending` is now applied to new files while loaded files
  keep their detected endings.

## [0.1.1] - 2026-11-28

### Fixed

- `cw` now changes only through the end of the word, preserving the following
  space as expected by Vim users.
- Command and search prompt history is retained and browsable with Up/Down.
- The unsupported substitution `c` (confirm) flag is rejected instead of being
  silently ignored.

### Changed

- Generated release archives are no longer tracked in Git; `dist/` is built on
  demand and ignored.

## [0.1.0] - 2026-11-28

### Added

- Modal editing with Normal, Insert, characterwise/linewise Visual and prompt
  modes, counts, Vim-style operators, and dot repeat.
- UTF-8 and grapheme-correct cursor motions with Unicode display-width
  handling and a preserved vertical goal column.
- Bounded multi-level undo/redo grouped into editing transactions.
- Literal forward/backward search with wrapping, match highlighting, and
  `:s`/`:%s` substitution, including first-match-per-line mode.
- Atomic, crash-safe saving with temporary files, `fsync`, symlink resolution,
  permission preservation, and optional `name~` backups.
- LF/CRLF/mixed line-ending preservation and exact round-tripping of trailing
  newlines.
- Rule-based syntax highlighting for C, Rust, Python, JavaScript, Shell, JSON,
  TOML and Markdown, with visible-line caching and edit invalidation.
- TOML configuration in `~/.config/vellum/` (XDG-aware), built-in themes, and
  configurable named-key overrides.
- Terminal UI with line numbers, status line, cursor styling, transient
  messages, viewport scrolling, resize handling, bracketed paste, and OSC 52
  clipboard writes.
- RAII terminal restoration on exit, panic and `SIGINT`/`SIGTERM`/`SIGHUP`.
- Linux packaging: Makefile install/uninstall with `PREFIX`/`DESTDIR`, a
  user-local installer, an Arch PKGBUILD, CI and release workflows, a release
  archive and SHA-256 checksum.
- Comprehensive unit tests and terminal-independent integration tests.

### Known limitations

- Linux x86_64 only; no Windows or macOS support.
- Search and substitution are literal, not regular-expression based.
- Single buffer/window; no plugins, splits, tabs or mouse support.

[0.2.2]: https://github.com/roland-yegon/vellum-cli/releases/tag/v0.2.2
[0.2.1]: https://github.com/roland-yegon/vellum-cli/releases/tag/v0.2.1
[0.2.0]: https://github.com/roland-yegon/vellum-cli/releases/tag/v0.2.0
[0.1.1]: https://github.com/roland-yegon/vellum-cli/releases/tag/v0.1.1
[0.1.0]: https://github.com/roland-yegon/vellum-cli/releases/tag/v0.1.0
