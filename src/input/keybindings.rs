//! User-overridable key bindings.

use std::collections::BTreeMap;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeySpec {
    pub code: KeyCode,
    pub modifiers: KeyModifiers,
}

impl KeySpec {
    pub fn matches(self, key: KeyEvent) -> bool {
        // SHIFT is encoded in the character itself for printable keys.
        let expected = self.modifiers & !KeyModifiers::SHIFT;
        let actual = key.modifiers & !KeyModifiers::SHIFT;
        self.code == key.code && expected == actual
    }
}

/// Parses Vim-style key names: `g`, `<Esc>`, `<CR>`, `<C-s>`, `<S-Tab>`.
pub fn parse_key(value: &str) -> Option<KeySpec> {
    let value = value.trim();
    if let Some(inner) = value.strip_prefix('<').and_then(|v| v.strip_suffix('>')) {
        let mut parts = inner.split('-').collect::<Vec<_>>();
        let name = parts.pop()?;
        let mut modifiers = KeyModifiers::NONE;
        for part in parts {
            match part.to_ascii_uppercase().as_str() {
                "C" | "CTRL" => modifiers |= KeyModifiers::CONTROL,
                "S" | "SHIFT" => modifiers |= KeyModifiers::SHIFT,
                "A" | "M" | "ALT" => modifiers |= KeyModifiers::ALT,
                _ => return None,
            }
        }
        let code = match name.to_ascii_lowercase().as_str() {
            "esc" | "escape" => KeyCode::Esc,
            "cr" | "enter" | "return" => KeyCode::Enter,
            "tab" => KeyCode::Tab,
            "space" => KeyCode::Char(' '),
            "backspace" | "bs" => KeyCode::Backspace,
            "del" | "delete" => KeyCode::Delete,
            "home" => KeyCode::Home,
            "end" => KeyCode::End,
            "pageup" | "pgup" => KeyCode::PageUp,
            "pagedown" | "pgdn" => KeyCode::PageDown,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "f1" => KeyCode::F(1),
            "f2" => KeyCode::F(2),
            "f3" => KeyCode::F(3),
            "f4" => KeyCode::F(4),
            "f5" => KeyCode::F(5),
            "f6" => KeyCode::F(6),
            "f7" => KeyCode::F(7),
            "f8" => KeyCode::F(8),
            "f9" => KeyCode::F(9),
            "f10" => KeyCode::F(10),
            "f11" => KeyCode::F(11),
            "f12" => KeyCode::F(12),
            single if single.chars().count() == 1 => {
                let ch = single.chars().next()?;
                KeyCode::Char(if modifiers.contains(KeyModifiers::SHIFT) {
                    ch.to_ascii_uppercase()
                } else {
                    ch.to_ascii_lowercase()
                })
            }
            _ => return None,
        };
        Some(KeySpec { code, modifiers })
    } else {
        let mut chars = value.chars();
        let ch = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        Some(KeySpec {
            code: KeyCode::Char(ch),
            modifiers: KeyModifiers::NONE,
        })
    }
}

#[derive(Debug, Default)]
pub struct KeyBindings {
    entries: Vec<(String, KeySpec)>,
}

impl KeyBindings {
    pub fn from_config(overrides: &BTreeMap<String, String>) -> Self {
        let mut entries = Vec::new();
        for (action, key) in overrides {
            if Action::from_name(action).is_none() {
                log::warn!("ignoring unknown keybinding action '{action}'");
                continue;
            }
            match parse_key(key) {
                Some(spec) => entries.push((action.clone(), spec)),
                None => log::warn!("ignoring invalid keybinding '{key}' for '{action}'"),
            }
        }
        Self { entries }
    }

    pub fn action_for(&self, key: KeyEvent) -> Option<Action> {
        self.entries
            .iter()
            .find(|(_, spec)| spec.matches(key))
            .and_then(|(name, _)| Action::from_name(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn parses_special_keys() {
        assert_eq!(
            parse_key("<Esc>"),
            Some(KeySpec {
                code: KeyCode::Esc,
                modifiers: KeyModifiers::NONE
            })
        );
        assert_eq!(
            parse_key("<C-s>"),
            Some(KeySpec {
                code: KeyCode::Char('s'),
                modifiers: KeyModifiers::CONTROL
            })
        );
        assert_eq!(parse_key("g").unwrap().code, KeyCode::Char('g'));
        assert!(parse_key("<unknown>").is_none());
    }

    #[test]
    fn overrides_resolve_to_actions() {
        let mut map = BTreeMap::new();
        map.insert("save".to_owned(), "<C-s>".to_owned());
        map.insert("bogus".to_owned(), "x".to_owned());
        let bindings = KeyBindings::from_config(&map);
        assert_eq!(
            bindings.action_for(key(KeyCode::Char('s'), KeyModifiers::CONTROL)),
            Some(Action::Command(super::super::commands::Command::Write(
                None
            )))
        );
        assert_eq!(
            bindings.action_for(key(KeyCode::Char('s'), KeyModifiers::NONE)),
            None
        );
    }
}
