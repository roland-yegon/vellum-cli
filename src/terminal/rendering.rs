//! Terminal rendering. This is a view over `App`; it never edits state.

use std::{
    borrow::Cow,
    io::{self, Stdout, Write},
};

use crossterm::{
    cursor::{MoveTo, SetCursorStyle},
    queue,
    style::{Color, Print, ResetColor, SetBackgroundColor, SetForegroundColor},
    terminal::{Clear, ClearType},
};

use crate::{
    app::App,
    config::theme::{SyntaxPalette, Theme},
    editor::{LineEnding, Pos, text},
    input::Mode,
    search,
    syntax::TokenKind,
    ui::{Level, statusline},
};

/// Compact in-app reference shown by `:help`. Kept short so it fits an
/// editing area on small but usable terminals.
const HELP_LINES: &[&str] = &[
    "Vellum quick help",
    "  i insert   a/A append   o/O open line      Esc leave insert",
    "  h j k l move   w b e words   0 ^ $ line    gg G document",
    "  d<motion> delete   c<motion> change   y<motion> yank",
    "  dd / cc / yy current line                 p/P paste",
    "  u undo   Ctrl-r redo   . repeat last change",
    "  / ? search   n N next/previous match   :noh clear",
    "  :w save   :w PATH save as   :q quit   :q! force quit",
    "  :e PATH open   :s/old/new/[g] substitute   :copy clipboard",
    "  See README.md for the full keymap and configuration.",
];

pub struct Renderer {
    out: Stdout,
}

impl Renderer {
    pub fn new() -> Self {
        Self { out: io::stdout() }
    }

    pub fn draw(&mut self, app: &mut App) -> io::Result<()> {
        let (width_u16, height_u16) = crossterm::terminal::size()?;
        let width = width_u16 as usize;
        let height = height_u16 as usize;
        if width < 12 || height < 3 {
            let hint = "Vellum: terminal too small";
            queue!(
                self.out,
                MoveTo(0, 0),
                ResetColor,
                Clear(ClearType::All),
                Print(hint.chars().take(width).collect::<String>())
            )?;
            return self.out.flush();
        }

        let editing_rows = height - 2;
        let line_digits = (app.buffer().line_count() + app.viewport().top)
            .max(1)
            .checked_ilog10()
            .unwrap_or(0) as usize
            + 1;
        let gutter = if app.config().line_numbers {
            line_digits + 1
        } else {
            0
        };
        let text_cols = width.saturating_sub(gutter);
        app.update_viewport(editing_rows, text_cols);

        let theme = app.theme();
        let tab_width = app.config().tab_width;
        let ignore_case = app.config().search.ignore_case;
        let search_query = if app.search_highlighting() {
            Some(app.search_query().to_owned())
        } else {
            None
        };
        let (cursor_line, cursor_col) = {
            let cursor = app.editor().cursor();
            (cursor.pos.line, cursor.pos.col)
        };
        let cursor_display = {
            let line = app.buffer().line_text(cursor_line);
            text::display_col_at(line, cursor_col)
        };
        let top = app.viewport().top;
        let left = app.viewport().left;
        let mode = app.mode();
        let line_count = app.buffer().line_count();

        queue!(
            self.out,
            MoveTo(0, 0),
            ResetColor,
            Clear(ClearType::FromCursorDown)
        )?;

        if app.help_visible() {
            for (row, line) in HELP_LINES.iter().enumerate().take(editing_rows) {
                queue!(
                    self.out,
                    MoveTo(0, row as u16),
                    SetForegroundColor(theme.text),
                    Print(truncate(line, width)),
                    ResetColor
                )?;
            }
        } else {
            for row in 0..editing_rows {
                let line_index = top + row;
                if line_index >= line_count {
                    break;
                }
                let screen_row = row as u16;
                if line_numbers_enabled(app) {
                    queue!(
                        self.out,
                        MoveTo(0, screen_row),
                        SetForegroundColor(theme.line_number),
                        Print(format!("{:>width$} ", line_index + 1, width = line_digits)),
                        ResetColor
                    )?;
                }
                let tokens = if app.config().syntax_highlighting {
                    app.tokens_for_line(line_index)
                } else {
                    Vec::new()
                };
                let highlights = search_query.as_deref().map_or_else(Vec::new, |query| {
                    let line = app.buffer().line_text(line_index);
                    search::matches_in_line(line, query, ignore_case)
                });
                let line_text = app.buffer().line_text(line_index);
                self.draw_text(
                    line_text,
                    &tokens,
                    left,
                    text_cols,
                    &theme,
                    tab_width,
                    line_index == cursor_line,
                    &highlights,
                )?;
            }
        }

        let status = statusline::format(
            mode.label(),
            app.buffer()
                .path()
                .map_or_else(
                    || "[No Name]".to_owned(),
                    |p| p.to_string_lossy().into_owned(),
                )
                .as_str(),
            app.buffer().is_modified(),
            Pos::new(cursor_line, cursor_col),
            line_count,
            app.highlighter().language().name(),
            app.buffer()
                .line(cursor_line.min(line_count - 1))
                .map_or(LineEnding::None, |line| line.ending),
            width,
        );
        queue!(
            self.out,
            MoveTo(0, editing_rows as u16),
            SetForegroundColor(theme.status_fg),
            SetBackgroundColor(theme.status_bg),
            Print(&status),
            ResetColor
        )?;

        let mut cursor_target = None;
        if let (Some(prefix), Some((prompt_text, prompt_cursor))) =
            (app.prompt_prefix(), app.prompt())
        {
            queue!(
                self.out,
                MoveTo(0, (height - 1) as u16),
                SetForegroundColor(theme.text),
                Print(prefix),
                Print(prompt_text),
                ResetColor
            )?;
            let col = prompt_cursor_col(prefix, prompt_text, prompt_cursor, width, gutter);
            cursor_target = Some((col, (height - 1) as u16));
        } else {
            let message_row = (height - 1) as u16;
            if app.help_visible() {
                queue!(
                    self.out,
                    MoveTo(0, message_row),
                    SetForegroundColor(theme.info),
                    Print(truncate("Press any key to close help", width)),
                    ResetColor
                )?;
            } else {
                match app.messages().current() {
                    Some((level, message)) => {
                        let color = if level == Level::Error {
                            theme.error
                        } else {
                            theme.info
                        };
                        queue!(
                            self.out,
                            MoveTo(0, message_row),
                            SetForegroundColor(color),
                            Print(truncate(message, width)),
                            ResetColor
                        )?;
                    }
                    None => {
                        let hint = if app.buffer().is_empty_document() {
                            concat!(
                                "Vellum ",
                                env!("CARGO_PKG_VERSION"),
                                "  |  i: insert   :help: keys   :q: quit"
                            )
                        } else {
                            ""
                        };
                        queue!(
                            self.out,
                            MoveTo(0, message_row),
                            Print(truncate(hint, width)),
                            ResetColor
                        )?;
                    }
                }
            }
        }

        if cursor_target.is_none()
            && !app.help_visible()
            && cursor_line >= top
            && cursor_line < top + editing_rows
        {
            let screen_col = gutter + cursor_display.saturating_sub(left);
            if screen_col < width {
                cursor_target = Some((screen_col as u16, (cursor_line - top) as u16));
            }
        }
        let style = match mode {
            Mode::Insert | Mode::Prompt(_) => SetCursorStyle::BlinkingBar,
            _ => SetCursorStyle::SteadyBlock,
        };
        queue!(self.out, style)?;
        match cursor_target {
            Some((col, row)) => queue!(self.out, MoveTo(col, row))?,
            None => queue!(self.out, MoveTo(0, 0))?,
        }
        self.out.flush()
    }
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &mut self,
        text: &str,
        tokens: &[crate::syntax::Token],
        left: usize,
        max_cols: usize,
        theme: &Theme,
        tab_width: usize,
        current_line: bool,
        highlights: &[(usize, usize)],
    ) -> io::Result<()> {
        let offsets = text::grapheme_offsets(text);
        let mut col = 0;
        for pair in offsets.windows(2) {
            let (start, end) = (pair[0], pair[1]);
            let cluster = &text[start..end];
            let rendered: Cow<'_, str> = if cluster == "\t" {
                Cow::Owned(" ".repeat(tab_width - col % tab_width.max(1)))
            } else {
                text::display_text(cluster, tab_width)
            };
            let width = text::display_width(&rendered);
            if width == 0 {
                continue;
            }
            if col + width <= left {
                col += width;
                continue;
            }
            if col >= left + max_cols || col + width > left + max_cols {
                break;
            }
            let kind = tokens
                .iter()
                .find(|token| token.start <= start && start < token.end)
                .map_or(TokenKind::Plain, |token| token.kind);
            let searched = highlights
                .iter()
                .any(|(from, to)| start < *to && *from < end);
            let foreground = if searched {
                theme.search_fg
            } else {
                token_color(theme.syntax, kind)
            };
            let background = if searched {
                theme.search_bg
            } else if current_line {
                theme.current_line
            } else {
                Color::Reset
            };
            queue!(
                self.out,
                SetForegroundColor(foreground),
                SetBackgroundColor(background),
                Print(rendered)
            )?;
            col += width;
        }
        queue!(self.out, ResetColor)
    }
}

fn line_numbers_enabled(app: &App) -> bool {
    app.config().line_numbers
}

fn token_color(palette: SyntaxPalette, kind: TokenKind) -> Color {
    match kind {
        TokenKind::Plain => Color::Reset,
        TokenKind::Keyword => palette.keyword,
        TokenKind::TypeName => palette.type_name,
        TokenKind::String => palette.string,
        TokenKind::Number => palette.number,
        TokenKind::Comment => palette.comment,
        TokenKind::Function => palette.function,
        TokenKind::Heading => palette.heading,
        TokenKind::Punctuation => palette.punctuation,
    }
}

/// Prompt text is printed from screen column 0. `gutter` is accepted so the
/// caller cannot accidentally apply the document gutter to this calculation.
fn prompt_cursor_col(
    prefix: &str,
    prompt_text: &str,
    cursor: usize,
    width: usize,
    _gutter: usize,
) -> u16 {
    let prefix_cols = text::display_width(prefix);
    let prompt_cols = text::display_col_at(prompt_text, cursor);
    prefix_cols
        .saturating_add(prompt_cols)
        .min(width.saturating_sub(1)) as u16
}

fn truncate(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_lines_fit_a_compact_overlay() {
        assert!(HELP_LINES.len() <= 12);
        assert!(HELP_LINES.iter().all(|line| line.len() <= 80));
        assert!(HELP_LINES.first().is_some_and(|line| line.contains("help")));
    }

    #[test]
    fn prompt_cursor_does_not_include_gutter_width() {
        for gutter in [0, 4, 12, 40] {
            assert_eq!(prompt_cursor_col(":", "abc", 3, 80, gutter), 4);
            assert_eq!(
                prompt_cursor_col("Save as: ", "file.txt", 8, 80, gutter),
                17
            );
        }
    }

    #[test]
    fn prompt_cursor_clamps_to_last_column() {
        assert_eq!(prompt_cursor_col(":", "abcdefghij", 10, 5, 3), 4);
        assert_eq!(prompt_cursor_col(":", "", 0, 0, 3), 0);
        assert_eq!(prompt_cursor_col(":", "", 0, 1, 3), 0);
    }

    #[test]
    fn prompt_cursor_uses_display_width_and_snaps_byte_offsets() {
        assert_eq!(prompt_cursor_col(":", "界", 3, 80, 0), 3);
        assert_eq!(prompt_cursor_col(":", "é", 1, 80, 0), 1);
    }
}
