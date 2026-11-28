//! Bounded undo/redo history built from reversible transactions.

use super::{Buffer, Pos, buffer::Change};

#[derive(Clone, Debug)]
pub struct Transaction {
    changes: Vec<Change>,
    before: Pos,
    after: Pos,
}

impl Transaction {
    pub fn new(before: Pos, after: Pos) -> Self {
        Self {
            changes: Vec::new(),
            before,
            after,
        }
    }

    pub fn push(&mut self, change: Change) {
        if !change.is_empty() {
            self.changes.push(change);
        }
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn finish(&mut self, after: Pos) {
        self.after = after;
    }

    pub fn apply_forward(&self, buffer: &mut Buffer) {
        for change in &self.changes {
            buffer.apply_forward(change);
        }
    }

    pub fn apply_backward(&self, buffer: &mut Buffer) {
        for change in self.changes.iter().rev() {
            buffer.apply_backward(change);
        }
    }
}

#[derive(Debug)]
pub struct History {
    undo_stack: Vec<Transaction>,
    redo_stack: Vec<Transaction>,
    limit: usize,
}

impl History {
    pub fn new(limit: usize) -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            limit: limit.max(1),
        }
    }

    pub fn commit(&mut self, transaction: Transaction) {
        if transaction.is_empty() {
            return;
        }
        self.undo_stack.push(transaction);
        if self.undo_stack.len() > self.limit {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self, buffer: &mut Buffer) -> Option<Pos> {
        let transaction = self.undo_stack.pop()?;
        transaction.apply_backward(buffer);
        let cursor = transaction.before;
        self.redo_stack.push(transaction);
        Some(cursor)
    }

    pub fn redo(&mut self, buffer: &mut Buffer) -> Option<Pos> {
        let transaction = self.redo_stack.pop()?;
        transaction.apply_forward(buffer);
        let cursor = transaction.after;
        self.undo_stack.push(transaction);
        Some(cursor)
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn len(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo_stack.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::cursor::Cursor;

    fn transaction(buf: &mut Buffer, before: Pos, change: Change, after: Pos) -> Transaction {
        buf.apply_forward(&change);
        let mut tx = Transaction::new(before, after);
        tx.push(change);
        tx
    }

    #[test]
    fn undo_redo_restores_text_and_cursor() {
        let mut buf = Buffer::from_text("abcd");
        let change = buf.insert(Pos::new(0, 2), "XY");
        let tx = transaction(&mut buf, Pos::new(0, 2), change, Pos::new(0, 4));
        let mut history = History::new(10);
        history.commit(tx);
        assert_eq!(buf.text(), "abXYcd");
        assert_eq!(history.undo(&mut buf), Some(Pos::new(0, 2)));
        assert_eq!(buf.text(), "abcd");
        assert_eq!(history.redo(&mut buf), Some(Pos::new(0, 4)));
        assert_eq!(buf.text(), "abXYcd");
    }

    #[test]
    fn grouped_transaction_undoes_in_reverse_order() {
        let mut buf = Buffer::from_text("");
        let mut tx = Transaction::new(Pos::new(0, 0), Pos::new(0, 0));
        let first = buf.insert(Pos::new(0, 0), "a\n");
        buf.apply_forward(&first);
        tx.push(first);
        let second = buf.insert(Pos::new(1, 0), "b");
        buf.apply_forward(&second);
        tx.push(second);
        tx.finish(Pos::new(1, 1));
        let mut history = History::new(10);
        history.commit(tx);
        assert_eq!(buf.text(), "a\nb");
        history.undo(&mut buf);
        assert_eq!(buf.text(), "");
        history.redo(&mut buf);
        assert_eq!(buf.text(), "a\nb");
    }

    #[test]
    fn history_limit_drops_oldest_entries() {
        let mut history = History::new(2);
        for i in 0..3 {
            let mut tx = Transaction::new(Pos::default(), Pos::default());
            tx.push(Change::new(
                i,
                vec![],
                vec![super::super::buffer::Line::empty()],
            ));
            history.commit(tx);
        }
        assert_eq!(history.len(), 2);
        assert!(history.can_undo());
    }

    #[test]
    fn cursor_clamps_to_restored_buffer() {
        let mut buf = Buffer::from_text("long line");
        let change = buf.delete_range(Pos::new(0, 4), Pos::new(0, 9));
        let tx = transaction(&mut buf, Pos::new(0, 8), change, Pos::new(0, 4));
        let mut history = History::new(5);
        history.commit(tx);
        let pos = history.undo(&mut buf).unwrap();
        let mut cursor = Cursor::new(pos);
        cursor.clamp(&buf);
        assert_eq!(cursor.pos, Pos::new(0, 8));
    }
}
