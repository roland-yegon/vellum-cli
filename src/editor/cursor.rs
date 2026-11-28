//! Grapheme-aware cursor positioning and Vim-style motion.

use super::{Buffer, text};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub line: usize,
    pub col: usize,
}

impl Pos {
    pub fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }

    pub fn clamp(self, buffer: &Buffer) -> Self {
        buffer.clamp_pos(self)
    }
}

/// `pos.col` is a byte offset; `goal_col` is the desired *display* column used
/// when moving vertically through lines of different widths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub pos: Pos,
    /// `None` until a horizontal motion or `sync_goal` establishes a target.
    goal_col: Option<usize>,
    tab_width: usize,
}

impl Default for Cursor {
    fn default() -> Self {
        Self::new(Pos::default())
    }
}

impl Cursor {
    pub fn new(pos: Pos) -> Self {
        Self {
            pos,
            goal_col: None,
            tab_width: 4,
        }
    }

    /// Keeps vertical motion and horizontal scrolling consistent with the
    /// renderer's tab expansion.
    pub fn set_tab_width(&mut self, tab_width: usize) {
        self.tab_width = tab_width.max(1);
    }

    /// Desired display column for vertical motion.
    pub fn goal_col(&self, buffer: &Buffer) -> usize {
        self.goal_col.unwrap_or_else(|| {
            text::display_col_at_with_tab(
                buffer.line_text(self.pos.line),
                self.pos.col,
                self.tab_width,
            )
        })
    }

    pub fn clamp(&mut self, buffer: &Buffer) {
        self.pos = buffer.clamp_pos(self.pos);
        self.sync_goal(buffer);
    }

    pub fn sync_goal(&mut self, buffer: &Buffer) {
        self.goal_col = Some(text::display_col_at_with_tab(
            buffer.line_text(self.pos.line),
            self.pos.col,
            self.tab_width,
        ));
    }

    fn line_text<'a>(&self, buffer: &'a Buffer) -> &'a str {
        buffer.line_text(self.pos.line)
    }

    fn set_col(&mut self, buffer: &Buffer, col: usize) {
        let current = self.line_text(buffer);
        self.pos.col = text::snap_to_grapheme(current, col);
        self.sync_goal(buffer);
    }

    pub fn left(&mut self, buffer: &Buffer, count: usize) {
        for _ in 0..count {
            if self.pos.col == 0 {
                break;
            }
            let col = text::prev_grapheme(self.line_text(buffer), self.pos.col);
            self.set_col(buffer, col);
        }
    }

    pub fn right(&mut self, buffer: &Buffer, count: usize) {
        for _ in 0..count {
            let current = self.line_text(buffer);
            if self.pos.col >= current.len() {
                break;
            }
            let col = text::next_grapheme(current, self.pos.col);
            self.set_col(buffer, col);
        }
    }

    pub fn up(&mut self, buffer: &Buffer, count: usize) {
        let line = self.pos.line.saturating_sub(count.max(1));
        if line != self.pos.line {
            // Read the goal before changing lines: the fallback derives from
            // the line the cursor is currently on.
            let goal = self.goal_col(buffer);
            self.goal_col = Some(goal);
            self.pos.line = line;
            let current = self.line_text(buffer);
            self.pos.col = text::snap_to_grapheme(
                current,
                text::byte_at_display_col_with_tab(current, goal, self.tab_width),
            );
        }
    }

    pub fn down(&mut self, buffer: &Buffer, count: usize) {
        let line = self
            .pos
            .line
            .saturating_add(count.max(1))
            .min(buffer.line_count() - 1);
        if line != self.pos.line {
            let goal = self.goal_col(buffer);
            self.goal_col = Some(goal);
            self.pos.line = line;
            let current = self.line_text(buffer);
            self.pos.col = text::snap_to_grapheme(
                current,
                text::byte_at_display_col_with_tab(current, goal, self.tab_width),
            );
        }
    }

    pub fn page_up(&mut self, buffer: &Buffer, page_rows: usize) {
        self.up(buffer, page_rows.saturating_sub(1).max(1));
    }

    pub fn page_down(&mut self, buffer: &Buffer, page_rows: usize) {
        self.down(buffer, page_rows.saturating_sub(1).max(1));
    }

    pub fn line_start(&mut self, buffer: &Buffer) {
        self.set_col(buffer, 0);
    }

    pub fn first_non_blank(&mut self, buffer: &Buffer) {
        let current = self.line_text(buffer);
        let stripped = current.trim_start();
        let col = current.len() - stripped.len();
        self.set_col(buffer, col);
    }

    pub fn line_end(&mut self, buffer: &Buffer) {
        let len = self.line_text(buffer).len();
        self.set_col(buffer, len);
    }

    pub fn document_start(&mut self, buffer: &Buffer) {
        self.pos = Pos::new(0, 0);
        self.sync_goal(buffer);
    }

    pub fn document_end(&mut self, buffer: &Buffer) {
        self.pos = buffer.document_end();
        self.sync_goal(buffer);
    }

    /// Vim-style `w`: moves to the start of the next word or punctuation run,
    /// crossing line boundaries when needed.
    pub fn word_forward(&mut self, buffer: &Buffer, count: usize) {
        for _ in 0..count {
            let mut crossed = false;
            loop {
                let current = self.line_text(buffer);
                let offsets = text::grapheme_offsets(current);
                let index = offsets
                    .iter()
                    .position(|&offset| offset == self.pos.col)
                    .unwrap_or(0);
                let last = offsets.len() - 1;
                let mut cursor_index = index;
                if !crossed
                    && index < last
                    && word_class(&current[offsets[index]..offsets[index + 1]]) != Class::Blank
                {
                    let class = word_class(&current[offsets[index]..offsets[index + 1]]);
                    while cursor_index + 1 < last
                        && word_class(
                            &current[offsets[cursor_index + 1]..offsets[cursor_index + 2]],
                        ) == class
                    {
                        cursor_index += 1;
                    }
                }
                while cursor_index + 1 < last
                    && word_class(&current[offsets[cursor_index + 1]..offsets[cursor_index + 2]])
                        == Class::Blank
                {
                    cursor_index += 1;
                }
                if cursor_index + 1 < last {
                    self.set_col(buffer, offsets[cursor_index + 1]);
                    break;
                }
                if self.pos.line + 1 >= buffer.line_count() {
                    self.set_col(buffer, current.len());
                    return;
                }
                self.pos.line += 1;
                self.pos.col = first_non_blank(buffer.line_text(self.pos.line));
                crossed = true;
            }
        }
    }

    /// Vim-style `b`: moves to the start of the previous word.
    pub fn word_backward(&mut self, buffer: &Buffer, count: usize) {
        for _ in 0..count {
            loop {
                let current = self.line_text(buffer);
                let offsets = text::grapheme_offsets(current);
                let index = offsets
                    .iter()
                    .position(|&offset| offset == self.pos.col)
                    .unwrap_or(offsets.len() - 1);
                let mut cursor_index = index;
                while cursor_index > 0
                    && word_class(&current[offsets[cursor_index - 1]..offsets[cursor_index]])
                        == Class::Blank
                {
                    cursor_index -= 1;
                }
                if cursor_index > 0 {
                    let class =
                        word_class(&current[offsets[cursor_index - 1]..offsets[cursor_index]]);
                    while cursor_index > 0
                        && word_class(&current[offsets[cursor_index - 1]..offsets[cursor_index]])
                            == class
                    {
                        cursor_index -= 1;
                    }
                    self.set_col(buffer, offsets[cursor_index]);
                    break;
                }
                if self.pos.line == 0 {
                    self.set_col(buffer, 0);
                    return;
                }
                self.pos.line -= 1;
                self.pos.col = buffer.line_len(self.pos.line);
            }
        }
    }

    /// Vim-style `e`: moves to the last character of the current/next word.
    pub fn word_end(&mut self, buffer: &Buffer, count: usize) {
        for _ in 0..count {
            let mut crossed = false;
            loop {
                let current = self.line_text(buffer);
                let offsets = text::grapheme_offsets(current);
                let index = offsets
                    .iter()
                    .position(|&offset| offset == self.pos.col)
                    .unwrap_or(0);
                let last = offsets.len() - 1;
                let mut cursor_index = if crossed { 0 } else { index + 1 };
                while cursor_index < last
                    && word_class(&current[offsets[cursor_index]..offsets[cursor_index + 1]])
                        == Class::Blank
                {
                    cursor_index += 1;
                }
                if cursor_index < last {
                    let class =
                        word_class(&current[offsets[cursor_index]..offsets[cursor_index + 1]]);
                    while cursor_index + 1 < last
                        && word_class(
                            &current[offsets[cursor_index + 1]..offsets[cursor_index + 2]],
                        ) == class
                    {
                        cursor_index += 1;
                    }
                    self.set_col(buffer, offsets[cursor_index]);
                    break;
                }
                if self.pos.line + 1 >= buffer.line_count() {
                    self.set_col(buffer, current.len());
                    return;
                }
                self.pos.line += 1;
                self.pos.col = 0;
                crossed = true;
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Blank,
    Word,
    Punct,
}

fn word_class(grapheme: &str) -> Class {
    match grapheme.chars().next() {
        Some(c) if c.is_whitespace() => Class::Blank,
        Some(c) if c.is_alphanumeric() || c == '_' => Class::Word,
        Some(_) => Class::Punct,
        None => Class::Blank,
    }
}

fn first_non_blank(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_motion_stops_at_line_edges() {
        let buf = Buffer::from_text("ab\ncd");
        let mut cursor = Cursor::new(Pos::new(0, 1));
        cursor.left(&buf, 5);
        assert_eq!(cursor.pos, Pos::new(0, 0));
        cursor.right(&buf, 5);
        assert_eq!(cursor.pos, Pos::new(0, 2));
    }

    #[test]
    fn vertical_motion_preserves_display_column() {
        let buf = Buffer::from_text("abcdef\n界x\nshort");
        let mut cursor = Cursor::new(Pos::new(0, 5));
        cursor.down(&buf, 1);
        assert_eq!(cursor.pos.col, 4); // after the 2-cell character
        cursor.down(&buf, 1);
        assert_eq!(cursor.pos, Pos::new(2, 5));
    }

    #[test]
    fn word_motions_match_vim_semantics() {
        let buf = Buffer::from_text("one two.three");
        let mut cursor = Cursor::new(Pos::default());
        cursor.word_forward(&buf, 1);
        assert_eq!(cursor.pos.col, 4);
        cursor.word_forward(&buf, 1);
        assert_eq!(cursor.pos.col, 7);
        cursor.word_forward(&buf, 1);
        assert_eq!(cursor.pos.col, 8);
        cursor.word_backward(&buf, 1);
        assert_eq!(cursor.pos.col, 7);
        cursor.word_end(&buf, 1);
        assert_eq!(cursor.pos.col, 12);
    }

    #[test]
    fn grapheme_motion_never_splits_combining_sequences() {
        let buf = Buffer::from_text("a\u{0301}bc");
        let mut cursor = Cursor::new(Pos::new(0, 3));
        cursor.left(&buf, 1);
        assert_eq!(cursor.pos.col, 0);
        cursor.right(&buf, 1);
        assert_eq!(cursor.pos.col, 3);
    }

    #[test]
    fn cursor_clamps_after_buffer_shrinks() {
        let buf = Buffer::from_text("a");
        let mut cursor = Cursor::new(Pos::new(80, 80));
        cursor.clamp(&buf);
        assert_eq!(cursor.pos, Pos::new(0, 1));
    }
}
