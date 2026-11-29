//! Terminal-independent application state machine.

use std::path::{Path, PathBuf};

use crossterm::event::KeyEvent;

use crate::{
    config::{Config, theme::Theme},
    editor::{self, Buffer, Editor, Pos, Selection, rules, text},
    file::{self, FileError, SaveOptions},
    input::{
        Action, Command, Direction, InsertAt, KeyBindings, KeyResult, Mode, Motion, Operator,
        Pending, PromptKind, map_key,
    },
    search::{self, Match},
    syntax::{Highlighter, Language, Token},
    ui::{MessageLog, Viewport},
};

#[derive(Debug)]
struct PromptState {
    kind: PromptKind,
    text: String,
    cursor: usize,
    history: Vec<String>,
    history_index: Option<usize>,
    /// Original Save As path, reused when the lossy prompt text is unchanged.
    path_hint: Option<PathBuf>,
}

impl PromptState {
    fn prefix(&self) -> &'static str {
        match self.kind {
            PromptKind::Command => ":",
            PromptKind::SearchForward => "/",
            PromptKind::SearchBackward => "?",
            PromptKind::SaveAs => "Save as: ",
        }
    }
}

#[derive(Debug, Default)]
struct SearchState {
    query: String,
    enabled: bool,
    /// The match last jumped to; `n`/`N` continue from it.
    current: Option<Match>,
}

/// The editor application. All state changes flow through `handle_key` or
/// `execute`, which makes complete workflows testable without a terminal.
#[derive(Debug)]
pub struct App {
    editor: Editor,
    mode: Mode,
    pending: Pending,
    config: Config,
    bindings: KeyBindings,
    clipboard: String,
    prompt: Option<PromptState>,
    command_history: Vec<String>,
    search_history: Vec<String>,
    messages: MessageLog,
    search: SearchState,
    help: bool,
    viewport: Viewport,
    highlighter: Highlighter,
    last_change: Option<Action>,
    quit: bool,
    insert_typed: bool,
    clipboard_request: Option<String>,
}

impl App {
    pub fn new(config: Config, buffer: Buffer) -> Self {
        let language = buffer.path().map_or(Language::Plain, Language::detect);
        let highlighter = Highlighter::new(language);
        let bindings = KeyBindings::from_config(&config.keymap);
        let mut editor = Editor::new(buffer, config.history_limit);
        editor.set_tab_width(config.tab_width);
        Self {
            editor,
            mode: Mode::Normal,
            pending: Pending::default(),
            config,
            bindings,
            clipboard: String::new(),
            prompt: None,
            command_history: Vec::new(),
            search_history: Vec::new(),
            messages: MessageLog::default(),
            search: SearchState::default(),
            help: false,
            viewport: Viewport::new(),
            highlighter,
            last_change: None,
            quit: false,
            insert_typed: false,
            clipboard_request: None,
        }
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn buffer(&self) -> &Buffer {
        self.editor.buffer()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    fn edit_settings(&self) -> rules::EditSettings {
        rules::EditSettings::new(
            self.config.editing.auto_close_pairs,
            self.config.editing.auto_indent,
            self.config.editing.expand_tabs,
            self.config.tab_width,
        )
    }

    pub fn theme(&self) -> Theme {
        self.config.theme()
    }

    pub fn messages(&self) -> &MessageLog {
        &self.messages
    }

    pub fn help_visible(&self) -> bool {
        self.help
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn viewport_mut(&mut self) -> &mut Viewport {
        &mut self.viewport
    }

    pub fn highlighter(&self) -> &Highlighter {
        &self.highlighter
    }

    pub fn highlighter_mut(&mut self) -> &mut Highlighter {
        &mut self.highlighter
    }

    /// Tokenises a line while borrowing the two required fields separately.
    pub fn tokens_for_line(&mut self, line: usize) -> Vec<Token> {
        let buffer = self.editor.buffer();
        self.highlighter.tokens(buffer, line)
    }

    pub fn search_query(&self) -> &str {
        &self.search.query
    }

    pub fn search_highlighting(&self) -> bool {
        self.search.enabled && self.config.search.highlight && !self.search.query.is_empty()
    }

    /// Position of the match that `n`/`N` will continue from.
    pub fn current_match(&self) -> Option<Pos> {
        self.search.current.map(|found| found.start)
    }

    pub fn prompt(&self) -> Option<(&str, usize)> {
        self.prompt
            .as_ref()
            .map(|prompt| (prompt.text.as_str(), prompt.cursor))
    }

    pub fn prompt_prefix(&self) -> Option<&'static str> {
        self.prompt.as_ref().map(PromptState::prefix)
    }

    pub fn should_quit(&self) -> bool {
        self.quit
    }

    pub fn request_quit(&mut self) {
        self.quit = true;
    }

    pub fn take_clipboard_request(&mut self) -> Option<String> {
        self.clipboard_request.take()
    }

    /// Recomputes the viewport for the available editing area.
    pub fn update_viewport(&mut self, rows: usize, cols: usize) {
        self.viewport.rows = rows;
        self.viewport.cols = cols;
        let line = self.editor.buffer().line_text(self.editor.pos().line);
        let col = text::display_col_at_with_tab(line, self.editor.pos().col, self.config.tab_width);
        let width =
            text::grapheme_display_width_at(line, self.editor.pos().col, self.config.tab_width);
        self.viewport
            .ensure_visible(self.editor.pos().line, col, width);
    }

    /// Handles one key event.
    pub fn handle_key(&mut self, key: KeyEvent) {
        if self.help {
            // The help overlay is modal: any key returns to the editor.
            self.help = false;
            return;
        }
        let result = map_key(self.mode, key, &mut self.pending, &self.bindings);
        match result {
            KeyResult::Action(action) => self.execute(action),
            KeyResult::Text(ch) => self.execute(Action::InsertChar(ch)),
            KeyResult::None => {}
        }
    }

    /// Handles a bracketed paste according to the active mode.
    pub fn handle_paste(&mut self, pasted: &str) {
        if self.help {
            self.help = false;
            return;
        }
        if pasted.is_empty() {
            return;
        }
        match self.mode {
            Mode::Prompt(_) => {
                self.prompt_insert(pasted);
                return;
            }
            Mode::Insert => {
                let pos = self.editor.pos();
                let had_open_change = self.editor.has_open_change();
                if !had_open_change {
                    self.editor.begin_change();
                }
                self.insert_pasted_text(pos, pasted);
                if !had_open_change {
                    self.editor.commit_change();
                }
            }
            Mode::Normal => {
                // Normal mode uses the same rules as the `p` command instead
                // of silently injecting arbitrary text at the cursor.
                self.clipboard = pasted.to_owned();
                self.paste(true);
                self.messages.info(format!("Pasted {} bytes", pasted.len()));
            }
            Mode::Visual(_) => {
                self.paste_over_selection(pasted);
                return;
            }
        }
        self.invalidate_edits(0);
        self.search.current = None;
    }

    fn insert_pasted_text(&mut self, pos: Pos, pasted: &str) {
        self.editor.insert_text(pos, pasted);
        self.editor.cursor_mut().pos = self.end_pos_after_insert(pos, pasted);
        self.insert_typed = matches!(self.mode, Mode::Insert);
    }

    fn paste_over_selection(&mut self, pasted: &str) {
        let Some((start, end)) = self.selection_range() else {
            return;
        };
        self.editor.perform(|editor| {
            editor.delete_text(start, end);
            editor.insert_text(start, pasted);
        });
        self.editor.cursor_mut().pos = self.end_pos_after_insert(start, pasted);
        self.editor.set_selection(None);
        self.mode = Mode::Normal;
        self.insert_typed = false;
        self.invalidate_edits(start.line);
        self.search.current = None;
        self.messages
            .info(format!("Pasted {} bytes over selection", pasted.len()));
    }

    /// Executes an action directly (also used by integration tests).
    pub fn execute(&mut self, action: Action) {
        let mutation = action.is_mutation();
        let repeat = matches!(action, Action::RepeatLastChange);
        let repeated_mutation = if repeat {
            self.last_change
                .as_ref()
                .is_some_and(|action| action.is_mutation())
        } else {
            false
        };
        let remembered = action.clone();
        self.dispatch(action);
        if mutation && !repeat {
            // The exact action is remembered for `.`; cursor-relative motions
            // are re-evaluated when it is replayed.
            self.last_change = Some(remembered);
        }
        if mutation || repeated_mutation {
            let line = self.editor.pos().line;
            self.invalidate_edits(line);
            self.search.current = None;
        }
    }

    fn dispatch(&mut self, action: Action) {
        match action {
            Action::Motion(motion, count) => self.move_cursor(motion, count),
            Action::Operator(operator, motion, count) => {
                self.apply_operator(operator, motion, count)
            }
            Action::EnterInsert(at) => self.enter_insert(at),
            Action::ExitInsert => self.exit_insert(),
            Action::EnterVisual(kind) => {
                self.mode = Mode::Visual(kind);
                let pos = self.editor.pos();
                self.editor
                    .set_selection(Some(Selection::new(pos, pos, kind)));
            }
            Action::ExitVisual => {
                self.editor.set_selection(None);
                self.mode = Mode::Normal;
            }
            Action::InsertChar(ch) => self.insert_char(ch),
            Action::InsertNewline => self.insert_newline(),
            Action::Backspace => self.backspace(),
            Action::DeleteForward => self.delete_forward(),
            Action::ReplaceChar(ch) => self.replace_char(ch),
            Action::PasteAfter => self.paste(true),
            Action::PasteBefore => self.paste(false),
            Action::YankSelection => self.yank_selection(),
            Action::DeleteSelection => self.delete_selection(),
            Action::ChangeSelection => self.change_selection(),
            Action::ReplaceSelection(ch) => self.replace_selection(ch),
            Action::CopyClipboard => {
                self.clipboard_request = Some(self.clipboard.clone());
                self.messages
                    .info("Yank register sent to terminal clipboard");
            }
            Action::Undo => {
                if self.editor.undo() {
                    self.messages.info("Undo");
                } else {
                    self.messages.info("Nothing to undo");
                }
                self.sync_after_history();
            }
            Action::Redo => {
                if self.editor.redo() {
                    self.messages.info("Redo");
                } else {
                    self.messages.info("Nothing to redo");
                }
                self.sync_after_history();
            }
            Action::RepeatLastChange => {
                if let Some(action) = self.last_change.clone() {
                    self.dispatch(action);
                } else {
                    self.messages.info("No change to repeat");
                }
            }
            Action::NextMatch => self.find_match(false),
            Action::PreviousMatch => self.find_match(true),
            Action::ClearSearch => {
                self.search.enabled = false;
                self.messages.info("Search highlighting cleared");
            }
            Action::Prompt(kind) => self.open_prompt(kind),
            Action::PromptAccept => self.accept_prompt(),
            Action::PromptCancel => {
                self.prompt = None;
                self.mode = Mode::Normal;
            }
            Action::PromptChar(ch) => self.prompt_char(ch),
            Action::PromptBackspace => self.prompt_backspace(),
            Action::PromptLeft => self.prompt_move(-1),
            Action::PromptRight => self.prompt_move(1),
            Action::PromptHistory(previous) => self.prompt_history(previous),
            Action::Command(command) => self.execute_command(command),
            Action::Cancel => {
                self.pending.clear();
                self.help = false;
                if self.mode != Mode::Normal {
                    self.mode = Mode::Normal;
                    self.prompt = None;
                    self.editor.set_selection(None);
                }
                self.messages.clear();
            }
            Action::Refresh => self.messages.info("Redraw"),
        }
    }

    fn invalidate_edits(&mut self, line: usize) {
        self.highlighter
            .invalidate_from(line.min(self.editor.buffer().line_count()));
    }

    fn sync_after_history(&mut self) {
        self.mode = Mode::Normal;
        self.editor.set_selection(None);
        self.highlighter.reset();
        self.search.current = None;
    }

    fn move_cursor(&mut self, motion: Motion, count: usize) {
        let page_rows = self.viewport.rows.max(1);
        self.editor.with_cursor(|cursor, buffer| match motion {
            Motion::Left => cursor.left(buffer, count),
            Motion::Right => cursor.right(buffer, count),
            Motion::Up => cursor.up(buffer, count),
            Motion::Down => cursor.down(buffer, count),
            Motion::Word => cursor.word_forward(buffer, count),
            Motion::WordBack => cursor.word_backward(buffer, count),
            Motion::WordEnd => cursor.word_end(buffer, count),
            Motion::LineStart => cursor.line_start(buffer),
            Motion::FirstNonBlank => cursor.first_non_blank(buffer),
            Motion::LineEnd => cursor.line_end(buffer),
            Motion::DocStart => cursor.document_start(buffer),
            Motion::DocEnd => cursor.document_end(buffer),
            Motion::PageUp => cursor.page_up(buffer, page_rows),
            Motion::PageDown => cursor.page_down(buffer, page_rows),
            Motion::Line => {}
        });
        self.update_selection_head();
    }

    fn update_selection_head(&mut self) {
        if let Some(selection) = self.editor.selection() {
            let mut updated = selection;
            updated.head = self.editor.pos();
            self.editor.set_selection(Some(updated));
        }
    }

    fn operator_range(&self, operator: Operator, motion: Motion, count: usize) -> (Pos, Pos) {
        let buffer = self.editor.buffer();
        let pos = self.editor.pos();
        let end = match motion {
            Motion::Line => Pos::new(pos.line.saturating_add(count), 0),
            Motion::Left
            | Motion::Right
            | Motion::Word
            | Motion::WordBack
            | Motion::WordEnd
            | Motion::Up
            | Motion::Down
            | Motion::PageUp
            | Motion::PageDown => {
                let mut cursor = *self.editor.cursor();
                match motion {
                    Motion::Left => cursor.left(buffer, count),
                    Motion::Right => cursor.right(buffer, count),
                    Motion::Word => cursor.word_forward(buffer, count),
                    Motion::WordBack => cursor.word_backward(buffer, count),
                    Motion::WordEnd => cursor.word_end(buffer, count),
                    Motion::Up => cursor.up(buffer, count),
                    Motion::Down => cursor.down(buffer, count),
                    Motion::PageUp => cursor.page_up(buffer, self.viewport.rows.max(1)),
                    Motion::PageDown => cursor.page_down(buffer, self.viewport.rows.max(1)),
                    _ => unreachable!(),
                }
                if matches!(motion, Motion::WordEnd) {
                    let line = buffer.line_text(cursor.pos.line);
                    Pos::new(cursor.pos.line, text::next_grapheme(line, cursor.pos.col))
                } else {
                    cursor.pos
                }
            }
            Motion::LineStart => Pos::new(pos.line, 0),
            Motion::FirstNonBlank => {
                let line = buffer.line_text(pos.line);
                Pos::new(pos.line, line.len() - line.trim_start().len())
            }
            Motion::LineEnd => buffer.line_end_pos(pos.line),
            Motion::DocStart => Pos::new(0, 0),
            Motion::DocEnd => buffer.document_end(),
        };
        let end = buffer.clamp_pos(end);
        if operator == Operator::Change && matches!(motion, Motion::Word | Motion::WordEnd) {
            // `cw` behaves like `ce`: change through the end of the word.
            let end = if motion == Motion::Word {
                let mut cursor = *self.editor.cursor();
                cursor.word_end(buffer, count);
                let line = buffer.line_text(cursor.pos.line);
                buffer.clamp_pos(Pos::new(
                    cursor.pos.line,
                    text::next_grapheme(line, cursor.pos.col),
                ))
            } else {
                end
            };
            return (pos.min(end), end);
        }
        (pos.min(end), pos.max(end))
    }

    fn apply_operator(&mut self, operator: Operator, motion: Motion, count: usize) {
        let (start, end) = self.operator_range(operator, motion, count);
        match operator {
            Operator::Delete => {
                self.editor.perform(|editor| editor.delete_text(start, end));
                self.editor.cursor_mut().pos = start;
                self.editor
                    .with_cursor(|cursor, buffer| cursor.clamp(buffer));
                self.editor.set_selection(None);
                self.messages.info("Deleted");
            }
            Operator::Change => {
                self.editor.begin_change();
                self.editor.delete_text(start, end);
                self.editor.cursor_mut().pos = start;
                self.editor
                    .with_cursor(|cursor, buffer| cursor.clamp(buffer));
                self.mode = Mode::Insert;
                self.insert_typed = false;
                self.pending.clear();
            }
            Operator::Yank => {
                let text = editor::selection::slice_range(self.editor.buffer(), start, end);
                self.clipboard = text;
                self.messages
                    .info(format!("Yanked {} bytes", self.clipboard.len()));
                self.pending.clear();
            }
        }
    }

    fn enter_insert(&mut self, at: InsertAt) {
        let pos = self.editor.pos();
        let needs_newline = matches!(at, InsertAt::NewLineBelow | InsertAt::NewLineAbove);
        let target = {
            let buffer = self.editor.buffer();
            match at {
                InsertAt::BeforeCursor => pos,
                InsertAt::AfterCursor => {
                    let mut cursor = *self.editor.cursor();
                    cursor.right(buffer, 1);
                    cursor.pos
                }
                InsertAt::LineStart => {
                    let line = buffer.line_text(pos.line);
                    Pos::new(pos.line, line.len() - line.trim_start().len())
                }
                InsertAt::LineEnd => buffer.line_end_pos(pos.line),
                InsertAt::NewLineBelow => Pos::new(pos.line + 1, 0),
                InsertAt::NewLineAbove => pos,
            }
        };
        // Newline insertion and subsequent typing belong to one undo step.
        self.editor.begin_change();
        if needs_newline {
            let insertion_at = if at == InsertAt::NewLineBelow {
                self.editor.buffer().line_end_pos(pos.line)
            } else {
                Pos::new(pos.line, 0)
            };
            self.editor.insert_text(insertion_at, "\n");
        }
        self.editor.cursor_mut().pos = target;
        self.editor
            .with_cursor(|cursor, buffer| cursor.clamp(buffer));
        self.mode = Mode::Insert;
        self.insert_typed = false;
        self.pending.clear();
    }

    fn exit_insert(&mut self) {
        if self.insert_typed {
            self.editor
                .with_cursor(|cursor, buffer| cursor.left(buffer, 1));
        }
        self.editor.commit_change();
        self.mode = Mode::Normal;
        self.insert_typed = false;
    }

    fn insert_char(&mut self, ch: char) {
        let in_insert = matches!(self.mode, Mode::Insert);
        if !in_insert {
            self.editor.begin_change();
        }
        let settings = self.edit_settings();
        let mut pos = self.editor.pos();
        let has_selection = self.editor.selection().is_some();

        // A closing bracket on a blank indented line closes the block before
        // it is inserted, matching the indentation added after an opener.
        if settings.auto_indent && rules::is_bracket_closer(ch) && !has_selection && pos.col > 0 {
            let line = self.editor.buffer().line_text(pos.line).to_owned();
            let prefix = &line[..pos.col.min(line.len())];
            if rules::is_indent_only(prefix) {
                let start = rules::dedent_len(prefix, settings);
                if start < pos.col {
                    self.editor.delete_text(Pos::new(pos.line, start), pos);
                    pos = Pos::new(pos.line, start);
                    self.editor.cursor_mut().pos = pos;
                }
            }
        }

        let line = self.editor.buffer().line_text(pos.line).to_owned();
        if !has_selection && rules::should_skip_closing(ch, &line, pos.col, settings) {
            pos.col = text::next_grapheme(&line, pos.col);
            self.editor.cursor_mut().pos = pos;
            self.insert_typed = true;
            if !in_insert {
                self.editor.commit_change();
            }
            return;
        }

        let mut pair_opener_len = 0;
        let value = if !has_selection && rules::should_auto_pair(ch, &line, pos.col, settings) {
            pair_opener_len = ch.len_utf8();
            match rules::closing_pair(ch) {
                Some(close) => format!("{ch}{close}"),
                None => ch.to_string(),
            }
        } else if ch == '\t' && settings.expand_tabs {
            let col = text::display_col_at_with_tab(&line, pos.col, settings.tab_width);
            let spaces = settings.tab_width - col % settings.tab_width;
            " ".repeat(spaces)
        } else {
            ch.to_string()
        };
        self.editor.insert_text(pos, &value);
        self.editor.cursor_mut().pos = if pair_opener_len > 0 {
            Pos::new(pos.line, pos.col + pair_opener_len)
        } else {
            self.end_pos_after_insert(pos, &value)
        };
        if !in_insert {
            self.editor.commit_change();
        }
        self.insert_typed = true;
    }

    fn insert_newline(&mut self) {
        let in_insert = matches!(self.mode, Mode::Insert);
        if !in_insert {
            self.editor.begin_change();
        }
        let pos = self.editor.pos();
        let settings = self.edit_settings();
        let line = self.editor.buffer().line_text(pos.line).to_owned();
        if let Some(split) = rules::pair_split(&line, pos.col, settings) {
            // Only the empty pair is replaced; text before the opener and
            // after the closer is left exactly where it was.
            let mut value = split.opener;
            value.push('\n');
            value.push_str(&split.inner_indent);
            value.push('\n');
            value.push_str(&split.closing_indent);
            value.push_str(&split.closer);
            let start = Pos::new(pos.line, split.start);
            self.editor
                .delete_text(start, Pos::new(pos.line, split.end));
            self.editor.insert_text(start, &value);
            self.editor.cursor_mut().pos = Pos::new(pos.line + 1, split.inner_indent.len());
        } else {
            let indent = if settings.auto_indent {
                let base = rules::leading_whitespace(&line).to_owned();
                let before_cursor = &line[..pos.col.min(line.len())];
                if rules::opened_block_before_cursor(before_cursor) {
                    rules::next_indent(&base, settings)
                } else {
                    base
                }
            } else {
                String::new()
            };
            let mut value = String::from("\n");
            value.push_str(&indent);
            self.editor.insert_text(pos, &value);
            self.editor.cursor_mut().pos = self.end_pos_after_insert(pos, &value);
        }
        self.insert_typed = true;
        if !in_insert {
            self.editor.commit_change();
        }
    }

    fn end_pos_after_insert(&self, start: Pos, inserted: &str) -> Pos {
        let newlines = inserted.bytes().filter(|byte| *byte == b'\n').count();
        if newlines == 0 {
            Pos::new(start.line, start.col + inserted.len())
        } else {
            let tail = inserted.rsplit('\n').next().unwrap_or_default();
            Pos::new(
                start.line + newlines,
                tail.strip_prefix('\r').unwrap_or(tail).len(),
            )
        }
    }

    fn backspace(&mut self) {
        let in_insert = matches!(self.mode, Mode::Insert);
        if !in_insert {
            self.editor.begin_change();
        }
        let settings = self.edit_settings();
        let pos = self.editor.pos();
        let has_selection = self.editor.selection().is_some();

        if !has_selection && pos.col > 0 {
            let line = self.editor.buffer().line_text(pos.line).to_owned();
            if let Some((start, end)) = rules::pair_span(&line, pos.col, settings) {
                self.editor
                    .delete_text(Pos::new(pos.line, start), Pos::new(pos.line, end));
                self.editor.cursor_mut().pos = Pos::new(pos.line, start);
                if !in_insert {
                    self.editor.commit_change();
                }
                return;
            }
            if settings.auto_indent {
                let prefix = &line[..pos.col.min(line.len())];
                if rules::is_indent_only(prefix) {
                    let start = rules::dedent_len(prefix, settings);
                    if start < pos.col {
                        self.editor.delete_text(Pos::new(pos.line, start), pos);
                        self.editor.cursor_mut().pos = Pos::new(pos.line, start);
                        if !in_insert {
                            self.editor.commit_change();
                        }
                        return;
                    }
                }
            }
        }

        if pos.col > 0 {
            let line = self.editor.buffer().line_text(pos.line);
            let start = text::prev_grapheme(line, pos.col);
            self.editor.delete_text(Pos::new(pos.line, start), pos);
            self.editor.cursor_mut().pos = Pos::new(pos.line, start);
        } else if pos.line > 0 {
            let start = self.editor.buffer().line_end_pos(pos.line - 1);
            self.editor.delete_text(start, Pos::new(pos.line, 0));
            self.editor.cursor_mut().pos = start;
        }
        if !in_insert {
            self.editor.commit_change();
        }
    }

    fn delete_forward(&mut self) {
        let pos = self.editor.pos();
        if !matches!(self.mode, Mode::Insert) {
            self.editor.begin_change();
        }
        let line = self.editor.buffer().line_text(pos.line);
        if pos.col < line.len() {
            let end = Pos::new(pos.line, text::next_grapheme(line, pos.col));
            self.editor.delete_text(pos, end);
        } else if pos.line + 1 < self.editor.buffer().line_count() {
            self.editor.delete_text(pos, Pos::new(pos.line + 1, 0));
        }
        if !matches!(self.mode, Mode::Insert) {
            self.editor.commit_change();
        }
    }

    fn replace_char(&mut self, ch: char) {
        let pos = self.editor.pos();
        let line = self.editor.buffer().line_text(pos.line);
        if pos.col >= line.len() {
            return;
        }
        let end = Pos::new(pos.line, text::next_grapheme(line, pos.col));
        let value = ch.to_string();
        self.editor.perform(|editor| {
            editor.delete_text(pos, end);
            editor.insert_text(pos, &value);
        });
        self.editor.cursor_mut().pos = pos;
    }

    fn paste(&mut self, after: bool) {
        if self.clipboard.is_empty() {
            self.messages.info("Yank register is empty");
            return;
        }
        let pos = self.editor.pos();
        self.editor.begin_change();
        if self.clipboard.ends_with('\n') {
            let text = self.clipboard.trim_end_matches('\n').trim_end_matches('\r');
            let at = if after {
                Pos::new(self.editor.buffer().line_end_pos(pos.line).line + 1, 0)
            } else {
                Pos::new(pos.line, 0)
            };
            let value = format!("{text}\n");
            self.editor.insert_text(at, &value);
            self.editor.cursor_mut().pos = at;
        } else {
            let at = if after {
                let line = self.editor.buffer().line_text(pos.line);
                Pos::new(pos.line, text::next_grapheme(line, pos.col))
            } else {
                pos
            };
            self.editor.insert_text(at, &self.clipboard.clone());
            self.editor.cursor_mut().pos = self.end_pos_after_insert(at, &self.clipboard);
        }
        self.editor.commit_change();
        self.messages.info("Pasted from yank register");
    }

    fn yank_selection(&mut self) {
        let Some(selection) = self.editor.selection() else {
            return;
        };
        let (start, end) = selection.range(self.editor.buffer());
        self.clipboard = editor::selection::slice_range(self.editor.buffer(), start, end);
        self.messages
            .info(format!("Yanked {} bytes", self.clipboard.len()));
        self.mode = Mode::Normal;
        self.editor.set_selection(None);
    }

    fn selection_range(&self) -> Option<(Pos, Pos)> {
        self.editor
            .selection()
            .map(|selection| selection.range(self.editor.buffer()))
    }

    fn delete_selection(&mut self) {
        if let Some((start, end)) = self.selection_range() {
            self.editor.perform(|editor| editor.delete_text(start, end));
            self.editor.cursor_mut().pos = start;
            self.editor.set_selection(None);
            self.messages.info("Deleted selection");
        }
        self.mode = Mode::Normal;
    }

    fn change_selection(&mut self) {
        if let Some((start, end)) = self.selection_range() {
            self.editor.begin_change();
            self.editor.delete_text(start, end);
            self.editor.cursor_mut().pos = start;
            self.mode = Mode::Insert;
            self.insert_typed = false;
        }
        self.editor.set_selection(None);
    }

    fn replace_selection(&mut self, ch: char) {
        let Some((start, end)) = self.selection_range() else {
            return;
        };
        self.editor.perform(|editor| {
            for line in (start.line..=end.line.min(editor.buffer().line_count() - 1)).rev() {
                let from_col = if line == start.line { start.col } else { 0 };
                let to_col = if line == end.line {
                    end.col
                } else {
                    editor.buffer().line_len(line)
                };
                let text = editor.buffer().line_text(line);
                let count = text::grapheme_count_before(text, to_col)
                    - text::grapheme_count_before(text, from_col);
                if count == 0 {
                    continue;
                }
                editor.delete_text(Pos::new(line, from_col), Pos::new(line, to_col));
                editor.insert_text(Pos::new(line, from_col), &ch.to_string().repeat(count));
            }
        });
        self.editor.set_selection(None);
        self.mode = Mode::Normal;
    }

    fn open_prompt(&mut self, kind: PromptKind) {
        let text = match kind {
            PromptKind::SaveAs => self
                .editor
                .buffer()
                .path()
                .map_or_else(String::new, |path| path.to_string_lossy().into_owned()),
            _ => String::new(),
        };
        let history = match kind {
            PromptKind::Command => &self.command_history,
            PromptKind::SearchForward | PromptKind::SearchBackward => &self.search_history,
            PromptKind::SaveAs => &self.command_history,
        }
        .clone();
        let cursor = text.len();
        let path_hint = if kind == PromptKind::SaveAs {
            self.editor.buffer().path().map(Path::to_path_buf)
        } else {
            None
        };
        self.prompt = Some(PromptState {
            kind,
            text,
            cursor,
            history,
            history_index: None,
            path_hint,
        });
        self.mode = Mode::Prompt(kind);
    }

    fn prompt_char(&mut self, ch: char) {
        if let Some(prompt) = &mut self.prompt {
            let value = ch.to_string();
            let byte = text::snap_to_grapheme(&prompt.text, prompt.cursor);
            prompt.text.insert_str(byte, &value);
            prompt.cursor = byte + value.len();
            prompt.history_index = None;
            prompt.path_hint = None;
        }
    }

    /// Inserts paste text into a single-line prompt. Line breaks become spaces
    /// and other control characters are dropped so prompts cannot inject
    /// terminal escape sequences.
    fn prompt_insert(&mut self, pasted: &str) {
        let value: String = pasted
            .chars()
            .filter_map(|ch| match ch {
                '\n' | '\r' => Some(' '),
                ch if ch.is_control() => None,
                ch => Some(ch),
            })
            .collect();
        if value.is_empty() {
            return;
        }
        if let Some(prompt) = &mut self.prompt {
            let byte = text::snap_to_grapheme(&prompt.text, prompt.cursor);
            prompt.text.insert_str(byte, &value);
            prompt.cursor = byte + value.len();
            prompt.history_index = None;
            prompt.path_hint = None;
        }
    }

    fn prompt_backspace(&mut self) {
        if let Some(prompt) = &mut self.prompt {
            if prompt.cursor > 0 {
                let start = text::prev_grapheme(&prompt.text, prompt.cursor);
                prompt.text.drain(start..prompt.cursor);
                prompt.cursor = start;
                prompt.path_hint = None;
            }
        }
    }

    fn prompt_move(&mut self, direction: isize) {
        if let Some(prompt) = &mut self.prompt {
            if direction < 0 {
                prompt.cursor = text::prev_grapheme(&prompt.text, prompt.cursor);
            } else {
                prompt.cursor = text::next_grapheme(&prompt.text, prompt.cursor);
            }
        }
    }

    fn prompt_history(&mut self, previous: bool) {
        if let Some(prompt) = &mut self.prompt {
            if prompt.history.is_empty() {
                return;
            }
            let index = match prompt.history_index {
                None if previous => prompt.history.len() - 1,
                Some(index) if previous => index.saturating_sub(1),
                Some(index) => {
                    if index + 1 >= prompt.history.len() {
                        prompt.history_index = None;
                        prompt.path_hint = None;
                        prompt.text.clear();
                        prompt.cursor = 0;
                        return;
                    }
                    index + 1
                }
                None => return,
            };
            prompt.history_index = Some(index);
            prompt.text = prompt.history[index].clone();
            prompt.cursor = prompt.text.len();
            prompt.path_hint = None;
        }
    }

    fn accept_prompt(&mut self) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        self.mode = Mode::Normal;
        match prompt.kind {
            PromptKind::Command => {
                if !prompt.text.trim().is_empty() {
                    self.remember_history(PromptKind::Command, &prompt.text);
                    self.pending_command(&prompt.text);
                }
            }
            PromptKind::SearchForward => {
                self.remember_history(PromptKind::SearchForward, &prompt.text);
                self.start_search(&prompt.text, Direction::Forward);
            }
            PromptKind::SearchBackward => {
                self.remember_history(PromptKind::SearchBackward, &prompt.text);
                self.start_search(&prompt.text, Direction::Backward);
            }
            PromptKind::SaveAs => {
                let entered = prompt.text.trim();
                if entered.is_empty() {
                    self.messages.error("Filename cannot be empty");
                } else {
                    let path = prompt
                        .path_hint
                        .filter(|original| original.to_string_lossy().trim() == entered)
                        .unwrap_or_else(|| PathBuf::from(entered));
                    let _ = self.save_to(&path);
                }
            }
        }
    }

    fn remember_history(&mut self, kind: PromptKind, text: &str) {
        let value = text.trim();
        if value.is_empty() {
            return;
        }
        let history = match kind {
            PromptKind::Command | PromptKind::SaveAs => &mut self.command_history,
            PromptKind::SearchForward | PromptKind::SearchBackward => &mut self.search_history,
        };
        if history.last().is_some_and(|last| last == value) {
            return;
        }
        history.push(value.to_owned());
    }

    fn pending_command(&mut self, line: &str) {
        let command = crate::input::parse_command(line);
        self.execute_command(command);
    }

    fn execute_command(&mut self, command: Command) {
        match command {
            Command::Help => {
                self.help = true;
                self.messages.clear();
            }
            Command::Quit(force) => {
                if self.editor.buffer().is_modified() && !force {
                    self.messages
                        .error("Unsaved changes: use :q! to discard or :w to save");
                } else {
                    self.quit = true;
                }
            }
            Command::Write(path) => {
                let _ = match path {
                    Some(path) => self.save_to(Path::new(&path)),
                    None => self.save(),
                };
            }
            Command::WriteQuit => {
                if self.save().is_ok() {
                    self.quit = true;
                }
            }
            Command::Edit(path) => {
                if self.editor.buffer().is_modified() {
                    self.messages
                        .error("Unsaved changes: save or discard them before :e");
                } else {
                    self.open_file(Path::new(&path));
                }
            }
            Command::Substitute {
                query,
                replacement,
                global,
                all_lines,
            } => self.substitute(&query, &replacement, global, all_lines),
            Command::NoHighlight => {
                self.search.enabled = false;
                self.messages.info("Search highlighting disabled");
            }
            Command::Copy => {
                self.clipboard_request = Some(self.clipboard.clone());
                self.messages
                    .info("Yank register sent to terminal clipboard");
            }
            Command::Invalid(text) => self.messages.error(format!("Unknown command: {text}")),
        }
    }

    fn substitute(&mut self, query: &str, replacement: &str, global: bool, all_lines: bool) {
        let lines = if all_lines {
            0..self.editor.buffer().line_count()
        } else {
            let line = self.editor.pos().line;
            line..line + 1
        };
        let changes = search::replacement_changes_flags(
            self.editor.buffer(),
            query,
            replacement,
            self.config.search.ignore_case,
            lines,
            !global,
        );
        if changes.is_empty() {
            self.messages.error(format!("No matches for '{query}'"));
            return;
        }
        let line = changes[0].line;
        self.editor.perform(|editor| {
            for change in changes {
                editor.apply_change(change);
            }
        });
        self.editor
            .with_cursor(|cursor, buffer| cursor.clamp(buffer));
        self.highlighter.invalidate_from(line);
        self.messages.info("Substitution complete");
    }

    fn start_search(&mut self, query: &str, direction: Direction) {
        if query.is_empty() {
            self.messages.error("Empty search pattern");
            return;
        }
        self.search.query = query.to_owned();
        self.search.enabled = true;
        self.search.current = None;
        let from = self.editor.pos();
        let query = self.search.query.clone();
        match search::find_next_or_previous(
            self.editor.buffer(),
            &query,
            from,
            self.config.search.ignore_case,
            self.config.search.wrap,
            direction == Direction::Backward,
        ) {
            Some(found) => {
                self.goto_match(found);
                self.messages.info(format!("Searching for '{query}'"));
            }
            None => self.messages.error(format!("Pattern not found: {query}")),
        }
    }

    fn find_match(&mut self, backwards: bool) {
        if self.search.query.is_empty() {
            self.messages.error("No search pattern");
            return;
        }
        let from = match self.search.current {
            Some(current) if backwards => current.start,
            Some(current) => current.end,
            None => self.editor.pos(),
        };
        let query = self.search.query.clone();
        match search::find_next_or_previous(
            self.editor.buffer(),
            &query,
            from,
            self.config.search.ignore_case,
            self.config.search.wrap,
            backwards,
        ) {
            Some(found) => self.goto_match(found),
            None => self.messages.error("No more matches"),
        }
    }

    fn goto_match(&mut self, found: Match) {
        self.editor.cursor_mut().pos = found.start;
        self.editor
            .with_cursor(|cursor, buffer| cursor.sync_goal(buffer));
        self.search.current = Some(found);
    }

    /// Opens a file, discarding current undo history (a fresh document).
    pub fn open_file(&mut self, path: &Path) {
        match file::read(path) {
            Ok(buffer) => {
                self.highlighter.set_language(Language::detect(path));
                self.highlighter.reset();
                self.editor.reset(buffer);
                self.search.enabled = false;
                self.search.current = None;
                self.messages.info(format!("Opened {}", path.display()));
            }
            Err(error) => self.report_file_error(&error),
        }
    }

    /// Saves to the current path, or opens the Save As prompt.
    pub fn save(&mut self) -> Result<(), FileError> {
        let Some(path) = self.editor.buffer().path().map(Path::to_path_buf) else {
            self.open_prompt(PromptKind::SaveAs);
            return Err(FileError::Save {
                path: PathBuf::from("<unnamed>"),
                message: "filename required".to_owned(),
            });
        };
        self.save_to(&path)
    }

    fn save_to(&mut self, path: &Path) -> Result<(), FileError> {
        let options = SaveOptions {
            atomic: self.config.file.atomic_save,
            backup: self.config.file.backup_on_save,
        };
        match file::save(self.editor.buffer(), path, &options) {
            Ok(()) => {
                self.editor.buffer_mut_for_save(path.to_path_buf());
                self.highlighter.set_language(Language::detect(path));
                self.messages.info(format!("Saved {}", path.display()));
                Ok(())
            }
            Err(error) => {
                self.report_file_error(&error);
                Err(error)
            }
        }
    }

    fn report_file_error(&mut self, error: &FileError) {
        log::error!("{error}");
        self.messages.error(error.to_string());
    }
}
