//! Property tests for `core::redact` (docs/11 section 8, rule 3).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use core::redact::{redact, redact_with, rules_without, RULES};
use proptest::prelude::*;
#[macro_use]
#[path = "support/props.rs"]
mod props;

const KEYS: [&str; 10] = [
    "SecretAccessKey",
    "SessionToken",
    "TokenValue",
    "StreamUrl",
    "aws_secret_access_key",
    "aws_session_token",
    "AWS_SSM_START_SESSION_RESPONSE",
    "sessiontoken",
    "TOKENVALUE",
    "STREAMURL",
];

/// Lower-case words separated by single spaces: no 40 character run, no key word.
fn plain_text() -> impl Strategy<Value = String> {
    proptest::collection::vec("[a-z]{1,8}", 0..12).prop_map(|w| w.join(" "))
}

/// A secret value that cannot occur in `plain_text` and is below the 40 character run limit.
fn short_secret() -> impl Strategy<Value = String> {
    "[A-Za-z0-9]{8,20}".prop_map(|s| format!("Zq9{s}"))
}

fn access_key_id() -> impl Strategy<Value = String> {
    (prop_oneof![Just("AKIA"), Just("ASIA")], "[A-Z0-9]{16}").prop_map(|(p, b)| format!("{p}{b}"))
}

fn base64_run() -> impl Strategy<Value = String> {
    "[A-Za-z0-9+/=_-]{40,90}"
}

fn kv(key: &str, sep: &str, value: &str) -> String {
    format!("{key}{sep}{value}")
}

const SEPS: [&str; 6] = ["\":\"", "\": \"", "=", " = ", ": ", "':'"];

props! {
    fn prop_redact_removes_seeded_access_key_ids(pre in plain_text(), id in access_key_id(), post in plain_text()) {
        let out = redact(&format!("{pre} {id} {post}"));
        check!(!out.contains(&id));
    }

    fn prop_redact_removes_seeded_key_value_secrets(
        pre in plain_text(),
        key in 0usize..KEYS.len(),
        sep in 0usize..SEPS.len(),
        secret in short_secret(),
        post in plain_text(),
        json_end in any::<bool>(),
    ) {
        let end = if json_end { "\"}" } else { " ," };
        let text = format!("{pre} {}{end} {post}", kv(KEYS[key], SEPS[sep], &secret));
        let out = redact(&text);
        check!(!out.contains(&secret));
    }

    fn prop_redact_removes_seeded_json_secrets(
        pre in plain_text(),
        key in 0usize..KEYS.len(),
        secret in short_secret(),
    ) {
        let text = format!("{pre} {{\"{}\":\"{secret}\",\"other\":1}}", KEYS[key]);
        check!(!redact(&text).contains(&secret));
    }

    fn prop_redact_removes_seeded_base64_runs(pre in plain_text(), run in base64_run(), post in plain_text()) {
        let out = redact(&format!("{pre} {run} {post}"));
        check!(!out.contains(&run));
    }

    fn prop_redact_removes_seeded_authorization_values(pre in plain_text(), secret in short_secret(), scheme in prop_oneof![Just("Bearer"), Just("AWS4-HMAC-SHA256"), Just("Basic")]) {
        let out = redact(&format!("{pre}\nAuthorization: {scheme} {secret}\nnext line"));
        check!(!out.contains(&secret));
    }

    fn prop_redact_is_idempotent(s in ".{0,200}") {
        let once = redact(&s);
        check_eq!(redact(&once), once);
    }

    fn prop_redact_is_idempotent_on_seeded_text(
        pre in plain_text(),
        key in 0usize..KEYS.len(),
        secret in short_secret(),
        id in access_key_id(),
        run in base64_run(),
    ) {
        let text = format!("{pre} {} {id} {run}", kv(KEYS[key], "=", &secret));
        let once = redact(&text);
        check_eq!(redact(&once), once);
    }

    fn prop_redact_never_panics_on_arbitrary_unicode(s in "\\PC{0,300}") {
        let _ = redact(&s);
    }

    fn prop_redact_never_panics_on_key_heavy_text(parts in proptest::collection::vec(
        prop_oneof![
            Just("SessionToken".to_owned()), Just("\"".to_owned()), Just(":".to_owned()), Just("=".to_owned()),
            Just(" ".to_owned()), Just("AKIA".to_owned()), Just("é".to_owned()), Just("Authorization".to_owned()),
            "[A-Z0-9]{1,20}",
        ], 0..30)) {
        let _ = redact(&parts.concat());
    }

    fn prop_redact_leaves_text_without_secret_shapes_unchanged(s in plain_text()) {
        check_eq!(redact(&s), s);
    }

    fn prop_redact_never_grows_more_than_the_masks(s in ".{0,200}") {
        // Output length is bounded by input length plus 10 bytes per mask, and a mask replaces
        // at least one byte.
        let out = redact(&s);
        check!(out.len() <= s.len() * 11);
    }
}

#[test]
fn prop_every_rule_is_needed() {
    // For each rule, a seed that leaks when that rule alone is removed and is clean with all rules.
    let seeds: [(&str, &str, &str); 4] = [
        (
            "access_key_id",
            "id AKIAABCDEFGHIJKLMNOP end",
            "AKIAABCDEFGHIJKLMNOP",
        ),
        (
            "secret_key_value",
            "SessionToken=Zq9abcdef12 end",
            "Zq9abcdef12",
        ),
        (
            "authorization",
            "Authorization: Bearer Zq9abcdef12\nx",
            "Zq9abcdef12",
        ),
        (
            "base64_run",
            "blob QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5 end",
            "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5",
        ),
    ];
    assert_eq!(seeds.len(), RULES.len());
    for rule in &RULES {
        let (_, text, secret) = seeds
            .iter()
            .find(|(n, _, _)| *n == rule.name)
            .unwrap_or_else(|| unreachable!("a seed exists for every rule: {}", rule.name));
        assert!(!redact(text).contains(secret), "{} full set", rule.name);
        let weakened = redact_with(rules_without(rule.name), text);
        assert!(weakened.contains(secret), "rule {} is dead code", rule.name);
    }
}

/// B43: a word that merely starts with AKIA and has 16 more upper-case characters is redacted.
/// Accepted fail-safe over-redaction, pinned so a change is deliberate.
#[test]
fn fixed_b43_word_with_akia_prefix_is_redacted() {
    let out = redact("AKIAHOUSEKEEPING1234");
    assert!(out.contains("[REDACTED]"), "{out}");
}
