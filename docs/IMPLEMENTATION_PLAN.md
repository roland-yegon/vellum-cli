# Vellum: technical assessment and implementation roadmap

## 1. Repository assessment (Stage 1)

The repository at `main` contains a single commit (`3d29298 Initial commit`) with:

| Path | State | Purpose |
| --- | --- | --- |
| `LICENSE` | tracked | GNU GPL v2, verbatim FSF text |
| `README.md` | tracked | Two-line project description |
| `Cargo.toml` | untracked | Cargo package `vellum-cli`, edition 2024, no dependencies |
| `src/main.rs` | untracked | `println!("Hello, world!")` |

There is **no C implementation** in the worktree or anywhere in Git history (only one commit,
one branch, no other refs). The brief's statement that an earlier C implementation is present
therefore does not match this checkout. Nothing can be preserved or translated from it. Keybindings
follow Vim conventions and the README's stated intent (fast, minimal, terminal-first) instead.

Consequences:

* Keep the existing GPL-2 `LICENSE` unchanged; keep Roland Yegon as copyright holder.
* Replace the placeholder binary with a real editor; expose it as `/usr/local/bin/vellum`.
* Treat all decisions as greenfield, but preserve the project identity already in the README.

## 2. Architecture decisions and trade-offs

1. **Line-oriented buffer.** `Vec<Line>` where each line owns its text and its line ending
   (`None`/`LF`/`CRLF`, mixed endings allowed). A trailing newline is represented by a final empty
   line, matching Vim's display. Edits copy only the affected line(s), never the whole document.
   *Trade-off:* editing inside a multi-megabyte single line costs O(line length); a rope/gap buffer
   would fix that but adds substantial complexity and bug surface. This is the maintainable choice
   for v0.1.0.
2. **Grapheme-safe cursor.** Cursor columns are byte offsets snapped to Unicode grapheme-cluster
   boundaries (`unicode-segmentation`). Display columns use `unicode-width` so CJK/emoji occupy two
   cells and combining marks zero. Invalid UTF-8 boundaries cannot be produced.
3. **Terminal-independent core.** `App` consumes `Action` values and owns editor state, messages,
   and mode. Rendering is a separate view. Integration tests drive `App` directly with no TTY.
4. **Reversible transactions.** Each change records the exact line slice before/after plus cursor
   positions. Undo/redo splice those slices back. Insert-mode typing is grouped into one
   transaction; history is bounded by configuration.
5. **Terminal safety.** `crossterm` provides raw mode, key events, bracketed paste, resize, and
   styling. An RAII guard restores the terminal on all normal/unwinding exits, a panic hook restores
   it on panics, and signal handlers turn SIGTERM/SIGHUP into a cooperative shutdown. All user text
   goes through styled print calls; control characters are sanitized before output.
6. **Syntax highlighting.** A small rule-driven highlighter over visible lines (keywords, strings,
   comments, numbers) with one language spec per supported language. `syntect` was evaluated:
   actively maintained and MIT-licensed, but its regex engines, syntax corpus, compile time and
   binary size conflict with the lightweight goal and are disproportionate for eight languages.
7. **Minimal dependencies.** `serde`+`toml` for config, `anyhow`/`thiserror` for errors, `log`
   facade with an in-app file sink (keeps the TUI clean), `signal-hook` for signals. CLI parsing is
   small enough to write by hand instead of pulling in `clap`. OSC 52 clipboard support uses a local
   base64 encoder rather than an external utility; it degrades gracefully.
8. **File safety.** Save to a temp file in the target directory, copy permissions, `fsync`, then
   atomic `rename`; optionally keep a backup. Symlinks are resolved to their target so saving does
   not replace the link. Any failure removes only the temp file and leaves the original intact.

## 3. Implementation roadmap

* **Stage 2 – Foundation:** Cargo metadata, CLI arguments, logging, config/theme, terminal guard,
  error model, application skeleton. Compile + test.
* **Stage 3 – Engine:** buffer, grapheme cursor, text utilities, selection, transactions/history.
  Unit tests for UTF-8, CRLF, empty/large documents, undo/redo.
* **Stage 4 – Modal editing:** normal/insert/visual/command/search/replace modes, unified action
  model, counts, word/line/document navigation, yank/paste, delete/change/repeat.
* **Stage 5 – Features:** search/replace/global substitution, safe file I/O, bracketed paste, OSC 52.
* **Stage 6 – Interface:** renderer, viewport/scrolling, line numbers, status line, messages,
  search highlighting, syntax highlighting, resizing.
* **Stage 7 – Reliability:** edge-case tests, integration workflows, fmt/clippy/test, audits of
  terminal and file paths.
* **Stage 8 – Distribution:** Makefile/install script, man page, PKGBUILD, GitHub Actions, release
  archive/checksums/notes, README/CHANGELOG/CONTRIBUTING, commit and push.

Each stage ends with `cargo build`, `cargo test` and a review before the next stage begins.
