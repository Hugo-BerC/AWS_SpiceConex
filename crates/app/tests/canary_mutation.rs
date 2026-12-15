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

/// M5 layer c: the canaries for the new free-text paths can fail. Each DTO that carries free text
/// is built by hand with the raw (unredacted) seeded text, as it would look if the redaction on
/// that path were removed, and the same scan the canary tests use must flag it. The sink-side
/// regression tests (`regression_*` in `canary_m5.rs`) cover the converse: with the real code
/// the same input is clean.
#[test]
fn mutation_each_new_canary_path_detects_a_leak_when_redaction_is_removed() {
    use app::dto::{
        AppErrorDto, ContextDto, FavouriteDto, FindingDto, NodeDto, RunDto, SettingsDto,
        TunnelRequestOut,
    };
    use std::collections::BTreeMap;
    let raw = seeded();
    let scan = |label: &str, json: String| {
        let leaked = find_canaries(&json).len() + usize::from(json.contains(BASE64_CANARY));
        assert!(leaked > 0, "the scan must flag raw text on path {label}");
    };
    let node = NodeDto {
        id: "i-0".to_owned(),
        kind: "Ec2".to_owned(),
        name: Some(raw.clone()),
        managed: true,
        readiness: "Ready".to_owned(),
        not_ready_cause: None,
        agent_version: Some(raw.clone()),
        platform: Some(raw.clone()),
        ip_address: Some(raw.clone()),
        ec2_state: Some(raw.clone()),
        tags: BTreeMap::from([(raw.clone(), raw.clone())]),
        cause_checklist: vec![raw.clone()],
    };
    scan("aws names and tags", serde_json::to_string(&node).unwrap());
    let err = AppErrorDto {
        kind: "Network".to_owned(),
        user_message: raw.clone(),
        detail_redacted: raw.clone(),
        denied_action: None,
        recoverable: true,
    };
    scan("error dialog", serde_json::to_string(&err).unwrap());
    let finding = FindingDto {
        tool: "aws_cli".to_owned(),
        kind: "unparseable".to_owned(),
        message: raw.clone(),
        install_url: raw.clone(),
    };
    scan("preflight output", serde_json::to_string(&finding).unwrap());
    let fav = FavouriteDto {
        name: raw.clone(),
        request: TunnelRequestOut {
            node_id: "i-0".to_owned(),
            mode: "RemoteHost".to_owned(),
            remote_host: Some(raw.clone()),
            remote_port: 1,
            local_port: None,
        },
    };
    scan(
        "favourite and remote host",
        serde_json::to_string(&fav).unwrap(),
    );
    let run = RunDto {
        run_id: "t-run-1".to_owned(),
        kind: "tunnel".to_owned(),
        node_id: "i-0".to_owned(),
        state: "Failed(EarlyExit)".to_owned(),
        local_port: None,
        remote_host: Some(raw.clone()),
        remote_port: None,
        session_id: None,
        detail: Some(raw.clone()),
        profile: "dev".to_owned(),
        account_id: "123456789012".to_owned(),
        region: "us-east-1".to_owned(),
        production: false,
    };
    scan(
        "plugin text and remote host",
        serde_json::to_string(&run).unwrap(),
    );
    let ctx = ContextDto {
        profile: raw.clone(),
        account_id: "123456789012".to_owned(),
        region: "us-east-1".to_owned(),
        principal_arn: raw.clone(),
        production: false,
        read_only: false,
        matched_pattern: Some(raw.clone()),
        demo: false,
        generation: 1,
    };
    scan("context text", serde_json::to_string(&ctx).unwrap());
    let settings = SettingsDto {
        production_patterns: vec![raw.clone()],
        read_only_patterns: vec![raw.clone()],
        device_code: false,
        aws_cli_path: Some(raw.clone()),
        plugin_path: Some(raw),
        refresh_minutes: 30,
        update_notice: false,
        collapsed_groups: Vec::new(),
        demo_enabled: false,
        patterns_empty: false,
    };
    scan(
        "settings and warnings",
        serde_json::to_string(&settings).unwrap(),
    );
}
