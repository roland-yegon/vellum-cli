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
    editor::{Buffer, Pos},
    input::{Action, Command as EditorCommand, InsertAt, Mode, Motion, Operator, PromptKind},
};

fn app(text: &str) -> App {
    App::new(Config::default(), Buffer::from_text(text))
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
