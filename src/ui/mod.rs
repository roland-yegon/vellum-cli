//! Presentation helpers. The editor core never depends on this module.

pub mod messages;
pub mod statusline;

pub use messages::{Level, MessageLog};

/// Scroll position and visible text area in terminal cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Viewport {
    pub top: usize,
    pub left: usize,
    pub rows: usize,
    pub cols: usize,
}

impl Viewport {
    pub fn new() -> Self {
        Self::default()
    }

    /// Scrolls vertically and horizontally so the cursor is visible.
    pub fn ensure_visible(&mut self, line: usize, display_col: usize) {
        if self.rows == 0 || self.cols == 0 {
            return;
        }
        if line < self.top {
            self.top = line;
        } else if line >= self.top + self.rows {
            self.top = line + 1 - self.rows;
        }
        if display_col < self.left {
            self.left = display_col;
        } else if display_col >= self.left + self.cols {
            self.left = display_col + 1 - self.cols;
        }
    }

    pub fn line_visible(&self, line: usize) -> bool {
        line >= self.top && line < self.top + self.rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolls_to_keep_cursor_visible() {
        let mut view = Viewport {
            top: 0,
            left: 0,
            rows: 5,
            cols: 10,
        };
        view.ensure_visible(9, 12);
        assert_eq!(view.top, 5);
        assert_eq!(view.left, 3);
        view.ensure_visible(4, 2);
        assert_eq!(view.top, 4);
        assert_eq!(view.left, 2);
    }

    #[test]
    fn zero_sized_viewport_does_not_scroll() {
        let mut view = Viewport::default();
        view.ensure_visible(99, 99);
        assert_eq!(view, Viewport::default());
    }

    #[test]
    fn scrolls_back_to_the_start_without_underflow() {
        let mut view = Viewport {
            top: 7,
            left: 9,
            rows: 2,
            cols: 2,
        };
        view.ensure_visible(0, 0);
        assert_eq!(view.top, 0);
        assert_eq!(view.left, 0);
        view.ensure_visible(1, 1);
        assert_eq!(view.top, 0);
        assert_eq!(view.left, 0);
    }
}
