# Vellum 0.2.0 — release notes

**Date:** 2026-11-28  
**Target:** Linux x86_64, stable Rust 1.85+ (build), GPL-2.0-only

Vellum 0.2.0 adds a built-in help overlay and hardens saving, pasting,
terminal rendering and configuration handling. The editor architecture,
`Vec<Line>` buffer, configuration format and document format are unchanged;
existing configuration files and documents remain compatible.

## Added

- Built-in `:help` / `:h` modal quick-reference overlay and a discoverable
  first-run hint.
- Current architecture documentation in `docs/ARCHITECTURE.md`.

## Changed

- Release archives are deterministic, so the published SHA-256 checksum and the
  Arch package pin stay identical across CI rebuilds.

## Fixed

### File handling and paths

- Atomic saves write and flush the complete private temporary file before
  applying permissions, preserve special bits, and remove temporary files after
  failed writes or renames.
- Existing permissions survive restrictive umasks; new files still respect the
  umask.
- Backups preserve exact non-UTF-8 filename bytes, are written privately, and
  never follow or truncate an existing `name~` symlink or hard link.
- Symlink targets are written instead of being replaced by a regular file.
- Command-line and Save As paths retain their original non-UTF-8 bytes.
- Configuration loading distinguishes missing files from filesystem, parse and
  validation errors, and reports unreadable configs instead of silently
  ignoring them.
- Relative `XDG_CONFIG_HOME` and `HOME` values are ignored.

### Editing and input

- Bracketed paste is mode-aware: prompts receive text without editing the
  document, Normal mode follows `p` semantics, Visual mode replaces the
  selection, and Insert-mode pastes remain one undoable change.
- Prompt cursor placement no longer includes the document gutter and clamps at
  width boundaries.
- Vertical delete/change/yank operators follow display columns on lines with
  wide Unicode characters.
- `editing.default_line_ending` applies to new files while loaded files keep
  their detected endings.
- Dot repeat invalidates edit highlighting and clears the `n`/`N` search
  continuation after a repeated mutation.
- Prompt insertion, deletion and cursor motion treat grapheme clusters as
  single characters.
- Oversized counts saturate instead of overflowing, and line-wise motions and
  operators clamp to the document end.

### Terminal rendering

- Status lines, messages, prompts and filenames escape control characters, so
  dynamic text cannot inject terminal sequences; bare carriage returns render
  as `^M`.
- Long prompts scroll horizontally, dynamic rows are truncated by display
  cells, and cursor placement, tab expansion and viewport scrolling share one
  tab-aware display-width model. Wide grapheme clusters fit at the right edge
  of the viewport.

## Artifacts

| File | Purpose |
| --- | --- |
| `vellum-0.2.0-x86_64-unknown-linux-gnu.tar.gz` | Stripped release binary, README, CHANGELOG, LICENSE, release notes, man page and example config |
| `vellum-0.2.0-x86_64-unknown-linux-gnu.tar.gz.sha256` | SHA-256 checksum |

Verify the archive from the directory containing both files:

```sh
sha256sum -c vellum-0.2.0-x86_64-unknown-linux-gnu.tar.gz.sha256
```

Available at <https://github.com/roland-yegon/vellum-cli/releases/tag/v0.2.0>.

## Upgrading

Replace the installed `vellum` binary with the one from this archive. The README
installs it to `/usr/local/bin/vellum`; `make user-install` installs it to
`~/.local/bin/vellum`. No configuration or document migration is required. See
[CHANGELOG.md](https://github.com/roland-yegon/vellum-cli/blob/main/CHANGELOG.md)
for the full history.

## Known limitations

Literal search only (no regular expressions), one buffer/window, no plugins,
splits, tabs or mouse support, and no Windows or macOS builds.

## Validation

The following all pass on stable Rust: `cargo fmt --check`,
`cargo check --all-targets --all-features`, `cargo test` (100 unit, 2 binary and
22 integration tests; 0 failed), `cargo clippy --all-targets --all-features --
-D warnings`, `cargo build --release`, `make test`, `make dist`,
`sha256sum -c dist/*.sha256`, and staged install/uninstall checks.
