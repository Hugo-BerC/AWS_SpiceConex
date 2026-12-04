//! Production and read-only markers from user patterns (docs/11 section 4). No built-in patterns.
use serde::{Deserialize, Serialize};

/// User-defined patterns matched against the profile name and the account ID.
/// `*` matches any run of characters. Matching is case-sensitive.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextPatterns {
    pub production: Vec<String>,
    pub read_only: Vec<String>,
}

impl ContextPatterns {
    pub fn is_production(&self, profile: &str, account_id: &str) -> bool {
        any_match(&self.production, profile, account_id)
    }
    pub fn is_read_only(&self, profile: &str, account_id: &str) -> bool {
        any_match(&self.read_only, profile, account_id)
    }
    /// The first production pattern that matches the profile or the account ID.
    pub fn matched_production(&self, profile: &str, account_id: &str) -> Option<String> {
        self.production
            .iter()
            .find(|p| wildcard(p, profile) || wildcard(p, account_id))
            .cloned()
    }
    /// True when no pattern is set at all, so nothing can be marked (one-time UI notice).
    pub fn is_empty(&self) -> bool {
        self.production.is_empty() && self.read_only.is_empty()
    }
}

fn any_match(patterns: &[String], profile: &str, account_id: &str) -> bool {
    patterns
        .iter()
        .any(|p| wildcard(p, profile) || wildcard(p, account_id))
}

/// Glob with `*` only. An empty pattern matches nothing.
fn wildcard(pattern: &str, text: &str) -> bool {
    if pattern.is_empty() {
        return false;
    }
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == text;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if text.len() < first.len() + last.len() || !text.starts_with(first) || !text.ends_with(last) {
        return false;
    }
    let mut rest = &text[first.len()..text.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(production: &[&str], read_only: &[&str]) -> ContextPatterns {
        let v = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect();
        ContextPatterns {
            production: v(production),
            read_only: v(read_only),
        }
    }

    #[test]
    fn no_builtin_patterns() {
        assert!(!ContextPatterns::default().is_production("prod", "123456789012"));
    }

    #[test]
    fn matches_profile_or_account() {
        let c = p(&["prod-*", "999999999999"], &["*-ro"]);
        assert!(c.is_production("prod-eu", "111111111111"));
        assert!(c.is_production("dev", "999999999999"));
        assert!(!c.is_production("dev", "111111111111"));
        assert!(c.is_read_only("audit-ro", "1"));
        assert!(!c.is_read_only("audit", "1"));
    }

    #[test]
    fn matched_production_table() {
        // (production, read-only, profile, account, expected match, expected empty)
        type Row<'a> = (
            &'a [&'a str],
            &'a [&'a str],
            &'a str,
            &'a str,
            Option<&'a str>,
            bool,
        );
        let rows: [Row; 8] = [
            (&[], &[], "prod", "1", None, true),
            (&["prod-*"], &[], "prod-eu", "1", Some("prod-*"), false),
            (&["prod-*"], &[], "Prod-eu", "1", None, false),
            (
                &["999999999999"],
                &[],
                "dev",
                "999999999999",
                Some("999999999999"),
                false,
            ),
            (&["a*", "b*"], &[], "bx", "1", Some("b*"), false),
            (&["a*", "*x"], &[], "ax", "1", Some("a*"), false),
            (&[], &["*-ro"], "x-ro", "1", None, false),
            (&[""], &[], "", "", None, false),
        ];
        for (prod, ro, profile, account, want, empty) in rows {
            let c = p(prod, ro);
            assert_eq!(c.matched_production(profile, account).as_deref(), want);
            assert_eq!(c.is_empty(), empty);
        }
    }

    #[test]
    fn wildcard_edges() {
        assert!(wildcard("a*b*c", "aXbYc"));
        assert!(!wildcard("a*b*c", "aXcYb"));
        assert!(wildcard("*", "anything"));
        assert!(!wildcard("", ""));
        assert!(!wildcard("ab*ba", "aba"));
    }
}
