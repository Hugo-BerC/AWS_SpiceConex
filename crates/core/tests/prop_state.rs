//! Property tests for the session and tunnel state machines (docs/10 section 4) and for
//! generation isolation (testing-strategy section 3). The reference models below are written from
//! the document, not from the implementation.
#![cfg(feature = "fakes")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
use core::domain::context::{Context, Generation};
use core::domain::fleet_inputs::SsmInstance;
use core::domain::patterns::ContextPatterns;
use core::domain::readiness::PingStatus;
use core::domain::region::{ProfileName, Region};
use core::domain::session::{RunId, SessionEvent, SessionRecord, SessionState};
use core::domain::tunnel::{
    FailReason, TunnelEvent, TunnelMode, TunnelRecord, TunnelSpec, TunnelState,
};
use core::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit};
use core::ports::{Identity, ProfileInfo, ProfileKind};
use core::services::audit::AuditService;
use core::services::context::ContextService;
use core::services::fleet::FleetService;
use proptest::prelude::*;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};
#[macro_use]
#[path = "support/props.rs"]
mod props;

fn ctx() -> Context {
    Context {
        profile: ProfileName::from_discovered("dev", &["dev".to_owned()]).unwrap(),
        region: Region::parse("us-east-1").unwrap(),
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
        generation: Generation(1),
        production: false,
        read_only: false,
        matched_pattern: None,
    }
}

const SESSION_STATES: [SessionState; 5] = [
    SessionState::Starting,
    SessionState::Active,
    SessionState::Ending,
    SessionState::Ended,
    SessionState::Failed,
];
const SESSION_EVENTS: [SessionEvent; 4] = [
    SessionEvent::Started,
    SessionEvent::StartFailed,
    SessionEvent::StopRequested,
    SessionEvent::Exited,
];

/// docs/10 section 4: Starting -> Active -> Ending -> Ended, Starting -> Failed. A stop request
/// is also legal from Starting (quit during Starting, section 10).
fn session_model(s: SessionState, e: SessionEvent) -> Option<SessionState> {
    use SessionEvent as E;
    use SessionState as S;
    match (s, e) {
        (S::Starting, E::Started) => Some(S::Active),
        (S::Starting, E::StartFailed) => Some(S::Failed),
        (S::Starting | S::Active, E::StopRequested) => Some(S::Ending),
        (S::Active | S::Ending, E::Exited) => Some(S::Ended),
        _ => None,
    }
}

fn session_state() -> impl Strategy<Value = SessionState> {
    proptest::sample::select(SESSION_STATES.to_vec())
}
fn session_event() -> impl Strategy<Value = SessionEvent> {
    proptest::sample::select(SESSION_EVENTS.to_vec())
}

const TUNNEL_STATES: [TunnelState; 7] = [
    TunnelState::Starting,
    TunnelState::Ready,
    TunnelState::Ending,
    TunnelState::Ended,
    TunnelState::Failed(FailReason::Launch),
    TunnelState::Failed(FailReason::EarlyExit),
    TunnelState::Failed(FailReason::Timeout),
];
const TUNNEL_EVENTS: [TunnelEvent; 5] = [
    TunnelEvent::Ready,
    TunnelEvent::StartFailed,
    TunnelEvent::TimedOut,
    TunnelEvent::StopRequested,
    TunnelEvent::Exited,
];

fn tunnel_model(s: TunnelState, e: TunnelEvent) -> Option<TunnelState> {
    use TunnelEvent as E;
    use TunnelState as S;
    match (s, e) {
        (S::Starting, E::Ready) => Some(S::Ready),
        (S::Starting, E::StartFailed) => Some(S::Failed(FailReason::Launch)),
        (S::Starting, E::TimedOut) => Some(S::Failed(FailReason::Timeout)),
        (S::Starting, E::Exited) => Some(S::Failed(FailReason::EarlyExit)),
        (S::Starting | S::Ready, E::StopRequested) => Some(S::Ending),
        (S::Ready | S::Ending, E::Exited) => Some(S::Ended),
        _ => None,
    }
}

fn tunnel_state() -> impl Strategy<Value = TunnelState> {
    proptest::sample::select(TUNNEL_STATES.to_vec())
}
fn tunnel_event() -> impl Strategy<Value = TunnelEvent> {
    proptest::sample::select(TUNNEL_EVENTS.to_vec())
}

fn session_record() -> SessionRecord {
    SessionRecord::new(RunId::from_counter(1), "i-0123456789abcdef0", ctx()).unwrap()
}
fn tunnel_record() -> TunnelRecord {
    let spec = TunnelSpec::new("i-0123456789abcdef0", TunnelMode::Port, None, 22, None).unwrap();
    TunnelRecord::new(RunId::from_counter(2), spec, 2222, ctx())
}

props! {
    fn prop_session_next_matches_reference_model_for_every_state_event_pair(s in session_state(), e in session_event()) {
        check_eq!(s.next(e).ok(), session_model(s, e));
    }

    fn prop_session_random_event_sequences_never_leave_a_terminal_state(events in proptest::collection::vec(session_event(), 0..40)) {
        let mut state = SessionState::Starting;
        for e in events {
            let was_terminal = state.is_terminal();
            match state.next(e) {
                Ok(n) => {
                    check!(!was_terminal);
                    check_eq!(Some(n), session_model(state, e));
                    state = n;
                }
                Err(_) => check_eq!(session_model(state, e), None),
            }
            if was_terminal {
                check!(state.is_terminal());
            }
        }
    }

    fn prop_session_record_apply_rejects_invalid_and_keeps_state(events in proptest::collection::vec(session_event(), 0..40)) {
        let mut rec = session_record();
        let mut model = SessionState::Starting;
        for e in events {
            let before = rec.state;
            match rec.apply(e) {
                Ok(n) => {
                    check_eq!(Some(n), session_model(model, e));
                    model = n;
                    check_eq!(rec.state, n);
                }
                Err(_) => {
                    check_eq!(rec.state, before);
                    check_eq!(session_model(model, e), None);
                }
            }
        }
    }

    fn prop_tunnel_next_matches_reference_model_for_every_state_event_pair(s in tunnel_state(), e in tunnel_event()) {
        check_eq!(s.next(e).ok(), tunnel_model(s, e));
    }

    fn prop_tunnel_random_event_sequences_never_leave_a_terminal_state(events in proptest::collection::vec(tunnel_event(), 0..40)) {
        let mut state = TunnelState::Starting;
        for e in events {
            let was_terminal = state.is_terminal();
            match state.next(e) {
                Ok(n) => {
                    check!(!was_terminal);
                    check_eq!(Some(n), tunnel_model(state, e));
                    state = n;
                }
                Err(_) => check_eq!(tunnel_model(state, e), None),
            }
            if was_terminal {
                check!(state.is_terminal());
            }
        }
    }

    fn prop_tunnel_record_apply_rejects_invalid_and_keeps_state(events in proptest::collection::vec(tunnel_event(), 0..40)) {
        let mut rec = tunnel_record();
        let mut model = TunnelState::Starting;
        for e in events {
            let before = rec.state;
            match rec.apply(e) {
                Ok(n) => {
                    check_eq!(Some(n), tunnel_model(model, e));
                    model = n;
                    check_eq!(rec.state, n);
                }
                Err(_) => {
                    check_eq!(rec.state, before);
                    check_eq!(tunnel_model(model, e), None);
                }
            }
        }
    }

    /// Ready is reachable only through Starting, and Ended only after a stop or an exit from a
    /// live state: a tunnel never reports Ready after it failed.
    fn prop_tunnel_failed_is_absorbing(reason in proptest::sample::select(vec![FailReason::Launch, FailReason::EarlyExit, FailReason::Timeout]), e in tunnel_event()) {
        check!(TunnelState::Failed(reason).next(e).is_err());
    }
}

// ---- generation isolation -------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Op {
    /// Select a context in region number `n` (bumps the generation).
    Select(u8),
    /// Complete a fleet load for the session captured at the latest select.
    LoadFresh,
    /// Complete a fleet load for the session captured at the select before the latest one.
    LoadStale,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u8..4).prop_map(Op::Select),
        Just(Op::LoadFresh),
        Just(Op::LoadStale),
    ]
}

const REGIONS: [&str; 4] = ["us-east-1", "eu-west-1", "ap-southeast-2", "us-west-2"];

fn aws_with_nodes(n: usize) -> FakeAws {
    let mut aws = FakeAws::new(Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
    });
    let all: Vec<SsmInstance> = (0..n)
        .map(|i| SsmInstance {
            id: format!("i-{i:017x}"),
            ping: PingStatus::Online,
            agent_version: None,
            platform: None,
            computer_name: None,
            ip_address: None,
            ..Default::default()
        })
        .collect();
    aws.ssm_pages = all.chunks(50).map(<[SsmInstance]>::to_vec).collect();
    aws
}

// Random interleavings of select-context and fleet-load completions. After every step no
// snapshot of an older generation is visible, and stale loads never replace newer data.
props! {
    fn prop_stale_generation_rows_never_visible(ops in proptest::collection::vec(op(), 1..25), nodes in 0usize..120) {
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let aws = Arc::new(aws_with_nodes(nodes));
            let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
                name: "dev".to_owned(),
                kind: ProfileKind::Sso,
            }]));
            let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH + Duration::days(1)));
            let audit = Arc::new(AuditService::new(Arc::new(MemoryAudit::new()), clock.clone()));
            let svc = ContextService::new(aws.clone(), creds, audit, clock, ContextPatterns::default());
            let fleet = FleetService::new(aws);
            // sessions[last] is the live one.
            let mut sessions = Vec::new();
            // Generation of the snapshot the model expects to be visible.
            let mut loaded_in: Option<Generation> = None;
            for op in ops {
                match op {
                    Op::Select(r) => {
                        let c = svc.select_context("dev", REGIONS[usize::from(r)]).await.unwrap();
                        sessions.push(svc.session().await.unwrap());
                        check_eq!(sessions.last().map(|s| s.context.generation), Some(c.generation));
                        loaded_in = None;
                    }
                    Op::LoadFresh => {
                        if let Some(s) = sessions.last() {
                            let snap = fleet.load_session(s).await.unwrap();
                            check_eq!(snap.as_ref().map(|x| x.generation), Some(s.context.generation));
                            check_eq!(snap.map(|x| x.rows.len()), Some(nodes));
                            loaded_in = Some(s.context.generation);
                        }
                    }
                    Op::LoadStale => {
                        if sessions.len() >= 2 {
                            let s = &sessions[sessions.len() - 2];
                            let snap = fleet.load_session(s).await.unwrap();
                            check!(snap.is_none());
                        }
                    }
                }
                let visible = fleet.current(&svc.gate());
                check_eq!(visible.as_ref().map(|s| s.generation), loaded_in);
                if let Some(v) = visible {
                    check_eq!(Some(v.generation), svc.current().map(|c| c.generation));
                }
            }
            Ok(())
        })?;
    }
}
