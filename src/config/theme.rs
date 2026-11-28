//! Built-in colour themes.

use crossterm::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyntaxPalette {
    pub keyword: Color,
    pub type_name: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
    pub function: Color,
    pub heading: Color,
    pub punctuation: Color,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    pub text: Color,
    pub line_number: Color,
    pub current_line: Color,
    pub status_fg: Color,
    pub status_bg: Color,
    pub search_fg: Color,
    pub search_bg: Color,
    pub error: Color,
    pub info: Color,
    pub syntax: SyntaxPalette,
}

pub const THEME_NAMES: &[&str] = &["dark", "light", "ansi"];

/// Returns a built-in theme by name. Unknown names fall back to `dark` at the
/// call site so configuration errors never leave the editor unstyled.
pub fn builtin(name: &str) -> Option<Theme> {
    match name.trim().to_ascii_lowercase().as_str() {
        "dark" => Some(dark()),
        "light" => Some(light()),
        "ansi" => Some(ansi()),
        _ => None,
    }
}

pub fn dark() -> Theme {
    Theme {
        name: "dark",
        text: Color::White,
        line_number: Color::DarkGrey,
        current_line: Color::Rgb {
            r: 35,
            g: 38,
            b: 44,
        },
        status_fg: Color::White,
        status_bg: Color::Rgb {
            r: 44,
            g: 62,
            b: 88,
        },
        search_fg: Color::Black,
        search_bg: Color::Yellow,
        error: Color::Red,
        info: Color::Green,
        syntax: SyntaxPalette {
            keyword: Color::Cyan,
            type_name: Color::Blue,
            string: Color::Green,
            number: Color::Yellow,
            comment: Color::DarkGrey,
            function: Color::Yellow,
            heading: Color::Magenta,
            punctuation: Color::Grey,
        },
    }
}

pub fn light() -> Theme {
    Theme {
        name: "light",
        text: Color::Black,
        line_number: Color::DarkGrey,
        current_line: Color::Rgb {
            r: 235,
            g: 235,
            b: 235,
        },
        status_fg: Color::Black,
        status_bg: Color::Rgb {
            r: 205,
            g: 215,
            b: 230,
        },
        search_fg: Color::Black,
        search_bg: Color::Yellow,
        error: Color::DarkRed,
        info: Color::DarkGreen,
        syntax: SyntaxPalette {
            keyword: Color::DarkBlue,
            type_name: Color::DarkCyan,
            string: Color::DarkGreen,
            number: Color::DarkRed,
            comment: Color::Grey,
            function: Color::DarkMagenta,
            heading: Color::DarkMagenta,
            punctuation: Color::DarkGrey,
        },
    }
}

pub fn ansi() -> Theme {
    Theme {
        name: "ansi",
        text: Color::Reset,
        line_number: Color::DarkGrey,
        current_line: Color::Reset,
        status_fg: Color::White,
        status_bg: Color::Blue,
        search_fg: Color::Black,
        search_bg: Color::Yellow,
        error: Color::Red,
        info: Color::Green,
        syntax: SyntaxPalette {
            keyword: Color::Cyan,
            type_name: Color::Blue,
            string: Color::Green,
            number: Color::Yellow,
            comment: Color::DarkGrey,
            function: Color::Yellow,
            heading: Color::Magenta,
            punctuation: Color::Grey,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_themes_are_available_case_insensitively() {
        for name in THEME_NAMES {
            let theme = builtin(&name.to_uppercase()).expect("built-in theme");
            assert_eq!(theme.name, *name);
        }
        assert!(builtin("missing").is_none());
    }
}
