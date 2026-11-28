//! Unicode-aware text helpers shared by the buffer, cursor and renderer.
//!
//! Cursor columns are always *byte offsets* into a line. Every helper in this
//! module either accepts an arbitrary byte offset and snaps it to a grapheme
//! cluster boundary, or returns a boundary. This makes invalid UTF-8 slicing
//! impossible without an explicit, audited conversion.

use std::borrow::Cow;

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// `true` when `byte` is the start of a Unicode grapheme cluster in `s`.
pub fn is_grapheme_boundary(s: &str, byte: usize) -> bool {
    byte == s.len()
        || (byte < s.len() && s.grapheme_indices(true).any(|(offset, _)| offset == byte))
}

/// Largest grapheme boundary strictly smaller than `byte` (or 0).
pub fn prev_grapheme(s: &str, byte: usize) -> usize {
    let byte = byte.min(s.len());
    if byte == 0 {
        return 0;
    }
    s.grapheme_indices(true)
        .take_while(|(offset, _)| *offset < byte)
        .map(|(offset, _)| offset)
        .last()
        .unwrap_or(0)
}

/// Smallest grapheme boundary strictly greater than `byte` (or `s.len()`).
pub fn next_grapheme(s: &str, byte: usize) -> usize {
    let byte = byte.min(s.len());
    s.grapheme_indices(true)
        .find(|(offset, _)| *offset > byte)
        .map(|(offset, _)| offset)
        .unwrap_or(s.len())
}

/// Snaps an arbitrary byte offset to the closest preceding grapheme boundary.
pub fn snap_to_grapheme(s: &str, byte: usize) -> usize {
    let byte = byte.min(s.len());
    if is_grapheme_boundary(s, byte) {
        byte
    } else {
        prev_grapheme(s, byte)
    }
}

/// Number of grapheme clusters starting before `byte`.
pub fn grapheme_count_before(s: &str, byte: usize) -> usize {
    let byte = byte.min(s.len());
    s.grapheme_indices(true)
        .take_while(|(offset, _)| *offset < byte)
        .count()
}

/// Byte offsets of every grapheme boundary, including 0 and `s.len()`.
pub fn grapheme_offsets(s: &str) -> Vec<usize> {
    let mut offsets: Vec<usize> = s.grapheme_indices(true).map(|(offset, _)| offset).collect();
    if offsets.first() != Some(&0) {
        offsets.insert(0, 0);
    }
    offsets.push(s.len());
    offsets
}

/// Display width in terminal cells (`unicode-width` handles CJK and emoji).
pub fn display_width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Display column of a byte offset. `byte` is snapped first.
pub fn display_col_at(s: &str, byte: usize) -> usize {
    let byte = snap_to_grapheme(s, byte);
    display_width(&s[..byte])
}

/// Byte offset at a display column. For a double-width cluster the cursor is
/// placed at the start of that cluster.
pub fn byte_at_display_col(s: &str, target_col: usize) -> usize {
    let mut col = 0;
    for (offset, grapheme) in s.grapheme_indices(true) {
        if col >= target_col {
            return offset;
        }
        let width = display_width(grapheme);
        if col + width > target_col {
            return offset;
        }
        col += width;
    }
    s.len()
}

/// Expands tabs to tab stops and renders control characters as `^X`.
///
/// Keeping control characters out of terminal output prevents escape-sequence
/// injection from file contents.
pub fn display_text(s: &str, tab_width: usize) -> Cow<'_, str> {
    let tab_width = tab_width.max(1);
    let needs_changes = s.chars().any(|c| {
        c == '\t'
            || (c.is_control() && c != '\n' && c != '\r')
            || c == '\u{00ad}'
    });
    if !needs_changes {
        return Cow::Borrowed(s);
    }

    let mut out = String::with_capacity(s.len() + tab_width);
    let mut col = 0;
    for c in s.chars() {
        match c {
            '\t' => {
                let spaces = tab_width - (col % tab_width);
                out.extend(std::iter::repeat_n(' ', spaces));
                col += spaces;
            }
            c if c.is_control() => {
                let visible = control_repr(c);
                out.push_str(visible);
                col += visible.len();
            }
            '\u{00ad}' => {
                // Soft hyphens have zero width and no visible glyph.
            }
            c => {
                out.push(c);
                col += display_width(&c.to_string());
            }
        }
    }
    Cow::Owned(out)
}

fn control_repr(c: char) -> &'static str {
    match c as u32 {
        0..=31 => {
            const NAMES: [&str; 32] = [
                "^@", "^A", "^B", "^C", "^D", "^E", "^F", "^G", "^H", "^I", "^J", "^K", "^L",
                "^M", "^N", "^O", "^P", "^Q", "^R", "^S", "^T", "^U", "^V", "^W", "^X", "^Y",
                "^Z", "^[", "^\\", "^]", "^^", "^_",
            ];
            NAMES[c as usize]
        }
        127 => "^?",
        _ => "\u{fffd}",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grapheme_boundaries_handle_combining_marks() {
        let s = "e\u{0301}xy";
        assert!(is_grapheme_boundary(s, 0));
        assert!(!is_grapheme_boundary(s, 1));
        assert!(is_grapheme_boundary(s, 3));
        assert_eq!(prev_grapheme(s, 1), 0);
        assert_eq!(next_grapheme(s, 0), 3);
        assert_eq!(snap_to_grapheme(s, 1), 0);
        assert_eq!(grapheme_count_before(s, s.len()), 3);
    }

    #[test]
    fn wide_characters_occupy_two_cells() {
        assert_eq!(display_width("日本"), 4);
        let s = "a界b";
        assert_eq!(display_col_at(s, s.len()), 4);
        assert_eq!(display_col_at(s, 2), 1);
        assert_eq!(byte_at_display_col(s, 1), 1);
        assert_eq!(byte_at_display_col(s, 2), 1);
        assert_eq!(byte_at_display_col(s, 3), 4);
    }

    #[test]
    fn control_characters_are_sanitized() {
        assert_eq!(display_text("a\tb", 4), "a   b");
        assert_eq!(display_text("\u{0001}\u{007f}", 4), "^A^?");
        assert_eq!(display_text("plain", 4), "plain");
    }
}
