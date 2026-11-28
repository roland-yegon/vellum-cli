//! Key-to-action mapping across editing modes.

pub mod commands;
pub mod keybindings;

pub use commands::*;
pub use keybindings::{KeyBindings, KeySpec, parse_key};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use editor::SelectionKind;

use crate::editor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    Visual(SelectionKind),
    Prompt(PromptKind),
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Insert => "INSERT",
            Self::Visual(SelectionKind::Char) => "VISUAL",
            Self::Visual(SelectionKind::Line) => "VISUAL LINE",
            Self::Prompt(_) => "COMMAND",
        }
    }
}

#[derive(Debug, Default)]
pub struct Pending {
    pub count: usize,
    pub operator: Option<Operator>,
    pub awaiting_replace: bool,
    pub g_pending: bool,
}

impl Pending {
    pub fn take_count(&mut self) -> usize {
        let count = self.count.max(1);
        self.count = 0;
        count
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyResult {
    Action(Action),
    /// Printable text to insert in Insert mode.
    Text(char),
    None,
}

impl KeyResult {
    fn action(action: Action) -> Self {
        Self::Action(action)
    }

    fn motion(motion: Motion, count: usize) -> Self {
        Self::action(Action::Motion(motion, count))
    }
}

fn is_plain_char(key: KeyEvent) -> Option<char> {
    match key.code {
        KeyCode::Char(c)
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            Some(c)
        }
        _ => None,
    }
}

fn motion_for_char(c: char) -> Option<Motion> {
    Some(match c {
        'h' => Motion::Left,
        'j' => Motion::Down,
        'k' => Motion::Up,
        'l' => Motion::Right,
        'w' => Motion::Word,
        'b' => Motion::WordBack,
        'e' => Motion::WordEnd,
        '0' => Motion::LineStart,
        '^' => Motion::FirstNonBlank,
        '$' => Motion::LineEnd,
        'G' => Motion::DocEnd,
        _ => return None,
    })
}

fn motion_for_key(key: KeyEvent) -> Option<Motion> {
    Some(match key.code {
        KeyCode::Left => Motion::Left,
        KeyCode::Down => Motion::Down,
        KeyCode::Up => Motion::Up,
        KeyCode::Right => Motion::Right,
        KeyCode::Home => Motion::LineStart,
        KeyCode::End => Motion::LineEnd,
        KeyCode::PageUp => Motion::PageUp,
        KeyCode::PageDown => Motion::PageDown,
        KeyCode::Enter => Motion::Down,
        KeyCode::Backspace => Motion::Left,
        KeyCode::Tab => Motion::Right,
        _ => return None,
    })
}

/// Maps a key event to an action, updating pending counts/operators.
pub fn map_key(
    mode: Mode,
    key: KeyEvent,
    pending: &mut Pending,
    bindings: &KeyBindings,
) -> KeyResult {
    if let Some(action) = bindings.action_for(key) {
        pending.clear();
        return KeyResult::Action(action);
    }

    match mode {
        Mode::Normal => map_normal(key, pending),
        Mode::Insert => map_insert(key),
        Mode::Visual(_) => map_visual(key, pending),
        Mode::Prompt(_) => map_prompt(key),
    }
}

fn map_normal(key: KeyEvent, pending: &mut Pending) -> KeyResult {
    if pending.awaiting_replace {
        pending.awaiting_replace = false;
        return is_plain_char(key)
            .map(|c| KeyResult::action(Action::ReplaceChar(c)))
            .unwrap_or(KeyResult::None);
    }

    if let Some(c) = is_plain_char(key) {
        if c.is_ascii_digit() {
            if c != '0' || pending.count > 0 {
                pending.count = pending
                    .count
                    .saturating_mul(10)
                    .saturating_add(c.to_digit(10).unwrap_or(0) as usize);
            }
            return KeyResult::None;
        }
    }

    if key.code == KeyCode::Esc {
        pending.clear();
        return KeyResult::action(Action::Cancel);
    }

    if key.modifiers.contains(KeyModifiers::CONTROL) {
        if let KeyCode::Char(c) = key.code {
            return match c.to_ascii_lowercase() {
                'd' | 'f' => KeyResult::motion(Motion::PageDown, pending.take_count()),
                'u' | 'b' => KeyResult::motion(Motion::PageUp, pending.take_count()),
                'r' => {
                    pending.clear();
                    KeyResult::action(Action::Redo)
                }
                's' => {
                    pending.clear();
                    KeyResult::action(Action::Command(Command::Write(None)))
                }
                'h' => {
                    pending.clear();
                    KeyResult::action(Action::ClearSearch)
                }
                _ => KeyResult::None,
            };
        }
    }

    let Some(c) = is_plain_char(key) else {
        return motion_for_key(key).map_or(KeyResult::None, |motion| {
            KeyResult::motion(motion, pending.take_count())
        });
    };

    // Operator-pending mappings.
    if let Some(operator) = pending.operator {
        if pending.g_pending {
            pending.clear();
            return KeyResult::action(Action::Operator(operator, Motion::DocStart, 1));
        }
        if c == 'g' {
            pending.g_pending = true;
            return KeyResult::None;
        }
        let motion = if c == operator_char(operator) {
            Motion::Line
        } else {
            match motion_for_char(c) {
                Some(motion) => motion,
                None => {
                    pending.clear();
                    return KeyResult::None;
                }
            }
        };
        let count = pending.take_count();
        pending.operator = None;
        return KeyResult::action(Action::Operator(operator, motion, count));
    }

    if pending.g_pending {
        pending.g_pending = false;
        if c == 'g' {
            let count = pending.take_count();
            return KeyResult::motion(Motion::DocStart, count);
        }
    }

    let count = pending.take_count();
    match c {
        'i' => KeyResult::action(Action::EnterInsert(InsertAt::BeforeCursor)),
        'I' => KeyResult::action(Action::EnterInsert(InsertAt::LineStart)),
        'a' => KeyResult::action(Action::EnterInsert(InsertAt::AfterCursor)),
        'A' => KeyResult::action(Action::EnterInsert(InsertAt::LineEnd)),
        'o' => KeyResult::action(Action::EnterInsert(InsertAt::NewLineBelow)),
        'O' => KeyResult::action(Action::EnterInsert(InsertAt::NewLineAbove)),
        'x' => KeyResult::action(Action::Operator(Operator::Delete, Motion::Right, count)),
        'X' => KeyResult::action(Action::Operator(Operator::Delete, Motion::Left, count)),
        'D' => KeyResult::action(Action::Operator(Operator::Delete, Motion::LineEnd, count)),
        'C' => KeyResult::action(Action::Operator(Operator::Change, Motion::LineEnd, count)),
        's' => KeyResult::action(Action::Operator(Operator::Change, Motion::Right, count)),
        'd' => {
            pending.operator = Some(Operator::Delete);
            pending.count = count;
            KeyResult::None
        }
        'c' => {
            pending.operator = Some(Operator::Change);
            pending.count = count;
            KeyResult::None
        }
        'y' => {
            pending.operator = Some(Operator::Yank);
            pending.count = count;
            KeyResult::None
        }
        'r' => {
            pending.awaiting_replace = true;
            KeyResult::None
        }
        'p' => KeyResult::action(Action::PasteAfter),
        'P' => KeyResult::action(Action::PasteBefore),
        'u' => KeyResult::action(Action::Undo),
        '.' => KeyResult::action(Action::RepeatLastChange),
        'v' => KeyResult::action(Action::EnterVisual(SelectionKind::Char)),
        'V' => KeyResult::action(Action::EnterVisual(SelectionKind::Line)),
        '/' => KeyResult::action(Action::Prompt(PromptKind::SearchForward)),
        '?' => KeyResult::action(Action::Prompt(PromptKind::SearchBackward)),
        ':' => KeyResult::action(Action::Prompt(PromptKind::Command)),
        'n' => KeyResult::action(Action::NextMatch),
        'N' => KeyResult::action(Action::PreviousMatch),
        'g' => {
            pending.g_pending = true;
            pending.count = count;
            KeyResult::None
        }
        _ => motion_for_char(c).map_or(KeyResult::None, |motion| KeyResult::motion(motion, count)),
    }
}

fn operator_char(operator: Operator) -> char {
    match operator {
        Operator::Delete => 'd',
        Operator::Change => 'c',
        Operator::Yank => 'y',
    }
}

fn map_insert(key: KeyEvent) -> KeyResult {
    if key.code == KeyCode::Esc
        || (key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c')))
    {
        return KeyResult::action(Action::ExitInsert);
    }
    match key.code {
        KeyCode::Enter => KeyResult::action(Action::InsertNewline),
        KeyCode::Backspace => KeyResult::action(Action::Backspace),
        KeyCode::Delete => KeyResult::action(Action::DeleteForward),
        KeyCode::Tab => KeyResult::action(Action::InsertChar('\t')),
        _ => match motion_for_key(key) {
            Some(motion) => KeyResult::motion(motion, 1),
            None => is_plain_char(key)
                .filter(|c| *c != '\t')
                .map_or(KeyResult::None, KeyResult::Text),
        },
    }
}

fn map_visual(key: KeyEvent, pending: &mut Pending) -> KeyResult {
    if pending.awaiting_replace {
        pending.awaiting_replace = false;
        return is_plain_char(key)
            .map(|c| KeyResult::action(Action::ReplaceSelection(c)))
            .unwrap_or(KeyResult::None);
    }
    if key.code == KeyCode::Esc
        || (key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c')))
    {
        pending.clear();
        return KeyResult::action(Action::ExitVisual);
    }
    if let Some(motion) = motion_for_key(key) {
        return KeyResult::motion(motion, 1);
    }
    let Some(c) = is_plain_char(key) else {
        return KeyResult::None;
    };
    if c.is_ascii_digit() {
        pending.count = pending
            .count
            .saturating_mul(10)
            .saturating_add(c.to_digit(10).unwrap_or(0) as usize);
        return KeyResult::None;
    }
    if pending.g_pending {
        pending.g_pending = false;
        if c == 'g' {
            return KeyResult::motion(Motion::DocStart, 1);
        }
    }
    if c == 'g' {
        pending.g_pending = true;
        return KeyResult::None;
    }
    match c {
        'h' | 'j' | 'k' | 'l' | 'w' | 'b' | 'e' | '0' | '^' | '$' | 'G' => motion_for_char(c)
            .map_or(KeyResult::None, |motion| {
                KeyResult::motion(motion, pending.take_count())
            }),
        'd' | 'x' => KeyResult::action(Action::DeleteSelection),
        'c' | 's' => KeyResult::action(Action::ChangeSelection),
        'y' => KeyResult::action(Action::YankSelection),
        'r' => {
            pending.awaiting_replace = true;
            KeyResult::None
        }
        _ => KeyResult::None,
    }
}

fn map_prompt(key: KeyEvent) -> KeyResult {
    if key.code == KeyCode::Esc
        || (key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c')))
    {
        return KeyResult::action(Action::PromptCancel);
    }
    match key.code {
        KeyCode::Enter => KeyResult::action(Action::PromptAccept),
        KeyCode::Backspace => KeyResult::action(Action::PromptBackspace),
        KeyCode::Left => KeyResult::action(Action::PromptLeft),
        KeyCode::Right => KeyResult::action(Action::PromptRight),
        KeyCode::Up => KeyResult::action(Action::PromptHistory(true)),
        KeyCode::Down => KeyResult::action(Action::PromptHistory(false)),
        _ => is_plain_char(key).map_or(KeyResult::None, |c| {
            KeyResult::action(Action::PromptChar(c))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
    }

    #[test]
    fn normal_counts_and_operators() {
        let bindings = KeyBindings::default();
        let mut pending = Pending::default();
        assert_eq!(
            map_key(Mode::Normal, key('2'), &mut pending, &bindings),
            KeyResult::None
        );
        assert_eq!(pending.count, 2);
        assert_eq!(
            map_key(Mode::Normal, key('d'), &mut pending, &bindings),
            KeyResult::None
        );
        assert_eq!(pending.operator, Some(Operator::Delete));
        assert_eq!(
            map_key(Mode::Normal, key('d'), &mut pending, &bindings),
            KeyResult::action(Action::Operator(Operator::Delete, Motion::Line, 2))
        );
        assert_eq!(pending.count, 0);
    }

    #[test]
    fn gg_maps_to_document_start() {
        let bindings = KeyBindings::default();
        let mut pending = Pending::default();
        map_key(Mode::Normal, key('g'), &mut pending, &bindings);
        assert_eq!(
            map_key(Mode::Normal, key('g'), &mut pending, &bindings),
            KeyResult::motion(Motion::DocStart, 1)
        );
    }

    #[test]
    fn insert_mode_yields_printable_text() {
        let bindings = KeyBindings::default();
        let mut pending = Pending::default();
        assert_eq!(
            map_key(Mode::Insert, key('é'), &mut pending, &bindings),
            KeyResult::Text('é')
        );
        assert_eq!(
            map_key(
                Mode::Insert,
                KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
                &mut pending,
                &bindings
            ),
            KeyResult::action(Action::ExitInsert)
        );
    }

    #[test]
    fn huge_counts_saturate_without_overflow() {
        let bindings = KeyBindings::default();
        let digits = "99999999999999999999";
        let mut normal = Pending::default();
        for digit in digits.chars() {
            map_key(Mode::Normal, key(digit), &mut normal, &bindings);
        }
        assert_eq!(normal.count, usize::MAX);

        let mut visual = Pending::default();
        for digit in digits.chars() {
            map_key(
                Mode::Visual(SelectionKind::Char),
                key(digit),
                &mut visual,
                &bindings,
            );
        }
        assert_eq!(visual.count, usize::MAX);
    }

    #[test]
    fn visual_repeat_maps_to_linewise() {
        let bindings = KeyBindings::default();
        let mut pending = Pending::default();
        map_key(Mode::Normal, key('V'), &mut pending, &bindings);
        assert_eq!(
            map_key(
                Mode::Visual(SelectionKind::Line),
                key('y'),
                &mut pending,
                &bindings
            ),
            KeyResult::action(Action::YankSelection)
        );
    }
}
