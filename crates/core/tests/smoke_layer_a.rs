//! Layer (a) smoke: domain types, ports and fakes working together, no AWS, no processes.
#![cfg(feature = "fakes")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use core::domain::confirm::ConfirmationRequirement;
use core::domain::context::{Context, Generation};
use core::domain::region::{ProfileName, Region};
use core::domain::session::{RunId, SessionEvent, SessionRecord, SessionState};
use core::domain::tunnel::{
    LocalPort, TunnelEvent, TunnelMode, TunnelRecord, TunnelSpec, TunnelState,
};
use core::domain::validate::{session_reason, validate_node_ids};
use core::fakes::{FakeAws, FakePortProbe, FakeProcess, CANARY_START_SESSION_TOKEN, RESPONSE_ENV};
use core::ports::{
    AwsApi, Credentials, Identity, LaunchMode, PluginLaunch, PortProbe, ProcessEvent,
    ProcessHandle, ProcessHost, Scope, StartSessionRequest,
};
use core::secret::Secret;

fn ctx(production: bool) -> Context {
    Context {
        profile: ProfileName::from_discovered("dev", &["dev".to_owned()]).unwrap(),
        region: Region::parse("us-east-1").unwrap(),
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
        generation: Generation(1),
        production,
        read_only: false,
        matched_pattern: None,
    }
}

fn creds() -> Credentials {
    Credentials {
        access_key_id: Secret::new("AKIAFAKE".to_owned()),
        secret_access_key: Secret::new("fake".to_owned()),
        session_token: None,
        expiration: None,
    }
}

#[test]
fn session_and_tunnel_flow_with_fakes() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    rt.block_on(flow());
}

async fn flow() {
    let aws = FakeAws::new(Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn".to_owned(),
    });
    let process = FakeProcess::new();
    let probe = FakePortProbe::new();
    let c = ctx(false);
    let credentials = creds();
    let scope = Scope {
        profile: "dev",
        region: &c.region,
        generation: c.generation,
        credentials: &credentials,
    };

    // Session: validate, gate, StartSession, spawn, state machine.
    let nodes = vec!["i-0123456789abcdef0".to_owned()];
    validate_node_ids(&nodes).unwrap();
    let gate = ConfirmationRequirement::for_access(&c, nodes.len());
    println!("gate for 1 node: {gate:?}");
    assert_eq!(gate, ConfirmationRequirement::None);
    let started = aws
        .start_session(
            &scope,
            &StartSessionRequest {
                target: nodes[0].clone(),
                document: None,
                parameters: Default::default(),
                reason: session_reason("0.0.0", None),
            },
        )
        .await
        .unwrap();
    println!("started: {started:?}");
    assert!(!format!("{started:?}").contains(CANARY_START_SESSION_TOKEN));
    let session_id = started.session_id.clone();
    let handle = process
        .spawn(PluginLaunch {
            mode: LaunchMode::Pty { rows: 24, cols: 80 },
            response: started.response,
            region: "us-east-1".to_owned(),
            profile: "dev".to_owned(),
            request_json: "{}".to_owned(),
        })
        .unwrap();
    let launch = &process.launches()[0];
    println!("argv: {:?}", launch.argv);
    assert!(launch
        .env
        .iter()
        .any(|(k, v)| k == RESPONSE_ENV && v.contains(CANARY_START_SESSION_TOKEN)));
    assert!(launch
        .argv
        .iter()
        .all(|a| !a.contains(CANARY_START_SESSION_TOKEN)));
    let mut rec = SessionRecord::new(RunId::from_counter(1), &nodes[0], c.clone()).unwrap();
    rec.apply(SessionEvent::Started).unwrap();
    handle.kill().unwrap();
    aws.terminate_session(&scope, &session_id).await.unwrap();
    rec.apply(SessionEvent::StopRequested).unwrap();
    assert_eq!(handle.poll_event(), Some(ProcessEvent::Exited(None)));
    rec.apply(SessionEvent::Exited).unwrap();
    println!("session state: {:?}", rec.state);
    assert_eq!(rec.state, SessionState::Ended);
    assert_eq!(aws.terminated_sessions(), vec![session_id]);

    // Tunnel: port 0 rejected, busy port, Auto pick, Ready after line and probe.
    assert!(TunnelSpec::new(&nodes[0], TunnelMode::Port, None, 22, Some(0)).is_err());
    probe.set_busy(2222);
    assert!(!probe.is_free(2222));
    let spec = TunnelSpec::new(
        &nodes[0],
        TunnelMode::RemoteHost,
        Some("db.internal"),
        5432,
        None,
    )
    .unwrap();
    assert_eq!(spec.local_port(), LocalPort::Auto);
    let local = probe.pick_free().unwrap();
    println!(
        "tunnel doc {} params {:?}",
        spec.document().name(),
        spec.parameters(local)
    );
    let mut t = TunnelRecord::new(RunId::from_counter(2), spec, local, c);
    assert_eq!(t.state, TunnelState::Starting);
    if probe.connect(local) {
        t.apply(TunnelEvent::Ready).unwrap();
    }
    println!("tunnel state: {:?}", t.state);
    assert_eq!(t.state, TunnelState::Ready);
    assert_eq!(aws.calls().start_session, 1);
}
