#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::audit::AuditService;
use super::config_setup::{ConfigSetupService, LIST_DENIED_TEXT};
use crate::domain::audit::{AuditAction, Outcome};
use crate::domain::config_gen::{RowStatus, SsoSetup};
use crate::error::ErrorKind;
use crate::fakes::{ConfigCall, FakeClock, FakeConfigFile, FakeOrganizations, MemoryAudit};
use std::sync::Arc;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;

type Svc =
    ConfigSetupService<FakeOrganizations, FakeConfigFile, FakeConfigFile, MemoryAudit, FakeClock>;

struct Rig {
    org: Arc<FakeOrganizations>,
    file: Arc<FakeConfigFile>,
    sink: Arc<MemoryAudit>,
    svc: Svc,
}

fn rig() -> Rig {
    let org = Arc::new(FakeOrganizations::demo());
    let file = Arc::new(FakeConfigFile::new());
    let sink = Arc::new(MemoryAudit::new());
    let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
    let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
    let svc = ConfigSetupService::new(org.clone(), file.clone(), file.clone(), audit, clock);
    Rig {
        org,
        file,
        sink,
        svc,
    }
}

fn setup() -> SsoSetup {
    SsoSetup::new(
        "https://demo.awsapps.com/start",
        "eu-west-1",
        "eu-west-1",
        "AWSAdministratorAccess",
        "111111111111",
        "demo-management",
    )
    .unwrap()
}

fn run<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(f)
}

#[test]
fn discover_writes_the_org_profile_signs_in_and_pages_through_accounts() {
    let r = rig();
    let d = run(r.svc.discover(setup(), &CancellationToken::new())).unwrap();
    assert_eq!(d.accounts, 6);
    assert_eq!(r.org.calls(), 3, "six accounts in pages of two");
    assert_eq!(*r.file.sign_ins.lock().unwrap(), ["demo-management"]);
    let calls = r.file.calls();
    assert!(
        matches!(calls[0], ConfigCall::Backup(_)),
        "backup before the first set"
    );
    assert_eq!(calls.len(), 7);
    assert!(!r
        .file
        .calls()
        .iter()
        .any(|c| matches!(c, ConfigCall::Set { key, .. } if key == "sso_session")));
    let o = d.org_profile.unwrap();
    assert_eq!(o.written, ["demo-management"]);
}

#[test]
fn preview_diff_and_write_only_the_selection() {
    let r = rig();
    // An existing profile for demo-dev with another role, and a foreign "demo-stage".
    for (k, v) in [
        ("sso_start_url", "https://demo.awsapps.com/start"),
        ("sso_region", "eu-west-1"),
        ("sso_account_id", "333333333333"),
        ("sso_role_name", "ReadOnly"),
        ("region", "eu-west-1"),
        ("output", "json"),
    ] {
        r.file.put("demo-dev", k, v);
    }
    r.file.put("demo-stage", "region", "us-east-1");
    run(r.svc.discover(setup(), &CancellationToken::new())).unwrap();
    let p = run(r.svc.preview(setup(), false)).unwrap();
    let by = |n: &str| p.rows.iter().find(|x| x.name == n).unwrap().clone();
    assert_eq!(by("demo-management").status, RowStatus::Unchanged);
    assert_eq!(by("demo-shared-services").status, RowStatus::New);
    let dev = by("demo-dev");
    assert_eq!(
        (dev.status, dev.keys.clone()),
        (RowStatus::Update, vec!["sso_role_name"])
    );
    assert_eq!(by("demo-stage-444444444444").status, RowStatus::New);
    assert_eq!(by("demo-old-sandbox").status, RowStatus::Skipped);
    assert_eq!(p.path.as_deref(), Some("/home/test/.aws/config"));

    let before = r.file.calls().len();
    let out = run(r
        .svc
        .write(&["demo-dev".to_owned(), "demo-prod".to_owned()]))
    .unwrap();
    assert_eq!(out.written, ["demo-dev", "demo-prod"]);
    let new_calls = r.file.calls()[before..].to_vec();
    assert!(
        matches!(new_calls[0], ConfigCall::Backup(ref b) if b.contains(".spiceconex-backup-19700101T000000Z"))
    );
    let sets: Vec<(String, String)> = new_calls[1..]
        .iter()
        .map(|c| match c {
            ConfigCall::Set { profile, key, .. } => (profile.clone(), key.clone()),
            ConfigCall::Backup(_) => panic!("one backup per write"),
        })
        .collect();
    assert_eq!(sets[0], ("demo-dev".to_owned(), "sso_role_name".to_owned()));
    assert_eq!(sets.len(), 1 + 6);
    // Untouched: the foreign profile keeps its only key.
    assert_eq!(r.file.profiles.lock().unwrap()["demo-stage"].len(), 1);
    // A second write needs a new preview.
    assert!(run(r.svc.write(&["demo-prod".to_owned()])).is_err());
    let rec = r.sink.snapshot();
    let last = rec.last().unwrap();
    assert_eq!(last.entry.action, AuditAction::ConfigWritten);
    assert_eq!(last.entry.outcome, Outcome::Success);
    assert_eq!(last.entry.targets, ["demo-dev", "demo-prod"]);
    let cfg = last.entry.config.clone().unwrap();
    assert_eq!(
        (cfg.profile_count, cfg.sso_host.as_str()),
        (2, "demo.awsapps.com")
    );
    assert!(cfg.backup_path.is_some());
}

#[test]
fn unchanged_conflict_and_unknown_selections_are_refused() {
    let r = rig();
    run(r.svc.discover(setup(), &CancellationToken::new())).unwrap();
    run(r.svc.preview(setup(), false)).unwrap();
    assert!(run(r.svc.write(&["demo-management".to_owned()])).is_err());
    assert!(run(r.svc.write(&["nope".to_owned()])).is_err());
}

#[test]
fn access_denied_on_list_accounts_has_a_clear_message_and_manual_fallback_works() {
    let r = rig();
    r.org.set_denied(true);
    let e = run(r.svc.discover(setup(), &CancellationToken::new())).unwrap_err();
    assert_eq!(e.kind, ErrorKind::AccessDenied);
    assert_eq!(e.user_message, LIST_DENIED_TEXT);
    assert_eq!(
        e.denied_action().map(|d| d.action).as_deref(),
        Some("organizations:ListAccounts")
    );
    let n = r
        .svc
        .use_manual(
            setup(),
            "222222222222 Shared Services\n333333333333 Shared Services\n",
        )
        .unwrap();
    assert_eq!(n, 2);
    let p = run(r.svc.preview(setup(), false)).unwrap();
    let names: Vec<&str> = p.rows.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Shared-Services", "Shared-Services-333333333333"]);
    assert!(p.manual);
}

#[test]
fn preview_needs_the_same_source() {
    let r = rig();
    assert!(run(r.svc.preview(setup(), false)).is_err());
    r.svc.use_manual(setup(), "222222222222 a").unwrap();
    let other = SsoSetup::new(
        "https://other.awsapps.com/start",
        "eu-west-1",
        "eu-west-1",
        "AWSAdministratorAccess",
        "111111111111",
        "x",
    )
    .unwrap();
    assert!(run(r.svc.preview(other, false)).is_err());
}

#[test]
fn a_failing_set_reports_progress_and_the_backup_and_audits_failure() {
    let r = rig();
    r.svc
        .use_manual(setup(), "222222222222 a\n333333333333 b")
        .unwrap();
    run(r.svc.preview(setup(), false)).unwrap();
    r.file.fail_on_set(Some(7));
    let e = run(r.svc.write(&["a".to_owned(), "b".to_owned()])).unwrap_err();
    assert!(
        e.user_message.contains("after 1 of 2"),
        "{}",
        e.user_message
    );
    assert!(e.user_message.contains(".spiceconex-backup-"));
    let last = r.sink.snapshot().last().cloned().unwrap();
    assert_eq!(last.entry.outcome, Outcome::Failure);
}

#[test]
fn audit_unavailable_stops_before_any_set() {
    let r = rig();
    r.svc.use_manual(setup(), "222222222222 a").unwrap();
    run(r.svc.preview(setup(), false)).unwrap();
    r.sink.set_failing(true);
    assert!(run(r.svc.write(&["a".to_owned()])).is_err());
    assert!(!r
        .file
        .calls()
        .iter()
        .any(|c| matches!(c, ConfigCall::Set { .. })));
}

#[test]
fn a_conflicting_org_profile_stops_discovery_before_sign_in() {
    let r = rig();
    r.file.put("demo-management", "sso_session", "corp");
    let e = run(r.svc.discover(setup(), &CancellationToken::new())).unwrap_err();
    assert!(e.user_message.contains("sso_session"));
    assert!(r.file.sign_ins.lock().unwrap().is_empty());
    assert_eq!(r.org.calls(), 0);
}

#[test]
fn cancel_stops_sign_in() {
    let r = rig();
    let t = CancellationToken::new();
    t.cancel();
    let e = run(r.svc.discover(setup(), &t)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Cancelled);
    assert_eq!(r.org.calls(), 0);
}
