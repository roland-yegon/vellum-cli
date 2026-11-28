//! Line-based text buffer with per-line line endings.

use std::{
    fmt,
    path::{Path, PathBuf},
};

use super::{Pos, text};

/// Line ending stored with each line. A trailing newline is represented by an
/// extra empty final line, so `None` only appears on the final line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineEnding {
    #[default]
    Lf,
    CrLf,
    None,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::None => "",
        }
    }

    /// Parses a configuration value (`"lf"`, `"crlf"`, `"none"`).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "lf" | "unix" => Some(Self::Lf),
            "crlf" | "dos" | "windows" => Some(Self::CrLf),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub ending: LineEnding,
}

impl Line {
    pub fn new(text: impl Into<String>, ending: LineEnding) -> Self {
        Self {
            text: text.into(),
            ending,
        }
    }

    pub fn empty() -> Self {
        Self::new(String::new(), LineEnding::None)
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// A reversible, line-slice-based change.
///
/// Applying `inserted` in place of `removed` at `line` performs the change;
/// swapping the two and iterating changes backwards undoes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    pub line: usize,
    pub removed: Vec<Line>,
    pub inserted: Vec<Line>,
}

impl Change {
    pub fn new(line: usize, removed: Vec<Line>, inserted: Vec<Line>) -> Self {
        Self {
            line,
            removed,
            inserted,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.removed == self.inserted
    }

    pub fn inverse(&self) -> Self {
        Self::new(self.line, self.inserted.clone(), self.removed.clone())
    }
}

#[derive(Clone, Debug)]
pub struct Buffer {
    lines: Vec<Line>,
    path: Option<PathBuf>,
    /// Ending used for newlines inserted into lines that do not carry one.
    /// Loaded files infer this from their contents; new files take it from
    /// configuration.
    default_ending: LineEnding,
    modified: bool,
}

impl Default for Buffer {
    fn default() -> Self {
        Self::new()
    }
}

impl Buffer {
    pub fn new() -> Self {
        Self {
            lines: vec![Line::empty()],
            path: None,
            default_ending: LineEnding::Lf,
            modified: false,
        }
    }

    pub fn from_text(text: &str) -> Self {
        let lines = parse_lines(text);
        let default_ending = lines
            .iter()
            .find(|line| line.ending != LineEnding::None)
            .map_or(LineEnding::None, |line| line.ending);
        Self {
            lines,
            path: None,
            default_ending,
            modified: false,
        }
    }

    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// Overrides the ending used for newly inserted line breaks. Used for
    /// unnamed/new files; loaded files infer it from their first ending.
    pub fn with_default_ending(mut self, ending: LineEnding) -> Self {
        self.default_ending = ending;
        self
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    pub fn is_modified(&self) -> bool {
        self.modified
    }

    pub fn set_modified(&mut self, modified: bool) {
        self.modified = modified;
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    pub fn line(&self, index: usize) -> Option<&Line> {
        self.lines.get(index)
    }

    pub fn line_text(&self, index: usize) -> &str {
        &self.lines[index].text
    }

    pub fn line_len(&self, index: usize) -> usize {
        self.lines[index].text.len()
    }

    pub fn is_empty_document(&self) -> bool {
        self.lines.len() == 1 && self.lines[0].text.is_empty()
    }

    pub fn clamp_pos(&self, pos: Pos) -> Pos {
        let line = pos.line.min(self.lines.len() - 1);
        Pos::new(line, text::snap_to_grapheme(self.line_text(line), pos.col))
    }

    pub fn line_end_pos(&self, line: usize) -> Pos {
        let line = line.min(self.lines.len() - 1);
        Pos::new(line, self.line_len(line))
    }

    pub fn document_end(&self) -> Pos {
        self.line_end_pos(self.lines.len() - 1)
    }

    /// Full document text with original line endings.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.write_to(&mut out)
            .expect("writing to a String cannot fail");
        out
    }

    pub fn write_to(&self, writer: &mut impl fmt::Write) -> fmt::Result {
        for line in &self.lines {
            writer.write_str(&line.text)?;
            writer.write_str(line.ending.as_str())?;
        }
        Ok(())
    }

    /// Inserts text at `pos`. Newlines split lines and inherit the ending of
    /// the inserted newline sequence; the final resulting line keeps the
    /// original line's ending.
    pub fn insert(&mut self, pos: Pos, text: &str) -> Change {
        if text.is_empty() {
            return Change::default();
        }
        let pos = self.clamp_pos(pos);
        let old = self.lines[pos.line].clone();
        let left = &old.text[..pos.col];
        let right = &old.text[pos.col..];
        let newline = if text.contains("\r\n") {
            LineEnding::CrLf
        } else if text.contains('\n') && self.default_ending != LineEnding::None {
            self.default_ending
        } else {
            LineEnding::Lf
        };
        let parts: Vec<&str> = text.split('\n').collect();
        let last = parts.len() - 1;
        let new_lines: Vec<Line> = parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let part = if index < last {
                    part.strip_suffix('\r').unwrap_or(part)
                } else {
                    part
                };
                let content = if last == 0 {
                    format!("{left}{part}{right}")
                } else {
                    match index {
                        0 => format!("{left}{part}"),
                        _ if index == last => format!("{part}{right}"),
                        _ => (*part).to_owned(),
                    }
                };
                let ending = if index == last { old.ending } else { newline };
                Line::new(content, ending)
            })
            .collect();
        self.lines
            .splice(pos.line..=pos.line, new_lines.iter().cloned());
        self.modified = true;
        Change::new(pos.line, vec![old], new_lines)
    }

    /// Deletes the half-open range `[from, to)`. Returns an empty change for a
    /// no-op range.
    pub fn delete_range(&mut self, from: Pos, to: Pos) -> Change {
        let mut from = self.clamp_pos(from);
        let mut to = self.clamp_pos(to);
        if to < from {
            std::mem::swap(&mut from, &mut to);
        }
        if from == to {
            return Change::default();
        }
        if from.line == to.line {
            let old = self.lines[from.line].clone();
            let mut text = String::with_capacity(old.text.len());
            text.push_str(&old.text[..from.col]);
            text.push_str(&old.text[to.col..]);
            let line = vec![Line::new(text, old.ending)];
            self.lines[from.line] = line[0].clone();
            self.modified = true;
            return Change::new(from.line, vec![old], line);
        }

        let removed = self.lines[from.line..=to.line].to_vec();
        let mut text =
            String::with_capacity(removed[0].text.len() + removed.last().unwrap().text.len());
        text.push_str(&removed[0].text[..from.col]);
        text.push_str(&removed[removed.len() - 1].text[to.col..]);
        let inserted = vec![Line::new(text, removed[removed.len() - 1].ending)];
        self.lines
            .splice(from.line..=to.line, inserted.iter().cloned());
        self.modified = true;
        Change::new(from.line, removed, inserted)
    }

    /// Deletes then inserts. Used by change/replace commands.
    pub fn replace_range(&mut self, from: Pos, to: Pos, text: &str) -> Vec<Change> {
        let from = self.clamp_pos(from);
        let to = self.clamp_pos(to);
        let mut changes = Vec::with_capacity(2);
        if from != to {
            let change = self.delete_range(from, to);
            if !change.is_empty() {
                changes.push(change);
            }
        }
        if !text.is_empty() {
            changes.push(self.insert(from, text));
        }
        changes
    }

    pub fn delete_line(&mut self, line: usize) -> Change {
        if line >= self.lines.len() {
            return Change::default();
        }
        let old = self.lines[line].clone();
        if self.lines.len() == 1 {
            let empty = vec![Line::empty()];
            self.lines[0] = empty[0].clone();
            self.modified = true;
            return Change::new(0, vec![old], empty);
        }
        self.lines.remove(line);
        self.modified = true;
        Change::new(line, vec![old], Vec::new())
    }

    /// Inserts a new line before `at`, inheriting the ending of the line that
    /// currently sits there.
    pub fn insert_line(&mut self, at: usize, text: &str) -> Change {
        let at = at.min(self.lines.len());
        let ending = self
            .lines
            .get(at)
            .map_or(LineEnding::None, |line| line.ending);
        let line = Line::new(text, ending);
        self.lines.insert(at, line.clone());
        self.modified = true;
        Change::new(at, Vec::new(), vec![line])
    }

    pub(crate) fn apply_forward(&mut self, change: &Change) {
        self.splice_change(change, &change.inserted, &change.removed);
    }

    pub(crate) fn apply_backward(&mut self, change: &Change) {
        self.splice_change(change, &change.removed, &change.inserted);
    }

    fn splice_change(&mut self, change: &Change, insert: &[Line], remove: &[Line]) {
        let line = change.line.min(self.lines.len());
        let end = (line + remove.len()).min(self.lines.len());
        self.lines.splice(line..end, insert.iter().cloned());
        if self.lines.is_empty() {
            self.lines.push(Line::empty());
        }
        self.modified = true;
    }
}

/// Splits a string into lines, preserving LF/CRLF endings per line.
pub fn parse_lines(text: &str) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for chunk in text.split_inclusive('\n') {
        if let Some(stripped) = chunk.strip_suffix("\r\n") {
            lines.push(Line::new(stripped, LineEnding::CrLf));
        } else if let Some(stripped) = chunk.strip_suffix('\n') {
            lines.push(Line::new(stripped, LineEnding::Lf));
        } else {
            lines.push(Line::new(chunk, LineEnding::None));
        }
    }
    if text.is_empty() || text.ends_with('\n') {
        lines.push(Line::empty());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lf_crlf_and_mixed_endings() {
        let buf = Buffer::from_text("a\nb\r\nc");
        assert_eq!(buf.line_count(), 3);
        assert_eq!(buf.line_text(0), "a");
        assert_eq!(buf.line(0).unwrap().ending, LineEnding::Lf);
        assert_eq!(buf.line(1).unwrap().ending, LineEnding::CrLf);
        assert_eq!(buf.line(2).unwrap().ending, LineEnding::None);
        assert_eq!(buf.text(), "a\nb\r\nc");
    }

    #[test]
    fn trailing_newline_creates_final_empty_line() {
        let buf = Buffer::from_text("a\n");
        assert_eq!(buf.line_count(), 2);
        assert_eq!(buf.line_text(1), "");
        assert_eq!(buf.text(), "a\n");
        assert_eq!(Buffer::from_text("").line_count(), 1);
    }

    #[test]
    fn insert_handles_utf8_and_multiline_text() {
        let mut buf = Buffer::from_text("hllo");
        let change = buf.insert(Pos::new(0, 1), "é\nw");
        assert_eq!(buf.text(), "hé\nwllo");
        assert_eq!(buf.line(0).unwrap().ending, LineEnding::Lf);
        buf.apply_backward(&change);
        assert_eq!(buf.text(), "hllo");
        buf.apply_forward(&change);
        assert_eq!(buf.text(), "hé\nwllo");
    }

    #[test]
    fn insert_preserves_crlf_when_used() {
        let mut buf = Buffer::from_text("ab");
        buf.insert(Pos::new(0, 1), "x\r\ny");
        assert_eq!(buf.text(), "ax\r\nyb");
    }

    #[test]
    fn new_files_use_the_configured_default_ending() {
        let mut buf = Buffer::new().with_default_ending(LineEnding::CrLf);
        buf.insert(Pos::new(0, 0), "a");
        buf.insert(Pos::new(0, 1), "\n");
        assert_eq!(buf.text(), "a\r\n");
        assert_eq!(buf.line(0).unwrap().ending, LineEnding::CrLf);
        assert_eq!(buf.line(1).unwrap().ending, LineEnding::None);
    }

    #[test]
    fn loaded_files_infer_the_default_ending() {
        let mut buf = Buffer::from_text("a\r\nb");
        buf.insert(Pos::new(1, 1), "\n");
        assert_eq!(buf.text(), "a\r\nb\r\n");
    }

    #[test]
    fn none_default_keeps_new_files_without_a_trailing_newline() {
        let mut buf = Buffer::new().with_default_ending(LineEnding::None);
        buf.insert(Pos::new(0, 0), "a");
        buf.insert(Pos::new(0, 1), "\n");
        assert_eq!(buf.text(), "a\n");
        assert_eq!(buf.line(1).unwrap().ending, LineEnding::None);
    }

    #[test]
    fn delete_across_lines_preserves_right_line_ending() {
        let mut buf = Buffer::from_text("abc\r\ndef\r\nghi");
        let change = buf.delete_range(Pos::new(0, 2), Pos::new(2, 1));
        assert_eq!(buf.text(), "abhi");
        assert_eq!(buf.line(0).unwrap().ending, LineEnding::None);
        buf.apply_backward(&change);
        assert_eq!(buf.text(), "abc\r\ndef\r\nghi");
    }

    #[test]
    fn delete_line_never_leaves_zero_lines() {
        let mut buf = Buffer::from_text("only");
        let change = buf.delete_line(0);
        assert!(buf.is_empty_document());
        buf.apply_backward(&change);
        assert_eq!(buf.text(), "only");
    }

    #[test]
    fn replace_range_deletes_then_inserts() {
        let mut buf = Buffer::from_text("hello world");
        let changes = buf.replace_range(Pos::new(0, 6), Pos::new(0, 11), "Rust");
        assert_eq!(changes.len(), 2);
        assert_eq!(buf.text(), "hello Rust");
        for change in changes.iter().rev() {
            buf.apply_backward(change);
        }
        assert_eq!(buf.text(), "hello world");
    }
}
