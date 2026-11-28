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
            let prompt_col = text::display_col_at(prompt_text, prompt_cursor);
            queue!(
                self.out,
                MoveTo(0, (height - 1) as u16),
                SetForegroundColor(theme.text),
                Print(prefix),
                Print(prompt_text),
                ResetColor
            )?;
            let col = gutter.min(width - 1) + prefix.chars().count() + prompt_col;
            cursor_target = Some((col.min(width - 1) as u16, (height - 1) as u16));
        } else {
            let message_row = (height - 1) as u16;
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
                            "  |  i: insert   : help via README   :q: quit"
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

        if cursor_target.is_none() && cursor_line >= top && cursor_line < top + editing_rows {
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

fn truncate(text: &str, width: usize) -> String {
    text.chars().take(width).collect()
}
