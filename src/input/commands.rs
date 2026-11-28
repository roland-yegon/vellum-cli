//! Unified editor actions and command-line parsing.

use crate::editor::SelectionKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    Word,
    WordBack,
    WordEnd,
    LineStart,
    FirstNonBlank,
    LineEnd,
    DocStart,
    DocEnd,
    PageUp,
    PageDown,
    /// Whole line, used by `dd`, `cc`, `yy`.
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Delete,
    Change,
    Yank,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertAt {
    BeforeCursor,
    LineStart,
    AfterCursor,
    LineEnd,
    NewLineBelow,
    NewLineAbove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptKind {
    Command,
    SearchForward,
    SearchBackward,
    SaveAs,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Motion(Motion, usize),
    Operator(Operator, Motion, usize),
    EnterInsert(InsertAt),
    ExitInsert,
    EnterVisual(SelectionKind),
    ExitVisual,
    InsertChar(char),
    InsertNewline,
    Backspace,
    DeleteForward,
    ReplaceChar(char),
    PasteAfter,
    PasteBefore,
    YankSelection,
    DeleteSelection,
    ChangeSelection,
    ReplaceSelection(char),
    CopyClipboard,
    Undo,
    Redo,
    RepeatLastChange,
    NextMatch,
    PreviousMatch,
    ClearSearch,
    Prompt(PromptKind),
    PromptAccept,
    PromptCancel,
    PromptChar(char),
    PromptBackspace,
    PromptLeft,
    PromptRight,
    PromptHistory(bool),
    Command(Command),
    Cancel,
    Refresh,
}

impl Action {
    /// Whether this action changes document text (used for `.` repeat).
    pub fn is_mutation(&self) -> bool {
        matches!(
            self,
            Self::Operator(Operator::Delete | Operator::Change, _, _)
                | Self::InsertChar(_)
                | Self::InsertNewline
                | Self::Backspace
                | Self::DeleteForward
                | Self::ReplaceChar(_)
                | Self::PasteAfter
                | Self::PasteBefore
                | Self::DeleteSelection
                | Self::ChangeSelection
                | Self::ReplaceSelection(_)
                | Self::Command(Command::Substitute { .. })
        )
    }

    /// Named actions that may be remapped in the configuration file.
    pub fn from_name(name: &str) -> Option<Self> {
        let action = match name.trim().to_ascii_lowercase().as_str() {
            "save" => Self::Command(Command::Write(None)),
            "save_as" => Self::Prompt(PromptKind::SaveAs),
            "quit" => Self::Command(Command::Quit(false)),
            "force_quit" => Self::Command(Command::Quit(true)),
            "write_quit" => Self::Command(Command::WriteQuit),
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            "search_next" => Self::NextMatch,
            "search_previous" => Self::PreviousMatch,
            "search" => Self::Prompt(PromptKind::SearchForward),
            "search_backward" => Self::Prompt(PromptKind::SearchBackward),
            "command" => Self::Prompt(PromptKind::Command),
            "copy_clipboard" => Self::CopyClipboard,
            "clear_search" => Self::ClearSearch,
            _ => return None,
        };
        Some(action)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Quit(bool),
    Write(Option<String>),
    WriteQuit,
    Edit(String),
    Substitute {
        query: String,
        replacement: String,
        global: bool,
        all_lines: bool,
    },
    NoHighlight,
    Copy,
    Invalid(String),
}

/// Parses a command typed after `:`. Substitution syntax is
/// `:s/old/new/[g]` and `:%s/old/new/[g]`.
pub fn parse_command(line: &str) -> Command {
    let line = line.trim();
    match line {
        "help" | "h" => Command::Help,
        "q" => Command::Quit(false),
        "q!" => Command::Quit(true),
        "w" => Command::Write(None),
        "wq" | "x" => Command::WriteQuit,
        "noh" | "nohlsearch" => Command::NoHighlight,
        "copy" | "yankclip" => Command::Copy,
        _ => {
            if let Some(rest) = line.strip_prefix("w ") {
                return Command::Write(Some(rest.trim().to_owned()));
            }
            if let Some(rest) = line
                .strip_prefix("e ")
                .or_else(|| line.strip_prefix("edit "))
            {
                return Command::Edit(rest.trim().to_owned());
            }
            if let Some(sub) = parse_substitute(line) {
                return sub;
            }
            Command::Invalid(line.to_owned())
        }
    }
}

fn parse_substitute(line: &str) -> Option<Command> {
    let (all_lines, rest) = match line.strip_prefix("%s") {
        Some(rest) => (true, rest),
        None => line.strip_prefix('s').map(|rest| (false, rest))?,
    };
    let delimiter = rest.chars().next()?;
    if delimiter.is_alphanumeric() {
        return None;
    }
    let body = &rest[delimiter.len_utf8()..];
    let mut parts = body.split(delimiter);
    let query = parts.next()?.to_owned();
    let replacement = parts.next()?.to_owned();
    let flags = parts.next().unwrap_or_default();
    if parts.next().is_some() || flags.chars().any(|c| c != 'g') {
        return None;
    }
    Some(Command::Substitute {
        query,
        replacement,
        global: flags.contains('g'),
        all_lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_commands() {
        assert_eq!(parse_command("help"), Command::Help);
        assert_eq!(parse_command(" h "), Command::Help);
        assert_eq!(parse_command("q"), Command::Quit(false));
        assert_eq!(parse_command("q!"), Command::Quit(true));
        assert_eq!(parse_command(" wq "), Command::WriteQuit);
        assert_eq!(
            parse_command("w /tmp/a b.txt"),
            Command::Write(Some("/tmp/a b.txt".to_owned()))
        );
        assert_eq!(
            parse_command("edit notes.md"),
            Command::Edit("notes.md".to_owned())
        );
    }

    #[test]
    fn parses_substitutions() {
        assert_eq!(
            parse_command("s#foo/bar#baz/qux#g"),
            Command::Substitute {
                query: "foo/bar".into(),
                replacement: "baz/qux".into(),
                global: true,
                all_lines: false,
            }
        );
        assert_eq!(
            parse_command("s/foo/bar/g"),
            Command::Substitute {
                query: "foo".into(),
                replacement: "bar".into(),
                global: true,
                all_lines: false,
            }
        );
        assert_eq!(
            parse_command("%s/a b/c d/"),
            Command::Substitute {
                query: "a b".into(),
                replacement: "c d".into(),
                global: false,
                all_lines: true,
            }
        );
        assert!(matches!(parse_command("s/foo"), Command::Invalid(_)));
        // Confirmation is not implemented; do not pretend to honour `c`.
        assert!(matches!(parse_command("s/foo/bar/c"), Command::Invalid(_)));
    }

    #[test]
    fn named_actions_cover_remappable_commands() {
        assert_eq!(
            Action::from_name("SAVE"),
            Some(Action::Command(Command::Write(None)))
        );
        assert_eq!(Action::from_name("undo"), Some(Action::Undo));
        assert_eq!(Action::from_name("unknown"), None);
    }
}
