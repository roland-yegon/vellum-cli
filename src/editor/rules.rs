//! Central rules for typed pairs and indentation.
//!
//! Keeping these decisions here means the input layer only maps keys to
//! actions, while `App` applies one consistent policy for every insertion.

use super::text;

/// Values from the configuration that affect typed editing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditSettings {
    pub auto_pairs: bool,
    pub auto_indent: bool,
    pub expand_tabs: bool,
    pub tab_width: usize,
}

impl EditSettings {
    pub fn new(auto_pairs: bool, auto_indent: bool, expand_tabs: bool, tab_width: usize) -> Self {
        Self {
            auto_pairs,
            auto_indent,
            expand_tabs,
            tab_width: tab_width.max(1),
        }
    }
}

/// The character inserted after `ch` when an opening pair is typed.
pub fn closing_pair(ch: char) -> Option<char> {
    match ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' => Some('"'),
        '\'' => Some('\''),
        _ => None,
    }
}

/// `true` for a character that can step over an existing matching character.
pub fn is_closer(ch: char) -> bool {
    is_bracket_closer(ch) || matches!(ch, '"' | '\'')
}

/// `true` for closers that trigger a one-level dedent on a blank line.
pub fn is_bracket_closer(ch: char) -> bool {
    matches!(ch, ')' | ']' | '}')
}

fn single_char(cluster: &str) -> Option<char> {
    let mut chars = cluster.chars();
    let ch = chars.next()?;
    chars.next().is_none().then_some(ch)
}

fn cluster_at(s: &str, byte: usize) -> Option<&str> {
    if byte >= s.len() {
        return None;
    }
    let end = text::next_grapheme(s, byte);
    Some(&s[byte..end])
}

fn cluster_before(s: &str, byte: usize) -> Option<&str> {
    let start = text::prev_grapheme(s, byte);
    (start < byte).then(|| &s[start..byte])
}

fn wordish(cluster: Option<&str>) -> bool {
    cluster
        .and_then(single_char)
        .is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
}

/// Whether typing `ch` should insert a matching character after the cursor.
pub fn should_auto_pair(ch: char, line: &str, byte: usize, settings: EditSettings) -> bool {
    if !settings.auto_pairs || closing_pair(ch).is_none() {
        return false;
    }
    if should_skip_closing(ch, line, byte, settings) {
        return false;
    }
    if matches!(ch, '"' | '\'')
        && wordish(cluster_before(line, byte))
        && wordish(cluster_at(line, byte))
    {
        // A quote between two word characters is inside a word: a contraction
        // such as `don't`, or text embedded in an identifier. At a word
        // boundary (including before text or after a completed word) a quote
        // still opens a pair.
        return false;
    }
    true
}

/// Whether typing `ch` should step over the character already at the cursor.
pub fn should_skip_closing(ch: char, line: &str, byte: usize, settings: EditSettings) -> bool {
    settings.auto_pairs && is_closer(ch) && cluster_at(line, byte).and_then(single_char) == Some(ch)
}

/// The byte range of an empty pair immediately around the cursor.
pub fn pair_span(line: &str, byte: usize, settings: EditSettings) -> Option<(usize, usize)> {
    if !settings.auto_pairs {
        return None;
    }
    let start = text::prev_grapheme(line, byte);
    let opener = single_char(cluster_before(line, byte)?)?;
    let closer = closing_pair(opener)?;
    let end = text::next_grapheme(line, byte);
    (single_char(cluster_at(line, byte)?) == Some(closer)).then_some((start, end))
}

/// Text needed to split an empty pair onto three indented lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairSplit {
    pub start: usize,
    pub end: usize,
    pub opener: String,
    pub closer: String,
    pub inner_indent: String,
    pub closing_indent: String,
}

/// The empty pair around `byte`, expanded for Enter. Returns `None` when the
/// cursor is not between an empty pair or pairs are disabled. Indentation is
/// empty when `auto_indent` is off; otherwise the closer returns to the
/// indentation of the line containing the opener.
pub fn pair_split(line: &str, byte: usize, settings: EditSettings) -> Option<PairSplit> {
    let (start, end) = pair_span(line, byte, settings)?;
    let opener = cluster_at(line, start)?.to_owned();
    let closer = cluster_at(line, text::prev_grapheme(line, end))?.to_owned();
    if !closer.chars().next().is_some_and(is_bracket_closer) {
        // Quotes are inline text, not blocks to expand onto three lines.
        return None;
    }
    let base = leading_whitespace(line);
    let (inner_indent, closing_indent) = if settings.auto_indent {
        (next_indent(base, settings), base.to_owned())
    } else {
        (String::new(), String::new())
    };
    Some(PairSplit {
        start,
        end,
        opener,
        closer,
        inner_indent,
        closing_indent,
    })
}

/// Leading whitespace of a line, used as the base for automatic indentation.
pub fn leading_whitespace(line: &str) -> &str {
    let end = line
        .char_indices()
        .find(|(_, ch)| !ch.is_whitespace())
        .map_or(line.len(), |(byte, _)| byte);
    &line[..end]
}

/// Whether everything up to the cursor is indentation.
pub fn is_indent_only(prefix: &str) -> bool {
    prefix.chars().all(|ch| ch.is_whitespace())
}

/// Whether the text before the cursor just opened a block or pair.
pub fn opened_block_before_cursor(before_cursor: &str) -> bool {
    before_cursor
        .trim_end()
        .chars()
        .next_back()
        .is_some_and(|ch| matches!(ch, '{' | '(' | '['))
}

/// One indentation level, following the existing style where possible.
pub fn indent_unit(indent: &str, settings: EditSettings) -> String {
    let tabs = indent.bytes().filter(|byte| *byte == b'\t').count();
    let spaces = indent.bytes().filter(|byte| *byte == b' ').count();
    let tab_width = settings.tab_width.max(1);
    if tabs > 0 && spaces == 0 {
        return "\t".to_owned();
    }
    if spaces > 0 && tabs == 0 {
        let width = text::display_width_with_tab(indent, tab_width);
        return " ".repeat(tab_width - width % tab_width);
    }
    if settings.expand_tabs {
        " ".repeat(tab_width)
    } else {
        "\t".to_owned()
    }
}

/// The current indentation plus one level, without mixing tabs and spaces.
pub fn next_indent(indent: &str, settings: EditSettings) -> String {
    format!("{indent}{}", indent_unit(indent, settings))
}

/// Byte length of the indentation left after removing one level.
pub fn dedent_len(indent: &str, settings: EditSettings) -> usize {
    if indent.is_empty() {
        return 0;
    }
    if indent.ends_with('\t') {
        return indent.len() - 1;
    }
    let tab_width = settings.tab_width.max(1);
    let width = text::display_width_with_tab(indent, tab_width);
    let columns = if width % tab_width == 0 {
        tab_width.min(width)
    } else {
        width % tab_width
    };
    let mut new_len = indent.len();
    for (removed, (byte, _)) in indent.char_indices().rev().enumerate() {
        if removed >= columns {
            break;
        }
        new_len = byte;
    }
    new_len
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> EditSettings {
        EditSettings::new(true, true, true, 4)
    }

    #[test]
    fn required_pairs_are_closed() {
        for (open, close) in [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')] {
            assert_eq!(closing_pair(open), Some(close));
            assert!(should_auto_pair(open, "", 0, settings()));
        }
    }

    #[test]
    fn quotes_inside_words_are_not_pairs() {
        assert!(!should_auto_pair('\'', "dont", 1, settings()));
        assert!(!should_auto_pair('\'', "can", 2, settings()));
        assert!(!should_auto_pair('"', "ab", 1, settings()));
        assert!(should_auto_pair('"', "say ", 4, settings()));
    }

    #[test]
    fn quotes_open_at_word_boundaries() {
        assert!(should_auto_pair('"', "hello", 0, settings()));
        assert!(should_auto_pair('"', "say", 3, settings()));
        assert!(should_auto_pair('"', "say hello", 3, settings()));
        assert!(should_auto_pair('"', "say, next", 4, settings()));
        assert!(should_auto_pair('\'', "hello", 0, settings()));
        assert!(should_auto_pair('\'', "words", 5, settings()));
        assert!(should_auto_pair('\'', "after ", 6, settings()));
    }

    #[test]
    fn only_closers_step_over_existing_characters() {
        assert!(should_skip_closing(')', "()", 1, settings()));
        assert!(should_skip_closing('"', "\"\"", 1, settings()));
        assert!(!should_skip_closing('(', "()", 1, settings()));
        assert!(!should_skip_closing(')', "(x)", 1, settings()));
    }

    #[test]
    fn backspace_span_matches_an_empty_pair() {
        assert_eq!(pair_span("()", 1, settings()), Some((0, 2)));
        assert_eq!(pair_span("\"\"", 1, settings()), Some((0, 2)));
        assert_eq!(pair_span("(x)", 1, settings()), None);
        assert_eq!(
            pair_span("()", 1, EditSettings::new(false, true, true, 4)),
            None
        );
    }

    #[test]
    fn pair_split_uses_the_opening_indentation() {
        let split = pair_split("    {}", 5, settings()).unwrap();
        assert_eq!((split.start, split.end), (4, 6));
        assert_eq!((split.opener.as_str(), split.closer.as_str()), ("{", "}"));
        assert_eq!(split.inner_indent, "        ");
        assert_eq!(split.closing_indent, "    ");

        let split = pair_split("{[]}", 2, settings()).unwrap();
        assert_eq!((split.start, split.end), (1, 3));
        assert_eq!((split.opener.as_str(), split.closer.as_str()), ("[", "]"));
        assert_eq!(split.inner_indent, "    ");
        assert_eq!(split.closing_indent, "");

        let no_indent = EditSettings::new(true, false, true, 4);
        let split = pair_split("    ()", 5, no_indent).unwrap();
        assert_eq!(split.inner_indent, "");
        assert_eq!(split.closing_indent, "");

        assert!(pair_split("(x)", 1, settings()).is_none());
        assert!(pair_split("{}", 0, settings()).is_none());
        assert!(pair_split("\"\"", 1, settings()).is_none());
        assert!(pair_split("{}", 1, EditSettings::new(false, true, true, 4)).is_none());
    }

    #[test]
    fn opening_brackets_request_an_extra_level() {
        for line in ["{", "if x {  ", "foo(", "arr["] {
            assert!(opened_block_before_cursor(line), "{line:?}");
        }
        for line in ["", "foo", "foo)", "foo }"] {
            assert!(!opened_block_before_cursor(line), "{line:?}");
        }
    }

    #[test]
    fn generated_indent_follows_existing_style_and_tab_width() {
        assert_eq!(indent_unit("", settings()), "    ");
        assert_eq!(
            indent_unit("", EditSettings::new(true, true, false, 4)),
            "\t"
        );
        assert_eq!(indent_unit("    ", settings()), "    ");
        assert_eq!(indent_unit("  ", settings()), "  ");
        assert_eq!(indent_unit("\t", settings()), "\t");
        assert_eq!(next_indent("  ", settings()), "    ");
    }

    #[test]
    fn dedent_removes_one_visual_level() {
        assert_eq!(dedent_len("        ", settings()), 4);
        assert_eq!(dedent_len("      ", settings()), 4);
        assert_eq!(dedent_len("    ", settings()), 0);
        assert_eq!(dedent_len("\t\t", settings()), 1);
        assert_eq!(dedent_len("\t", settings()), 0);
        assert_eq!(dedent_len("", settings()), 0);
    }
}
