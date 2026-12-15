//! In-memory diagnostic log the Log panel shows. Every text passes through `redact` on the way
//! in, so nothing secret is ever held here. Bounded: the oldest entries fall off. Not a file and
//! not the audit log.
use crate::redact::redact;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Entries kept.
const CAPACITY: usize = 2000;
/// Longest text of one entry, in characters.
const MAX_CHARS: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub seq: u64,
    /// Unix milliseconds.
    pub at_ms: u64,
    pub level: Level,
    /// Short component name, e.g. `cli` or `sign-in`.
    pub source: String,
    pub text: String,
}

#[derive(Default)]
struct Inner {
    next: u64,
    entries: VecDeque<Entry>,
}

#[derive(Default)]
pub struct LogBuffer {
    inner: Mutex<Inner>,
}

impl LogBuffer {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Redact, bound and append.
    pub fn push(&self, level: Level, source: &str, text: &str) {
        let clean: String = redact(text)
            .chars()
            .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
            .take(MAX_CHARS)
            .collect();
        let at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0));
        let mut g = self.lock();
        g.next += 1;
        let seq = g.next;
        if g.entries.len() >= CAPACITY {
            g.entries.pop_front();
        }
        g.entries.push_back(Entry {
            seq,
            at_ms,
            level,
            source: redact(source),
            text: clean,
        });
    }

    /// Entries with `seq` greater than `after`, oldest first.
    pub fn since(&self, after: u64) -> Vec<Entry> {
        self.lock()
            .entries
            .iter()
            .filter(|e| e.seq > after)
            .cloned()
            .collect()
    }
}

/// The process-wide buffer.
pub fn global() -> &'static LogBuffer {
    static G: OnceLock<LogBuffer> = OnceLock::new();
    G.get_or_init(LogBuffer::default)
}

pub fn debug(source: &str, text: &str) {
    global().push(Level::Debug, source, text);
}
pub fn info(source: &str, text: &str) {
    global().push(Level::Info, source, text);
}
pub fn warn(source: &str, text: &str) {
    global().push(Level::Warn, source, text);
}
pub fn error(source: &str, text: &str) {
    global().push(Level::Error, source, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_redacted_bounded_and_ordered() {
        let b = LogBuffer::default();
        b.push(Level::Info, "cli", "key AKIACANARY0000000001 here");
        for i in 0..CAPACITY + 5 {
            b.push(Level::Debug, "cli", &format!("n{i}"));
        }
        let all = b.since(0);
        assert_eq!(all.len(), CAPACITY);
        assert!(all.windows(2).all(|w| w[0].seq < w[1].seq));
        let b2 = LogBuffer::default();
        b2.push(Level::Info, "cli", "key AKIACANARY0000000001 here");
        assert!(!b2.since(0)[0].text.contains("AKIACANARY"));
        assert_eq!(b2.since(1).len(), 0);
    }
}
