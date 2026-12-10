//! B3 canary tests (requirements 5.1, 5.2, 5.4): AWS-supplied text in the diagnosis evidence is
//! redacted and bounded at the single exit to the UI, and no secret shape reaches the serialised
//! `DiagnosisDto`, the diagnostic log or the audit directory.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::dto::{bound_evidence, DiagnosisDto, MAX_EVIDENCE_CHARS};
use common::m3::{build_with, node, M3};
use common::{find_canaries, AKID, SECRET, TOKEN, TOKEN_VALUE};
use spice_core::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use spice_core::domain::readiness::PingStatus;
use spice_core::fakes::{FakeAws, FakeClock, FakeCredentials, FakeToolProbe};
use std::collections::BTreeMap;
use std::path::Path;
use store::{
    DiagnosticLog, FileAuditSink, FileFavouritesStore, FileSettingsStore, Level, Settings,
};

type TestApi = Api<
    FakeAws,
    FakeCredentials,
    FileAuditSink,
    FakeClock,
    exec::ExecHost,
    exec::TcpPortProbe,
    FakeToolProbe,
>;

fn kv(secret: &str) -> String {
    format!("note SecretAccessKey={SECRET} SessionToken={TOKEN} TokenValue={TOKEN_VALUE} {secret}")
}

#[test]
fn evidence_redacts_an_access_key_id_shape() {
    let out = bound_evidence(&format!("profile {AKID} end"));
    assert!(!out.contains(AKID), "{out}");
    assert!(out.contains("profile"));
}

#[test]
fn evidence_redacts_a_secret_key_pair() {
    let out = bound_evidence(&format!("SecretAccessKey={SECRET} SessionToken={TOKEN}"));
    assert_eq!(find_canaries(&out), Vec::<&str>::new(), "{out}");
}

#[test]
fn evidence_of_250_characters_is_cut_with_an_ellipsis() {
    let out = bound_evidence(&"a ".repeat(125));
    assert_eq!(out.chars().count(), MAX_EVIDENCE_CHARS);
    assert!(out.ends_with('\u{2026}'));
    let short = bound_evidence("User initiated");
    assert_eq!(short, "User initiated");
}

#[test]
fn evidence_control_characters_are_removed() {
    let out = bound_evidence("a\u{0}b\u{1b}[31mc\nd\u{7f}");
    assert!(out.chars().all(|c| !c.is_control()), "{out:?}");
    assert!(out.contains('a') && out.contains('d'));
}

fn customize(aws: &mut FakeAws) {
    let seeded = |n: usize| (node(n), format!("web {AKID}"));
    let (lost_id, lost_name) = seeded(1);
    let (bare_id, bare_name) = seeded(2);
    aws.ssm_pages = vec![vec![SsmInstance {
        id: lost_id.clone(),
        ping: PingStatus::ConnectionLost,
        agent_version: Some(format!("2.0.{AKID}")),
        computer_name: Some(lost_name.clone()),
        platform_type: Some(kv(AKID)),
        last_ping: Some(1_000),
        ..Default::default()
    }]];
    let tag =
        |v: String| BTreeMap::from([("Name".to_owned(), lost_name.clone()), ("k".to_owned(), v)]);
    aws.ec2_instances = vec![
        Ec2Instance {
            id: lost_id,
            state: "stopped".to_owned(),
            tags: tag(kv(AKID)),
            instance_profile: Some(kv(AKID)),
            state_reason: Some(kv(AKID)),
            launch_time: Some(500),
            ..Default::default()
        },
        Ec2Instance {
            id: bare_id,
            state: "running".to_owned(),
            tags: BTreeMap::from([("Name".to_owned(), bare_name)]),
            instance_profile: Some(kv(AKID)),
            state_reason: Some(kv(AKID)),
            ..Default::default()
        },
    ];
}

#[test]
fn canary_absent_from_the_dto_the_log_and_the_audit_directory() {
    common::run(async {
        let m = build_with("b3-canary", 0, vec![], customize);
        let M3 { rt, dir, .. } = m;
        let api: TestApi = Api::new(
            rt,
            Settings::default(),
            FileSettingsStore::new(dir.join("settings.toml")),
            FileFavouritesStore::new(dir.join("favourites.toml")),
            Vec::new(),
        );
        api.select_context("dev", "us-east-1").await.unwrap();
        let fleet = api.load_fleet(true).await.unwrap().unwrap();
        assert_eq!(fleet.rows.len(), 2);
        let log = DiagnosticLog::open(dir.join("logs"), Level::Debug).unwrap();
        let mut ui = String::new();
        for row in &fleet.rows {
            for _ in 0..5 {
                let d: DiagnosisDto = api.diagnose_node(&row.id).unwrap();
                ui.push_str(&serde_json::to_string(&d).unwrap());
                ui.push_str(&format!("{d:?}"));
            }
            log.log(Level::Debug, "diagnose_node ok").unwrap();
        }
        // The evidence is present (the benign words survive) and carries no secret shape.
        assert!(ui.contains("note"), "evidence must still be shown");
        assert_eq!(find_canaries(&ui), Vec::<&str>::new());
        let mut files = String::new();
        for sub in ["audit", "logs"] {
            if Path::new(&dir.join(sub)).is_dir() {
                files.push_str(&common::read_dir_text(&dir.join(sub)));
            }
        }
        assert_eq!(find_canaries(&files), Vec::<&str>::new());
        // 5.4: no node ID and no evidence in the audit directory after 10 diagnoses.
        let audit = common::read_dir_text(&dir.join("audit"));
        for row in &fleet.rows {
            assert!(!audit.contains(&row.id));
        }
    });
}
