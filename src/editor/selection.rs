//! Characterwise and linewise visual selections.

use super::{Buffer, Pos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    Char,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
    pub kind: SelectionKind,
}

impl Selection {
    pub fn new(anchor: Pos, head: Pos, kind: SelectionKind) -> Self {
        Self {
            anchor,
            head,
            kind,
        }
    }

    /// Half-open range with `start <= end`. Linewise selections span whole
    /// lines so that yanking/deleting them includes their newlines.
    pub fn range(&self, buffer: &Buffer) -> (Pos, Pos) {
        let (first, last) = if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        };
        match self.kind {
            SelectionKind::Char => {
                let start = buffer.clamp_pos(first);
                let end = buffer.clamp_pos(last);
                // Include the character under `end`.
                let line_text = buffer.line_text(end.line);
                let after = super::text::next_grapheme(line_text, end.col);
                let end = if after > end.col {
                    Pos::new(end.line, after)
                } else if end.line + 1 < buffer.line_count() {
                    // Selecting the final empty line still includes it.
                    Pos::new(end.line + 1, 0)
                } else {
                    end
                };
                (start, end)
            }
            SelectionKind::Line => {
                let first_line = first.line.min(last.line);
                let last_line = (first.line.max(last.line) + 1).min(buffer.line_count());
                (Pos::new(first_line, 0), Pos::new(last_line, 0))
            }
        }
    }

    pub fn selected_text(&self, buffer: &Buffer) -> String {
        let (start, end) = self.range(buffer);
        slice_range(buffer, start, end)
    }
}

/// Returns the document text in `[start, end)`.
pub fn slice_range(buffer: &Buffer, start: Pos, end: Pos) -> String {
    let start = buffer.clamp_pos(start);
    // `(line_count, 0)` is the valid exclusive end of the document.
    let end = if end.line == buffer.line_count() && end.col == 0 {
        end
    } else {
        buffer.clamp_pos(end)
    };
    if start >= end {
        return String::new();
    }
    let mut out = String::new();
    if start.line == end.line {
        out.push_str(&buffer.line_text(start.line)[start.col..end.col]);
        return out;
    }
    out.push_str(&buffer.line_text(start.line)[start.col..]);
    out.push_str(buffer.line(start.line).unwrap().ending.as_str());
    for line in (start.line + 1)..end.line {
        out.push_str(buffer.line_text(line));
        out.push_str(buffer.line(line).unwrap().ending.as_str());
    }
    if end.line < buffer.line_count() {
        out.push_str(&buffer.line_text(end.line)[..end.col]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_selection_includes_head_character() {
        let buf = Buffer::from_str("hello\nworld");
        let selection = Selection::new(Pos::new(0, 1), Pos::new(0, 3), SelectionKind::Char);
        assert_eq!(selection.selected_text(&buf), "ell");
    }

    #[test]
    fn char_selection_can_span_lines() {
        let buf = Buffer::from_str("abc\ndef");
        let selection = Selection::new(Pos::new(0, 2), Pos::new(1, 1), SelectionKind::Char);
        assert_eq!(selection.selected_text(&buf), "c\nde");
    }

    #[test]
    fn line_selection_includes_complete_lines() {
        let buf = Buffer::from_str("one\ntwo\nthree");
        let selection = Selection::new(Pos::new(2, 4), Pos::new(0, 0), SelectionKind::Line);
        assert_eq!(selection.selected_text(&buf), "one\ntwo\nthree");
    }
}
