# Vellum

Vellum is a lightweight, modal terminal text editor written in Rust. It is
designed for Linux x86_64 systems, from old laptops to modern workstations:
small dependency tree, fast startup, no runtime framework, and no background
services.

It supports UTF-8 text, grapheme-correct cursor movement, Unicode display
widths, auto-closing pairs, automatic indentation, LF/CRLF files, undo/redo,
search and substitution, visual selections, sensible syntax highlighting for
common languages, and atomic file saving.

## Contents

- [Installation](#installation)
- [Usage](#usage)
- [Editing model](#editing-model)
- [Keymap](#keymap)
- [Ex commands](#ex-commands)
- [Configuration](#configuration)
- [Building from source](#building-from-source)
- [Packaging](#packaging)
- [Scope and limitations](#scope-and-limitations)
- [License](#license)

## Installation

### From a release archive (Linux x86_64)

Each GitHub release provides `vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz`
and its `SHA-256` checksum. Verify and install it with:

```sh
sha256sum -c vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz
sudo install -m 755 vellum-0.2.2-x86_64-unknown-linux-gnu/vellum /usr/local/bin/vellum
```

### User-local install

From a checkout, install into `~/.local/bin` (override with `PREFIX`):

```sh
make user-install
```

### System-wide install

```sh
make build-release
sudo make install PREFIX=/usr/local
```

`make uninstall PREFIX=/usr/local` removes the installed binary, man page and
license file. `DESTDIR` is honoured for staged package builds.

### Arch Linux

A `PKGBUILD` is provided in `packaging/PKGBUILD`:

```sh
cd packaging
makepkg -si
```

## Usage

```sh
vellum [OPTIONS] [FILE]
```

| Option | Meaning |
| --- | --- |
| `FILE` | File to open. A non-existent path starts a new buffer at that path. |
| `--config PATH` | Use a specific configuration file instead of the XDG default. |
| `-h`, `--help` | Show help. |
| `-V`, `--version` | Show version. |

Examples:

```sh
vellum                       # empty, unnamed buffer
vellum notes.md              # open an existing file or create a new one
vellum --config ./v.toml src/main.rs
```

File paths are kept as operating-system strings, so Linux filenames containing
non-UTF-8 bytes open and save without being rewritten.

Vellum uses the alternate screen and restores the terminal on normal exit,
signals (`SIGINT`, `SIGTERM`, `SIGHUP`) and panics. It shows the real cursor
again without changing the style you configured.
Bracketed paste is
mode-aware: it edits the active prompt in Prompt mode, inserts one undoable
change in Insert mode, follows `p` semantics in Normal mode, and replaces the
selection in Visual mode. Clipboard writes use OSC 52 when the terminal
supports it; the internal yank register always works.

## Editing model

Modes:

- **Normal** — navigation, operators, undo/redo, prompts.
- **Insert** — type text; `Esc` returns to Normal.
- **Visual** — characterwise (`v`) or linewise (`V`) selection.
- **Prompt** — command line (`:`), search (`/`, `?`) or Save As.
- **Help** — compact in-app reference (`:help`); any key returns to the editor.

Counts work before motions and operators: `10j`, `3w`, `2dd`. Operators may be
combined with motions: `dw`, `y$`, `c2w`. Dot repeat (`.`) replays the last text
change at the current cursor position.

A trailing newline is represented by a final empty line, so files can be
round-tripped exactly. Mixed line endings are preserved per line; new files
use the configured default (`lf` by default).

## Keymap

### Normal mode

| Keys | Action |
| --- | --- |
| `h` `j` `k` `l` | Move left/down/up/right |
| `w` `b` `e` | Next word / previous word / end of word |
| `0` `^` `$` | Line start / first non-blank / line end |
| `gg`, `G` | Document start / document end |
| `Ctrl-d`, `Ctrl-f` | Page down |
| `Ctrl-u`, `Ctrl-b` | Page up |
| `i` `I` `a` `A` | Insert before cursor / line start / after cursor / line end |
| `o` `O` | Open a new line below / above |
| `v` `V` | Characterwise / linewise visual mode |
| `d<motion>`, `dd`, `c<motion>`, `cc`, `y<motion>`, `yy` | Delete / change / yank |
| `x`, `X`, `D`, `C`, `s` | Delete char, delete previous char, delete/change to end of line, substitute char |
| `r<char>` | Replace one character |
| `p`, `P` | Paste after / before |
| `u`, `Ctrl-r` | Undo / redo |
| `.` | Repeat last change |
| `/`, `?` | Search forward / backward |
| `n`, `N` | Next / previous match (wraps) |
| `:` | Command prompt |
| `Ctrl-s` | Save (`:w`) |
| `Ctrl-h` | Clear search highlighting |
| `Esc` | Cancel pending command / clear message |

Arrow keys, Home/End, Page Up/Down work in every mode.

### Insert and Visual modes

| Mode | Keys | Action |
| --- | --- | --- |
| Insert | `Esc`, `Ctrl-c` | Leave Insert mode |
| Insert | `Enter`, `Backspace`, `Delete`, `Tab` | Newline, delete backwards, delete forwards, tab |
| Insert | `(`, `[`, `{`, `"`, `'` | Auto-close a pair and leave the cursor inside |
| Visual | motions | Extend the selection |
| Visual | `d`, `x` | Delete selection |
| Visual | `c`, `s` | Change selection |
| Visual | `y` | Yank selection |
| Visual | `r<char>` | Replace every character in the selection |

#### Pairs and indentation

Typing `(`, `[`, `{`, `"` or `'` inserts the matching character and leaves the
cursor between the pair. Typing an existing closer steps over it instead of
duplicating it, and `Backspace` between an empty pair removes both characters.
Pasted text and active selections are never wrapped. A quote at a word boundary
(the start of a word, after a word, after whitespace or before punctuation)
opens a pair, including before existing text. Quotes are deliberately **not**
paired between two word characters, so contractions such as `don't` stay intact.
This is a boundary rule, not a language parser: it does not inspect string or
comment syntax.

When `auto_indent` is enabled, `Enter` carries the current line's indentation
and adds one level after `{`, `(` or `[`. Pressing `Enter` between empty `{}`,
`()` or `[]` puts the closer on its own line at the opener's indentation and
leaves the cursor on the blank inner line; nested pairs keep their surrounding
structure. With `auto_indent` disabled the split still happens but no
indentation is inserted. A closing bracket on an otherwise blank indented line
removes one level before insertion, and `Backspace` in leading whitespace
removes one level. Generated indentation follows the existing tabs-or-spaces
style; new indentation uses tabs unless `expand_tabs` is true, in which case it
uses spaces of width `tab_width`.

The editor draws a reverse-video block at the logical cursor position, including
empty lines, end of line, tabs and horizontally scrolled text. The overlay
preserves whole Unicode grapheme clusters, so decomposed accents and combining
marks are not split from their base character; wide glyphs stay two cells and
only one cell of an expanded tab is highlighted. The real terminal cursor is
hidden while editing and shown again on cleanup without changing its style.

### Prompt mode

| Keys | Action |
| --- | --- |
| `Enter` | Accept |
| `Esc`, `Ctrl-c` | Cancel |
| `Left`, `Right` | Move within the prompt |
| `Up`, `Down` | Browse prompt history |

## Ex commands

| Command | Effect |
| --- | --- |
| `:help`, `:h` | Show the in-app quick reference (any key closes it) |
| `:q` | Quit (fails if there are unsaved changes) |
| `:q!` | Quit, discarding changes |
| `:w` | Save to the current path |
| `:w PATH` | Save as `PATH` |
| `:wq`, `:x` | Save and quit |
| `:e PATH` | Open another file (only when the current buffer is saved) |
| `:s/old/new/[g]` | Substitute on the current line (`g` = all matches on the line) |
| `:%s/old/new/[g]` | Substitute on every line |
| `:noh`, `:nohlsearch` | Clear search highlighting |
| `:copy`, `:yankclip` | Send the yank register to the terminal clipboard |

Search and substitution are literal-string operations, not regular
expressions. Any non-alphanumeric byte can be used as the substitution
delimiter (for example `:s#old#new#g`). With `ignore_case = true`, matching
folds ASCII letters; non-ASCII offsets remain byte-exact and on character
boundaries.

## Configuration

The configuration file is read from `$XDG_CONFIG_HOME/vellum/config.toml`, or
`~/.config/vellum/config.toml` when `XDG_CONFIG_HOME` is unset. A missing file
is fine: built-in defaults are used. A complete example is in
[docs/config.example.toml](docs/config.example.toml).

```toml
tab_width = 4
line_numbers = true
syntax_highlighting = true
theme = "dark"          # dark, light or ansi
history_limit = 1000

[search]
ignore_case = false
wrap = true
highlight = true

[editing]
expand_tabs = false
auto_indent = true
auto_close_pairs = true
default_line_ending = "lf"   # lf, crlf or none

[file]
atomic_save = true
backup_on_save = false

[keymap]
save = "<C-s>"
quit = "<C-q>"
```

`auto_close_pairs = false` disables pair insertion, closer skipping, empty-pair
deletion and Enter-in-pair expansion; typed characters are then inserted
literally. `auto_indent = false` disables carried and generated indentation
(Enter in an empty pair still moves the closer to its own line). Both flags
default to `true` and existing config files need no changes.

Named actions that can be remapped: `save`, `save_as`, `quit`, `force_quit`,
`write_quit`, `undo`, `redo`, `search`, `search_backward`, `search_next`,
`search_previous`, `command`, `copy_clipboard`, `clear_search`. Keys use Vim
notation: `g`, `<Esc>`, `<CR>`, `<Tab>`, `<C-s>`, `<S-Tab>`, `<F1>`. Unknown
actions and invalid key names are ignored with a warning.

Set `VELLUM_DEBUG=1` to emit diagnostic messages on stderr.

## Building from source

Requirements: stable Rust 1.85 or newer and a C toolchain only if your Rust
distribution needs one.

```sh
cargo build --release
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
make build-release          # release binary in target/release/vellum
make test                   # all checks above
```

The executable is `target/release/vellum`.

## Packaging

- `Makefile` — build, test, install, uninstall, release archive and checksum.
- `scripts/install.sh` — user-local installer; defaults to `~/.local/bin`.
- `packaging/PKGBUILD` — Arch Linux package.
- `.github/workflows/ci.yml` — formatting, clippy, tests and release build.
- `.github/workflows/release.yml` — release archive and SHA-256 checksum.

`make dist` writes deterministic
`dist/vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz` and
`dist/vellum-0.2.2-x86_64-unknown-linux-gnu.tar.gz.sha256`. The installer verifies
the published checksum, and the Arch package pins the checksum of the actual
published archive rather than a local rebuild.

## Scope and limitations

Vellum 0.2.2 targets Linux x86_64 only; Windows and macOS are out of scope.
It is a single-window, single-buffer editor without plugins, regex search,
splits, tabs, or mouse support. Syntax highlighting is intentionally
lightweight: it uses rule-based tokenisation for C, Rust, Python, JavaScript,
Shell, JSON, TOML and Markdown, not a full language parser. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for design notes.

## License

GPL-2.0-only. See [LICENSE](LICENSE), [CHANGELOG.md](CHANGELOG.md) and
[CONTRIBUTING.md](CONTRIBUTING.md).
