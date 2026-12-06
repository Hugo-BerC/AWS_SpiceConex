//! Mutation check (audit-and-redaction 2.3): removing one redaction rule makes the canary scan fail.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::{find_canaries, AKID, SECRET, TOKEN, TOKEN_VALUE};
use spice_core::redact::{redact, redact_with, rules_without, RULES};

const BASE64_CANARY: &str = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5";

fn seeded() -> String {
    format!(
        "{} Authorization: Bearer {TOKEN_VALUE}-hdr\n blob {BASE64_CANARY}",
        common::leaky_text()
    )
}

#[test]
fn full_rule_set_leaves_no_canary() {
    let out = redact(&seeded());
    assert_eq!(find_canaries(&out), Vec::<&str>::new());
    assert!(!out.contains(BASE64_CANARY));
}

#[test]
fn dropping_any_one_rule_makes_the_canary_scan_fail() {
    let text = seeded();
    for rule in &RULES {
        let out = redact_with(rules_without(rule.name), &text);
        let leaked = find_canaries(&out).len() + usize::from(out.contains(BASE64_CANARY));
        assert!(leaked > 0, "removing rule {} must leak a canary", rule.name);
    }
}

#[test]
fn each_rule_protects_its_own_class() {
    let text = seeded();
    let leaks = |rule: &str, needle: &str| redact_with(rules_without(rule), &text).contains(needle);
    assert!(leaks("access_key_id", AKID));
    assert!(leaks("secret_key_value", SECRET));
    assert!(leaks("secret_key_value", TOKEN));
    assert!(leaks("base64_run", BASE64_CANARY));
}
