//! End-to-end workflows exercised through `App`, with no terminal attached.

use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::atomic::{AtomicUsize, Ordering},
};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use vellum::{
    app::App,
    config::Config,
    editor::{Buffer, Pos, SelectionKind},
    input::{Action, Command as EditorCommand, InsertAt, Mode, Motion, Operator, PromptKind},
};

fn app(text: &str) -> App {
    App::new(Config::default(), Buffer::from_text(text))
}

fn app_with_config(config: Config, text: &str) -> App {
    App::new(config, Buffer::from_text(text))
}

fn key(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

fn special(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn type_text(app: &mut App, text: &str) {
    for ch in text.chars() {
        app.handle_key(key(ch));
    }
}

fn prompt(app: &mut App, kind: PromptKind, text: &str) {
    app.execute(Action::Prompt(kind));
    for ch in text.chars() {
        app.execute(Action::PromptChar(ch));
    }
    app.execute(Action::PromptAccept);
}

fn temp_dir() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "vellum-app-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn insert_undo_redo_and_dot_repeat() {
    let mut app = app("");
    app.handle_key(key('i'));
    assert_eq!(app.mode(), Mode::Insert);
    type_text(&mut app, "héllo");
    app.handle_key(special(KeyCode::Esc));
    assert_eq!(app.mode(), Mode::Normal);
    assert_eq!(app.buffer().text(), "héllo");

    app.handle_key(key('u'));
    assert_eq!(app.buffer().text(), "");
    app.handle_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL));
    assert_eq!(app.buffer().text(), "héllo");

    app.handle_key(key('.'));
    assert_eq!(app.buffer().text(), "hélloo");
}

#[test]
fn typed_pairs_keep_the_cursor_between_them_and_backspace_removes_both() {
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')] {
        let mut app = app("");
        app.execute(Action::InsertChar(open));
        assert_eq!(app.buffer().text(), format!("{open}{close}"));
        assert_eq!(app.editor().pos(), Pos::new(0, 1));

        app.execute(Action::Backspace);
        assert_eq!(app.buffer().text(), "");
        assert_eq!(app.editor().pos(), Pos::new(0, 0));
    }
}

#[test]
fn typing_a_closer_steps_over_an_existing_closer() {
    let mut app = app("()");
    app.execute(Action::Motion(Motion::Right, 1));
    app.execute(Action::InsertChar(')'));
    assert_eq!(app.buffer().text(), "()");
    assert_eq!(app.editor().pos(), Pos::new(0, 2));
}

#[test]
fn enter_between_empty_brackets_moves_the_closer_to_its_own_line() {
    let mut config = Config::default();
    config.editing.expand_tabs = true;
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
        let mut app = app_with_config(config.clone(), "");
        app.execute(Action::InsertChar(open));
        app.execute(Action::InsertNewline);
        assert_eq!(app.buffer().line_text(0), open.to_string());
        assert_eq!(app.buffer().line_text(1), "    ");
        assert_eq!(app.buffer().line_text(2), close.to_string());
        assert_eq!(app.editor().pos(), Pos::new(1, 4), "{open}{close}");
    }
}

#[test]
fn enter_between_nested_pairs_keeps_the_outer_structure() {
    let mut config = Config::default();
    config.editing.expand_tabs = true;
    let mut app = app_with_config(config, "");
    app.execute(Action::InsertChar('{'));
    app.execute(Action::InsertNewline);
    app.execute(Action::InsertChar('['));
    app.execute(Action::InsertNewline);
    assert_eq!(app.buffer().text(), "{\n    [\n        \n    ]\n}");
    assert_eq!(app.editor().pos(), Pos::new(2, 8));
}

#[test]
fn enter_in_a_pair_uses_the_opening_indentation() {
    let mut config = Config::default();
    config.editing.expand_tabs = true;
    let mut app = app_with_config(config, "    {}");
    for _ in 0..5 {
        app.execute(Action::Motion(Motion::Right, 1));
    }
    app.execute(Action::InsertNewline);
    assert_eq!(app.buffer().line_text(0), "    {");
    assert_eq!(app.buffer().line_text(1), "        ");
    assert_eq!(app.buffer().line_text(2), "    }");
    assert_eq!(app.editor().pos(), Pos::new(1, 8));
}

#[test]
fn enter_in_a_pair_preserves_text_outside_the_pair() {
    let mut config = Config::default();
    config.editing.expand_tabs = true;
    let mut app = app_with_config(config, "before {} after");
    for _ in 0..8 {
        app.execute(Action::Motion(Motion::Right, 1));
    }
    app.execute(Action::InsertNewline);
    assert_eq!(app.buffer().line_text(0), "before {");
    assert_eq!(app.buffer().line_text(1), "    ");
    assert_eq!(app.buffer().line_text(2), "} after");
    assert_eq!(app.editor().pos(), Pos::new(1, 4));
}

#[test]
fn enter_in_a_pair_respects_auto_indent_and_is_one_undo_step() {
    let mut config = Config::default();
    config.editing.auto_indent = false;
    let mut plain = app_with_config(config, "");
    plain.execute(Action::InsertChar('{'));
    plain.execute(Action::InsertNewline);
    assert_eq!(plain.buffer().text(), "{\n\n}");
    assert_eq!(plain.editor().pos(), Pos::new(1, 0));

    plain.execute(Action::Undo);
    assert_eq!(plain.buffer().text(), "{}");
    assert_eq!(plain.editor().pos(), Pos::new(0, 1));
    plain.execute(Action::Redo);
    assert_eq!(plain.buffer().text(), "{\n\n}");
    assert_eq!(plain.editor().pos(), Pos::new(1, 0));

    let mut typed_config = Config::default();
    typed_config.editing.expand_tabs = true;
    let mut typed = app_with_config(typed_config, "");
    typed.handle_key(key('i'));
    typed.handle_key(key('{'));
    typed.handle_key(special(KeyCode::Enter));
    typed.handle_key(special(KeyCode::Esc));
    assert_eq!(typed.buffer().text(), "{\n    \n}");
    typed.handle_key(key('u'));
    assert_eq!(typed.buffer().text(), "");
}

#[test]
fn quotes_are_not_auto_closed_inside_words() {
    let mut app = app("dont");
    app.execute(Action::Motion(Motion::Right, 1));
    app.execute(Action::InsertChar('\''));
    assert_eq!(app.buffer().text(), "d'ont");
    assert_eq!(app.editor().pos(), Pos::new(0, 2));
}

#[test]
fn quotes_open_at_word_boundaries_and_before_punctuation() {
    for ch in ['"', '\''] {
        let mut before_word = app("hello");
        before_word.execute(Action::InsertChar(ch));
        assert_eq!(before_word.buffer().text(), format!("{ch}{ch}hello"));
        assert_eq!(before_word.editor().pos(), Pos::new(0, 1));
        before_word.execute(Action::Backspace);
        assert_eq!(before_word.buffer().text(), "hello");

        let mut after_word = app("hello");
        after_word.execute(Action::Motion(Motion::LineEnd, 1));
        after_word.execute(Action::InsertChar(ch));
        assert_eq!(after_word.buffer().text(), format!("hello{ch}{ch}"));
        assert_eq!(after_word.editor().pos(), Pos::new(0, 6));

        let mut after_space = app("say hello");
        for _ in 0..4 {
            after_space.execute(Action::Motion(Motion::Right, 1));
        }
        after_space.execute(Action::InsertChar(ch));
        assert_eq!(after_space.buffer().text(), format!("say {ch}{ch}hello"));
        assert_eq!(after_space.editor().pos(), Pos::new(0, 5));

        let mut before_punctuation = app(".next");
        before_punctuation.execute(Action::InsertChar(ch));
        assert_eq!(before_punctuation.buffer().text(), format!("{ch}{ch}.next"));
    }
}

#[test]
fn apostrophes_inside_contractions_stay_unpaired() {
    let mut app = app("can");
    app.execute(Action::Motion(Motion::LineEnd, 1));
    app.execute(Action::InsertChar('t'));
    app.execute(Action::Motion(Motion::Left, 1));
    app.execute(Action::InsertChar('\''));
    assert_eq!(app.buffer().text(), "can't");
    assert_eq!(app.editor().pos(), Pos::new(0, 4));
}

#[test]
fn quote_pairs_skip_closers_delete_and_undo() {
    let mut app = app("\"\"");
    app.execute(Action::Motion(Motion::Right, 1));
    app.execute(Action::InsertChar('"'));
    assert_eq!(app.buffer().text(), "\"\"");
    assert_eq!(app.editor().pos(), Pos::new(0, 2));

    app.execute(Action::Motion(Motion::Left, 1));
    app.execute(Action::Backspace);
    assert_eq!(app.buffer().text(), "");
    app.execute(Action::Undo);
    assert_eq!(app.buffer().text(), "\"\"");
    app.execute(Action::Redo);
    assert_eq!(app.buffer().text(), "");
}

#[test]
fn auto_pairs_are_undoable_but_paste_and_selections_are_not_wrapped() {
    let mut paired = app("");
    paired.execute(Action::InsertChar('('));
    paired.execute(Action::Undo);
    assert_eq!(paired.buffer().text(), "");
    paired.execute(Action::Redo);
    assert_eq!(paired.buffer().text(), "()");

    let mut pasted = app("");
    pasted.handle_paste("(");
    assert_eq!(pasted.buffer().text(), "(");

    let mut visual = app("ab");
    visual.execute(Action::EnterVisual(SelectionKind::Char));
    visual.execute(Action::InsertChar('('));
    assert_eq!(visual.buffer().text(), "(ab");
}

#[test]
fn enter_carries_indentation_and_opens_a_level_after_brackets() {
    let mut config = Config::default();
    config.editing.expand_tabs = true;

    let mut spaces = app_with_config(config.clone(), "    if x {");
    spaces.execute(Action::Motion(Motion::LineEnd, 1));
    spaces.execute(Action::InsertNewline);
    assert_eq!(spaces.buffer().line_text(0), "    if x {");
    assert_eq!(spaces.buffer().line_text(1), "        ");

    for text in ["    call(", "    values["] {
        let mut app = app_with_config(config.clone(), text);
        app.execute(Action::Motion(Motion::LineEnd, 1));
        app.execute(Action::InsertNewline);
        assert_eq!(app.buffer().line_text(1), "        ", "{text:?}");
    }

    let mut tabbed = app("if x {");
    tabbed.execute(Action::Motion(Motion::LineEnd, 1));
    tabbed.execute(Action::InsertNewline);
    assert_eq!(tabbed.buffer().line_text(1), "\t");
}

#[test]
fn closing_brackets_dedent_blank_lines_before_insertion() {
    let mut config = Config::default();
    config.editing.expand_tabs = true;

    let mut inserted = app_with_config(config.clone(), "if x {\n    ");
    inserted.execute(Action::Motion(Motion::Down, 1));
    inserted.execute(Action::Motion(Motion::LineEnd, 1));
    inserted.execute(Action::InsertChar('}'));
    assert_eq!(inserted.buffer().line_text(1), "}");
    assert_eq!(inserted.editor().pos(), Pos::new(1, 1));

    let mut skipped = app_with_config(config, "if x {\n    }");
    skipped.execute(Action::Motion(Motion::Down, 1));
    for _ in 0..4 {
        skipped.execute(Action::Motion(Motion::Right, 1));
    }
    skipped.execute(Action::InsertChar('}'));
    assert_eq!(skipped.buffer().line_text(1), "}");
    assert_eq!(skipped.editor().pos(), Pos::new(1, 1));
}

#[test]
fn backspace_in_leading_whitespace_removes_one_indent_level() {
    let mut config = Config::default();
    config.editing.expand_tabs = true;
    let mut app = app_with_config(config, "        value");
    for _ in 0..8 {
        app.execute(Action::Motion(Motion::Right, 1));
    }
    app.execute(Action::Backspace);
    assert_eq!(app.buffer().text(), "    value");
    assert_eq!(app.editor().pos(), Pos::new(0, 4));
    app.execute(Action::Backspace);
    assert_eq!(app.buffer().text(), "value");
    assert_eq!(app.editor().pos(), Pos::new(0, 0));
}

#[test]
fn editing_can_opt_out_of_pairs_and_indentation() {
    let mut config = Config::default();
    config.editing.auto_close_pairs = false;
    config.editing.auto_indent = false;
    let mut app = app_with_config(config, "    ");
    app.execute(Action::Motion(Motion::LineEnd, 1));
    app.execute(Action::InsertNewline);
    assert_eq!(app.buffer().line_text(1), "");
    app.execute(Action::InsertChar('('));
    assert_eq!(app.buffer().line_text(1), "(");
}

#[test]
fn counts_and_linewise_delete_are_undoable() {
    let mut app = app("alpha\nbeta\ngamma\n");
    app.handle_key(key('2'));
    app.handle_key(key('d'));
    app.handle_key(key('d'));
    assert_eq!(app.buffer().text(), "gamma\n");
    app.handle_key(key('u'));
    assert_eq!(app.buffer().text(), "alpha\nbeta\ngamma\n");
}

#[test]
fn vertical_operators_follow_display_columns_with_unicode() {
    let mut downward = app("界x\nabc\n");
    downward.execute(Action::Motion(Motion::Right, 1));
    downward.execute(Action::Operator(Operator::Delete, Motion::Down, 1));
    assert_eq!(downward.buffer().text(), "界c\n");

    let mut upward = app("abc\n界x\n");
    upward.execute(Action::Motion(Motion::Down, 1));
    upward.execute(Action::Motion(Motion::Right, 1));
    upward.execute(Action::Operator(Operator::Delete, Motion::Up, 1));
    assert_eq!(upward.buffer().text(), "abx\n");
}

#[test]
fn change_word_leaves_the_following_space() {
    let mut app = app("alpha beta");
    app.execute(Action::Operator(Operator::Change, Motion::Word, 1));
    assert_eq!(app.mode(), Mode::Insert);
    assert_eq!(app.buffer().text(), " beta");
    app.execute(Action::InsertChar('X'));
    app.execute(Action::ExitInsert);
    assert_eq!(app.buffer().text(), "X beta");
}

#[test]
fn visual_selection_can_be_yanked_and_pasted() {
    let mut app = app("alpha beta\ngamma");
    app.handle_key(key('V'));
    assert_eq!(
        app.mode(),
        Mode::Visual(vellum::editor::SelectionKind::Line)
    );
    app.handle_key(key('y'));
    assert_eq!(app.mode(), Mode::Normal);
    app.execute(Action::Motion(Motion::DocEnd, 1));
    app.handle_key(key('p'));
    assert_eq!(app.buffer().text().matches("alpha beta").count(), 2);
    app.handle_key(key('u'));
    assert_eq!(app.buffer().text().matches("alpha beta").count(), 1);
}

#[test]
fn search_finds_match_at_cursor_wraps_and_navigates() {
    let mut app = app("foo bar foo");
    prompt(&mut app, PromptKind::SearchForward, "foo");
    assert_eq!(app.editor().pos(), Pos::new(0, 0));
    assert!(app.search_highlighting());
    app.handle_key(key('n'));
    assert_eq!(app.editor().pos(), Pos::new(0, 8));
    app.handle_key(key('n'));
    assert_eq!(app.editor().pos(), Pos::new(0, 0));
    app.handle_key(key('N'));
    assert_eq!(app.editor().pos(), Pos::new(0, 8));
}

#[test]
fn substitution_is_literal_global_and_undoable() {
    let mut app = app("foo bar foo\nfoo baz");
    app.execute(Action::Command(EditorCommand::Substitute {
        query: "foo".into(),
        replacement: "quux".into(),
        global: true,
        all_lines: true,
    }));
    assert_eq!(app.buffer().text(), "quux bar quux\nquux baz");
    app.handle_key(key('u'));
    assert_eq!(app.buffer().text(), "foo bar foo\nfoo baz");

    app.execute(Action::Command(EditorCommand::Substitute {
        query: "foo".into(),
        replacement: "x".into(),
        global: false,
        all_lines: true,
    }));
    assert_eq!(app.buffer().text(), "x bar foo\nx baz");
}

#[test]
fn save_as_creates_file_and_clears_modified_flag() {
    let dir = temp_dir();
    let path = dir.join("notes.txt");
    let mut app = app("hello");
    app.execute(Action::EnterInsert(InsertAt::LineEnd));
    app.execute(Action::InsertChar('!'));
    app.execute(Action::ExitInsert);
    assert!(app.buffer().is_modified());

    prompt(&mut app, PromptKind::SaveAs, &path.to_string_lossy());
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello!");
    assert!(!app.buffer().is_modified());
    assert_eq!(app.buffer().path(), Some(path.as_path()));

    app.execute(Action::EnterInsert(InsertAt::LineEnd));
    app.execute(Action::InsertChar('?'));
    app.execute(Action::ExitInsert);
    app.execute(Action::Command(EditorCommand::Write(None)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello!?");
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn unchanged_save_as_prompt_preserves_non_utf8_paths() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let dir = temp_dir();
    let path = dir.join(OsString::from_vec(b"vellum-\xff-name.txt".to_vec()));
    let mut app = App::new(
        Config::default(),
        Buffer::from_text("raw").with_path(path.clone()),
    );
    app.execute(Action::Prompt(PromptKind::SaveAs));
    app.execute(Action::PromptAccept);

    assert_eq!(fs::read(&path).unwrap(), b"raw");
    assert_eq!(app.buffer().path(), Some(path.as_path()));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dot_repeat_clears_search_continuation() {
    let mut app = app("aa");
    app.execute(Action::InsertChar('x'));
    prompt(&mut app, PromptKind::SearchForward, "a");
    assert!(app.current_match().is_some());

    app.execute(Action::RepeatLastChange);
    assert_eq!(app.current_match(), None);
}

#[test]
fn prompt_editing_is_grapheme_aware() {
    let mut app = app("document");
    app.execute(Action::Prompt(PromptKind::Command));
    app.handle_paste("e\u{0301}");
    assert_eq!(app.prompt(), Some(("e\u{0301}", 3)));
    app.execute(Action::PromptLeft);
    assert_eq!(app.prompt(), Some(("e\u{0301}", 0)));
    app.execute(Action::PromptRight);
    assert_eq!(app.prompt(), Some(("e\u{0301}", 3)));
    app.execute(Action::PromptBackspace);
    assert_eq!(app.prompt(), Some(("", 0)));
}

#[test]
fn huge_motion_counts_clamp_to_the_document() {
    let mut down = app("a\nb\nc");
    down.execute(Action::Motion(Motion::Down, usize::MAX));
    assert_eq!(down.editor().cursor().pos.line, 2);

    let mut delete = app("a\nb\nc");
    delete.execute(Action::Operator(Operator::Delete, Motion::Line, usize::MAX));
    assert_eq!(delete.buffer().line_count(), 1);
}

#[test]
fn quit_refuses_unsaved_changes_unless_forced() {
    let mut app = app("dirty");
    app.execute(Action::EnterInsert(InsertAt::LineEnd));
    app.execute(Action::InsertChar('!'));
    app.execute(Action::ExitInsert);

    app.execute(Action::Command(EditorCommand::Quit(false)));
    assert!(!app.should_quit());
    assert!(matches!(
        app.messages().current(),
        Some((vellum::ui::Level::Error, _))
    ));
    app.execute(Action::Command(EditorCommand::Quit(true)));
    assert!(app.should_quit());
}

#[test]
fn bracketed_paste_into_insert_mode_is_one_undo_step() {
    let mut app = app("");
    app.execute(Action::EnterInsert(InsertAt::BeforeCursor));
    type_text(&mut app, "ab");
    app.handle_paste("界c");
    app.execute(Action::ExitInsert);
    assert_eq!(app.buffer().text(), "ab界c");
    app.execute(Action::Undo);
    assert_eq!(app.buffer().text(), "");
}

#[test]
fn bracketed_paste_into_normal_mode_uses_paste_semantics() {
    let mut characterwise = app("ab");
    characterwise.execute(Action::Motion(Motion::LineEnd, 1));
    characterwise.handle_paste("XY");
    assert_eq!(characterwise.buffer().text(), "abXY");
    characterwise.execute(Action::Undo);
    assert_eq!(characterwise.buffer().text(), "ab");

    let mut linewise = app("ab\ncd");
    linewise.handle_paste("X\n");
    assert_eq!(linewise.buffer().text(), "ab\nX\ncd");
    linewise.execute(Action::Undo);
    assert_eq!(linewise.buffer().text(), "ab\ncd");
}

#[test]
fn bracketed_paste_into_visual_mode_replaces_the_selection() {
    let mut app = app("alpha beta");
    app.execute(Action::EnterVisual(vellum::editor::SelectionKind::Char));
    app.execute(Action::Motion(Motion::Right, 4));
    app.handle_paste("X");
    assert_eq!(app.buffer().text(), "X beta");
    assert_eq!(app.mode(), Mode::Normal);
    app.execute(Action::Undo);
    assert_eq!(app.buffer().text(), "alpha beta");
}

#[test]
fn bracketed_paste_into_prompts_does_not_edit_the_document() {
    for kind in [
        PromptKind::Command,
        PromptKind::SearchForward,
        PromptKind::SearchBackward,
        PromptKind::SaveAs,
    ] {
        let mut app = app("document");
        app.execute(Action::Prompt(kind));
        app.execute(Action::PromptChar('x'));
        app.execute(Action::PromptLeft);
        app.handle_paste("YZ\nQ");
        assert_eq!(app.prompt(), Some(("YZ Qx", 4)));
        assert_eq!(app.mode(), Mode::Prompt(kind));
        assert_eq!(app.buffer().text(), "document");
        assert!(!app.buffer().is_modified());
    }
}

#[test]
fn bracketed_paste_closes_the_help_overlay() {
    let mut app = app("text");
    prompt(&mut app, PromptKind::Command, "help");
    app.handle_paste("ignored");
    assert!(!app.help_visible());
    assert_eq!(app.buffer().text(), "text");
}

#[test]
fn help_command_opens_a_modal_overlay() {
    let mut app = app("text");
    prompt(&mut app, PromptKind::Command, "help");
    assert!(app.help_visible());
    assert_eq!(app.mode(), Mode::Normal);

    app.handle_key(key('x'));
    assert!(!app.help_visible());
    assert_eq!(app.buffer().text(), "text");
}

#[test]
fn command_prompt_history_is_browsable() {
    let mut app = app("text");
    prompt(&mut app, PromptKind::Command, "noh");

    app.execute(Action::Prompt(PromptKind::Command));
    app.execute(Action::PromptHistory(true));
    assert_eq!(app.prompt(), Some(("noh", 3)));
    app.execute(Action::PromptHistory(false));
    assert_eq!(app.prompt(), Some(("", 0)));
    app.execute(Action::PromptCancel);
    assert_eq!(app.mode(), Mode::Normal);
}

#[test]
fn configured_key_override_can_trigger_save_prompt() {
    let mut config = Config::default();
    config.keymap.insert("save".to_owned(), "<C-s>".to_owned());
    let mut app = App::new(config, Buffer::from_text("x"));
    app.handle_key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    assert_eq!(app.prompt_prefix(), Some("Save as: "));
}

#[test]
fn binary_reports_version_and_help() {
    let version = Command::new(env!("CARGO_BIN_EXE_vellum"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(version.status.success());
    let expected = format!("Vellum {}", env!("CARGO_PKG_VERSION"));
    assert!(String::from_utf8_lossy(&version.stdout).contains(&expected));

    let help = Command::new(env!("CARGO_BIN_EXE_vellum"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("Usage: vellum"));
}
