//! Demo mode (spec demo-mode): the whole flow over fakes, no network, audit under the demo dir.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::demo::{
    check_audit_dirs, demo_runtime, DEMO_BANNER, DEMO_NODES, DEMO_PROFILE, DEMO_SCENARIOS,
};
use spice_core::domain::diagnose::{Check, Headline, Status};
use spice_core::domain::patterns::ContextPatterns;
use spice_core::domain::session::SessionState;
use spice_core::domain::tunnel::{TunnelMode, TunnelSpec, TunnelState};
use spice_core::fakes::DIAGNOSTIC_SCENARIO_NAMES;
use spice_core::services::session::OpenSessions;
use spice_core::services::tunnel::OpenTunnel;
use std::path::Path;
use std::time::{Duration, Instant};

fn ip_in_documentation_range(ip: &str) -> bool {
    ["192.0.2.", "198.51.100.", "203.0.113."]
        .iter()
        .any(|p| ip.starts_with(p))
}

#[test]
fn demo_flow_uses_fakes_only_and_writes_audit_under_the_demo_dir() {
    common::run(async {
        let root = common::temp_dir("demo-flow");
        let real = root.join("audit");
        let demo_dir = root.join("demo-audit");
        let d = demo_runtime(&real, &demo_dir, ContextPatterns::default()).unwrap();
        let rt = &d.runtime;
        assert!(rt.demo);
        assert!(rt.preflight.report().connect_allowed());

        let ctx = rt
            .context
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .unwrap();
        assert_eq!(ctx.account_id, "123456789012");
        let snap = rt.fleet.load(&rt.context).await.unwrap().unwrap();
        assert_eq!(snap.rows.len(), DEMO_NODES);
        // 1,000 nodes came through 20 pages of the fake backend.
        assert_eq!(d.aws.calls().ssm, 20);

        let node = snap.rows[0].id.clone();
        let OpenSessions::Started(runs) = rt
            .sessions
            .open_session(std::slice::from_ref(&node), None)
            .await
            .unwrap()
        else {
            panic!("no confirmation expected in a non-production demo");
        };
        let end = Instant::now() + Duration::from_secs(5);
        let mut text = String::new();
        while !text.contains("demo session") && Instant::now() < end {
            for c in rt.sessions.drain_output(&runs[0]).unwrap() {
                text.push_str(&String::from_utf8_lossy(&c));
            }
        }
        assert!(
            text.contains(DEMO_BANNER.trim_end_matches("$ ").trim_end()),
            "{text}"
        );

        let spec = TunnelSpec::new(&node, TunnelMode::Port, None, 5432, None).unwrap();
        let OpenTunnel::Started(t) = rt.tunnels.open_tunnel(spec, None).await.unwrap() else {
            panic!("no confirmation expected");
        };
        rt.tunnels.poll().await;
        assert_eq!(rt.tunnels.list()[0].record.state, TunnelState::Ready);

        // Stop both. The fake plugin exits when killed, after the 5 s grace.
        assert!(rt.sessions.stop(&runs[0]).await.unwrap());
        assert!(rt.tunnels.stop(&t.run_id).await.unwrap());
        std::thread::sleep(Duration::from_millis(5200));
        rt.sessions.enforce_kill_deadlines().await;
        rt.tunnels.enforce_kill_deadlines().await;
        assert_eq!(rt.sessions.list()[0].state, SessionState::Ended);
        assert_eq!(rt.tunnels.list()[0].record.state, TunnelState::Ended);
        assert_eq!(d.aws.calls().start_session, 2);
        assert_eq!(d.aws.calls().terminate_session, 2);

        // The audit trail exists only under the demo directory.
        assert!(
            !real.exists(),
            "the real audit directory must not be created"
        );
        let audit = common::read_dir_text(&demo_dir);
        assert!(audit.contains("session_start") && audit.contains("tunnel_start"));
        let entries: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            // The advisory lock file sits next to the audit folder; it is not an audit trail.
            .filter(|n| !n.ends_with(".lock"))
            .collect();
        assert_eq!(entries, vec!["demo-audit".to_owned()]);
        assert_eq!(common::find_canaries(&audit), Vec::<&str>::new());
    });
}

#[test]
fn demo_data_conforms() {
    let aws = spice_core::fakes::FakeAws::demo_fleet(DEMO_NODES);
    let ssm: Vec<_> = aws.ssm_pages.iter().flatten().collect();
    assert_eq!(ssm.len(), DEMO_NODES);
    let mut ids: Vec<&str> = ssm.iter().map(|s| s.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), DEMO_NODES, "ids are unique");
    for s in &ssm {
        let ok = (s.id.starts_with("i-") || s.id.starts_with("mi-"))
            && s.id
                .rsplit('-')
                .next()
                .is_some_and(|h| h.len() == 17 && h.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(ok, "{}", s.id);
        if let Some(ip) = &s.ip_address {
            assert!(ip_in_documentation_range(ip), "{ip}");
        }
    }
    assert!(aws.ec2_instances.iter().all(|e| e
        .private_ip
        .as_deref()
        .is_none_or(ip_in_documentation_range)));
    assert_eq!(aws.identity.account_id, "123456789012");
}

#[test]
fn demo_audit_dir_must_be_separate_from_the_real_one() {
    let p = Path::new;
    assert!(check_audit_dirs(p("/d/audit"), p("/d/audit")).is_err());
    assert!(check_audit_dirs(p("/d/audit"), p("/d/AUDIT")).is_err());
    assert!(check_audit_dirs(p("/d/audit"), p("/d/audit/demo")).is_err());
    assert!(check_audit_dirs(p("/d/audit/real"), p("/d/audit")).is_err());
    assert!(check_audit_dirs(p("/d/audit"), p("/d/demo-audit")).is_ok());
    let root = common::temp_dir("demo-same");
    let e = demo_runtime(&root, &root, ContextPatterns::default()).err();
    assert!(e.is_some());
}

/// The demo wiring must not name an adapter that reaches the network or spawns a process.
#[test]
fn demo_source_names_no_network_adapter() {
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/demo.rs")).unwrap();
    let code: String = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    for banned in [
        "aws::",
        "auth::",
        "exec::",
        "TcpStream",
        "TcpListener",
        "SdkAws",
        "ExecHost",
        "ExportCredentialsSource",
        "reqwest",
        "hyper",
    ] {
        assert!(!code.contains(banned), "demo.rs names {banned}");
    }
}

use Check::{
    Ec2State, HybridScope, InstanceProfile, ManagedListing, Ping, SsmRead, StartPermission,
};
use Status::{Clear, Note, Problem, Unknown};
type Expected = &'static [(Check, Status)];
const AGENT: Check = Check::AgentVersion;

/// Requirement 7.1: the expected `(check, status)` list of each scenario (a) to (h).
const SCENARIOS: [(&str, Expected, Headline); 8] = [
    (
        "demo-stopped",
        &[
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ec2State, Problem),
            (Ping, Problem),
            (AGENT, Clear),
            (StartPermission, Unknown),
        ],
        Headline::ProblemsFound(2),
    ),
    (
        "demo-ping-3d",
        &[
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ec2State, Clear),
            (Ping, Problem),
            (AGENT, Clear),
            (StartPermission, Unknown),
        ],
        Headline::ProblemsFound(1),
    ),
    (
        "demo-no-profile",
        &[
            (SsmRead, Clear),
            (ManagedListing, Problem),
            (Ec2State, Clear),
            (InstanceProfile, Problem),
            (StartPermission, Unknown),
        ],
        Headline::ProblemsFound(2),
    ),
    (
        "demo-profile",
        &[
            (SsmRead, Clear),
            (ManagedListing, Problem),
            (Ec2State, Clear),
            (InstanceProfile, Unknown),
            (StartPermission, Unknown),
        ],
        Headline::ProblemsFound(1),
    ),
    (
        "demo-agent-old",
        &[
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ec2State, Clear),
            (Ping, Unknown),
            (AGENT, Problem),
            (StartPermission, Unknown),
        ],
        Headline::ProblemsFound(1),
    ),
    (
        "demo-agent-no-remote-host",
        &[
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ec2State, Clear),
            (Ping, Unknown),
            (AGENT, Problem),
            (StartPermission, Unknown),
        ],
        Headline::ProblemsFound(1),
    ),
    (
        "demo-hybrid-lost",
        &[
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ping, Problem),
            (AGENT, Clear),
            (HybridScope, Note),
            (StartPermission, Unknown),
        ],
        Headline::ProblemsFound(1),
    ),
    (
        "demo-inactive",
        &[
            (SsmRead, Clear),
            (ManagedListing, Clear),
            (Ec2State, Clear),
            (Ping, Unknown),
            (AGENT, Clear),
            (StartPermission, Unknown),
        ],
        Headline::NothingFoundInLoadedData,
    ),
];

#[test]
fn demo_scenario_names_match_the_scenario_table() {
    assert_eq!(DEMO_SCENARIOS, 8);
    let names: Vec<&str> = SCENARIOS.iter().map(|s| s.0).collect();
    assert_eq!(names, DIAGNOSTIC_SCENARIO_NAMES.to_vec());
}

/// 7.1: the eight scenario nodes give the listed findings, the fleet keeps 1,000 rows and 20 pages.
#[test]
fn demo_scenarios_give_the_expected_findings() {
    common::run(async {
        let root = common::temp_dir("demo-scenarios");
        let d = demo_runtime(
            &root.join("audit"),
            &root.join("demo-audit"),
            ContextPatterns::default(),
        )
        .unwrap();
        let rt = &d.runtime;
        rt.context
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .unwrap();
        let snap = rt.fleet.load(&rt.context).await.unwrap().unwrap();
        assert_eq!(
            snap.rows.len(),
            DEMO_NODES,
            "the scenarios replace base nodes"
        );
        assert_eq!(d.aws.calls().ssm, 20);
        let calls = d.aws.calls();
        for (name, expected, headline) in SCENARIOS {
            let row = snap
                .rows
                .iter()
                .find(|r| r.name.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("{name} is not in the demo fleet"));
            let diag = rt.fleet.diagnose(&row.id, &rt.context.gate()).unwrap();
            let got: Vec<(Check, Status)> =
                diag.findings.iter().map(|f| (f.check, f.status)).collect();
            assert_eq!(got, expected, "{name}");
            assert_eq!(diag.headline, headline, "{name}");
            assert_eq!(diag.not_checked.len(), 7);
        }
        assert_eq!(d.aws.calls(), calls, "diagnosing makes no AWS call");
    });
}

/// 7.2: with the SSM read denied, the rows are Unknown and every diagnosis starts with `ssm_read`.
#[test]
fn demo_with_ssm_denied_starts_the_diagnosis_with_ssm_read_unknown() {
    common::run(async {
        let root = common::temp_dir("demo-ssm-denied");
        let d = demo_runtime(
            &root.join("audit"),
            &root.join("demo-audit"),
            ContextPatterns::default(),
        )
        .unwrap();
        d.aws.set_ssm_denied(true);
        let rt = &d.runtime;
        rt.context
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .unwrap();
        let snap = rt.fleet.load(&rt.context).await.unwrap().unwrap();
        let row = snap
            .rows
            .iter()
            .find(|r| r.name.as_deref() == Some("demo-ping-3d"))
            .unwrap();
        let diag = rt.fleet.diagnose(&row.id, &rt.context.gate()).unwrap();
        let first = diag.findings.first().unwrap();
        assert_eq!((first.check, first.status), (SsmRead, Unknown));
        assert!(first
            .evidence
            .iter()
            .any(|(_, v)| v == "ssm:DescribeInstanceInformation"));
        assert_ne!(diag.headline, Headline::NodeIsReady);
    });
}
