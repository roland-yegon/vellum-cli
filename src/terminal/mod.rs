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
    cursor::{Hide, SetCursorStyle, Show},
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

/// Restores the terminal to its original state. Safe to call repeatedly.
pub fn restore_terminal() {
    if !ACTIVE.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut stdout = io::stdout();
    let _ = execute!(
        stdout,
        DisableBracketedPaste,
        ResetColor,
        SetCursorStyle::DefaultUserShape,
        Show,
        LeaveAlternateScreen
    );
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
