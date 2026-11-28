# Contributing to Vellum

Thanks for helping improve Vellum. This project targets stable Rust and
Linux x86_64. Keep changes small, focused and covered by tests.

## Development setup

```sh
git clone https://github.com/roland-yegon/vellum-cli.git
cd vellum-cli
cargo build
cargo test
```

Before opening a pull request, run the full validation suite:

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
make test       # runs the three commands above
```

All warnings are treated as errors. Do not add `#[allow(...)]` attributes to
silence a warning unless there is a clear rationale in a comment.

## Code organisation

- `src/editor/` — terminal-independent buffer, cursor, selection and history.
- `src/input/` — action model, key mapping and command-line parsing.
- `src/search/`, `src/syntax/` — pure logic over buffer text.
- `src/app.rs` — state machine tying the above together; no terminal I/O.
- `src/terminal/`, `src/ui/` — rendering and terminal lifecycle only.
- `tests/app.rs` — headless end-to-end workflows.

Keep the editor core independent of the terminal so workflows remain testable
without a TTY. New features should arrive with unit tests and, for user-facing
workflows, an integration test in `tests/app.rs`.

## Rust style

- Use `rustfmt` output verbatim; do not hand-format around it.
- Prefer `Result` and `thiserror` for recoverable errors; reserve `expect` for
  invariants that cannot fail (and document them).
- Use safe Rust only; no `unsafe` blocks.
- Avoid new dependencies unless they replace substantial handwritten logic.
  Justify each new dependency in the pull request.

## Commit and pull request guidelines

- Write imperative commit subjects, for example `Add binary search for modes`.
- Explain *why* in the pull request body, not just *what*.
- Include the output of the validation suite.
- Update `README.md`, `CHANGELOG.md` and the man page when behaviour changes.

## Reporting bugs

Open an issue with the Vellum version (`vellum --version`), Linux distribution,
terminal emulator, minimal reproduction steps, and the expected versus actual
behaviour. If the failure is terminal-related, include `$TERM` and whether it
happens outside the alternate screen. Set `VELLUM_DEBUG=1` and attach any
diagnostic output.

## License

By contributing you agree that your work is licensed under GPL-2.0-only, the
same license as the project.
