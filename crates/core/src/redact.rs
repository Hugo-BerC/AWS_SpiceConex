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

/// Redact an AWS identifier or display name (document, cluster, database, zone, tag, ARN). Same
/// rules as `redact`, but the long-run rule treats `-` and `_` as word separators, so a long name
/// made of words (`AWSSupport-TroubleshootManagedInstanceConnectivity...`) stays readable while one
/// unbroken run of 40 or more base64 characters is still masked. Free text (errors, command
/// output, parameter values) keeps using `redact`.
pub fn redact_name(input: &str) -> String {
    let masked = redact_with(rules_without("base64_run"), input);
    let mut out = String::with_capacity(masked.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        out.push_str(if run.len() >= 40 { MASK } else { run });
        run.clear();
    };
    for c in masked.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=') {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}
/// Redact `input` with a chosen rule set (used by the mutation test).
pub fn redact_with<'a>(rules: impl IntoIterator<Item = &'a Rule>, input: &str) -> String {
    rules
        .into_iter()
        .fold(input.to_owned(), |acc, r| (r.apply)(&acc))
}

/// Redact a local file path (AWS config file, backup, tool binary). A path is not a secret, and
/// Unix temp and home paths are often one long base64-shaped run, so the long-run rule is not
/// applied. Every other rule still is (access key ID shapes, secret key pairs, control characters
/// fall back to the full `redact`).
pub fn redact_path(input: &str) -> String {
    let strict = redact_with(rules_without("base64_run"), input);
    if strict == input && !input.chars().any(char::is_control) {
        strict
    } else {
        redact(input)
    }
}

/// Redact `input` but keep the whole-word occurrences of `keep` verbatim. For names that are not
/// secrets (AWS CLI profile and sso-session names), which the base64-run rule would otherwise mask
/// when they are 40 characters or longer. A name is kept only when the other rules leave it
/// unchanged (no access key ID shape, no secret key pair) and it has no control characters. A name
/// inside a longer run is not kept, so a secret that merely contains a name is still masked.
pub fn redact_keeping(input: &str, keep: &[&str]) -> String {
    const MARK: char = '\u{1}';
    let strict = rules_without("base64_run");
    let mut names: Vec<&str> = keep
        .iter()
        .copied()
        .filter(|n| {
            !n.is_empty()
                && n.len() <= 128
                && !n.chars().any(char::is_control)
                && redact_with(strict.iter().copied(), n) == *n
        })
        .collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    names.dedup();
    let mut text: String = input.chars().filter(|c| *c != MARK).collect();
    for (i, name) in names.iter().enumerate() {
        text = replace_whole(&text, name, &format!("{MARK}{i}{MARK}"));
    }
    let mut out = redact(&text);
    for (i, name) in names.iter().enumerate() {
        out = out.replace(&format!("{MARK}{i}{MARK}"), name);
    }
    out.chars().filter(|c| *c != MARK).collect()
}

fn is_b64(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-')
}

/// Replace occurrences of `name` not glued to another base64-like character.
fn replace_whole(s: &str, name: &str, with: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(pos) = s[from..].find(name) {
        let start = from + pos;
        let end = start + name.len();
        let before_ok = !s[..start].chars().next_back().is_some_and(is_b64);
        let after_ok = !s[end..].chars().next().is_some_and(is_b64);
        if before_ok && after_ok {
            out.push_str(&s[last..start]);
            out.push_str(with);
            last = end;
            from = end;
        } else {
            from = start + name.chars().next().map_or(1, char::len_utf8);
        }
    }
    out.push_str(&s[last..]);
    out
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
    fn local_paths_stay_readable_but_key_shapes_are_masked() {
        let mac = "/var/folders/td/609dj45d7gl546wl1mn7dsbh0000gn/T/spiceconex-app-cfg-flow-40373/aws/config";
        assert_eq!(redact_path(mac), mac);
        let linux = "/tmp/spiceconex-app-cfg-flow-15016/aws/config";
        assert_eq!(redact_path(linux), linux);
        assert!(redact_path("/Users/test/AKIACANARY0000000001/.aws/config").contains(MASK));
    }

    #[test]
    fn keeping_a_unix_config_path_shows_it_in_full() {
        let path = "/tmp/spiceconex-app-cfg-flow-15016/aws/config";
        let text = format!("Profile \"p\" (the AWS CLI read {path}). Fix it.");
        assert!(redact(&text).contains(MASK));
        assert_eq!(redact_keeping(&text, &[path]), text);
    }

    #[test]
    fn keeping_names_shows_long_profile_and_sso_session_names_but_masks_secrets() {
        let profile = "spiceconex-123456789012-AWSAdministratorAccess-eu";
        let session = "corp-identity-center-session-name-0123456789";
        let msg = format!(
            "Unable to retrieve credentials: Error loading SSO Token: Token for {session} does not exist (profile {profile}) AKIAIOSFODNN7EXAMPLE {}",
            "Q".repeat(48)
        );
        assert!(!redact(&msg).contains(session));
        let r = redact_keeping(&msg, &[profile, session]);
        assert!(
            r.contains(&format!("Token for {session} does not exist")),
            "{r}"
        );
        assert!(r.contains(&format!("(profile {profile})")), "{r}");
        assert!(!r.contains("AKIAIOSFODNN7EXAMPLE") && !r.contains(&"Q".repeat(48)));
        // A secret that contains a kept name, or a kept name that is a key shape, stays masked.
        let glued = format!("{}{session}", "Z".repeat(10));
        assert!(!redact_keeping(&glued, &[session]).contains(session));
        assert_eq!(
            redact_keeping("x AKIAIOSFODNN7EXAMPLE", &["AKIAIOSFODNN7EXAMPLE"]),
            "x [REDACTED]"
        );
        assert!(!redact_keeping("aws_session_token=abc", &["abc"]).contains("abc"));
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
    fn names_of_40_or_more_characters_stay_readable_but_secrets_do_not() {
        let doc = "AWSSupport-Troubleshoot-ManagedInstance-ConnectivityCheck-v2";
        assert!(doc.len() >= 40);
        assert_eq!(redact_name(doc), doc);
        assert_eq!(redact(doc), "[REDACTED]");
        assert!(!redact_name("key AKIAIOSFODNN7EXAMPLE").contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(!redact_name(&format!("blob {}", "Q".repeat(48))).contains("QQQQ"));
        assert!(!redact_name("aws_secret_access_key=abcdef0123").contains("abcdef0123"));
    }
    #[test]
    fn mutation_without_rule_leaks() {
        let rules = rules_without("access_key_id");
        let r = redact_with(rules, "AKIAIOSFODNN7EXAMPLE");
        assert!(r.contains("AKIAIOSFODNN7EXAMPLE"));
    }
}
