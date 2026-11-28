//! Lightweight, rule-driven syntax highlighting.
//!
//! Language definitions are plain data; adding a language means adding one
//! `Rules` constant and one enum variant. Highlighting is limited to visible
//! lines and memoises the lexer state at each line boundary, so scrolling a
//! large file does not rescans the whole document on every frame.

use std::path::Path;

use crate::editor::Buffer;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TokenKind {
    #[default]
    Plain,
    Keyword,
    TypeName,
    String,
    Number,
    Comment,
    Function,
    Heading,
    Punctuation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

/// Lexer state at the start of a line (multi-line comments/strings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    block_comment: bool,
    triple: Option<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    C,
    Python,
    JavaScript,
    Shell,
    Json,
    Toml,
    Markdown,
    Plain,
}

impl Language {
    pub fn detect(path: &Path) -> Self {
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match extension.as_str() {
            "rs" => Self::Rust,
            "c" | "h" | "cc" | "cpp" | "hpp" | "cxx" => Self::C,
            "py" | "pyw" => Self::Python,
            "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => Self::JavaScript,
            "sh" | "bash" | "zsh" => Self::Shell,
            "json" | "jsonc" => Self::Json,
            "toml" => Self::Toml,
            "md" | "markdown" | "mdown" => Self::Markdown,
            _ => Self::Plain,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::C => "C",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::Shell => "Shell",
            Self::Json => "JSON",
            Self::Toml => "TOML",
            Self::Markdown => "Markdown",
            Self::Plain => "Plain text",
        }
    }

    fn rules(self) -> &'static Rules {
        match self {
            Self::Rust => &RUST,
            Self::C => &C,
            Self::Python => &PYTHON,
            Self::JavaScript => &JAVASCRIPT,
            Self::Shell => &SHELL,
            Self::Json => &JSON,
            Self::Toml => &TOML,
            Self::Markdown => &MARKDOWN,
            Self::Plain => &PLAIN,
        }
    }
}

struct Rules {
    keywords: &'static [&'static str],
    types: &'static [&'static str],
    line_comment: Option<&'static str>,
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    triple_quotes: bool,
    heading_lines: bool,
}

const PLAIN: Rules = Rules {
    keywords: &[],
    types: &[],
    line_comment: None,
    block_comment: None,
    quotes: &[],
    triple_quotes: false,
    heading_lines: false,
};

const RUST: Rules = Rules {
    keywords: &[
        "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
        "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
        "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait",
        "true", "type", "unsafe", "use", "where", "while",
    ],
    types: &[
        "bool", "char", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64",
        "u128", "usize", "f32", "f64", "str", "String", "Vec", "Option", "Result",
    ],
    line_comment: Some("//"),
    block_comment: Some(("/*", "*/")),
    quotes: &['"', '\''],
    triple_quotes: false,
    heading_lines: false,
};

const C: Rules = Rules {
    keywords: &[
        "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
        "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
        "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
        "union", "unsigned", "void", "volatile", "while",
    ],
    types: &[
        "bool", "size_t", "ssize_t", "uint8_t", "int32_t", "FILE", "NULL",
    ],
    line_comment: Some("//"),
    block_comment: Some(("/*", "*/")),
    quotes: &['"', '\''],
    triple_quotes: false,
    heading_lines: false,
};

const PYTHON: Rules = Rules {
    keywords: &[
        "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
        "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
        "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True",
        "try", "while", "with", "yield",
    ],
    types: &[
        "int", "str", "float", "bool", "list", "dict", "tuple", "set", "bytes", "self",
    ],
    line_comment: Some("#"),
    block_comment: None,
    quotes: &['"', '\''],
    triple_quotes: true,
    heading_lines: false,
};

const JAVASCRIPT: Rules = Rules {
    keywords: &[
        "await",
        "break",
        "case",
        "catch",
        "class",
        "const",
        "continue",
        "default",
        "delete",
        "do",
        "else",
        "export",
        "extends",
        "false",
        "finally",
        "for",
        "from",
        "function",
        "if",
        "import",
        "in",
        "instanceof",
        "let",
        "new",
        "null",
        "of",
        "return",
        "static",
        "super",
        "switch",
        "this",
        "throw",
        "true",
        "try",
        "typeof",
        "undefined",
        "var",
        "void",
        "while",
        "yield",
    ],
    types: &[
        "Array", "Boolean", "Date", "Error", "Map", "Number", "Object", "Promise", "Set", "String",
    ],
    line_comment: Some("//"),
    block_comment: Some(("/*", "*/")),
    quotes: &['"', '\'', '`'],
    triple_quotes: false,
    heading_lines: false,
};

const SHELL: Rules = Rules {
    keywords: &[
        "alias", "case", "cd", "do", "done", "echo", "else", "elif", "esac", "exit", "export",
        "fi", "for", "function", "if", "in", "local", "read", "return", "set", "source", "then",
        "unset", "while",
    ],
    types: &[],
    line_comment: Some("#"),
    block_comment: None,
    quotes: &['"', '\''],
    triple_quotes: false,
    heading_lines: false,
};

const JSON: Rules = Rules {
    keywords: &["true", "false", "null"],
    types: &[],
    line_comment: None,
    block_comment: None,
    quotes: &['"'],
    triple_quotes: false,
    heading_lines: false,
};

const TOML: Rules = Rules {
    keywords: &["true", "false"],
    types: &[],
    line_comment: Some("#"),
    block_comment: None,
    quotes: &['"', '\''],
    triple_quotes: false,
    heading_lines: false,
};

const MARKDOWN: Rules = Rules {
    keywords: &[],
    types: &[],
    line_comment: None,
    block_comment: None,
    quotes: &['`'],
    triple_quotes: true,
    heading_lines: true,
};

/// Memoising highlighter. `states[i]` is the lexer state before line `i`.
#[derive(Debug)]
pub struct Highlighter {
    language: Language,
    states: Vec<Option<State>>,
}

impl Highlighter {
    pub fn new(language: Language) -> Self {
        Self {
            language,
            states: Vec::new(),
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn set_language(&mut self, language: Language) {
        if language != self.language {
            self.language = language;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.states.clear();
    }

    /// Invalidates cached state from `line` onwards after an edit.
    pub fn invalidate_from(&mut self, line: usize) {
        self.states.truncate(line);
    }

    fn state_before(&mut self, buffer: &Buffer, line: usize) -> State {
        while self.states.len() <= line {
            let index = self.states.len();
            let state = if index == 0 {
                State::default()
            } else {
                self.states[index - 1].unwrap_or_default()
            };
            // `states[index]` is the state at the *start* of line `index`,
            // i.e. the state left behind by the previous line.
            let next = if index > 0 && index - 1 < buffer.line_count() {
                scan_line(buffer.line_text(index - 1), state, self.language.rules()).1
            } else {
                state
            };
            self.states.push(Some(next));
        }
        self.states[line].unwrap_or_default()
    }

    /// Tokenises one line, returning byte ranges relative to that line.
    pub fn tokens(&mut self, buffer: &Buffer, line: usize) -> Vec<Token> {
        if line >= buffer.line_count() {
            return Vec::new();
        }
        let state = self.state_before(buffer, line);
        let (tokens, next) = scan_line(buffer.line_text(line), state, self.language.rules());
        if line + 1 == self.states.len() {
            self.states.push(Some(next));
        } else if line + 1 < self.states.len() {
            self.states[line + 1] = Some(next);
        }
        tokens
    }
}

fn emit(tokens: &mut Vec<Token>, start: usize, end: usize, kind: TokenKind) {
    if end <= start {
        return;
    }
    if let Some(last) = tokens.last_mut() {
        if last.kind == kind && last.end == start {
            last.end = end;
            return;
        }
    }
    tokens.push(Token { start, end, kind });
}

fn find_bytes(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    haystack
        .get(from..)?
        .find(needle)
        .map(|offset| from + offset)
}

fn scan_line(text: &str, mut state: State, rules: &Rules) -> (Vec<Token>, State) {
    let mut tokens = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;

    if let Some(quote) = state.triple {
        let marker = format!("{quote}{quote}{quote}");
        if let Some(end) = find_bytes(text, &marker, 0) {
            emit(&mut tokens, 0, end + 3, TokenKind::String);
            i = end + 3;
            state.triple = None;
        } else {
            emit(&mut tokens, 0, text.len(), TokenKind::String);
            return (tokens, state);
        }
    } else if state.block_comment {
        if let Some(end) = find_bytes(text, "*/", 0) {
            emit(&mut tokens, 0, end + 2, TokenKind::Comment);
            i = end + 2;
            state.block_comment = false;
        } else {
            emit(&mut tokens, 0, text.len(), TokenKind::Comment);
            return (tokens, state);
        }
    }

    if state.triple.is_none()
        && !state.block_comment
        && rules.heading_lines
        && text.trim_start().starts_with("```")
    {
        emit(&mut tokens, 0, text.len(), TokenKind::String);
        state.triple = Some('`');
        return (tokens, state);
    }
    if rules.heading_lines && state.triple.is_none() && text.trim_start().starts_with('#') {
        emit(&mut tokens, 0, text.len(), TokenKind::Heading);
        return (tokens, state);
    }

    let mut plain_start = i;
    while i < bytes.len() {
        let rest = &text[i..];
        let ch = bytes[i];

        if let Some(marker) = rules.line_comment {
            if rest.starts_with(marker) {
                emit(&mut tokens, plain_start, i, TokenKind::Plain);
                emit(&mut tokens, i, text.len(), TokenKind::Comment);
                return (tokens, state);
            }
        }
        if let Some((open, close)) = rules.block_comment {
            if rest.starts_with(open) {
                emit(&mut tokens, plain_start, i, TokenKind::Plain);
                match find_bytes(text, close, i + open.len()) {
                    Some(end) => {
                        emit(&mut tokens, i, end + close.len(), TokenKind::Comment);
                        i = end + close.len();
                    }
                    None => {
                        emit(&mut tokens, i, text.len(), TokenKind::Comment);
                        state.block_comment = true;
                        return (tokens, state);
                    }
                }
                plain_start = i;
                continue;
            }
        }
        if rules.triple_quotes && rest.starts_with("\"\"\"") {
            emit(&mut tokens, plain_start, i, TokenKind::Plain);
            match find_bytes(text, "\"\"\"", i + 3) {
                Some(end) => {
                    emit(&mut tokens, i, end + 3, TokenKind::String);
                    i = end + 3;
                }
                None => {
                    emit(&mut tokens, i, text.len(), TokenKind::String);
                    state.triple = Some('"');
                    return (tokens, state);
                }
            }
            plain_start = i;
            continue;
        }
        if rules.triple_quotes && rest.starts_with("'''") {
            emit(&mut tokens, plain_start, i, TokenKind::Plain);
            match find_bytes(text, "'''", i + 3) {
                Some(end) => {
                    emit(&mut tokens, i, end + 3, TokenKind::String);
                    i = end + 3;
                }
                None => {
                    emit(&mut tokens, i, text.len(), TokenKind::String);
                    state.triple = Some('\'');
                    return (tokens, state);
                }
            }
            plain_start = i;
            continue;
        }
        if rules.quotes.contains(&(ch as char)) {
            emit(&mut tokens, plain_start, i, TokenKind::Plain);
            let quote = ch;
            let mut j = i + 1;
            while j < bytes.len() {
                if bytes[j] == b'\\' && quote != b'`' {
                    j = (j + 2).min(bytes.len());
                    continue;
                }
                if bytes[j] == quote {
                    j += 1;
                    break;
                }
                j += char_at(bytes, j);
            }
            emit(&mut tokens, i, j, TokenKind::String);
            i = j;
            plain_start = i;
            continue;
        }
        if ch.is_ascii_digit() {
            let mut j = i + 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'.' | b'_'))
            {
                j += 1;
            }
            emit(&mut tokens, plain_start, i, TokenKind::Plain);
            emit(&mut tokens, i, j, TokenKind::Number);
            i = j;
            plain_start = i;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let mut j = i;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            let word = &text[i..j];
            let kind = if rules.keywords.contains(&word) {
                TokenKind::Keyword
            } else if rules.types.contains(&word) {
                TokenKind::TypeName
            } else if bytes.get(j) == Some(&b'(') {
                TokenKind::Function
            } else {
                TokenKind::Plain
            };
            if kind != TokenKind::Plain {
                emit(&mut tokens, plain_start, i, TokenKind::Plain);
                emit(&mut tokens, i, j, kind);
                plain_start = j;
            }
            i = j;
            continue;
        }
        if b"{}()[];:,.+-*/%=<>!&|^~?".contains(&ch) {
            emit(&mut tokens, plain_start, i, TokenKind::Plain);
            emit(&mut tokens, i, i + 1, TokenKind::Punctuation);
            i += 1;
            plain_start = i;
            continue;
        }
        i += char_at(bytes, i);
    }
    emit(&mut tokens, plain_start, text.len(), TokenKind::Plain);
    (tokens, state)
}

fn char_at(bytes: &[u8], index: usize) -> usize {
    let byte = bytes[index];
    if byte < 0x80 {
        1
    } else if byte < 0xe0 {
        2
    } else if byte < 0xf0 {
        3
    } else {
        4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(tokens: &[Token]) -> Vec<TokenKind> {
        tokens.iter().map(|token| token.kind).collect()
    }

    #[test]
    fn detects_languages_by_extension() {
        assert_eq!(Language::detect(Path::new("main.rs")), Language::Rust);
        assert_eq!(Language::detect(Path::new("x.RS")), Language::Rust);
        assert_eq!(Language::detect(Path::new("notes.md")), Language::Markdown);
        assert_eq!(Language::detect(Path::new("data")), Language::Plain);
    }

    #[test]
    fn highlights_rust_keywords_strings_and_comments() {
        let buffer = Buffer::from_text("fn main() { let x = \"hi\"; } // note");
        let mut highlighter = Highlighter::new(Language::Rust);
        let tokens = highlighter.tokens(&buffer, 0);
        assert!(kinds(&tokens).contains(&TokenKind::Keyword));
        assert!(kinds(&tokens).contains(&TokenKind::String));
        assert!(kinds(&tokens).contains(&TokenKind::Comment));
    }

    #[test]
    fn tracks_block_comments_across_lines() {
        let buffer = Buffer::from_text("/* start\nmiddle\nend */ fn f() {}");
        let mut highlighter = Highlighter::new(Language::C);
        assert_eq!(
            kinds(&highlighter.tokens(&buffer, 1)),
            vec![TokenKind::Comment]
        );
        let last = highlighter.tokens(&buffer, 2);
        assert_eq!(last[0].kind, TokenKind::Comment);
        assert!(kinds(&last).contains(&TokenKind::Function));
    }

    #[test]
    fn tracks_python_triple_quoted_strings() {
        let buffer = Buffer::from_text("\"\"\"doc\nmore\n\"\"\"\nvalue = 1");
        let mut highlighter = Highlighter::new(Language::Python);
        assert_eq!(
            kinds(&highlighter.tokens(&buffer, 1)),
            vec![TokenKind::String]
        );
        let tokens = highlighter.tokens(&buffer, 3);
        assert!(kinds(&tokens).contains(&TokenKind::Number));
    }

    #[test]
    fn invalidation_recomputes_state_after_edit() {
        let mut buffer = Buffer::from_text("/* comment\nstill comment\n");
        let mut highlighter = Highlighter::new(Language::Rust);
        assert_eq!(
            kinds(&highlighter.tokens(&buffer, 1)),
            vec![TokenKind::Comment]
        );
        buffer.insert(crate::editor::Pos::new(0, 0), "*/");
        highlighter.invalidate_from(0);
        let tokens = highlighter.tokens(&buffer, 1);
        assert!(!kinds(&tokens).contains(&TokenKind::Comment));
    }

    #[test]
    fn markdown_headings_are_highlighted() {
        let buffer = Buffer::from_text("# Title\ntext");
        let mut highlighter = Highlighter::new(Language::Markdown);
        assert_eq!(
            kinds(&highlighter.tokens(&buffer, 0)),
            vec![TokenKind::Heading]
        );
    }
}
