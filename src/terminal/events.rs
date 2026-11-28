//! Terminal event adapter.

use std::{io, time::Duration};

use crossterm::event::{self, Event, KeyEvent, KeyEventKind};

use super::signals;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputEvent {
    Key(KeyEvent),
    Paste(String),
    Resize,
    Shutdown,
}

/// Waits up to `timeout` for an input event. Key-release events (produced by
/// some enhanced-keyboard terminals) are ignored to avoid double actions.
pub fn poll(timeout: Duration) -> io::Result<Option<InputEvent>> {
    if signals::requested() {
        return Ok(Some(InputEvent::Shutdown));
    }
    if !event::poll(timeout)? {
        return Ok(None);
    }
    match event::read()? {
        Event::Key(key) if key.kind == KeyEventKind::Press || key.kind == KeyEventKind::Repeat => {
            Ok(Some(InputEvent::Key(key)))
        }
        Event::Key(_) => Ok(None),
        Event::Paste(text) => Ok(Some(InputEvent::Paste(text))),
        Event::Resize(_, _) => Ok(Some(InputEvent::Resize)),
        _ => Ok(None),
    }
}
