//! Smoke tests for M2: whole flows with fakes and the real store adapter. No AWS, no credentials.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
mod common;
use spice_core::domain::audit::{AuditAction, OpClass};
use spice_core::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use spice_core::domain::patterns::ContextPatterns;
use spice_core::domain::readiness::{PingStatus, Readiness};
use spice_core::error::ErrorKind;
use spice_core::fakes::{FakeAws, FakeClock, FakeCredentials};
use spice_core::ports::{Identity, ProfileInfo, ProfileKind};
use spice_core::services::audit::{AuditRequest, AuditService};
use spice_core::services::context::ContextService;
use spice_core::services::fleet::FleetService;
use std::collections::BTreeMap;
use std::sync::Arc;
use store::FileAuditSink;
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;

fn identity() -> Identity {
    Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
    }
}

fn ssm(i: usize) -> SsmInstance {
    SsmInstance {
        id: format!("i-{i:017x}"),
        ping: PingStatus::Online,
        agent_version: Some("3.3.0".to_owned()),
        platform: Some("Linux".to_owned()),
        computer_name: None,
        ip_address: None,
        ..Default::default()
    }
}

fn ec2(id: &str) -> Ec2Instance {
    Ec2Instance {
        id: id.to_owned(),
        state: "running".to_owned(),
        private_ip: Some("10.0.0.1".to_owned()),
        tags: BTreeMap::new(),
        ..Default::default()
    }
}

fn profiles() -> Vec<ProfileInfo> {
    vec![ProfileInfo {
        name: "dev".to_owned(),
        kind: ProfileKind::Sso,
    }]
}

#[test]
fn smoke_context() {
    common::run(async {
        let dir = common::temp_dir("smoke-context");
        let aws = Arc::new(FakeAws::new(identity()));
        let creds = Arc::new(FakeCredentials::new(profiles()));
        let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
        let sink = Arc::new(FileAuditSink::open(dir.join("audit")).unwrap());
        let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
        let patterns = ContextPatterns {
            production: vec!["123456789012".to_owned()],
            read_only: Vec::new(),
        };
        let ctx = ContextService::new(aws.clone(), creds.clone(), audit, clock, patterns);

        creds.set_expired(true);
        let e = ctx.select_context("dev", "us-east-1").await.err().unwrap();
        println!("expired SSO -> {:?}", e.kind);
        assert_eq!(e.kind, ErrorKind::SignInRequired);
        ctx.sign_in("dev", &CancellationToken::new()).await.unwrap();
        let c = ctx.select_context("dev", "us-east-1").await.unwrap();
        println!(
            "context: account={} arn={} region={} production={} generation={:?}",
            c.account_id, c.principal_arn, c.region, c.production, c.generation
        );
        assert_eq!(c.account_id, "123456789012");
        assert!(c.production);
        let bad = ctx.select_context("dev", "us-east").await.err().unwrap();
        println!("region us-east -> {:?}", bad.kind);
        let unknown = ctx.select_context("nope", "us-east-1").await.err().unwrap();
        println!("profile nope -> {:?}", unknown.kind);
        assert_eq!(sink.verify().unwrap(), Ok(()));
        println!("audit chain verifies after context flow");
    });
}

#[test]
fn smoke_fleet() {
    common::run(async {
        let dir = common::temp_dir("smoke-fleet");
        let mut fake = FakeAws::new(identity());
        let all: Vec<SsmInstance> = (0..1000).map(ssm).collect();
        fake.ssm_pages = all.chunks(50).map(<[SsmInstance]>::to_vec).collect();
        fake.ec2_instances = all.iter().map(|s| ec2(&s.id)).collect();
        let aws = Arc::new(fake);
        let creds = Arc::new(FakeCredentials::new(profiles()));
        let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
        let sink = Arc::new(FileAuditSink::open(dir.join("audit")).unwrap());
        let audit = Arc::new(AuditService::new(sink, clock.clone()));
        let ctx = ContextService::new(aws.clone(), creds, audit, clock, ContextPatterns::default());
        ctx.select_context("dev", "us-east-1").await.unwrap();
        let fleet = FleetService::new(aws.clone());
        let snap = fleet.load(&ctx).await.unwrap().unwrap();
        println!(
            "fleet: rows={} ssm_calls={} ec2_calls={} warnings={}",
            snap.rows.len(),
            snap.ssm_calls,
            snap.ec2_calls,
            snap.warnings.len()
        );
        assert_eq!((snap.rows.len(), snap.ssm_calls), (1000, 20));
        assert!(snap.ec2_calls <= 10);

        // New context: fleet data is cleared.
        ctx.select_context("dev", "eu-west-1").await.unwrap();
        assert!(fleet.current(&ctx.gate()).is_none());
        println!("context change cleared the fleet");

        // SSM AccessDenied degrades to Unknown and names the action.
        let mut denied = FakeAws::new(identity());
        denied.deny_ssm = true;
        denied.ec2_instances = vec![ec2("i-0aaaaaaaaaaaaaaaa")];
        let denied = Arc::new(denied);
        let creds = Arc::new(FakeCredentials::new(profiles()));
        let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
        let sink = Arc::new(FileAuditSink::open(dir.join("audit2")).unwrap());
        let audit = Arc::new(AuditService::new(sink, clock.clone()));
        let ctx2 = ContextService::new(
            denied.clone(),
            creds,
            audit,
            clock,
            ContextPatterns::default(),
        );
        ctx2.select_context("dev", "us-east-1").await.unwrap();
        let snap = FleetService::new(denied)
            .load(&ctx2)
            .await
            .unwrap()
            .unwrap();
        println!(
            "denied: readiness={:?} banner={}",
            snap.rows[0].readiness, snap.warnings[0].message
        );
        assert_eq!(snap.rows[0].readiness, Readiness::Unknown);
    });
}

#[test]
fn smoke_audit() {
    common::run(async {
        let dir = common::temp_dir("smoke-audit");
        let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
        let sink = Arc::new(FileAuditSink::open(dir.join("audit")).unwrap());
        let audit = AuditService::new(sink.clone(), clock.clone());
        for i in 0..1000 {
            let mut req = AuditRequest::new(AuditAction::SessionStart, OpClass::Access);
            req.targets = vec![format!("t-{i}")];
            audit.record_intent(req).await.unwrap();
        }
        println!("1000 records verify: {:?}", audit.verify().await.unwrap());
        assert_eq!(audit.verify().await.unwrap(), Ok(()));

        let file = std::fs::read_dir(dir.join("audit"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("\"t-500\"", "\"t-501\"")).unwrap();
        let res = audit.verify().await.unwrap();
        println!("after altering record 500: {res:?}");
        assert_eq!(res, Err(500));

        // Fail closed: the audit directory cannot be created below a file.
        let blocker = dir.join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let e = FileAuditSink::open(blocker.join("audit")).err().unwrap();
        println!("unwritable audit location -> {:?}", e.kind);
        assert_eq!(e.kind, ErrorKind::AuditUnavailable);
    });
}
