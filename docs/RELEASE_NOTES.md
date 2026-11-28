# Vellum 0.1.1 — release notes

**Date:** 2026-11-28  
**Target:** Linux x86_64, stable Rust 1.85+ (build), GPL-2.0-only

Vellum 0.1.1 is a maintenance release for the initial 0.1.0 editor. It fixes
three editing and prompt issues found immediately after the first release and
does not change the configuration format or file format.

## Fixed

- `cw` now changes only through the end of the word, preserving the following
  space as expected by Vim users.
- Command and search prompt history is retained and browsable with Up/Down.
- The unsupported substitution `c` (confirm) flag is rejected instead of being
  silently ignored.

## Changed

- Generated release archives are no longer committed to the repository.
  `make dist` creates them locally and CI publishes them for each release.

## Artifacts

| File | Purpose |
| --- | --- |
| `vellum-0.1.1-x86_64-unknown-linux-gnu.tar.gz` | Stripped release binary, README, CHANGELOG, LICENSE, man page and example config |
| `vellum-0.1.1-x86_64-unknown-linux-gnu.tar.gz.sha256` | SHA-256 checksum |

Verify the archive before installing:

```sh
sha256sum -c vellum-0.1.1-x86_64-unknown-linux-gnu.tar.gz.sha256
```

Available at <https://github.com/roland-yegon/vellum-cli/releases/tag/v0.1.1>.

## Upgrading

Replace the installed `vellum` binary with the one from this archive. Existing
configuration files and documents are compatible with 0.1.1; no migration is
required. See [CHANGELOG.md](../CHANGELOG.md) for the full history, including
the 0.1.0 feature set.

## Known limitations

Literal search only (no regular expressions), one buffer/window, no plugins,
no mouse support, and no Windows or macOS builds.

## Validation

`cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`
and `cargo test` all pass on stable Rust with no ignored tests.
