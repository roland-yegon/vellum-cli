//! Transient user-facing messages.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Info,
    Error,
}

#[derive(Debug, Default)]
pub struct MessageLog {
    current: Option<(Level, String)>,
}

impl MessageLog {
    pub fn set(&mut self, level: Level, text: impl Into<String>) {
        self.current = Some((level, text.into()));
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.set(Level::Info, text);
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.set(Level::Error, text);
    }

    pub fn clear(&mut self) {
        self.current = None;
    }

    pub fn current(&self) -> Option<(Level, &str)> {
        self.current
            .as_ref()
            .map(|(level, text)| (*level, text.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_latest_message() {
        let mut log = MessageLog::default();
        log.info("saved");
        assert_eq!(log.current(), Some((Level::Info, "saved")));
        log.error("failed");
        assert_eq!(log.current(), Some((Level::Error, "failed")));
        log.clear();
        assert!(log.current().is_none());
    }
}
