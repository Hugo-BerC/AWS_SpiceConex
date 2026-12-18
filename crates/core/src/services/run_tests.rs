//! Tests of `SessionService` and `TunnelService` against the fakes (MVP criteria 5 to 10).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::audit::AuditService;
use super::context::ContextService;
use super::fleet::FleetService;
use super::preflight::PreflightService;
use super::session::{OpenSessions, SessionService};
use super::tunnel::{OpenTunnel, TunnelService, READY_DEADLINE};
use crate::domain::audit::{AuditAction, Outcome};
use crate::domain::confirm::ConfirmationRequirement;
use crate::domain::fleet_inputs::SsmInstance;
use crate::domain::patterns::ContextPatterns;
use crate::domain::preflight::{ConnectGate, Tool};
use crate::domain::readiness::PingStatus;
use crate::domain::session::{RunId, SessionState};
use crate::domain::tunnel::{FailReason, LocalPort, TunnelMode, TunnelSpec, TunnelState};
use crate::error::ErrorKind;
use crate::fakes::{
    FakeAws, FakeClock, FakeCredentials, FakePortProbe, FakeProcess, FakeToolProbe, MemoryAudit,
    CANARY_START_SESSION_TOKEN, RESPONSE_ENV,
};
use crate::ports::{Identity, ProcessEvent, ProfileInfo, ProfileKind};
use std::sync::Arc;
use time::{Duration, OffsetDateTime};

type Ctx = ContextService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
type Sessions = SessionService<FakeAws, FakeCredentials, MemoryAudit, FakeClock, FakeProcess>;
type Tunnels =
    TunnelService<FakeAws, FakeCredentials, MemoryAudit, FakeClock, FakeProcess, FakePortProbe>;

struct Rig {
    aws: Arc<FakeAws>,
    sink: Arc<MemoryAudit>,
    clock: Arc<FakeClock>,
    process: FakeProcess,
    probe: Arc<FakePortProbe>,
    gate: ConnectGate,
    ctx: Arc<Ctx>,
    fleet: Arc<FleetService<FakeAws>>,
    sessions: Sessions,
    tunnels: Tunnels,
}

fn node(i: usize) -> String {
    format!("i-{i:017x}")
}

fn rig(patterns: ContextPatterns, nodes: usize) -> Rig {
    let mut aws = FakeAws::new(Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
    });
    aws.ssm_pages = vec![(0..nodes)
        .map(|i| SsmInstance {
            id: node(i),
            ping: PingStatus::Online,
            agent_version: None,
            platform: None,
            computer_name: Some(format!("web-{i}")),
            ip_address: None,
            ..Default::default()
        })
        .collect()];
    let aws = Arc::new(aws);
    let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
        name: "dev".to_owned(),
        kind: ProfileKind::Sso,
    }]));
    let sink = Arc::new(MemoryAudit::new());
    let clock = Arc::new(FakeClock::new(
        OffsetDateTime::UNIX_EPOCH + Duration::days(1),
    ));
    let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
    let ctx = Arc::new(ContextService::new(
        aws.clone(),
        creds,
        audit.clone(),
        clock.clone(),
        patterns,
    ));
    let fleet = Arc::new(FleetService::new(aws.clone()));
    let process = FakeProcess::new();
    let probe = Arc::new(FakePortProbe::new());
    let gate = ConnectGate::new();
    let sessions = SessionService::new(
        ctx.clone(),
        fleet.clone(),
        aws.clone(),
        audit.clone(),
        clock.clone(),
        Arc::new(process.clone()),
    )
    .with_gate(gate.clone());
    let tunnels = TunnelService::new(
        ctx.clone(),
        fleet.clone(),
        aws.clone(),
        audit,
        clock.clone(),
        Arc::new(process.clone()),
        probe.clone(),
    )
    .with_gate(gate.clone());
    Rig {
        aws,
        sink,
        clock,
        process,
        probe,
        gate,
        ctx,
        fleet,
        sessions,
        tunnels,
    }
}

/// Select the context and load the fleet. The fleet service is shared with both services.
async fn ready(patterns: ContextPatterns, nodes: usize) -> Rig {
    let r = rig(patterns, nodes);
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    r.fleet.load(&r.ctx).await.unwrap();
    r
}

impl Rig {
    fn audit_actions(&self) -> Vec<(AuditAction, Outcome)> {
        self.sink
            .snapshot()
            .iter()
            .map(|r| (r.entry.action, r.entry.outcome))
            .collect()
    }
}

fn production() -> ContextPatterns {
    ContextPatterns {
        production: vec!["123456789012".to_owned()],
        read_only: Vec::new(),
    }
}

fn ids(n: usize) -> Vec<String> {
    (0..n).map(node).collect()
}

fn started(o: OpenSessions) -> Vec<RunId> {
    match o {
        OpenSessions::Started(v) => v,
        OpenSessions::ConfirmationRequired { .. } => panic!("unexpected confirmation"),
    }
}

fn spec(port: Option<u32>) -> TunnelSpec {
    TunnelSpec::new(&node(0), TunnelMode::Port, None, 5432, port).unwrap()
}

fn tunnel_started(o: OpenTunnel) -> super::tunnel::TunnelStarted {
    match o {
        OpenTunnel::Started(s) => s,
        OpenTunnel::ConfirmationRequired { .. } => panic!("unexpected confirmation"),
    }
}

// ---- sessions ----

#[tokio::test]
async fn token_in_env_not_argv() {
    let r = ready(ContextPatterns::default(), 2).await;
    let runs = started(r.sessions.open_session(&ids(1), None).await.unwrap());
    assert_eq!(runs.len(), 1);
    let launches = r.process.launches();
    assert_eq!(launches.len(), 1);
    let l = &launches[0];
    assert!(l
        .env
        .iter()
        .any(|(k, v)| k == RESPONSE_ENV && v.contains(CANARY_START_SESSION_TOKEN)));
    assert!(l
        .argv
        .iter()
        .all(|a| !a.contains(CANARY_START_SESSION_TOKEN)));
    let rec = &r.sessions.list()[0];
    assert_eq!(rec.state, SessionState::Active);
    assert_eq!(rec.session_id.as_deref(), Some("alice-0001"));
    // Intent before outcome, both for the same action.
    let acts = r.audit_actions();
    assert_eq!(
        acts[acts.len() - 2..],
        [
            (AuditAction::SessionStart, Outcome::Intent),
            (AuditAction::SessionStart, Outcome::Success)
        ]
    );
    let audit_text = format!("{:?}", r.sink.snapshot());
    assert!(!audit_text.contains(CANARY_START_SESSION_TOKEN));
}

#[tokio::test]
async fn reason_carries_the_spiceconex_prefix() {
    let r = ready(ContextPatterns::default(), 1).await;
    started(
        r.sessions
            .open_session(&ids(1), Some("INC-42"))
            .await
            .unwrap(),
    );
    let req = r.aws.start_requests();
    assert!(req[0].reason.starts_with("SpiceConex "));
    assert!(req[0].reason.ends_with("INC-42"));
    assert!(req[0].document.is_none());
}

#[tokio::test]
async fn audit_fail_closed() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.sink.set_failing(true);
    let e = r.sessions.open_session(&ids(1), None).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuditUnavailable);
    assert_eq!(r.aws.calls().start_session, 0);
    assert_eq!(r.process.spawn_count(), 0);
    assert_eq!(r.sessions.list()[0].state, SessionState::Failed);
}

#[tokio::test]
async fn start_session_is_never_retried() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.aws
        .set_start_error(Some(crate::error::AppError::throttled("slow")));
    let e = r.sessions.open_session(&ids(1), None).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Throttled);
    assert_eq!(r.aws.calls().start_session, 1);
    assert_eq!(r.aws.calls().terminate_session, 0);
    assert_eq!(r.sessions.list()[0].state, SessionState::Failed);
    assert_eq!(
        r.audit_actions().last(),
        Some(&(AuditAction::SessionStart, Outcome::Failure))
    );
}

#[tokio::test]
async fn spawn_failure_terminates() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.process
        .set_spawn_error(Some(crate::error::AppError::launch_failed("no plugin")));
    let e = r.sessions.open_session(&ids(1), None).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::LaunchFailed);
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(r.aws.terminated_sessions(), vec!["alice-0001".to_owned()]);
    assert_eq!(r.sessions.list()[0].state, SessionState::Failed);
    assert!(r.sessions.take_warnings().is_empty());
}

#[tokio::test]
async fn spawn_failure_with_failed_terminate_warns() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.process
        .set_spawn_error(Some(crate::error::AppError::launch_failed("no plugin")));
    r.aws
        .set_terminate_error(Some(crate::error::AppError::network("down")));
    let e = r.sessions.open_session(&ids(1), None).await.unwrap_err();
    assert!(e.user_message.contains("may still be open on AWS"));
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert!(r
        .sessions
        .take_warnings()
        .iter()
        .any(|w| w.contains("alice-0001 may still be open on AWS")));
}

#[tokio::test]
async fn stale_start_session_terminated() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.aws.advance_generation_on_start(r.ctx.gate());
    let e = r.sessions.open_session(&ids(1), None).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ContextInvalidated);
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(r.process.spawn_count(), 0);
    assert_eq!(
        r.audit_actions().last(),
        Some(&(AuditAction::SessionStart, Outcome::Cancelled))
    );
}

#[tokio::test]
async fn read_only_context_refused_without_audit_or_aws() {
    let patterns = ContextPatterns {
        production: Vec::new(),
        read_only: vec!["123456789012".to_owned()],
    };
    let r = ready(patterns, 1).await;
    let before = r.sink.snapshot().len();
    let calls = r.aws.calls();
    let e = r.sessions.open_session(&ids(1), None).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ReadOnlyContext);
    assert_eq!(r.sink.snapshot().len(), before);
    assert_eq!(r.aws.calls(), calls);
    assert_eq!(r.process.spawn_count(), 0);
    let t = r.tunnels.open_tunnel(spec(Some(8080)), None).await;
    assert_eq!(t.unwrap_err().kind, ErrorKind::ReadOnlyContext);
    assert_eq!(r.aws.calls(), calls);
}

#[tokio::test]
async fn four_nodes_need_confirmation() {
    let r = ready(ContextPatterns::default(), 5).await;
    let out = r.sessions.open_session(&ids(4), None).await.unwrap();
    let OpenSessions::ConfirmationRequired { token, prompt } = out else {
        panic!("expected confirmation");
    };
    assert_eq!(prompt.account_id, "123456789012");
    assert_eq!(prompt.region, "us-east-1");
    assert_eq!(prompt.targets.len(), 4);
    assert!(prompt.targets[0].contains("web-0"));
    assert_eq!(r.aws.calls().start_session, 0);
    let runs = r.sessions.confirm(&token).await.unwrap();
    assert_eq!(runs.len(), 4);
    assert_eq!(r.aws.calls().start_session, 4);
    // A token works once.
    assert!(r.sessions.confirm(&token).await.is_err());
}

#[tokio::test]
async fn three_nodes_start_without_confirmation() {
    let r = ready(ContextPatterns::default(), 3).await;
    assert_eq!(
        started(r.sessions.open_session(&ids(3), None).await.unwrap()).len(),
        3
    );
}

#[tokio::test]
async fn production_needs_one_button_press_and_no_typed_text() {
    let r = ready(production(), 1).await;
    let OpenSessions::ConfirmationRequired { token, prompt } =
        r.sessions.open_session(&ids(1), None).await.unwrap()
    else {
        panic!("expected confirmation");
    };
    assert_eq!(prompt.targets.len(), 1);
    assert_eq!(r.aws.calls().start_session, 0);
    assert_eq!(prompt.requirement, ConfirmationRequirement::Production);
    assert_eq!(
        prompt.principal_arn,
        "arn:aws:sts::123456789012:assumed-role/Dev/alice"
    );
    assert_eq!(prompt.operation, "shell session");
    // Nothing starts until the button is pressed (confirm is called).
    assert_eq!(r.aws.calls().start_session, 0);
    let runs = r.sessions.confirm(&token).await.unwrap();
    assert_eq!(runs.len(), 1);
    // A token works once.
    let e = r.sessions.confirm(&token).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ConfirmationInvalid);
    assert_eq!(r.aws.calls().start_session, 1);
}

#[tokio::test]
async fn confirmation_is_void_after_a_context_change() {
    let r = ready(production(), 1).await;
    let OpenSessions::ConfirmationRequired { token, .. } =
        r.sessions.open_session(&ids(1), None).await.unwrap()
    else {
        panic!("expected confirmation");
    };
    r.ctx.select_context("dev", "us-west-2").await.unwrap();
    let e = r.sessions.confirm(&token).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ConfirmationInvalid);
    assert_eq!(r.aws.calls().start_session, 0);
}

#[tokio::test]
async fn confirmation_expires() {
    let r = ready(production(), 1).await;
    let OpenSessions::ConfirmationRequired { token, .. } =
        r.sessions.open_session(&ids(1), None).await.unwrap()
    else {
        panic!("expected confirmation");
    };
    r.clock.advance(Duration::minutes(6));
    let e = r.sessions.confirm(&token).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ConfirmationInvalid);
}

#[tokio::test]
async fn node_outside_the_fleet_is_refused() {
    let r = ready(ContextPatterns::default(), 1).await;
    let e = r
        .sessions
        .open_session(&["i-ffffffffffffffff0".to_owned()], None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert_eq!(r.aws.calls().start_session, 0);
}

#[tokio::test]
async fn stop_terminates_then_kills_after_five_seconds() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.process.set_ignore_kill_request(true);
    let run = started(r.sessions.open_session(&ids(1), None).await.unwrap()).remove(0);
    assert!(r.sessions.stop(&run).await.unwrap());
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(r.sessions.list()[0].state, SessionState::Ending);
    let control = r.process.control(0).unwrap();
    assert_eq!(control.kill_calls(), 0);
    r.clock.advance(Duration::seconds(4));
    r.sessions.enforce_kill_deadlines().await;
    assert_eq!(r.sessions.list()[0].state, SessionState::Ending);
    assert_eq!(control.kill_calls(), 0);
    r.clock.advance(Duration::seconds(2));
    r.sessions.enforce_kill_deadlines().await;
    assert_eq!(control.kill_calls(), 1);
    assert_eq!(r.sessions.list()[0].state, SessionState::Ended);
    assert!(!r.sessions.take_warnings().is_empty());
    assert_eq!(
        r.audit_actions().last(),
        Some(&(AuditAction::SessionEnd, Outcome::Success))
    );
}

#[tokio::test]
async fn stop_without_kill_when_plugin_exits_in_time() {
    let r = ready(ContextPatterns::default(), 1).await;
    let run = started(r.sessions.open_session(&ids(1), None).await.unwrap()).remove(0);
    r.sessions.stop(&run).await.unwrap();
    r.process.control(0).unwrap().exit(Some(0));
    r.sessions.enforce_kill_deadlines().await;
    assert_eq!(r.sessions.list()[0].state, SessionState::Ended);
    assert_eq!(r.process.control(0).unwrap().kill_calls(), 0);
    assert!(r.sessions.stop(&run).await.is_err());
}

#[tokio::test]
async fn stop_reports_unconfirmed_terminate_but_still_ends() {
    let r = ready(ContextPatterns::default(), 1).await;
    let run = started(r.sessions.open_session(&ids(1), None).await.unwrap()).remove(0);
    r.aws
        .set_terminate_error(Some(crate::error::AppError::network("down")));
    assert!(!r.sessions.stop(&run).await.unwrap());
    r.clock.advance(Duration::seconds(6));
    r.sessions.enforce_kill_deadlines().await;
    assert_eq!(r.sessions.list()[0].state, SessionState::Ended);
    // An ended run leaves the running set (counters, quit list) and stays in the history.
    assert!(r.sessions.running().is_empty());
    assert_eq!(r.sessions.list().len(), 1);
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert!(r
        .sessions
        .take_warnings()
        .iter()
        .any(|w| w.contains("Terminate not confirmed")));
}

#[tokio::test]
async fn stop_works_when_audit_is_down() {
    let r = ready(ContextPatterns::default(), 1).await;
    let run = started(r.sessions.open_session(&ids(1), None).await.unwrap()).remove(0);
    r.sink.set_failing(true);
    assert!(r.sessions.stop(&run).await.unwrap());
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert!(
        !r.sessions.take_warnings().is_empty(),
        "ADR-0009 stop exception: the failed audit write is surfaced"
    );
}

#[tokio::test]
async fn quit_lists_running_sessions_and_stop_all_ends_them() {
    let r = ready(ContextPatterns::default(), 2).await;
    started(r.sessions.open_session(&ids(2), None).await.unwrap());
    assert_eq!(r.sessions.running().len(), 2);
    r.sessions.stop_all().await.unwrap();
    assert_eq!(r.aws.calls().terminate_session, 2);
    r.clock.advance(Duration::seconds(6));
    r.sessions.enforce_kill_deadlines().await;
    assert!(r.sessions.running().is_empty());
}

#[tokio::test]
async fn copy_cli_command_has_no_token() {
    let r = ready(ContextPatterns::default(), 1).await;
    let c = r.sessions.copy_cli_command(&node(0)).unwrap();
    assert_eq!(
        c,
        format!(
            "aws ssm start-session --target {} --profile dev --region us-east-1",
            node(0)
        )
    );
    assert!(!c.contains(CANARY_START_SESSION_TOKEN));
    assert!(r.sessions.copy_cli_command("nope").is_err());
}

#[tokio::test]
async fn input_and_resize_are_guarded() {
    let r = ready(ContextPatterns::default(), 1).await;
    let run = started(r.sessions.open_session(&ids(1), None).await.unwrap()).remove(0);
    r.sessions.input(&run, b"ls\n").unwrap();
    assert_eq!(r.process.control(0).unwrap().written(), b"ls\n".to_vec());
    assert!(r.sessions.input(&run, &vec![0u8; 64 * 1024 + 1]).is_err());
    assert!(r.sessions.input(&run, &vec![0u8; 64 * 1024]).is_ok());
    r.sessions.resize(&run, 40, 120).unwrap();
    assert_eq!(r.process.control(0).unwrap().size(), Some((40, 120)));
    for (rows, cols) in [(0, 80), (24, 0), (1001, 80), (24, 1001)] {
        assert!(r.sessions.resize(&run, rows, cols).is_err());
    }
    assert!(r.sessions.input(&RunId::from_counter(99), b"x").is_err());
}

#[tokio::test]
async fn terminal_output_is_drained_and_an_unexpected_exit_ends_the_run() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.process
        .script(vec![ProcessEvent::Terminal(b"$ ".to_vec())]);
    let run = started(r.sessions.open_session(&ids(1), None).await.unwrap()).remove(0);
    assert_eq!(r.sessions.drain_output(&run).unwrap(), vec![b"$ ".to_vec()]);
    r.process.control(0).unwrap().exit(Some(0));
    r.sessions.poll_exits().await;
    assert_eq!(r.sessions.list()[0].state, SessionState::Ended);
    assert!(r.sessions.running().is_empty());
    assert_eq!(r.sessions.list().len(), 1);
}

// ---- tunnels ----

#[tokio::test]
async fn port_zero_rejected() {
    assert!(TunnelSpec::new(&node(0), TunnelMode::Port, None, 5432, Some(0)).is_err());
    assert!(TunnelSpec::new(&node(0), TunnelMode::Port, None, 0, Some(8080)).is_err());
}

#[tokio::test]
async fn port_65536_rejected() {
    assert!(TunnelSpec::new(&node(0), TunnelMode::Port, None, 5432, Some(65_536)).is_err());
}

#[tokio::test]
async fn port_busy_rejected() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.probe.set_busy(8080);
    let calls = r.aws.calls();
    let e = r
        .tunnels
        .open_tunnel(spec(Some(8080)), None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::PortBusy);
    assert_eq!(r.aws.calls(), calls);
    assert_eq!(r.aws.calls().start_session, 0);
    assert_eq!(r.process.spawn_count(), 0);
}

#[tokio::test]
async fn second_tunnel_same_port_refused_before_probe() {
    let r = ready(ContextPatterns::default(), 1).await;
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    let probes = r.probe.is_free_calls();
    let e = r
        .tunnels
        .open_tunnel(spec(Some(8080)), None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::PortBusy);
    assert_eq!(r.probe.is_free_calls(), probes);
    assert_eq!(r.aws.calls().start_session, 1);
}

#[tokio::test]
async fn node_port_document_params() {
    let r = ready(ContextPatterns::default(), 1).await;
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    let req = &r.aws.start_requests()[0];
    assert_eq!(
        req.document.as_deref(),
        Some("AWS-StartPortForwardingSession")
    );
    assert_eq!(req.parameters["portNumber"], vec!["5432".to_owned()]);
    assert_eq!(req.parameters["localPortNumber"], vec!["8080".to_owned()]);
    assert!(!req.parameters.contains_key("host"));
    let launch = &r.process.launches()[0];
    assert!(launch
        .argv
        .iter()
        .all(|a| !a.contains(CANARY_START_SESSION_TOKEN)));
    assert!(launch.env.iter().any(|(k, _)| k == RESPONSE_ENV));
}

#[tokio::test]
async fn remote_host_document_params() {
    let r = ready(ContextPatterns::default(), 1).await;
    let s = TunnelSpec::new(
        &node(0),
        TunnelMode::RemoteHost,
        Some("db.internal"),
        3306,
        Some(13306),
    )
    .unwrap();
    tunnel_started(r.tunnels.open_tunnel(s, None).await.unwrap());
    let req = &r.aws.start_requests()[0];
    assert_eq!(
        req.document.as_deref(),
        Some("AWS-StartPortForwardingSessionToRemoteHost")
    );
    assert_eq!(req.parameters["host"], vec!["db.internal".to_owned()]);
    assert_eq!(req.parameters["portNumber"], vec!["3306".to_owned()]);
    let recs = r.sink.snapshot();
    let last = recs.last().unwrap();
    assert_eq!(last.entry.remote_host.as_deref(), Some("db.internal"));
    assert_eq!(last.entry.local_port, Some(13_306));
}

#[tokio::test]
async fn auto_port_picks_a_free_port() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.probe.set_busy(40_000);
    let s = tunnel_started(r.tunnels.open_tunnel(spec(None), None).await.unwrap());
    assert_eq!(s.local_port, 40_001);
    assert_eq!(spec(None).local_port(), LocalPort::Auto);
    assert_eq!(
        r.aws.start_requests()[0].parameters["localPortNumber"],
        vec!["40001".to_owned()]
    );
}

#[tokio::test]
async fn privileged_port_warns_without_elevation() {
    let r = ready(ContextPatterns::default(), 1).await;
    let s = tunnel_started(r.tunnels.open_tunnel(spec(Some(443)), None).await.unwrap());
    assert!(s.warning.unwrap().contains("below 1024"));
    let r2 = ready(ContextPatterns::default(), 1).await;
    let s2 = tunnel_started(
        r2.tunnels
            .open_tunnel(spec(Some(8080)), None)
            .await
            .unwrap(),
    );
    assert!(s2.warning.is_none());
}

#[tokio::test]
async fn tunnel_audit_fail_closed() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.sink.set_failing(true);
    let e = r
        .tunnels
        .open_tunnel(spec(Some(8080)), None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuditUnavailable);
    assert_eq!(r.aws.calls().start_session, 0);
    // The failed run does not keep the port reserved.
    r.sink.set_failing(false);
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
}

#[tokio::test]
async fn ready_after_line_without_probing_the_port() {
    let r = ready(ContextPatterns::default(), 1).await;
    let s = tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    r.tunnels.poll().await;
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Starting);
    r.process
        .control(0)
        .unwrap()
        .push_event(ProcessEvent::StdoutLine(
            "Waiting for connections...".to_owned(),
        ));
    // Since #44 the plugin line alone makes the tunnel Ready, on the first poll after it.
    r.tunnels.poll().await;
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Ready);
    assert_eq!(r.probe.connect_calls(), 0);
    assert_eq!(s.local_port, 8080);
    assert_eq!(
        r.audit_actions().last(),
        Some(&(AuditAction::TunnelReady, Outcome::Success))
    );
}

#[tokio::test]
async fn other_output_without_line_is_not_ready() {
    let r = ready(ContextPatterns::default(), 1).await;
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    r.probe.set_connect_result(true);
    r.process
        .control(0)
        .unwrap()
        .push_event(ProcessEvent::StdoutLine("Port 8080 opened".to_owned()));
    r.tunnels.poll().await;
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Starting);
    assert_eq!(r.probe.connect_calls(), 0);
}

#[tokio::test]
async fn early_exit_failed_redacted() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.process.script(vec![
        ProcessEvent::StderrLine(
            r#"failed {"SessionToken":"canary-session-token-0001"} AKIACANARY0000000001"#
                .to_owned(),
        ),
        ProcessEvent::Exited(Some(1)),
    ]);
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    r.tunnels.poll().await;
    let v = &r.tunnels.list()[0];
    assert_eq!(v.record.state, TunnelState::Failed(FailReason::EarlyExit));
    let detail = v.detail.clone().unwrap();
    assert!(detail.contains("failed"));
    assert!(!detail.contains("canary-session-token-0001"));
    assert!(!detail.contains("AKIACANARY0000000001"));
    assert_eq!(
        r.audit_actions().last(),
        Some(&(AuditAction::TunnelEnd, Outcome::Failure))
    );
    let audit_text = format!("{:?}", r.sink.snapshot());
    assert!(!audit_text.contains("canary-session-token-0001"));
    assert_eq!(r.aws.calls().terminate_session, 1);
    // The port is free again.
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
}

#[tokio::test]
async fn timeout_terminates() {
    let r = ready(ContextPatterns::default(), 1).await;
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    r.clock.advance(READY_DEADLINE - Duration::seconds(1));
    r.tunnels.check_timeouts().await;
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Starting);
    assert_eq!(r.aws.calls().terminate_session, 0);
    r.clock.advance(Duration::seconds(2));
    r.tunnels.check_timeouts().await;
    assert_eq!(
        r.tunnels.list()[0].record.state,
        TunnelState::Failed(FailReason::Timeout)
    );
    assert_eq!(r.aws.calls().terminate_session, 1);
    r.tunnels.check_timeouts().await;
    assert_eq!(r.aws.calls().terminate_session, 1);
}

#[tokio::test]
async fn stale_generation_terminates() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.aws.advance_generation_on_start(r.ctx.gate());
    let e = r
        .tunnels
        .open_tunnel(spec(Some(8080)), None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::ContextInvalidated);
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(r.process.spawn_count(), 0);
}

#[tokio::test]
async fn tunnel_spawn_failure_terminates() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.process
        .set_spawn_error(Some(crate::error::AppError::launch_failed("no plugin")));
    let e = r
        .tunnels
        .open_tunnel(spec(Some(8080)), None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::LaunchFailed);
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(
        r.tunnels.list()[0].record.state,
        TunnelState::Failed(FailReason::Launch)
    );
}

#[tokio::test]
async fn tunnel_stop_terminates_then_kills() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.process.set_ignore_kill_request(true);
    let s = tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    assert!(r.tunnels.stop(&s.run_id).await.unwrap());
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Ending);
    r.clock.advance(Duration::seconds(6));
    r.tunnels.enforce_kill_deadlines().await;
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Ended);
    assert_eq!(r.process.control(0).unwrap().kill_calls(), 1);
    assert!(r.tunnels.running().is_empty());
}

#[tokio::test]
async fn tunnel_production_needs_one_button_press() {
    let r = ready(production(), 1).await;
    let OpenTunnel::ConfirmationRequired { token, prompt } =
        r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap()
    else {
        panic!("expected confirmation");
    };
    assert!(prompt.targets[0].contains("local port 8080"));
    assert_eq!(r.aws.calls().start_session, 0);
    assert_eq!(prompt.requirement, ConfirmationRequirement::Production);
    let s = r.tunnels.confirm(&token).await.unwrap();
    assert_eq!(s.local_port, 8080);
    assert_eq!(r.aws.calls().start_session, 1);
}

#[tokio::test]
async fn ready_tunnel_that_exits_ends() {
    let r = ready(ContextPatterns::default(), 1).await;
    tunnel_started(r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap());
    r.process
        .control(0)
        .unwrap()
        .push_event(ProcessEvent::StdoutLine(
            "Waiting for connections...".to_owned(),
        ));
    r.tunnels.poll().await;
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Ready);
    r.process.control(0).unwrap().exit(Some(0));
    r.tunnels.poll().await;
    assert_eq!(r.tunnels.list()[0].record.state, TunnelState::Ended);
    assert!(r.tunnels.running().is_empty());
    assert_eq!(r.tunnels.list().len(), 1);
}

#[tokio::test]
async fn stop_during_starting_terminates_session() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.aws.hold_start();
    let nodes = ids(1);
    let open = r.sessions.open_session(&nodes, None);
    let stopper = async {
        while r.aws.calls().start_session == 0 {
            tokio::task::yield_now().await;
        }
        let id = r.sessions.running()[0].run_id.clone();
        r.sessions.stop(&id).await.unwrap();
        r.aws.release_start();
    };
    let (res, ()) = tokio::join!(open, stopper);
    assert_eq!(res.unwrap_err().kind, ErrorKind::Cancelled);
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(r.aws.terminated_sessions(), vec!["alice-0001".to_owned()]);
    assert_eq!(r.process.spawn_count(), 0);
    assert!(r
        .sessions
        .list()
        .iter()
        .all(|s| s.state != SessionState::Active));
    assert_eq!(
        r.audit_actions().last(),
        Some(&(AuditAction::SessionStart, Outcome::Cancelled))
    );
    r.clock.advance(Duration::seconds(6));
    r.sessions.enforce_kill_deadlines().await;
    assert!(r.sessions.running().is_empty());
}

#[tokio::test]
async fn stop_all_during_starting_tunnel_terminates_session() {
    let r = ready(ContextPatterns::default(), 1).await;
    r.aws.hold_start();
    let open = r.tunnels.open_tunnel(spec(Some(8080)), None);
    let stopper = async {
        while r.aws.calls().start_session == 0 {
            tokio::task::yield_now().await;
        }
        r.tunnels.stop_all().await.unwrap();
        r.aws.release_start();
    };
    let (res, ()) = tokio::join!(open, stopper);
    assert_eq!(res.unwrap_err().kind, ErrorKind::Cancelled);
    assert_eq!(r.aws.calls().terminate_session, 1);
    assert_eq!(r.process.spawn_count(), 0);
    assert!(r
        .tunnels
        .list()
        .iter()
        .all(|t| !matches!(t.record.state, TunnelState::Ready)));
    r.clock.advance(Duration::seconds(6));
    r.tunnels.enforce_kill_deadlines().await;
    assert!(r.tunnels.running().is_empty());
}

// ---- preflight gate (MVP criterion 11, spec preflight 1.3) ----

fn preflight(r: &Rig, probe: &Arc<FakeToolProbe>) -> PreflightService<FakeToolProbe> {
    PreflightService::new(probe.clone(), r.gate.clone())
}

/// Preflight with the given probe outputs refuses sessions and tunnels with no AWS call, no audit
/// record and no spawn.
async fn assert_connect_refused(probe: FakeToolProbe, expect_in_message: &str) {
    let r = ready(ContextPatterns::default(), 1).await;
    let probe = Arc::new(probe);
    let report = preflight(&r, &probe).report();
    assert!(!report.connect_allowed());
    let before_audit = r.sink.snapshot().len();
    let calls = r.aws.calls();
    let e = r.sessions.open_session(&ids(1), None).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Unsupported);
    assert!(e.user_message.contains("Preflight failed"), "{e:?}");
    assert!(e.user_message.contains(expect_in_message), "{e:?}");
    let t = r.tunnels.open_tunnel(spec(Some(8080)), None).await;
    assert_eq!(t.unwrap_err().kind, ErrorKind::Unsupported);
    assert_eq!(
        r.sessions.confirm("t1").await.unwrap_err().kind,
        ErrorKind::Unsupported
    );
    assert_eq!(
        r.tunnels.confirm("t1").await.unwrap_err().kind,
        ErrorKind::Unsupported
    );
    assert_eq!(r.sink.snapshot().len(), before_audit);
    assert_eq!(r.aws.calls(), calls);
    assert_eq!(r.process.spawn_count(), 0);
}

#[tokio::test]
async fn preflight_cli_missing_refuses_connect() {
    let probe = FakeToolProbe::all_ok();
    probe.remove(Tool::AwsCli);
    assert_connect_refused(probe, "AWS CLI").await;
}

#[tokio::test]
async fn preflight_cli_too_old_refuses_connect() {
    let probe = FakeToolProbe::all_ok();
    probe.set(Tool::AwsCli, "aws-cli/2.8.9 Python/3.11 Linux/6.1");
    assert_connect_refused(probe, "2.8.9").await;
}

#[tokio::test]
async fn preflight_plugin_missing_refuses_connect() {
    let probe = FakeToolProbe::all_ok();
    probe.remove(Tool::Plugin);
    assert_connect_refused(probe, "plugin").await;
}

#[tokio::test]
async fn preflight_plugin_too_old_refuses_connect() {
    let probe = FakeToolProbe::all_ok();
    probe.set(Tool::Plugin, "1.2.763.0");
    assert_connect_refused(probe, "1.2.763.0").await;
}

#[tokio::test]
async fn preflight_ok_allows_connect() {
    let r = ready(ContextPatterns::default(), 1).await;
    let probe = Arc::new(FakeToolProbe::all_ok());
    let report = preflight(&r, &probe).report();
    assert!(report.connect_allowed());
    assert_eq!(report.cli_version.as_deref(), Some("2.15.0"));
    assert_eq!(report.plugin_version.as_deref(), Some("1.2.764.0"));
    assert_eq!(
        started(r.sessions.open_session(&ids(1), None).await.unwrap()).len(),
        1
    );
}

#[tokio::test]
async fn preflight_caches_and_refresh_reopens_the_gate() {
    let r = ready(ContextPatterns::default(), 1).await;
    let probe = Arc::new(FakeToolProbe::all_ok());
    probe.remove(Tool::Plugin);
    let svc = preflight(&r, &probe);
    svc.report();
    svc.report();
    assert_eq!(probe.spawn_count(Tool::AwsCli), 1);
    assert_eq!(probe.spawn_count(Tool::Plugin), 1);
    assert!(r.sessions.open_session(&ids(1), None).await.is_err());
    // The user installs the plugin and refreshes.
    probe.set(Tool::Plugin, "1.2.764.0");
    assert!(svc.refresh().connect_allowed());
    assert_eq!(probe.spawn_count(Tool::AwsCli), 2);
    assert_eq!(probe.spawn_count(Tool::Plugin), 2);
    assert_eq!(
        started(r.sessions.open_session(&ids(1), None).await.unwrap()).len(),
        1
    );
}

#[tokio::test]
async fn preflight_findings_carry_install_links_and_no_tool_output() {
    let r = ready(ContextPatterns::default(), 1).await;
    let probe = Arc::new(FakeToolProbe::all_ok());
    probe.set(Tool::AwsCli, "garbage AKIACANARY0000000001");
    let report = preflight(&r, &probe).report();
    assert_eq!(report.findings.len(), 1);
    let f = &report.findings[0];
    assert!(f.install_url.starts_with("https://docs.aws.amazon.com/"));
    assert!(!f.message().contains("AKIACANARY"));
}

// ---- production and read-only gate matrix (MVP criterion 7, spec production-safety 2.3) ----

fn both() -> ContextPatterns {
    ContextPatterns {
        production: vec!["123456789012".to_owned()],
        read_only: vec!["123456789012".to_owned()],
    }
}

#[tokio::test]
async fn read_only_wins_over_production_and_prompts_nothing() {
    let r = ready(both(), 5).await;
    let before = r.sink.snapshot().len();
    let calls = r.aws.calls();
    for n in [1, 4] {
        let e = r.sessions.open_session(&ids(n), None).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::ReadOnlyContext);
    }
    let e = r.tunnels.open_tunnel(spec(Some(8080)), None).await;
    assert_eq!(e.unwrap_err().kind, ErrorKind::ReadOnlyContext);
    assert_eq!(r.sink.snapshot().len(), before);
    assert_eq!(r.aws.calls(), calls);
    assert_eq!(r.process.spawn_count(), 0);
}

#[tokio::test]
async fn production_wins_over_count_and_prompt_names_the_match() {
    let r = ready(production(), 5).await;
    let OpenSessions::ConfirmationRequired { token, prompt } =
        r.sessions.open_session(&ids(4), None).await.unwrap()
    else {
        panic!("expected confirmation");
    };
    assert_eq!(prompt.targets.len(), 4);
    assert_eq!(prompt.operation, "shell session");
    assert_eq!(prompt.matched_pattern.as_deref(), Some("123456789012"));
    // Production wins over the count: the requirement is the production one, not the counted one.
    assert_eq!(prompt.requirement, ConfirmationRequirement::Production);
    assert_eq!(r.aws.calls().start_session, 0);
    assert_eq!(r.sessions.confirm(&token).await.unwrap().len(), 4);
}

#[tokio::test]
async fn an_unanswered_prompt_starts_nothing_for_tunnels() {
    let r = ready(production(), 1).await;
    let OpenTunnel::ConfirmationRequired { token, prompt } =
        r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap()
    else {
        panic!("expected confirmation");
    };
    assert_eq!(prompt.operation, "tunnel to node port 5432");
    assert_eq!(prompt.ports, vec![8080, 5432]);
    assert_eq!(prompt.matched_pattern.as_deref(), Some("123456789012"));
    // Dropping the prompt (Cancel, Escape) never calls confirm, so nothing starts.
    drop(token);
    assert_eq!(r.aws.calls().start_session, 0);
    assert_eq!(r.process.spawn_count(), 0);
    assert!(r
        .audit_actions()
        .iter()
        .all(|(a, _)| *a == AuditAction::ContextSelected));
}

#[tokio::test]
async fn unknown_or_stale_token_is_rejected() {
    let r = ready(production(), 1).await;
    for token in ["", "t-999", "../etc"] {
        assert_eq!(
            r.sessions.confirm(token).await.unwrap_err().kind,
            ErrorKind::ConfirmationInvalid
        );
        assert_eq!(
            r.tunnels.confirm(token).await.unwrap_err().kind,
            ErrorKind::ConfirmationInvalid
        );
    }
    let OpenTunnel::ConfirmationRequired { token, .. } =
        r.tunnels.open_tunnel(spec(Some(8080)), None).await.unwrap()
    else {
        panic!("expected confirmation");
    };
    r.ctx.select_context("dev", "us-west-2").await.unwrap();
    let e = r.tunnels.confirm(&token).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ConfirmationInvalid);
    assert_eq!(r.aws.calls().start_session, 0);
}
