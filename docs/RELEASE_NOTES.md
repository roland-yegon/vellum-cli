# Vellum 0.2.2 — release notes

**Date:** 2026-11-29
**Target:** Linux x86_64, stable Rust 1.85+ (build), GPL-2.0-only

Vellum 0.2.2 fixes the editing and rendering regressions found after 0.2.1 and
corrects the Arch Linux package metadata. The editor architecture, `Vec<Line>`
buffer, configuration format and document format are unchanged; existing
configuration files and documents need no migration.

## Fixed

### Typed pairs and indentation

- `Enter` between an empty `{}`, `()` or `[]` now places the closer on its own
  line at the opener's indentation and leaves the cursor on the blank inner
  line. Nested pairs keep their surrounding structure, text outside the pair is
  unchanged, and one `Enter` is one undo step. With `auto_indent = false` the
  pair is still split but no indentation is added.
- Quotes now open pairs at word boundaries: before existing text, after a
  completed word, after whitespace and before punctuation. They are still not
  paired between two word characters, so apostrophes in contractions such as
  `don't` stay literal. This is a boundary rule, not a language parser. Closing
  quotes still step over existing quotes and `Backspace` still deletes an empty
  quote pair.
- `auto_close_pairs = false` continues to disable pair insertion, closer
  skipping, empty-pair deletion and Enter-in-pair expansion; paste and visual
  selections are never wrapped.

### Cursor rendering

- The reverse-video cursor overlay now preserves the whole Unicode grapheme
  cluster, including decomposed accents and combining marks. Wide glyphs remain
  two cells, only one cell of an expanded tab is highlighted, and empty lines,
  EOL and horizontal scrolling remain correct.
- Terminal cleanup shows the real cursor again without requesting a different
  cursor style, resets colors and attributes, leaves the alternate screen and
  disables bracketed paste and raw mode. A partially failed initialization is
  rolled back before returning.

### Packaging

- The release tag, Cargo version, archive name, download URL and Arch package
  metadata agree. The PKGBUILD pins the SHA-256 of the archive actually
  published for this release, not of a local rebuild.

## Configuration

`editing.auto_close_pairs` and `editing.auto_indent` both default to `true`.
Set either to `false` to restore the corresponding pre-0.2.1 behavior; no other
configuration changes are needed. See `docs/config.example.toml` and the README
for the full description and intentional limitations.

## Artifacts

| File | Purpose |
| --- | --- |
| `vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz` | Stripped release binary, README, CHANGELOG, LICENSE, release notes, man page and example config |
| `vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz.sha256` | SHA-256 checksum |

Verify the archive from the directory containing both files:

```sh
sha256sum -c vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz.sha256
```

Available at <https://github.com/roland-yegon/vellum-cli/releases/tag/v0.2.2>.

## Upgrading

Replace the installed `vellum` binary with the one from this archive, or use
`make install` / `make user-install`. Existing configuration files and documents
remain compatible. Arch users should upgrade the `vellum` package to `0.2.2-1`
so the package checksum matches the published archive.

## Known limitations

Literal search only (no regular expressions), one buffer/window, no plugins,
splits, tabs or mouse support, and no Windows or macOS builds. Quote pairing is
based on word boundaries, not on programming-language syntax.

## Validation

The following pass on stable Rust: `cargo fmt --check`,
`cargo check --all-targets --all-features`, `cargo test` (114 unit, 2 binary and
38 integration tests; 0 failed), `cargo clippy --all-targets --all-features --
-D warnings`, `cargo build --release`, `make test`, `make dist` and
`sha256sum -c dist/*.sha256`. Staged install/uninstall checks also pass, and
the Arch package is verified with `makepkg`.
