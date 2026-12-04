//! Smoke tests for M3 layer C: sessions and tunnels end to end with `FakeAws`, the real audit file,
//! the real `ExecHost` (PTY and pipes) and the stub plugin. No AWS, no credentials, no real plugin.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
mod common;
use common::m3::{build, node, M3};
use common::{find_canaries, leaky_text};
use exec::TcpPortProbe;
use spice_core::domain::session::SessionState;
use spice_core::domain::tunnel::{FailReason, TunnelMode, TunnelSpec, TunnelState};
use spice_core::error::ErrorKind;
use spice_core::ports::PortProbe;
use spice_core::services::session::OpenSessions;
use spice_core::services::tunnel::OpenTunnel;
use std::net::TcpListener;
use std::time::{Duration, Instant};
use time::Duration as Td;

const WAIT: Duration = Duration::from_secs(20);

fn ids(n: usize) -> Vec<String> {
    (0..n).map(node).collect()
}

fn port_spec(local: Option<u32>) -> TunnelSpec {
    TunnelSpec::new(&node(0), TunnelMode::Port, None, 5432, local).unwrap()
}

/// Poll the tunnels until `done` holds or the wait expires.
async fn wait_tunnel(m: &M3, done: impl Fn(&M3) -> bool) {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        m.rt.tunnels.poll().await;
        if done(m) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("timed out; tunnels: {:?}", m.rt.tunnels.list());
}

#[test]
fn smoke_session_end_to_end() {
    common::run(async {
        let m = build("m3-session", 3, Vec::new());
        m.ready().await;
        let OpenSessions::Started(runs) = m.rt.sessions.open_session(&ids(1), None).await.unwrap()
        else {
            panic!("no confirmation expected");
        };
        let run = runs[0].clone();
        let mut text = String::new();
        let end = Instant::now() + WAIT;
        while !text.contains("token_in_argv=") && Instant::now() < end {
            for chunk in m.rt.sessions.drain_output(&run).unwrap() {
                // ConPTY asks for the cursor position and waits; xterm.js answers in the app.
                if chunk.windows(4).any(|w| w == b"\x1b[6n") {
                    m.rt.sessions.input(&run, b"\x1b[1;1R").unwrap();
                }
                text.push_str(&String::from_utf8_lossy(&chunk));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("terminal: {}", text.lines().next().unwrap_or(""));
        assert!(text.contains("env_present=true"), "{text}");
        assert!(text.contains("token_in_argv=false"), "{text}");
        assert_eq!(m.rt.sessions.list()[0].state, SessionState::Active);
        assert!(m.rt.sessions.stop(&run).await.unwrap());
        m.clock.advance(Td::seconds(6));
        m.rt.sessions.enforce_kill_deadlines().await;
        let state = m.rt.sessions.list()[0].state;
        println!(
            "after stop: {state:?}, terminate calls={}",
            m.aws.calls().terminate_session
        );
        assert_eq!(state, SessionState::Ended);
        assert_eq!(m.aws.calls().terminate_session, 1);
        assert_eq!(m.sink.verify().unwrap(), Ok(()));
        println!("audit chain verifies after session flow");
        let audit = common::read_dir_text(&m.dir.join("audit"));
        assert_eq!(find_canaries(&format!("{audit}{text}")), Vec::<&str>::new());
    });
}

#[test]
fn smoke_tunnel_ready_only_after_line_and_probe() {
    common::run(async {
        let m = build("m3-tunnel", 1, Vec::new());
        m.ready().await;
        let OpenTunnel::Started(t) =
            m.rt.tunnels
                .open_tunnel(port_spec(None), None)
                .await
                .unwrap()
        else {
            panic!("no confirmation expected");
        };
        println!("tunnel local port {}", t.local_port);
        wait_tunnel(&m, |m| {
            m.rt.tunnels.list()[0].record.state == TunnelState::Ready
        })
        .await;
        assert!(TcpPortProbe.connect(t.local_port));
        println!("tunnel Ready, local port accepts connections");
        // A second tunnel on the same port is refused (registry, then real probe).
        let e =
            m.rt.tunnels
                .open_tunnel(port_spec(Some(u32::from(t.local_port))), None)
                .await
                .unwrap_err();
        assert_eq!(e.kind, ErrorKind::PortBusy);
        assert_eq!(m.aws.calls().start_session, 1);
        assert!(m.rt.tunnels.stop(&t.run_id).await.unwrap());
        m.clock.advance(Td::seconds(6));
        m.rt.tunnels.enforce_kill_deadlines().await;
        assert_eq!(m.rt.tunnels.list()[0].record.state, TunnelState::Ended);
        assert_eq!(m.aws.calls().terminate_session, 1);
        assert_eq!(m.sink.verify().unwrap(), Ok(()));
        println!("tunnel Ended after stop, audit chain verifies");
    });
}

#[test]
fn smoke_tunnel_early_exit_is_failed_and_redacted() {
    common::run(async {
        let env = vec![
            ("STUB_MODE".to_owned(), "exit_early".to_owned()),
            ("STUB_STDERR_CANARY".to_owned(), leaky_text()),
        ];
        let m = build("m3-early-exit", 1, env);
        m.ready().await;
        m.rt.tunnels
            .open_tunnel(port_spec(None), None)
            .await
            .unwrap();
        wait_tunnel(&m, |m| m.rt.tunnels.list()[0].record.state.is_terminal()).await;
        let view = m.rt.tunnels.list().remove(0);
        println!(
            "early exit: {:?} detail={:?}",
            view.record.state, view.detail
        );
        assert_eq!(
            view.record.state,
            TunnelState::Failed(FailReason::EarlyExit)
        );
        let audit = common::read_dir_text(&m.dir.join("audit"));
        assert!(audit.contains("\"outcome\":\"failure\""));
        let all = format!("{view:?}{audit}{:?}", m.rt.tunnels.take_warnings());
        assert_eq!(find_canaries(&all), Vec::<&str>::new());
        assert_eq!(m.aws.calls().terminate_session, 1);
    });
}

#[test]
fn smoke_busy_port_and_port_zero() {
    common::run(async {
        let m = build("m3-ports", 1, Vec::new());
        m.ready().await;
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let busy = listener.local_addr().unwrap().port();
        let e =
            m.rt.tunnels
                .open_tunnel(port_spec(Some(u32::from(busy))), None)
                .await
                .unwrap_err();
        println!(
            "busy port {busy} -> {:?}, start_session calls={}",
            e.kind,
            m.aws.calls().start_session
        );
        assert_eq!(e.kind, ErrorKind::PortBusy);
        assert_eq!(m.aws.calls().start_session, 0);
        let zero = TunnelSpec::new(&node(0), TunnelMode::Port, None, 5432, Some(0)).unwrap_err();
        println!("port 0 -> {:?}", zero.kind);
        assert_eq!(zero.kind, ErrorKind::Validation);
        drop(listener);
    });
}

#[test]
fn smoke_quit_lists_two_sessions_and_stop_all() {
    common::run(async {
        let m = build("m3-quit", 2, Vec::new());
        m.ready().await;
        let OpenSessions::Started(runs) = m.rt.sessions.open_session(&ids(2), None).await.unwrap()
        else {
            panic!("no confirmation expected");
        };
        assert_eq!(runs.len(), 2);
        let listed: Vec<String> =
            m.rt.sessions
                .running()
                .iter()
                .map(|r| r.node_id.clone())
                .collect();
        println!("quit dialog lists {listed:?}");
        assert_eq!(listed.len(), 2);
        m.rt.sessions.stop_all().await.unwrap();
        m.clock.advance(Td::seconds(6));
        m.rt.sessions.enforce_kill_deadlines().await;
        assert!(m.rt.sessions.running().is_empty());
        assert_eq!(m.aws.calls().terminate_session, 2);
    });
}

#[test]
fn smoke_four_nodes_need_confirmation() {
    common::run(async {
        let m = build("m3-confirm", 4, Vec::new());
        m.ready().await;
        let out = m.rt.sessions.open_session(&ids(4), None).await.unwrap();
        let OpenSessions::ConfirmationRequired { token, prompt } = out else {
            panic!("expected confirmation");
        };
        println!(
            "confirmation names account {} region {} targets {}",
            prompt.account_id,
            prompt.region,
            prompt.targets.len()
        );
        assert_eq!(m.aws.calls().start_session, 0);
        assert_eq!(m.rt.sessions.confirm(&token, None).await.unwrap().len(), 4);
        m.rt.sessions.stop_all().await.unwrap();
    });
}

#[test]
fn smoke_favourites_round_trip() {
    let dir = common::temp_dir("m3-fav");
    let store = store::FileFavouritesStore::new(dir.join("favourites.toml"));
    let spec = TunnelSpec::new(
        &node(0),
        TunnelMode::RemoteHost,
        Some("db.internal"),
        5432,
        Some(15_432),
    )
    .unwrap();
    store
        .save_favourite("dev", "us-east-1", "prod db", spec.clone())
        .unwrap();
    let back = store.list("dev", "us-east-1").unwrap();
    println!(
        "favourites round trip: {} saved, spec equal={}",
        back.len(),
        back[0].spec == spec
    );
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].spec, spec);
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(!text.to_lowercase().contains("secret"));
    assert!(store.list("dev", "eu-west-1").unwrap().is_empty());
}
