//! Demo mode (spec demo-mode): the whole flow over fakes, no network, audit under the demo dir.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::demo::{check_audit_dirs, demo_runtime, DEMO_BANNER, DEMO_NODES, DEMO_PROFILE};
use spice_core::domain::patterns::ContextPatterns;
use spice_core::domain::session::SessionState;
use spice_core::domain::tunnel::{TunnelMode, TunnelSpec, TunnelState};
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
