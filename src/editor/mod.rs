//! Editing engine: buffer, cursor, selection and undo history.
//!
//! This module is deliberately independent of the terminal and of the input
//! layer so that editing workflows can be tested headlessly.

use std::path::PathBuf;

pub mod buffer;
pub mod cursor;
pub mod history;
pub mod rules;
pub mod selection;
pub mod text;

pub use buffer::{Buffer, Change, Line, LineEnding};
pub use cursor::{Cursor, Pos};
pub use history::{History, Transaction};
pub use selection::{Selection, SelectionKind};

/// Owns the document and all editing state.
#[derive(Debug)]
pub struct Editor {
    buffer: Buffer,
    cursor: Cursor,
    selection: Option<Selection>,
    history: History,
    draft: Option<Transaction>,
}

impl Editor {
    pub fn new(buffer: Buffer, history_limit: usize) -> Self {
        Self {
            buffer,
            cursor: Cursor::default(),
            selection: None,
            history: History::new(history_limit),
            draft: None,
        }
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    pub fn cursor(&self) -> &Cursor {
        &self.cursor
    }

    pub fn cursor_mut(&mut self) -> &mut Cursor {
        &mut self.cursor
    }

    pub fn pos(&self) -> Pos {
        self.cursor.pos
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn set_selection(&mut self, selection: Option<Selection>) {
        self.selection = selection;
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Keeps cursor columns aligned with the renderer's tab expansion.
    pub fn set_tab_width(&mut self, tab_width: usize) {
        self.cursor.set_tab_width(tab_width);
    }

    /// `true` while an Insert-mode change group is open.
    pub fn has_open_change(&self) -> bool {
        self.draft.is_some()
    }

    /// Updates document metadata after a successful save.
    pub fn buffer_mut_for_save(&mut self, path: PathBuf) {
        self.buffer.set_path(path);
        self.buffer.set_modified(false);
    }

    /// Opens a grouping scope. All changes until `commit_change` form one
    /// undo step; this is how a typing session in Insert mode is grouped.
    pub fn begin_change(&mut self) {
        if self.draft.is_none() {
            self.draft = Some(Transaction::new(self.cursor.pos, self.cursor.pos));
        }
    }

    pub fn commit_change(&mut self) {
        if let Some(mut transaction) = self.draft.take() {
            transaction.finish(self.cursor.pos);
            self.history.commit(transaction);
        }
    }

    fn record(&mut self, change: Change, before: Pos) {
        if change.is_empty() {
            return;
        }
        if let Some(draft) = &mut self.draft {
            draft.push(change);
        } else {
            let mut transaction = Transaction::new(before, self.cursor.pos);
            transaction.push(change);
            self.history.commit(transaction);
        }
    }

    /// Inserts text at `pos`; the cursor is left at `pos` and can be moved by
    /// the caller before the change group is committed.
    pub fn insert_text(&mut self, pos: Pos, text: &str) {
        let before = self.cursor.pos;
        let change = self.buffer.insert(pos, text);
        self.cursor.pos = pos;
        self.cursor.clamp(&self.buffer);
        self.record(change, before);
    }

    pub fn delete_text(&mut self, from: Pos, to: Pos) {
        let before = self.cursor.pos;
        let change = self.buffer.delete_range(from, to);
        self.cursor.clamp(&self.buffer);
        self.record(change, before);
    }

    /// Applies a change produced by the buffer directly and records it.
    pub fn apply_change(&mut self, change: Change) {
        if change.is_empty() {
            return;
        }
        let before = self.cursor.pos;
        self.buffer.apply_forward(&change);
        self.cursor.clamp(&self.buffer);
        self.record(change, before);
    }

    /// Applies a cursor operation without borrowing both fields at once.
    pub fn with_cursor<F: FnOnce(&mut Cursor, &Buffer)>(&mut self, action: F) {
        action(&mut self.cursor, &self.buffer);
    }

    /// Runs a closure as a single undo step.
    pub fn perform<F: FnOnce(&mut Self)>(&mut self, action: F) {
        self.begin_change();
        action(self);
        self.commit_change();
    }

    pub fn undo(&mut self) -> bool {
        self.commit_change();
        match self.history.undo(&mut self.buffer) {
            Some(pos) => {
                self.cursor.pos = pos;
                self.cursor.clamp(&self.buffer);
                self.selection = None;
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        self.commit_change();
        match self.history.redo(&mut self.buffer) {
            Some(pos) => {
                self.cursor.pos = pos;
                self.cursor.clamp(&self.buffer);
                self.selection = None;
                true
            }
            None => false,
        }
    }

    /// Replaces the document with fresh content (loading a file).
    pub fn reset(&mut self, buffer: Buffer) {
        self.commit_change();
        self.buffer = buffer;
        self.cursor = Cursor::default();
        self.selection = None;
        self.history.clear();
        self.draft = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_typing_session_is_one_undo_step() {
        let mut editor = Editor::new(Buffer::new(), 10);
        editor.begin_change();
        for ch in ['h', 'i'] {
            let pos = editor.pos();
            editor.insert_text(pos, &ch.to_string());
            editor.with_cursor(|cursor, buffer| cursor.right(buffer, 1));
        }
        editor.commit_change();
        assert_eq!(editor.buffer().text(), "hi");
        assert!(editor.undo());
        assert!(editor.buffer().is_empty_document());
        assert!(editor.redo());
        assert_eq!(editor.buffer().text(), "hi");
    }

    #[test]
    fn perform_groups_multiple_changes() {
        let mut editor = Editor::new(Buffer::from_text("abc"), 10);
        editor.perform(|editor| {
            editor.insert_text(Pos::new(0, 0), "!");
            editor.delete_text(Pos::new(0, 1), Pos::new(0, 4));
        });
        assert_eq!(editor.buffer().text(), "!");
        editor.undo();
        assert_eq!(editor.buffer().text(), "abc");
    }

    #[test]
    fn standalone_edits_are_individual_undo_steps() {
        let mut editor = Editor::new(Buffer::from_text("x"), 10);
        editor.insert_text(Pos::new(0, 1), "y");
        editor.insert_text(Pos::new(0, 2), "z");
        assert_eq!(editor.buffer().text(), "xyz");
        editor.undo();
        assert_eq!(editor.buffer().text(), "xy");
        editor.undo();
        assert_eq!(editor.buffer().text(), "x");
    }
}
