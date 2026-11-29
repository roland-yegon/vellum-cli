//! Terminal lifecycle: raw mode, alternate screen and guaranteed restoration.

pub mod clipboard;
pub mod events;
pub mod rendering;
pub mod signals;

pub use events::InputEvent;

use std::{
    io::{self, Write},
    sync::atomic::{AtomicBool, Ordering},
};

use crossterm::{
    cursor::{Hide, Show},
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute, queue,
    style::ResetColor,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TerminalError {
    #[error("terminal initialization failed: {0}")]
    Io(#[from] io::Error),
}

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Commands used whenever Vellum releases the terminal.
///
/// The real terminal cursor is hidden while Vellum draws its own logical
/// cursor. Showing it again is required, but its style is deliberately left
/// untouched: `DefaultUserShape` is not a query and can change a user's chosen
/// shape. These commands also avoid cursor-style capabilities entirely.
fn restore_commands<W: Write>(out: &mut W) -> io::Result<()> {
    queue!(
        out,
        DisableBracketedPaste,
        ResetColor,
        Show,
        LeaveAlternateScreen
    )
}

/// Restores the terminal to its original state. Safe to call repeatedly.
pub fn restore_terminal() {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut stdout = io::stdout();
    let _ = restore_commands(&mut stdout).and_then(|()| stdout.flush());
    let _ = disable_raw_mode();
}

/// Installs a panic hook that restores the terminal before printing the
/// panic message. `Terminal::drop` covers all non-panicking exits.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        previous(info);
    }));
}

pub struct Terminal {
    active: bool,
}

impl Terminal {
    pub fn new() -> Result<Self, TerminalError> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(error) = execute!(stdout, EnterAlternateScreen, EnableBracketedPaste, Hide) {
            // A partial setup may already have changed the screen, paste mode
            // or cursor visibility. Undo all of them before leaving raw mode.
            let _ = restore_commands(&mut stdout).and_then(|()| stdout.flush());
            let _ = disable_raw_mode();
            return Err(TerminalError::Io(error));
        }
        ACTIVE.store(true, Ordering::SeqCst);
        Ok(Self { active: true })
    }

    /// Sends an OSC 52 clipboard write. Terminals without support ignore it;
    /// the editor's internal yank register is always available.
    pub fn copy_to_clipboard(&mut self, text: &str) -> io::Result<()> {
        let mut stdout = io::stdout();
        queue!(stdout, crossterm::style::Print(clipboard::osc52(text)))?;
        stdout.flush()
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if self.active {
            self.active = false;
            restore_terminal();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_shows_the_cursor_without_changing_its_style() {
        let mut bytes = Vec::new();
        restore_commands(&mut bytes).unwrap();
        let output = String::from_utf8(bytes).unwrap();

        assert!(
            output.contains("\x1b[?25h"),
            "cursor must be shown: {output:?}"
        );
        assert!(
            output.contains("\x1b[?2004l"),
            "bracketed paste must be disabled: {output:?}"
        );
        assert!(
            output.contains("\x1b[?1049l"),
            "alternate screen must be left: {output:?}"
        );
        assert!(
            output.contains("\x1b[0m") || output.contains("\x1b[39;49m"),
            "colors and attributes must be reset: {output:?}"
        );
        assert!(
            !output.contains(" q"),
            "cursor style must not be changed: {output:?}"
        );
    }
}
