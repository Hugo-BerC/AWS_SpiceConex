//! The single redaction function for free text (docs/11 section 8, rule 3).
//!
//! Rules are named so a mutation test can drop one and prove the canary suite notices.

const MASK: &str = "[REDACTED]";

/// A named redaction rule.
pub struct Rule {
    pub name: &'static str,
    pub apply: fn(&str) -> String,
}

/// Every rule, in application order.
pub static RULES: [Rule; 4] = [
    Rule {
        name: "access_key_id",
        apply: access_key_ids,
    },
    Rule {
        name: "secret_key_value",
        apply: secret_key_values,
    },
    Rule {
        name: "authorization",
        apply: authorization_values,
    },
    Rule {
        name: "base64_run",
        apply: base64_runs,
    },
];

/// Redact `input` with all rules.
pub fn redact(input: &str) -> String {
    redact_with(RULES.iter(), input)
}

/// Redact `input` with a chosen rule set (used by the mutation test).
pub fn redact_with<'a>(rules: impl IntoIterator<Item = &'a Rule>, input: &str) -> String {
    rules
        .into_iter()
        .fold(input.to_owned(), |acc, r| (r.apply)(&acc))
}

/// Rules without the one called `name`.
pub fn rules_without(name: &str) -> Vec<&'static Rule> {
    RULES.iter().filter(|r| r.name != name).collect()
}

const SECRET_KEYS: [&str; 7] = [
    "secretaccesskey",
    "sessiontoken",
    "tokenvalue",
    "streamurl",
    "aws_secret_access_key",
    "aws_session_token",
    "aws_ssm_start_session_response",
];

fn access_key_ids(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut last = 0;
    while i + 20 <= b.len() {
        let prefix = &b[i..i + 4];
        let body_ok = b[i + 4..i + 20]
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
        if (prefix == b"AKIA" || prefix == b"ASIA") && body_ok {
            out.push_str(&s[last..i]);
            out.push_str(MASK);
            i += 20;
            last = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&s[last..]);
    out
}

/// Replace the value after `key` (case-insensitive) up to a terminator byte.
fn redact_after_key(s: &str, key: &str, is_end: fn(u8) -> bool) -> String {
    let lower = s.to_ascii_lowercase();
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(pos) = lower[from..].find(key) {
        let key_end = from + pos + key.len();
        from = key_end;
        let mut i = key_end;
        while i < b.len() && matches!(b[i], b'"' | b'\'' | b' ') {
            i += 1;
        }
        if i >= b.len() || !matches!(b[i], b':' | b'=') {
            continue;
        }
        i += 1;
        while i < b.len() && matches!(b[i], b' ' | b'"' | b'\'') {
            i += 1;
        }
        let start = i;
        while i < b.len() && !is_end(b[i]) {
            i += 1;
        }
        if i == start || start < last {
            continue;
        }
        out.push_str(&s[last..start]);
        out.push_str(MASK);
        last = i;
        from = i;
    }
    out.push_str(&s[last..]);
    out
}

fn secret_key_values(s: &str) -> String {
    let end: fn(u8) -> bool =
        |c| c.is_ascii_whitespace() || matches!(c, b',' | b'}' | b'"' | b'\'');
    SECRET_KEYS
        .iter()
        .fold(s.to_owned(), |acc, k| redact_after_key(&acc, k, end))
}

fn authorization_values(s: &str) -> String {
    redact_after_key(s, "authorization", |c| matches!(c, b'\n' | b'\r' | b'"'))
}

fn base64_runs(s: &str) -> String {
    let is_b64 = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-');
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() >= 40 {
            out.push_str(MASK);
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in s.chars() {
        if is_b64(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_key_id_akia_and_asia() {
        let r = redact("keys AKIAIOSFODNN7EXAMPLE and ASIAIOSFODNN7EXAMPLE end");
        assert_eq!(r, "keys [REDACTED] and [REDACTED] end");
    }

    #[test]
    fn access_key_id_glued_to_text() {
        assert_eq!(redact("keyAKIAIOSFODNN7EXAMPLE"), "key[REDACTED]");
        assert_eq!(redact("x_ASIAIOSFODNN7EXAMPLEy"), "x_[REDACTED]y");
    }
    #[test]
    fn secret_access_key_json_and_kv() {
        let r =
            redact(r#"{"SecretAccessKey": "wJalrXUtnFEMI", "x": 1} aws_secret_access_key=abc123"#);
        assert!(!r.contains("wJalrXUtnFEMI") && !r.contains("abc123"));
        assert!(r.contains("\"x\": 1"));
    }

    #[test]
    fn session_token_value() {
        let r = redact(r#"{"SessionToken":"tok-canary-1"} aws_session_token = tok-canary-2"#);
        assert!(!r.contains("tok-canary"));
    }

    #[test]
    fn token_value() {
        assert!(!redact(r#""TokenValue":"canary-token""#).contains("canary-token"));
    }

    #[test]
    fn stream_url() {
        let r = redact("StreamUrl: wss://ssmmessages.example/v1/data-channel/abc?x=1");
        assert!(!r.contains("wss://"));
    }

    #[test]
    fn start_session_response_env() {
        let r = redact(r#"AWS_SSM_START_SESSION_RESPONSE={"SessionId":"s-1"}"#);
        assert!(!r.contains("SessionId") || r.contains(MASK));
        assert!(r.contains(MASK));
    }

    #[test]
    fn authorization_header() {
        let r = redact("Authorization: AWS4-HMAC-SHA256 Credential=x\nnext line");
        assert!(!r.contains("HMAC"));
        assert!(r.contains("next line"));
    }

    #[test]
    fn base64_run_40_or_more() {
        let long = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5";
        assert!(!redact(&format!("blob {long} end")).contains(long));
        assert_eq!(redact("short abc123 text"), "short abc123 text");
    }

    #[test]
    fn plain_text_unchanged() {
        let s = "Access denied for ssm:DescribeInstanceInformation in us-east-1";
        assert_eq!(redact(s), s);
    }

    #[test]
    fn mutation_without_rule_leaks() {
        let rules = rules_without("access_key_id");
        let r = redact_with(rules, "AKIAIOSFODNN7EXAMPLE");
        assert!(r.contains("AKIAIOSFODNN7EXAMPLE"));
    }
}
