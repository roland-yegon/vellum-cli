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
    byte_at_display_col_with_tab(s, target_col, 4)
}

/// Display width in terminal cells after tab expansion and control escaping.
pub fn display_width_with_tab(s: &str, tab_width: usize) -> usize {
    display_width(&display_text(s, tab_width))
}

/// Display column of a byte offset using the same expansion as the renderer.
pub fn display_col_at_with_tab(s: &str, byte: usize, tab_width: usize) -> usize {
    let byte = snap_to_grapheme(s, byte);
    display_width_with_tab(&s[..byte], tab_width)
}

/// Byte offset at a display column, using the same widths as the renderer.
pub fn byte_at_display_col_with_tab(s: &str, target_col: usize, tab_width: usize) -> usize {
    let mut col = 0;
    for (offset, grapheme) in s.grapheme_indices(true) {
        if col >= target_col {
            return offset;
        }
        let width = rendered_cluster_width(grapheme, col, tab_width);
        if col + width > target_col {
            return offset;
        }
        col += width;
    }
    s.len()
}

/// Width of the grapheme cluster at `byte`, including tab stops and escaped
/// control characters.
pub fn grapheme_display_width_at(s: &str, byte: usize, tab_width: usize) -> usize {
    let byte = snap_to_grapheme(s, byte);
    let end = next_grapheme(s, byte);
    let col = display_col_at_with_tab(s, byte, tab_width);
    rendered_cluster_width(&s[byte..end], col, tab_width)
}

fn rendered_cluster_width(cluster: &str, col: usize, tab_width: usize) -> usize {
    if cluster == "\t" {
        let tab_width = tab_width.max(1);
        tab_width - col % tab_width
    } else {
        display_width(&display_text(cluster, tab_width))
    }
}

/// Truncates already sanitised text to at most `max_cols` terminal cells.
pub fn truncate_display(s: &str, max_cols: usize) -> String {
    let mut out = String::new();
    let mut col = 0;
    for (_, cluster) in s.grapheme_indices(true) {
        let width = display_width(cluster);
        if col + width > max_cols {
            break;
        }
        out.push_str(cluster);
        col += width;
    }
    out
}

/// Byte slice of already sanitised text occupying display columns
/// `start_col..start_col + max_cols`. Clusters that straddle the end are
/// omitted so the result never leaves a partial wide glyph.
pub fn visible_slice(s: &str, start_col: usize, max_cols: usize) -> &str {
    let mut col = 0;
    let mut start = 0;
    let mut end = 0;
    for (offset, cluster) in s.grapheme_indices(true) {
        let width = display_width(cluster);
        if col < start_col {
            col += width;
            start = offset + cluster.len();
            end = start;
            continue;
        }
        if max_cols == 0 || col + width > start_col.saturating_add(max_cols) {
            break;
        }
        end = offset + cluster.len();
        col += width;
    }
    &s[start..end]
}

/// Expands tabs to tab stops and renders control characters as `^X`.
///
/// Keeping control characters out of terminal output prevents escape-sequence
/// injection from file contents.
pub fn display_text(s: &str, tab_width: usize) -> Cow<'_, str> {
    let tab_width = tab_width.max(1);
    let needs_changes = s
        .chars()
        .any(|c| c == '\t' || c.is_control() || is_format_char(c) || c == '\u{00ad}');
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
            c if is_format_char(c) => {
                // Bidi controls and zero-width joiners must not affect layout.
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

/// Invisible format characters that can reorder or join surrounding text.
fn is_format_char(c: char) -> bool {
    matches!(c as u32,
        0x202a..=0x202e | 0x2060..=0x2064 | 0x2066..=0x2069 | 0xfeff
    )
}

fn control_repr(c: char) -> &'static str {
    match c as u32 {
        0..=31 => {
            const NAMES: [&str; 32] = [
                "^@", "^A", "^B", "^C", "^D", "^E", "^F", "^G", "^H", "^I", "^J", "^K", "^L", "^M",
                "^N", "^O", "^P", "^Q", "^R", "^S", "^T", "^U", "^V", "^W", "^X", "^Y", "^Z", "^[",
                "^\\", "^]", "^^", "^_",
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

    #[test]
    fn bare_line_controls_are_sanitized() {
        assert_eq!(display_text("A\rB", 4), "A^MB");
        assert_eq!(display_text("A\nB", 4), "A^JB");
    }

    #[test]
    fn invisible_format_characters_are_dropped() {
        assert_eq!(display_text("a\u{202e}b", 4), "ab");
        assert_eq!(display_text("a\u{2060}b", 4), "ab");
    }

    #[test]
    fn display_columns_account_for_tabs_and_controls() {
        assert_eq!(display_col_at_with_tab("\tx", 1, 4), 4);
        assert_eq!(display_col_at_with_tab("\u{0001}x", 1, 4), 2);
        assert_eq!(byte_at_display_col_with_tab("\tx", 4, 4), 1);
        assert_eq!(byte_at_display_col_with_tab("\u{0001}x", 2, 4), 1);
        assert_eq!(grapheme_display_width_at("a界", 1, 4), 2);
    }

    #[test]
    fn truncation_and_visible_slices_count_cells() {
        assert_eq!(truncate_display("界界界", 5), "界界");
        let s = "ab界cd";
        assert_eq!(visible_slice(s, 2, 2), "界");
        assert_eq!(visible_slice(s, 3, 1), "");
        assert_eq!(visible_slice(s, 4, 2), "cd");
    }
}
