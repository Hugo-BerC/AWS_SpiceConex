#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::audit::{AuditRequest, AuditService};
use super::context::ContextService;
use super::fleet::FleetService;
use crate::domain::audit::{verify_chain, AuditAction, OpClass, Outcome};
use crate::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use crate::domain::patterns::ContextPatterns;
use crate::domain::readiness::{PingStatus, Readiness};
use crate::error::ErrorKind;
use crate::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit};
use crate::ports::{Clock, Identity, ProfileInfo, ProfileKind};
use std::collections::BTreeMap;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
use tokio_util::sync::CancellationToken;

type Ctx = ContextService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

struct Rig {
    aws: Arc<FakeAws>,
    creds: Arc<FakeCredentials>,
    sink: Arc<MemoryAudit>,
    clock: Arc<FakeClock>,
    ctx: Ctx,
    fleet: FleetService<FakeAws>,
}

fn identity() -> Identity {
    Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
    }
}

fn profiles() -> Vec<ProfileInfo> {
    let p = |name: &str, kind| ProfileInfo {
        name: name.to_owned(),
        kind,
    };
    vec![
        p("dev", ProfileKind::Sso),
        p("mfa", ProfileKind::MfaUnsupported),
    ]
}

fn ssm(i: usize) -> SsmInstance {
    SsmInstance {
        id: format!("i-{i:017x}"),
        ping: PingStatus::Online,
        agent_version: None,
        platform: None,
        computer_name: None,
        ip_address: None,
        ..Default::default()
    }
}

fn ec2(id: &str, state: &str) -> Ec2Instance {
    Ec2Instance {
        id: id.to_owned(),
        state: state.to_owned(),
        private_ip: Some("10.0.0.1".to_owned()),
        tags: BTreeMap::new(),
        ..Default::default()
    }
}

fn rig_with(aws: FakeAws, patterns: ContextPatterns) -> Rig {
    let aws = Arc::new(aws);
    let creds = Arc::new(FakeCredentials::new(profiles()));
    let sink = Arc::new(MemoryAudit::new());
    let clock = Arc::new(FakeClock::new(
        OffsetDateTime::UNIX_EPOCH + Duration::days(1),
    ));
    let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
    let ctx = ContextService::new(aws.clone(), creds.clone(), audit, clock.clone(), patterns);
    let fleet = FleetService::new(aws.clone());
    Rig {
        aws,
        creds,
        sink,
        clock,
        ctx,
        fleet,
    }
}

fn rig() -> Rig {
    rig_with(FakeAws::new(identity()), ContextPatterns::default())
}

fn fleet_aws(n: usize, with_ec2: bool) -> FakeAws {
    let mut aws = FakeAws::new(identity());
    let all: Vec<SsmInstance> = (0..n).map(ssm).collect();
    aws.ssm_pages = all.chunks(50).map(<[SsmInstance]>::to_vec).collect();
    if with_ec2 {
        aws.ec2_instances = all.iter().map(|s| ec2(&s.id, "running")).collect();
    }
    aws
}

#[tokio::test]
async fn context_shows_identity() {
    let patterns = ContextPatterns {
        production: vec!["123456789012".to_owned()],
        read_only: Vec::new(),
    };
    let r = rig_with(FakeAws::new(identity()), patterns);
    let c = r.ctx.select_context("dev", "us-east-1").await.unwrap();
    assert_eq!(c.account_id, "123456789012");
    assert_eq!(c.principal_arn, identity().principal_arn);
    assert_eq!(c.region.as_str(), "us-east-1");
    assert!(c.production && !c.read_only);
    assert_eq!(c.matched_pattern.as_deref(), Some("123456789012"));
    assert!(!r.ctx.patterns_empty());
    assert_eq!(r.ctx.current(), Some(c));
    let recs = r.sink.snapshot();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].entry.action, AuditAction::ContextSelected);
    assert_eq!(recs[0].entry.outcome, Outcome::Success);
}

#[tokio::test]
async fn stale_generation_dropped() {
    let r = rig_with(fleet_aws(120, true), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let old = r.ctx.session().await.unwrap();
    let loaded = r.fleet.load_session(&old).await.unwrap();
    assert_eq!(loaded.map(|s| s.rows.len()), Some(120));
    assert!(r.fleet.current(&r.ctx.gate()).is_some());
    r.ctx.select_context("dev", "eu-west-1").await.unwrap();
    assert!(r.fleet.current(&r.ctx.gate()).is_none(), "fleet cleared");
    let late = r.fleet.load_session(&old).await.unwrap();
    assert!(
        late.is_none(),
        "late result from the old generation is dropped"
    );
    assert!(r.fleet.current(&r.ctx.gate()).is_none());
}

#[tokio::test]
async fn unknown_profile_rejected() {
    let r = rig();
    let e = r.ctx.select_context("nope", "us-east-1").await.err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::Validation));
    assert_eq!(r.creds.resolve_calls(), 0);
    assert_eq!(r.aws.calls().identity, 0);
}

#[tokio::test]
async fn region_validator_5_cases() {
    let r = rig();
    assert!(r.ctx.select_context("dev", "us-east-1").await.is_ok());
    let long = format!("us-{}-1", "a".repeat(59));
    for bad in ["us-east", "US-EAST-1", "", long.as_str()] {
        let e = r.ctx.select_context("dev", bad).await.err();
        assert_eq!(e.map(|e| e.kind), Some(ErrorKind::Validation), "{bad}");
    }
    assert_eq!(r.aws.calls().identity, 1, "bad regions make no AWS call");
}

#[tokio::test]
async fn mfa_profile_unsupported() {
    let r = rig();
    let e = r.ctx.select_context("mfa", "us-east-1").await.err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::Unsupported));
    assert_eq!(r.creds.resolve_calls(), 0);
}

#[tokio::test]
async fn refresh_before_expiry() {
    let r = rig();
    let t0 = r.clock.now();
    r.creds.set_expiration(Some(t0 + Duration::hours(1)));
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    assert_eq!(r.creds.resolve_calls(), 1);
    r.clock.advance(Duration::minutes(30));
    r.ctx.session().await.unwrap();
    assert_eq!(
        r.creds.resolve_calls(),
        1,
        "no refresh with 30 minutes left"
    );
    r.clock.advance(Duration::minutes(26));
    r.ctx.session().await.unwrap();
    assert_eq!(
        r.creds.resolve_calls(),
        2,
        "exactly 1 refresh at 4 minutes left"
    );
}

#[tokio::test]
async fn account_change_invalidates() {
    let r = rig();
    let t0 = r.clock.now();
    r.creds.set_expiration(Some(t0 + Duration::hours(1)));
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    r.aws.set_identity(Identity {
        account_id: "999999999999".to_owned(),
        principal_arn: "arn:aws:sts::999999999999:assumed-role/Other/bob".to_owned(),
    });
    r.clock.advance(Duration::minutes(56));
    let e = r.ctx.session().await.err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::ContextInvalidated));
    assert!(r.ctx.current().is_none(), "context cleared");
    assert!(r.fleet.current(&r.ctx.gate()).is_none());
    assert_eq!(verify_chain(&r.sink.snapshot()), Ok(()));
}

#[tokio::test]
async fn sign_in_then_resolve() {
    let r = rig();
    r.creds.set_expired(true);
    let e = r.ctx.select_context("dev", "us-east-1").await.err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::SignInRequired));
    assert!(r.ctx.current().is_none());
    r.ctx
        .sign_in("dev", &CancellationToken::new())
        .await
        .unwrap();
    assert!(r.ctx.select_context("dev", "us-east-1").await.is_ok());
    assert_eq!(r.creds.sign_in_calls(), 1);
    let outcomes: Vec<Outcome> = r.sink.snapshot().iter().map(|x| x.entry.outcome).collect();
    assert!(outcomes.starts_with(&[Outcome::Failure, Outcome::Intent, Outcome::Success]));
}

#[tokio::test]
async fn sign_in_cancel_reports_cancelled() {
    let r = rig();
    let t = CancellationToken::new();
    t.cancel();
    let e = r.ctx.sign_in("dev", &t).await.err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::Cancelled));
    let last = r.sink.snapshot().pop().map(|x| x.entry.outcome);
    assert_eq!(last, Some(Outcome::Cancelled));
}

#[tokio::test]
async fn fleet_paginates_1000() {
    let r = rig_with(fleet_aws(1000, true), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert_eq!(snap.rows.len(), 1000);
    assert_eq!(snap.ssm_calls, 20);
    assert!(snap.rows.iter().all(|n| n.readiness == Readiness::Ready));
}

#[tokio::test]
async fn ec2_batches_of_100() {
    // Listing covers every node: well under 10 calls.
    let r = rig_with(fleet_aws(1000, true), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert!(snap.ec2_calls <= 10);
    // Listing misses every node: 1 listing plus 10 batches of 100 IDs.
    let r = rig_with(fleet_aws(1000, false), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert_eq!(snap.ec2_calls, 11);
}

#[tokio::test]
async fn unmanaged_and_hybrid_rows() {
    let mut aws = FakeAws::new(identity());
    let mut hybrid = ssm(1);
    hybrid.id = "mi-0123456789abcdef0".to_owned();
    aws.ssm_pages = vec![vec![ssm(0), hybrid]];
    aws.ec2_instances = vec![
        ec2(&ssm(0).id, "running"),
        ec2("i-0unmanaged0000000", "running"),
    ];
    let r = rig_with(aws, ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert_eq!(snap.rows.len(), 3);
    assert!(snap
        .rows
        .iter()
        .any(|n| !n.managed && !n.cause_checklist.is_empty()));
    assert!(snap
        .rows
        .iter()
        .any(|n| n.id.starts_with("mi-") && n.ec2.is_none()));
}

#[tokio::test]
async fn ssm_access_denied_degrades_unknown() {
    let mut aws = FakeAws::new(identity());
    aws.deny_ssm = true;
    aws.ec2_instances = vec![
        ec2("i-0aaaaaaaaaaaaaaaa", "running"),
        ec2("i-0bbbbbbbbbbbbbbbb", "running"),
        ec2("i-0cccccccccccccccc", "stopped"),
    ];
    let r = rig_with(aws, ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert_eq!(snap.rows.len(), 2);
    assert!(snap.rows.iter().all(|n| n.readiness == Readiness::Unknown));
    assert_eq!(snap.warnings.len(), 1);
    assert_eq!(snap.warnings[0].action, "ssm:DescribeInstanceInformation");
    assert!(snap.warnings[0]
        .message
        .contains("ssm:DescribeInstanceInformation"));
}

#[tokio::test]
async fn ec2_access_denied_keeps_ssm_rows() {
    let mut aws = fleet_aws(3, true);
    aws.deny_ec2 = true;
    let r = rig_with(aws, ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert_eq!(snap.rows.len(), 3);
    assert!(snap.rows.iter().all(|n| n.ec2.is_none()));
    assert_eq!(snap.warnings[0].action, "ec2:DescribeInstances");
}

#[tokio::test]
async fn call_counter_matches_fake() {
    let r = rig_with(fleet_aws(230, true), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    let c = r.aws.calls();
    assert_eq!((snap.ssm_calls, snap.ec2_calls), (c.ssm, c.ec2));
}

#[tokio::test]
async fn audit_intent_fails_closed() {
    let r = rig();
    r.sink.set_failing(true);
    let audit = AuditService::new(r.sink.clone(), r.clock.clone());
    let req = AuditRequest::new(AuditAction::SessionStart, OpClass::Access);
    let e = audit.record_intent(req).await.err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::AuditUnavailable));
    // sign-in must not start when its intent cannot be recorded
    let e = r.ctx.sign_in("dev", &CancellationToken::new()).await.err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::AuditUnavailable));
    assert_eq!(r.creds.sign_in_calls(), 0);
    // Selecting a context only reads (Inspect class). With the audit log unavailable (a degraded
    // start, owner decision of the polish PR) it still works, so the read-only screens stay usable;
    // every Access and Execute action above and below keeps failing closed on its intent record.
    assert!(r.ctx.select_context("dev", "us-east-1").await.is_ok());
    assert!(r.ctx.current().is_some());
}

#[tokio::test]
async fn audit_verify_reports_position() {
    let r = rig();
    for _ in 0..4 {
        r.ctx.select_context("dev", "us-east-1").await.unwrap();
    }
    let audit = AuditService::new(r.sink.clone(), r.clock.clone());
    assert_eq!(audit.verify().await.unwrap(), Ok(()));
    r.sink
        .with_records(|v| v[2].entry.targets = vec!["x".to_owned()]);
    assert_eq!(audit.verify().await.unwrap(), Err(2));
}

#[tokio::test]
async fn diagnose_makes_no_aws_call() {
    let r = rig_with(fleet_aws(30, true), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert_eq!(snap.loaded_at, r.clock.now().unix_timestamp());
    let (calls, log) = (r.aws.calls(), r.aws.call_log());
    for i in 0..20 {
        let d = r
            .fleet
            .diagnose(&format!("i-{i:017x}"), &r.ctx.gate())
            .unwrap();
        assert_eq!(d.loaded_at, snap.loaded_at);
        assert_eq!(d.findings.len(), 6);
    }
    assert_eq!(r.aws.calls(), calls);
    assert_eq!(r.aws.call_log(), log);
}

#[tokio::test]
async fn diagnose_rejects_bad_absent_and_unloaded_ids() {
    let r = rig_with(fleet_aws(3, true), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let e = r.fleet.diagnose("i-00000000000000000", &r.ctx.gate()).err();
    assert_eq!(
        e.map(|e| e.user_message),
        Some("Load the fleet first".to_owned())
    );
    r.fleet.load(&r.ctx).await.unwrap();
    for bad in ["", "i-", "i-123 ", "mi-0123456789abcdef", "i-\n"] {
        let e = r.fleet.diagnose(bad, &r.ctx.gate()).err();
        assert_eq!(e.map(|e| e.kind), Some(ErrorKind::Validation), "{bad:?}");
    }
    let e = r.fleet.diagnose("i-0aaaaaaaaaaaaaaaa", &r.ctx.gate()).err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::Validation));
}

#[tokio::test]
async fn evidence_is_dropped_after_a_generation_change() {
    let r = rig_with(fleet_aws(5, true), ContextPatterns::default());
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    r.fleet.load(&r.ctx).await.unwrap();
    let id = format!("i-{:017x}", 1);
    assert!(r.fleet.diagnose(&id, &r.ctx.gate()).is_ok());
    assert_eq!(r.fleet.evidence_rows(), 5);
    r.ctx.select_context("dev", "eu-west-1").await.unwrap();
    let e = r.fleet.diagnose(&id, &r.ctx.gate()).err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::NotFound));
    assert_eq!(r.fleet.evidence_rows(), 0);
    let e = r.fleet.diagnose(&id, &r.ctx.gate()).err();
    assert_eq!(e.map(|e| e.kind), Some(ErrorKind::NotFound));
}

#[tokio::test]
async fn denied_fakes_give_unknown_evidence() {
    use crate::domain::diagnose::{Check, Status};
    // SSM denied: rows come from EC2, readiness Unknown, the first finding names the action.
    let r = rig_with(fleet_aws(2, true), ContextPatterns::default());
    r.aws.set_ssm_denied(true);
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    assert_eq!(snap.rows[0].readiness, Readiness::Unknown);
    let d = r.fleet.diagnose(&snap.rows[0].id, &r.ctx.gate()).unwrap();
    assert_eq!(
        (d.findings[0].check, d.findings[0].status),
        (Check::SsmRead, Status::Unknown)
    );
    // EC2 denied: managed rows have no instance state.
    let r = rig_with(fleet_aws(2, true), ContextPatterns::default());
    r.aws.set_ec2_denied(true);
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    let snap = r.fleet.load(&r.ctx).await.unwrap().unwrap();
    let d = r.fleet.diagnose(&snap.rows[0].id, &r.ctx.gate()).unwrap();
    let f = d
        .findings
        .iter()
        .find(|f| f.check == Check::Ec2State)
        .unwrap();
    assert_eq!(f.status, Status::Unknown);
    assert!(!f.evidence.is_empty());
}

#[tokio::test]
async fn profile_region_is_the_configured_one_and_invalid_or_unset_is_none() {
    let r = rig();
    assert_eq!(r.ctx.profile_region("dev").await, None);
    r.creds.set_region("dev", "us-east-2");
    assert_eq!(
        r.ctx.profile_region("dev").await.as_deref(),
        Some("us-east-2")
    );
    r.creds.set_region("dev", "not a region");
    assert_eq!(r.ctx.profile_region("dev").await, None);
}

#[tokio::test]
async fn switching_between_signed_in_profiles_never_signs_in_again() {
    // Two profiles with the same SSO start URL share the CLI's token: export-credentials
    // succeeds for both, so selecting one after the other starts no sign-in.
    let p = |name: &str| ProfileInfo {
        name: name.to_owned(),
        kind: ProfileKind::Sso,
    };
    let creds = Arc::new(FakeCredentials::new(vec![p("team-a"), p("team-b")]));
    let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
    let audit = Arc::new(AuditService::new(
        Arc::new(MemoryAudit::new()),
        clock.clone(),
    ));
    let ctx = ContextService::new(
        Arc::new(FakeAws::new(identity())),
        creds.clone(),
        audit,
        clock,
        ContextPatterns::default(),
    );
    ctx.select_context("team-a", "eu-west-1").await.unwrap();
    ctx.select_context("team-b", "eu-west-1").await.unwrap();
    ctx.select_context("team-a", "us-east-1").await.unwrap();
    assert_eq!(creds.sign_in_calls(), 0);
    assert_eq!(creds.resolve_calls(), 3);
    // Only an expired or missing token asks for sign-in.
    creds.set_expired(true);
    let e = ctx.select_context("team-b", "eu-west-1").await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::SignInRequired);
    assert_eq!(creds.sign_in_calls(), 0);
}
