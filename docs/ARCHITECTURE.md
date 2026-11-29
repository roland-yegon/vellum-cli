# Vellum architecture

This document describes the editor as implemented in v0.2.2. It replaces the
original greenfield implementation plan, whose stages are all complete.

## Scope and constraints

Vellum targets Linux x86_64 only. The design favours a small dependency tree,
fast startup, predictable memory use and terminal-independent tests over a
full-featured editor framework. There are no plugins, splits, tabs, mouse
support or regular-expression search.

The binary in `src/main.rs` is a thin shell over the `vellum` library in
`src/lib.rs`. Keeping editor state out of the binary makes complete workflows
testable without a TTY.

## Module map

| Module | Responsibility |
| --- | --- |
| `app` | State machine: modes, prompts, commands, search state, messages, viewport, file actions, help overlay |
| `editor` | `Buffer`, `Cursor`, `Selection`, `History` and Unicode text helpers |
| `input` | Key-to-`Action` mapping, remappable keys, command-line parsing |
| `file` | UTF-8 loading, atomic saving, backups, symlink resolution |
| `search` | Literal match discovery and replacement changes |
| `syntax` | Rule-driven tokenisation and per-line lexer-state cache |
| `ui` | Viewport, status line and transient messages |
| `terminal` | Raw mode, alternate screen, events, rendering, signals, OSC 52 clipboard |
| `config` | TOML configuration, validation and built-in themes |

## Data flow

1. `main` parses CLI arguments, loads configuration and reads the target file
   (or creates an empty buffer at that path).
2. A panic hook and signal handlers are installed, then `Terminal::new` enables
   raw mode, enters the alternate screen and enables bracketed paste.
3. The event loop polls for keys, pastes, resizes and shutdown signals. Keys are
   converted to `Action`s by `input::map_key` and applied to `App`.
4. `Renderer::draw` queries `App` for the current view and writes ANSI output.
   Resizes are handled implicitly because every frame reads
   `crossterm::terminal::size`.
5. `Terminal::drop` or the panic hook restores the terminal. Signals set a flag
   that the loop observes within its poll interval, so cleanup is cooperative.

The renderer never mutates document state; it only asks `App` to recompute the
viewport and to tokenise visible lines.

## Buffer and text model

`Buffer` owns `Vec<Line>`. Each `Line` stores its text and a `LineEnding`
(`Lf`, `CrLf` or `None`). A trailing newline is represented by a final empty
line, which allows LF, CRLF and mixed-ending files to round-trip exactly.

Cursor columns are **byte offsets**, always snapped to Unicode grapheme-cluster
boundaries by `editor::text`. A separate display-column calculation uses
`unicode-width`, so CJK characters and emoji occupy two cells and combining
marks occupy none. Vertical motions remember a display goal column rather than
reusing the byte offset of the previous line.

`default_ending` is inferred from the first ending found in a loaded file. New
files take it from `editing.default_line_ending`. `None` means inserted line
breaks use LF internally but no trailing newline is written; this avoids
collapsing distinct lines when the buffer is saved and reopened.

## Editing and history

`Editor` owns the buffer, cursor, optional selection and bounded undo history.
A `Transaction` stores reversible line-slice `Change`s plus cursor positions.
Insert-mode typing, Insert-mode bracketed paste and multi-change operations
are grouped so undo behaves as one user-visible step. Prompt pastes edit only
the prompt string, Normal-mode pastes use the `p` path, and Visual-mode pastes
replace the selection through the same transaction mechanism. Undo/redo splice
stored line slices back and clamp the cursor to the restored buffer.

`editor::rules` holds the typed-pair and indentation policy: it decides when a
character opens or skips a pair (quotes only at word boundaries, never between
two word characters), when an empty pair should be deleted, how an empty bracket
pair expands onto three lines on Enter, how much to dedent, and which
indentation unit matches existing text. `App` applies those decisions inside the
same transactions as ordinary typing, so auto-pairs, indentation and Enter in a
pair remain one undoable change. Paste and selections bypass pair wrapping.

`App::execute` records mutating actions for dot repeat. Replay uses the current
cursor position, which is why cursor-relative motions are re-evaluated; it also
invalidates edit highlighting and resets the `n`/`N` search continuation. Counts
saturate on overflow and line-wise motions/operators clamp to the document end.

## Input and commands

`Mode` is Normal, Insert, Visual(character/line), or Prompt. `Pending` tracks
counts, operators, replacement and `g`-prefixed sequences. Key bindings can be
overridden by named actions in the config file; unknown actions and key names
are ignored with a warning.

Prompts handle `:`, `/`, `?` and Save As, with Up/Down history browsing and
grapheme-aware insertion, deletion and cursor motion. The command parser accepts
`:q`, `:q!`, `:w`, `:w PATH`, `:wq`, `:x`, `:e PATH`,
`:noh`, `:copy`, substitution forms and `:help`. `:help` opens a compact modal
overlay; any key closes it.

## Search and substitution

Search is literal, not regex-based. Matches are reported as byte-offset `Pos`
ranges on grapheme boundaries so highlighting can slice safely. Overlapping
matches are retained for search (`:s` skips them while replacing). ASCII-only
case folding keeps byte offsets stable for non-ASCII text. Wrap is
configurable. Substitution generates line `Change`s through the normal editor
transaction path, so it is undoable and preserves line endings.

## File I/O

`file::save` resolves symlinks to their target, verifies the parent directory,
optionally writes `target~` backups and then saves atomically:

1. Create a uniquely named temp file in the destination directory.
2. Keep every temp file at `0o600` while it is incomplete, including saves to
   new paths.
3. Write and flush the complete contents.
4. Apply the final permissions with `set_permissions` only after the write.
   Existing targets reuse their exact mode (including special bits); new
   targets use `0o666` filtered by the process umask. `OpenOptions::mode` alone
   would be masked by the umask, and writing after a chmod can clear special
   bits or expose partial contents.
5. `fsync` the temp file, then `rename` it over the target.
6. Best-effort `fsync` the parent directory for rename durability.

Backups use the same temp-and-rename path, preserve exact filename bytes, and
replace existing backup names instead of following symlinks or truncating hard
links.

Any failure removes only the temp file and leaves the original intact.
`atomic_save = false` writes directly to the target; existing permissions are
unchanged by truncation and new files remain umask-derived.

## Rendering and UI

The renderer clears from the top, draws visible lines, a status line and one
message row. Line numbers are optional. Syntax highlighting is limited to
visible lines and memoises lexer state at line boundaries; edits invalidate
cached state from the changed line onward. Status, message and prompt text is
rendered through the same control-character escaping as document text and is
truncated by terminal cells, not scalar values.

`Viewport::ensure_visible` scrolls vertically and horizontally to keep the
cursor's whole grapheme cluster in view. Cursor columns, tab expansion and
horizontal scrolling share one tab-aware display-width calculation. The prompt
is drawn from screen column 0 and scrolls horizontally when it is longer than
the row; its cursor column is `prefix display width + visible prompt display
column`, clamped to the last column. The document gutter is deliberately not
part of that calculation. A reverse-video block is printed directly over the
whole grapheme cluster occupying that cell (or a blank cell at EOL), so the
cursor is independent of terminal colors and cursor-shape support and never
splits combining marks from their base character. Wide glyphs stay two cells
and only the current cell of an expanded tab is highlighted; the real cursor
stays hidden while editing.

Messages are transient and single-line. The help overlay replaces the editing
area and shows a short command reference plus a close hint.

## Terminal lifecycle

`crossterm` supplies raw mode, key/paste/resize events, bracketed paste and
styling. All dynamic text—including document lines, paths, prompts and
messages—is rendered through `text::display_text`, which expands tabs and turns
control characters into visible `^X` forms to prevent escape-sequence
injection. Bare carriage returns are escaped too. OSC 52 clipboard writes are
best-effort; the internal yank register always works. Cleanup restores normal
text attributes and shows the cursor again, but deliberately leaves its style
untouched instead of requesting a default shape. Partial initialization is
rolled back before raw mode is disabled. This also runs on panic. `SIGINT`, `SIGTERM` and
`SIGHUP` set a flag checked by the poll loop rather than performing cleanup in
the signal handler.

## Configuration and themes

Configuration is TOML from an absolute `$XDG_CONFIG_HOME/vellum/config.toml` or
absolute `$HOME/.config/vellum/config.toml`; relative environment values are
ignored. A genuinely missing file uses defaults, while
filesystem, parse and validation errors are reported to the user. Validation
rejects invalid tab widths, history limits, themes, line endings and empty key
bindings. Themes are built-in (`dark`, `light`, `ansi`); unknown themes fall
back to `dark`. `VELLUM_DEBUG=1` enables diagnostic stderr logging.

## Tests

- Unit tests cover buffer parsing/editing, grapheme and display-width helpers,
  cursor motions, history, selections, search, syntax states, config, commands,
  file I/O and renderer calculations.
- `tests/app.rs` drives the complete state machine headlessly, including
  workflows for undo/redo, search, substitution, prompts, saves, help and
  Unicode vertical operators.
- Umask-sensitive file tests serialise access to the process-wide umask and
  restore it with a drop guard.
- No test requires a real interactive terminal.

## Performance and trade-offs

The line-oriented `Vec<Line>` buffer keeps common line edits simple and makes
undo cheap: only affected line slices are cloned. Editing inside a very large
single line is O(line length); a rope, piece table or gap buffer would improve
that case at the cost of much greater complexity. There is no evidence that
this is the common workload for this editor, so the current representation is
intentional.

Rendering is bounded by the visible region. Syntax highlighting rescans only
visible lines plus any invalidated state, and search highlighting is per
visible line. Saving writes the full document once, as expected for an atomic
rename-based writer.

Potential future work, only if measured demand justifies it: whole-file line
index improvements for very large documents, paged help, multiple buffers and
a more capable configuration validation layer.
