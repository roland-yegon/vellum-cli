# Vellum 0.2.1 — release notes

**Date:** 2026-11-28
**Target:** Linux x86_64, stable Rust 1.85+ (build), GPL-2.0-only

Vellum 0.2.1 makes the cursor unambiguous, adds typed closing pairs and applies
one indentation policy across Insert mode. The editor architecture, `Vec<Line>`
buffer, configuration format and document format are unchanged; existing
configuration files and documents remain compatible.

## Added

- Typed `(`, `[`, `{`, `"` and `'` insert their matching character and leave the
  cursor between the pair. Typing an existing closer steps over it, and
  `Backspace` between an empty pair removes both characters. Quotes are not
  paired inside ordinary words; paste and active selections are never wrapped.
- Automatic indentation carries the current line's whitespace, adds one level
  after `{`, `(` or `[`, dedents before a closer on a blank indented line, and
  removes one level when `Backspace` is used in leading whitespace. Generated
  indentation follows the existing tab/space style and uses `tab_width` for
  spaces.
- `editing.auto_close_pairs` enables or disables pair insertion.

## Changed

- `editing.auto_indent` now defaults to `true`; set it to `false` to keep the
  previous newline behavior.
- The logical cursor is drawn as a reverse-video block over the glyph at its
  position, or a blank cell at EOL. It is visible on empty lines, at EOL, on
  tabs, on wide glyphs and while horizontally scrolled, independently of color
  themes and terminal cursor-shape support. The real cursor stays hidden while
  editing.

## Fixed

- Terminal cleanup restores normal attributes, cursor visibility and the
  user's default cursor shape on normal exit, signals and panics.
- Cursor placement, tab expansion, viewport scrolling and prompt scrolling share
  the same display-width calculation, including wide grapheme clusters.

## Artifacts

| File | Purpose |
| --- | --- |
| `vellum-0.2.1-x86_64-unknown-linux-gnu.tar.gz` | Stripped release binary, README, CHANGELOG, LICENSE, release notes, man page and example config |
| `vellum-0.2.1-x86_64-unknown-linux-gnu.tar.gz.sha256` | SHA-256 checksum |

Verify the archive from the directory containing both files:

```sh
sha256sum -c vellum-0.2.1-x86_64-unknown-linux-gnu.tar.gz.sha256
```

Available at <https://github.com/roland-yegon/vellum-cli/releases/tag/v0.2.1>.

## Upgrading

Replace the installed `vellum` binary with the one from this archive. The README
installs it to `/usr/local/bin/vellum`; `make user-install` installs it to
`~/.local/bin/vellum`. Existing configuration files need no migration, but
users who want the old newline behavior should set `auto_indent = false`. See
[CHANGELOG.md](https://github.com/roland-yegon/vellum-cli/blob/main/CHANGELOG.md)
for the full history.

## Known limitations

Literal search only (no regular expressions), one buffer/window, no plugins,
splits, tabs or mouse support, and no Windows or macOS builds.

## Validation

The following pass on stable Rust: `cargo fmt --check`,
`cargo check --all-targets --all-features`, `cargo test` (110 unit, 2 binary and
30 integration tests; 0 failed), `cargo clippy --all-targets --all-features --
-D warnings`, `cargo build --release`, `make test`, `make dist` and
`sha256sum -c dist/*.sha256`. Staged install/uninstall checks also pass.
