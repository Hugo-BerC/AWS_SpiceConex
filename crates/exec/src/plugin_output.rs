//! Parsing of the plugin's output: the port-forward readiness line and stderr excerpts.
use core::redact::redact;
use std::io::{BufRead, Read};
/// Line printed by the plugin when a port-forward session accepts connections (spike S4).
/// BLOCKED: the exact text of the real plugin is not verified (S4 is pending, ADR-0001). Only the
/// stub prints it. Readiness additionally requires a local connect probe, so a wrong constant
/// delays Ready (timeout) and never fakes it.
pub const WAITING_LINE: &str = core::domain::tunnel::WAITING_LINE;
/// Longest stderr excerpt kept for an error message.
pub const MAX_EXCERPT_CHARS: usize = 2000;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Waiting,
    Other,
}
#[must_use]
pub fn is_waiting_line(line: &str) -> bool {
    line.contains(WAITING_LINE)
}
#[must_use]
pub fn classify_line(line: &str) -> LineKind {
    if is_waiting_line(line) {
        LineKind::Waiting
    } else {
        LineKind::Other
    }
}
/// Redacted, control-character-free, length-capped copy of plugin text for errors and the audit
/// trail.
#[must_use]
pub fn redacted_excerpt(text: &str, max_chars: usize) -> String {
    let clean = redact(text);
    let mut out: String = clean
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(max_chars)
        .collect();
    if clean.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}
/// Longest chunk read as one line, in bytes.
pub const LINE_MAX: usize = 8192;

/// Read `source` line by line, handing each redacted excerpt to `on_line` until it returns false,
/// the source ends or a read fails.
///
/// A line longer than `LINE_MAX` bytes is cut there and the rest of it is discarded, never
/// emitted as a second line (B44). Each piece of a split line would be redacted on its own, so a
/// secret straddling the cut would reach the caller half by half. The trailing partial token of
/// the kept part is dropped too, since a secret may begin inside it.
pub fn read_redacted_lines<R: Read>(source: R, mut on_line: impl FnMut(String) -> bool) {
    let mut reader = std::io::BufReader::new(source);
    let mut raw = Vec::new();
    let mut skipped = Vec::new();
    loop {
        raw.clear();
        match (&mut reader)
            .take(LINE_MAX as u64)
            .read_until(b'\n', &mut raw)
        {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if raw.last() != Some(&b'\n') && raw.len() == LINE_MAX {
            loop {
                skipped.clear();
                match (&mut reader)
                    .take(LINE_MAX as u64)
                    .read_until(b'\n', &mut skipped)
                {
                    Ok(0) | Err(_) => break,
                    Ok(_) if skipped.last() == Some(&b'\n') => break,
                    Ok(_) => {}
                }
            }
            while raw.last().is_some_and(|c| {
                c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=' | b'_' | b'-')
            }) {
                raw.pop();
            }
        }
        let text = String::from_utf8_lossy(&raw);
        let line = redacted_excerpt(text.trim_end_matches(['\r', '\n']), MAX_EXCERPT_CHARS);
        if !on_line(line) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classifies_waiting_line() {
        assert_eq!(
            classify_line("Waiting for connections..."),
            LineKind::Waiting
        );
        assert_eq!(classify_line("Port 1 opened"), LineKind::Other);
    }
    #[test]
    fn excerpt_redacts_and_caps() {
        let e = redacted_excerpt("boom AKIAABCDEFGHIJKLMNOP \u{1b}[31m tail", 12);
        assert!(!e.contains("AKIAABCDEFGHIJKLMNOP"));
        assert!(!e.contains('\u{1b}'));
        assert!(e.ends_with("..."));
    }
}
