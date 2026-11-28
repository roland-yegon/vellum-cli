//! Status-line text formatting.

use crate::editor::{LineEnding, Pos};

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
    let marker = if modified { " [+]" } else { "" };
    let ending = match ending {
        LineEnding::Lf => "LF",
        LineEnding::CrLf => "CRLF",
        LineEnding::None => "EOF",
    };
    let left = format!("-- {mode} -- {name}{marker}");
    let right = format!(
        "{}:{}, {}/{}  {} {}",
        cursor.line + 1,
        cursor.col + 1,
        cursor.line + 1,
        total_lines,
        language,
        ending
    );
    let gap = width.saturating_sub(left.chars().count() + right.chars().count());
    let mut line = format!("{left}{}{right}", " ".repeat(gap));
    while line.chars().count() > width && width > 0 {
        line.pop();
    }
    line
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
        assert!(line.chars().count() <= 60);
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
        assert!(line.chars().count() <= 6);
    }
}
