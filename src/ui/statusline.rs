//! Status-line text formatting.

use crate::editor::{LineEnding, Pos, text};

/// Formats a single-line status line, truncating to `width` cells.
#[allow(clippy::too_many_arguments)]
pub fn format(
    mode: &str,
    name: &str,
    modified: bool,
    cursor: Pos,
    total_lines: usize,
    language: &str,
    ending: LineEnding,
    width: usize,
) -> String {
    if width == 0 {
        return String::new();
    }
    let marker = if modified { " [+]" } else { "" };
    let ending = match ending {
        LineEnding::Lf => "LF",
        LineEnding::CrLf => "CRLF",
        LineEnding::None => "EOF",
    };
    let mode = text::display_text(mode, 4);
    let name = text::display_text(name, 4);
    let language = text::display_text(language, 4);
    let right = format!(
        "{}:{}, {}/{}  {} {}",
        cursor.line + 1,
        cursor.col + 1,
        cursor.line + 1,
        total_lines,
        language,
        ending
    );
    let right_width = text::display_width(&right);
    let prefix = format!("-- {mode} -- ");
    let name_budget = width
        .saturating_sub(text::display_width(&prefix) + text::display_width(marker) + right_width);
    let name = text::truncate_display(&name, name_budget);
    let left = format!("{prefix}{name}{marker}");
    let gap = width.saturating_sub(text::display_width(&left) + right_width);
    let line = format!("{left}{}{right}", " ".repeat(gap));
    if text::display_width(&line) > width {
        text::truncate_display(&line, width)
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn includes_mode_name_modified_flag_and_position() {
        let line = format(
            "NORMAL",
            "notes.md",
            true,
            Pos::new(2, 4),
            10,
            "Markdown",
            LineEnding::Lf,
            60,
        );
        assert!(line.contains("-- NORMAL --"));
        assert!(line.contains("notes.md [+]"));
        assert!(line.contains("3:5, 3/10"));
        assert!(text::display_width(&line) <= 60);
    }

    #[test]
    fn handles_a_very_narrow_terminal() {
        let line = format(
            "INSERT",
            "x",
            false,
            Pos::default(),
            1,
            "Plain",
            LineEnding::None,
            6,
        );
        assert!(text::display_width(&line) <= 6);
    }

    #[test]
    fn wide_and_control_characters_in_names_cannot_overflow_the_row() {
        let line = format(
            "NORMAL",
            "界界界\u{001b}[2J",
            true,
            Pos::new(0, 0),
            1,
            "Plain",
            LineEnding::Lf,
            80,
        );
        assert!(text::display_width(&line) <= 80);
        assert!(!line.contains('\u{001b}'));
        assert!(line.contains("^["));
    }
}
