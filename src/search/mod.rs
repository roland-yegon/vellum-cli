//! Literal forward/backward search and replacement.
//!
//! Matching is performed on UTF-8 byte offsets that are guaranteed to be
//! character boundaries, so highlighting can slice lines safely. Case
//! insensitive mode folds ASCII only; this keeps byte offsets stable for
//! non-ASCII text.

use std::ops::Range;

use crate::editor::{Buffer, Change, Line, Pos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    /// Byte offset of the first character.
    pub start: Pos,
    /// Exclusive byte offset just past the match.
    pub end: Pos,
}

/// All matches in one line, including overlapping ones. Search relies on
/// overlaps; replacement skips matches that begin before the replacement
/// cursor.
pub fn matches_in_line(line: &str, query: &str, ignore_case: bool) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let query_len = query.len();
    let mut found = Vec::new();
    for (offset, _) in line.char_indices() {
        let Some(candidate) = line.get(offset..offset + query_len) else {
            continue;
        };
        let equal = if ignore_case {
            candidate
                .as_bytes()
                .iter()
                .zip(query.as_bytes())
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
        } else {
            candidate == query
        };
        if equal {
            found.push((offset, offset + query_len));
        }
    }
    found
}

/// First match at or after `from`, wrapping to the start of the document when
/// requested.
pub fn find_next(
    buffer: &Buffer,
    query: &str,
    from: Pos,
    ignore_case: bool,
    wrap: bool,
) -> Option<Match> {
    if query.is_empty() {
        return None;
    }
    let from = buffer.clamp_pos(from);
    for line in from.line..buffer.line_count() {
        for (start, end) in matches_in_line(buffer.line_text(line), query, ignore_case) {
            if line > from.line || start >= from.col {
                return Some(as_match(line, start, end));
            }
        }
    }
    if wrap {
        for line in 0..=from.line {
            for (start, end) in matches_in_line(buffer.line_text(line), query, ignore_case) {
                if line < from.line || start < from.col {
                    return Some(as_match(line, start, end));
                }
            }
        }
    }
    None
}

/// Last match strictly before `from`, wrapping to the end when requested.
pub fn find_previous(
    buffer: &Buffer,
    query: &str,
    from: Pos,
    ignore_case: bool,
    wrap: bool,
) -> Option<Match> {
    if query.is_empty() {
        return None;
    }
    let from = buffer.clamp_pos(from);
    for line in (0..=from.line).rev() {
        let matches = matches_in_line(buffer.line_text(line), query, ignore_case);
        if let Some(&(start, end)) = matches
            .iter()
            .rev()
            .find(|(start, _)| line < from.line || *start < from.col)
        {
            return Some(as_match(line, start, end));
        }
    }
    if wrap {
        for line in (from.line..buffer.line_count()).rev() {
            let matches = matches_in_line(buffer.line_text(line), query, ignore_case);
            if let Some(&(start, end)) = matches
                .iter()
                .rev()
                .find(|(start, _)| line > from.line || *start >= from.col)
            {
                return Some(as_match(line, start, end));
            }
        }
    }
    None
}

fn as_match(line: usize, start: usize, end: usize) -> Match {
    Match {
        start: Pos::new(line, start),
        end: Pos::new(line, end),
    }
}

/// Direction-aware search entry point used by the application.
pub fn find_next_or_previous(
    buffer: &Buffer,
    query: &str,
    from: Pos,
    ignore_case: bool,
    wrap: bool,
    backwards: bool,
) -> Option<Match> {
    if backwards {
        find_previous(buffer, query, from, ignore_case, wrap)
    } else {
        find_next(buffer, query, from, ignore_case, wrap)
    }
}

/// Replaces every match in the given (exclusive) line range.
pub fn replacement_changes(
    buffer: &Buffer,
    query: &str,
    replacement: &str,
    ignore_case: bool,
    lines: Range<usize>,
) -> Vec<Change> {
    replacement_changes_flags(buffer, query, replacement, ignore_case, lines, false)
}

/// Replacement with an optional "first match per line only" mode (`:s` vs
/// `:s/.../g`).
pub fn replacement_changes_flags(
    buffer: &Buffer,
    query: &str,
    replacement: &str,
    ignore_case: bool,
    lines: Range<usize>,
    first_only: bool,
) -> Vec<Change> {
    if query.is_empty() {
        return Vec::new();
    }
    let end = lines.end.min(buffer.line_count());
    let mut changes = Vec::new();
    for line in lines.start.min(end)..end {
        let old = buffer.line(line).unwrap();
        let replaced = replace_in_line(&old.text, query, replacement, ignore_case, first_only);
        if replaced != old.text {
            changes.push(Change::new(
                line,
                vec![old.clone()],
                vec![Line::new(replaced, old.ending)],
            ));
        }
    }
    changes
}

fn replace_in_line(
    text: &str,
    query: &str,
    replacement: &str,
    ignore_case: bool,
    first_only: bool,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end) in matches_in_line(text, query, ignore_case) {
        if start < cursor {
            continue;
        }
        out.push_str(&text[cursor..start]);
        out.push_str(replacement);
        cursor = end;
        if first_only {
            break;
        }
    }
    out.push_str(&text[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer() -> Buffer {
        Buffer::from_text("alpha beta\nalpha gamma\n")
    }

    #[test]
    fn searches_forward_and_backward_with_wrap() {
        let buf = buffer();
        let first = find_next(&buf, "alpha", Pos::new(0, 0), false, true).unwrap();
        assert_eq!(first.start, Pos::new(0, 0));
        let second = find_next(&buf, "alpha", first.end, false, true).unwrap();
        assert_eq!(second.start, Pos::new(1, 0));
        let wrapped = find_next(&buf, "alpha", second.end, false, true).unwrap();
        assert_eq!(wrapped.start, Pos::new(0, 0));
        let previous = find_previous(&buf, "alpha", Pos::new(0, 1), false, true).unwrap();
        assert_eq!(previous.start, Pos::new(0, 0));
        let wrapped_back = find_previous(&buf, "alpha", Pos::new(0, 0), false, true).unwrap();
        assert_eq!(wrapped_back.start, Pos::new(1, 0));
    }

    #[test]
    fn empty_query_never_yields_matches() {
        let buf = buffer();
        assert!(find_next(&buf, "", Pos::default(), false, true).is_none());
        assert!(find_previous(&buf, "", Pos::default(), false, true).is_none());
        assert!(matches_in_line("abc", "", false).is_empty());
    }

    #[test]
    fn overlapping_matches_are_available_to_search() {
        assert_eq!(matches_in_line("aaa", "aa", false), vec![(0, 2), (1, 3)]);
        let buf = Buffer::from_text("aaa");
        let first = find_next(&buf, "aa", Pos::new(0, 0), false, false).unwrap();
        let second = find_next(&buf, "aa", Pos::new(0, 1), false, false).unwrap();
        assert_eq!(first.start, Pos::new(0, 0));
        assert_eq!(second.start, Pos::new(0, 1));
    }

    #[test]
    fn first_only_replacement_skips_overlaps() {
        let buf = Buffer::from_text("aaa");
        let changes = replacement_changes_flags(&buf, "aa", "x", false, 0..1, true);
        let mut buf = buf;
        for change in &changes {
            buf.apply_forward(change);
        }
        assert_eq!(buf.text(), "xa");
    }

    #[test]
    fn case_insensitive_and_unicode_offsets() {
        assert_eq!(
            matches_in_line("Alpha alpha", "alpha", true),
            vec![(0, 5), (6, 11)]
        );
        // Non-ASCII offsets are byte-based and always land on boundaries.
        assert_eq!(
            matches_in_line("Éclair éclair", "éclair", false),
            vec![(8, 15)]
        );
    }

    #[test]
    fn no_wrap_stops_at_document_edges() {
        let buf = buffer();
        assert!(find_next(&buf, "alpha", Pos::new(1, 5), false, false).is_none());
        assert!(find_previous(&buf, "alpha", Pos::new(0, 0), false, false).is_none());
    }

    #[test]
    fn replacement_is_literal_and_preserves_line_endings() {
        let buf = buffer();
        let changes = replacement_changes(&buf, "alpha", "omega", false, 0..1);
        assert_eq!(changes.len(), 1);
        let mut buf = buf;
        buf.apply_forward(&changes[0]);
        assert_eq!(buf.line_text(0), "omega beta");
        assert_eq!(buf.line(0).unwrap().ending, crate::editor::LineEnding::Lf);
    }

    #[test]
    fn global_replacement_covers_all_lines() {
        let buf = buffer();
        let changes = replacement_changes(&buf, "alpha", "x", false, 0..buf.line_count());
        let mut buf = buf;
        for change in &changes {
            buf.apply_forward(change);
        }
        assert_eq!(buf.text(), "x beta\nx gamma\n");
    }
}
