//! Terminal rendering. This is a view over `App`; it never edits state.

use std::{
    borrow::Cow,
    io::{self, Stdout, Write},
};

use crossterm::{
    cursor::{Hide, MoveTo},
    queue,
    style::{
        Attribute, Color, Print, ResetColor, SetAttribute, SetBackgroundColor, SetForegroundColor,
    },
    terminal::{Clear, ClearType},
};

use crate::{
    app::App,
    config::theme::{SyntaxPalette, Theme},
    editor::{LineEnding, Pos, text},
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
    "  () [] {} \"\" '' auto-close   Enter indents   } dedents",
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
                Print(safe_line(hint, width, 4))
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
            text::display_col_at_with_tab(line, cursor_col, tab_width)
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
                    Print(safe_line(line, width, tab_width)),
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
            Pos::new(cursor_line, cursor_display),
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
        let mut cursor_overlay = None;
        if let (Some(prefix), Some((prompt_text, prompt_cursor))) =
            (app.prompt_prefix(), app.prompt())
        {
            let (rendered, col) =
                prompt_view(prefix, prompt_text, prompt_cursor, width, gutter, tab_width);
            queue!(
                self.out,
                MoveTo(0, (height - 1) as u16),
                SetForegroundColor(theme.text),
                Print(&rendered),
                ResetColor
            )?;
            cursor_target = Some((col, (height - 1) as u16));
            cursor_overlay = Some(glyph_at_display_col(&rendered, col as usize));
        } else {
            let message_row = (height - 1) as u16;
            if app.help_visible() {
                queue!(
                    self.out,
                    MoveTo(0, message_row),
                    SetForegroundColor(theme.info),
                    Print(safe_line("Press any key to close help", width, tab_width)),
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
                            Print(safe_line(message, width, tab_width)),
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
                            Print(safe_line(hint, width, tab_width)),
                            ResetColor
                        )?;
                    }
                }
            }
        }

        if cursor_target.is_none() && !app.help_visible() {
            if let Some((col, row)) = document_cursor_target(
                cursor_line,
                cursor_display,
                top,
                left,
                gutter,
                width,
                editing_rows,
            ) {
                let line = app.buffer().line_text(cursor_line);
                cursor_overlay = Some(cursor_cell(line, cursor_col, tab_width));
                cursor_target = Some((col, row));
            }
        }
        if let (Some((col, row)), Some(cell)) = (cursor_target, cursor_overlay) {
            let cell = if text::display_width(&cell) + col as usize > width {
                " ".to_owned()
            } else {
                cell
            };
            queue!(
                self.out,
                MoveTo(col, row),
                SetAttribute(Attribute::Reverse),
                Print(cell),
                SetAttribute(Attribute::NoReverse),
                ResetColor
            )?;
        }
        queue!(self.out, Hide)?;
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
            let rendered = rendered_cluster(cluster, col, tab_width);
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

/// Rendered text for the grapheme occupying a screen column range.
fn rendered_cluster<'a>(cluster: &'a str, col: usize, tab_width: usize) -> Cow<'a, str> {
    if cluster == "\t" {
        let tab_width = tab_width.max(1);
        Cow::Owned(" ".repeat(tab_width - col % tab_width))
    } else {
        text::display_text(cluster, tab_width)
    }
}

/// The rendered text under the cursor: one cell, except for a wide glyph.
///
/// `cluster` is the original grapheme and `rendered` its display form. The
/// whole cluster is preserved so combining marks are never split from their
/// base character. Single-cell clusters (including decomposed accents) are
/// clipped to one column by grapheme, not by scalar or byte. Tabs expand to
/// several spaces but only the cell under the cursor is highlighted.
fn cursor_glyph(cluster: &str, rendered: &str) -> String {
    if cluster == "\t" || rendered.is_empty() || text::display_width(rendered) == 0 {
        return " ".to_owned();
    }
    if text::display_width(cluster) >= 2 {
        return rendered.to_owned();
    }
    text::truncate_display(rendered, 1)
}

/// Screen position of the document cursor after viewport scrolling.
fn document_cursor_target(
    cursor_line: usize,
    cursor_display: usize,
    top: usize,
    left: usize,
    gutter: usize,
    width: usize,
    editing_rows: usize,
) -> Option<(u16, u16)> {
    if cursor_line < top || cursor_line >= top.saturating_add(editing_rows) {
        return None;
    }
    let offset = cursor_display.checked_sub(left)?;
    let screen_col = gutter.checked_add(offset)?;
    (screen_col < width).then_some((screen_col as u16, (cursor_line - top) as u16))
}

/// The visible glyph under the document cursor, or a blank cell at EOL.
fn cursor_cell(line: &str, byte: usize, tab_width: usize) -> String {
    let byte = text::snap_to_grapheme(line, byte);
    let mut col = text::display_col_at_with_tab(line, byte, tab_width);
    for pair in text::grapheme_offsets(line).windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start < byte {
            continue;
        }
        let cluster = &line[start..end];
        let rendered = rendered_cluster(cluster, col, tab_width);
        if text::display_width(&rendered) > 0 {
            return cursor_glyph(cluster, &rendered);
        }
        // Zero-width format characters do not occupy a terminal cell.
        col = text::display_col_at_with_tab(line, end, tab_width);
    }
    " ".to_owned()
}

/// The rendered glyph occupying a prompt column, or a blank cell at EOL.
fn glyph_at_display_col(rendered: &str, col: usize) -> String {
    let mut start_col = 0;
    for pair in text::grapheme_offsets(rendered).windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let cluster = &rendered[start..end];
        let width = text::display_width(cluster);
        if width == 0 {
            continue;
        }
        if col < start_col + width {
            return if col == start_col {
                cluster.to_owned()
            } else {
                // The cursor never lands in the second cell of a wide glyph.
                " ".to_owned()
            };
        }
        start_col += width;
    }
    " ".to_owned()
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

/// Sanitises and fits a line of dynamic UI text into one terminal row.
fn safe_line(text: &str, width: usize, tab_width: usize) -> String {
    text::truncate_display(&text::display_text(text, tab_width), width)
}

/// Renders a single prompt row and returns the cursor column. Long prompts are
/// scrolled horizontally so the cursor stays visible. `gutter` is accepted so
/// the caller cannot accidentally apply the document gutter to the prompt.
fn prompt_view(
    prefix: &str,
    prompt_text: &str,
    cursor: usize,
    width: usize,
    _gutter: usize,
    tab_width: usize,
) -> (String, u16) {
    let safe_prefix = text::display_text(prefix, tab_width);
    let prefix_cols = text::display_width(&safe_prefix);
    let cursor = text::snap_to_grapheme(prompt_text, cursor);
    let before_cursor = text::display_text(&prompt_text[..cursor], tab_width);
    let cursor_cols = text::display_width(&before_cursor);
    let safe_prompt = text::display_text(prompt_text, tab_width);
    let available = width.saturating_sub(prefix_cols);
    let scroll = if cursor_cols < available {
        0
    } else {
        cursor_cols
            .saturating_add(1)
            .saturating_sub(available.max(1))
    };
    let visible = text::visible_slice(&safe_prompt, scroll, available);
    let rendered = format!("{safe_prefix}{visible}");
    let cursor_in_view = cursor_cols
        .saturating_sub(scroll)
        .min(available.saturating_sub(1));
    let col = prefix_cols
        .saturating_add(cursor_in_view)
        .min(width.saturating_sub(1)) as u16;
    (rendered, col)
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
            assert_eq!(prompt_view(":", "abc", 3, 80, gutter, 4).1, 4);
            assert_eq!(prompt_view("Save as: ", "file.txt", 8, 80, gutter, 4).1, 17);
        }
    }

    #[test]
    fn prompt_cursor_clamps_to_last_column() {
        assert_eq!(prompt_view(":", "abcdefghij", 10, 5, 3, 4).1, 4);
        assert_eq!(prompt_view(":", "", 0, 0, 3, 4).1, 0);
        assert_eq!(prompt_view(":", "", 0, 1, 3, 4).1, 0);
    }

    #[test]
    fn prompt_cursor_uses_display_width_and_snaps_byte_offsets() {
        assert_eq!(prompt_view(":", "界", 3, 80, 0, 4).1, 3);
        assert_eq!(prompt_view(":", "é", 1, 80, 0, 4).1, 1);
        assert_eq!(prompt_view(":", "é", 2, 80, 0, 4).1, 2);
    }

    #[test]
    fn long_prompts_scroll_to_keep_the_cursor_visible() {
        let (rendered, col) = prompt_view(":", "0123456789", 10, 5, 0, 4);
        assert_eq!(rendered, ":789");
        assert_eq!(col, 4);
        let (rendered, col) = prompt_view(":", "0123456789", 4, 5, 0, 4);
        assert_eq!(rendered, ":1234");
        assert_eq!(col, 4);
    }

    #[test]
    fn document_cursor_target_follows_vertical_and_horizontal_scrolling() {
        assert_eq!(document_cursor_target(2, 10, 1, 8, 3, 12, 4), Some((5, 1)));
        assert_eq!(document_cursor_target(2, 7, 1, 8, 3, 12, 4), None);
        assert_eq!(document_cursor_target(5, 10, 1, 8, 3, 12, 4), None);
        assert_eq!(document_cursor_target(2, 10, 1, 8, 3, 5, 4), None);
    }

    #[test]
    fn cursor_cell_matches_tabs_wide_glyphs_and_empty_lines() {
        assert_eq!(cursor_cell("abc", 0, 4), "a");
        assert_eq!(cursor_cell("abc", 3, 4), " ");
        assert_eq!(cursor_cell("", 0, 4), " ");
        assert_eq!(cursor_cell("\tabc", 0, 4), " ");
        assert_eq!(cursor_cell("界x", 0, 4), "界");
        assert_eq!(cursor_cell("a\u{0001}", 1, 4), "^");
    }

    #[test]
    fn cursor_overlay_preserves_whole_grapheme_clusters() {
        // Decomposed accents and combining marks stay attached to their base.
        assert_eq!(cursor_cell("e\u{0301}x", 0, 4), "e\u{0301}");
        assert_eq!(cursor_cell("éx", 0, 4), "é");
        assert_eq!(cursor_cell("e\u{0301}\u{0300}x", 0, 4), "e\u{0301}\u{0300}");
        assert_eq!(cursor_cell("a e\u{0301}", 2, 4), "e\u{0301}");
        assert_eq!(cursor_cell("界x", 0, 4), "界");
        assert_eq!(cursor_cell("🎉x", 0, 4), "🎉");

        // Tabs expand to several cells but overlay only the current one.
        assert_eq!(cursor_cell("\tabc", 0, 4), " ");
        assert_eq!(cursor_cell("a\tb", 2, 4), "b");
        assert_eq!(cursor_cell("", 0, 4), " ");
        assert_eq!(cursor_cell("abc", 3, 4), " ");
        assert_eq!(cursor_cell("abcdef", 5, 4), "f");
        assert_eq!(cursor_cell("e\u{0301}", 3, 4), " ");
    }

    #[test]
    fn prompt_cursor_overlay_tracks_the_scrolled_glyph() {
        assert_eq!(glyph_at_display_col(":abc", 1), "a");
        assert_eq!(glyph_at_display_col(":abc", 4), " ");
        assert_eq!(glyph_at_display_col(":界x", 1), "界");
        assert_eq!(glyph_at_display_col(":界x", 3), "x");
        assert_eq!(glyph_at_display_col(":e\u{0301}x", 1), "e\u{0301}");
        assert_eq!(glyph_at_display_col(":e\u{0301}x", 3), " ");
        assert_eq!(glyph_at_display_col(":界x", 2), " ");
        let (rendered, col) = prompt_view(":", "0123456789", 10, 5, 0, 4);
        assert_eq!(rendered, ":789");
        assert_eq!(glyph_at_display_col(&rendered, col as usize), " ");
    }

    #[test]
    fn dynamic_ui_text_is_sanitized() {
        let (rendered, _) = prompt_view(":", "bad\u{001b}[2J", 12, 80, 0, 4);
        assert!(!rendered.contains('\u{001b}'));
        assert!(rendered.contains("^["));
        let line = safe_line("evil\u{000d}name", 80, 4);
        assert!(!line.contains('\r'));
        assert!(line.contains("^M"));
    }
}
