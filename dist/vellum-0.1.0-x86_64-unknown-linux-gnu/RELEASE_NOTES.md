# Vellum 0.1.0 — release notes

**Date:** 2026-11-28  
**Target:** Linux x86_64, stable Rust 1.85+ (build), GPL-2.0-only

Vellum 0.1.0 is the first release of the modal terminal editor. It focuses on
a dependable editing core, safe file handling and a polished terminal UI.

## Highlights

- Modal Normal/Insert/Visual editing with counts, operators and dot repeat.
- Correct UTF-8/grapheme movement and Unicode-aware display columns.
- Reliable grouped undo/redo with a configurable history limit.
- Literal search with wrapping, all-match highlighting and `:s`/`:%s`.
- Atomic saves that preserve permissions, symlinks and line endings.
- Lightweight highlighting for C, Rust, Python, JavaScript, Shell, JSON, TOML
  and Markdown.
- XDG configuration, built-in themes and remappable named actions.
- Terminal restoration on exit, panic and termination signals; bracketed
  paste and OSC 52 clipboard writes.
- Linux packages and CI/release automation.

## Artifacts

| File | Purpose |
| --- | --- |
| `vellum-0.1.0-x86_64-unknown-linux-gnu.tar.gz` | Stripped release binary, README, CHANGELOG, LICENSE, man page and example config |
| `vellum-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256` | SHA-256 checksum |

Verify the archive before installing:

```sh
sha256sum -c vellum-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256
```

## Upgrading

There is no previous release. Configuration files are new in 0.1.0.

## Known limitations

Literal search only (no regular expressions), one buffer/window, no plugins,
no mouse support, and no Windows or macOS builds.

## Validation

`cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`
and `cargo test` all pass on stable Rust with no ignored tests.
