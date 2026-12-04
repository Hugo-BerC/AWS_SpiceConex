//! Spike S4: port-forward readiness line, busy port, probe fallback (stub plugin, piped stdio).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]
mod common;
use exec::plugin_output::is_waiting_line;
use exec::probe::probe_connect;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const DOCS: [&str; 2] = [
    "AWS-StartPortForwardingSession",
    "AWS-StartPortForwardingSessionToRemoteHost",
];

fn spawn(args: &[&str]) -> (Child, mpsc::Receiver<String>) {
    let mut child = Command::new(common::stub_path())
        .arg("portforward")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let (tx, rx) = mpsc::channel();
    let out = child.stdout.take().expect("stdout");
    let tx_out = tx.clone();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if tx_out.send(l).is_err() {
                break;
            }
        }
    });
    let err = child.stderr.take().expect("stderr");
    std::thread::spawn(move || {
        for l in BufReader::new(err).lines().map_while(Result::ok) {
            if tx.send(format!("STDERR {l}")).is_err() {
                break;
            }
        }
    });
    (child, rx)
}

fn wait_waiting(rx: &mpsc::Receiver<String>, secs: u64) -> (bool, Vec<String>) {
    let mut seen = Vec::new();
    while let Ok(l) = rx.recv_timeout(Duration::from_secs(secs)) {
        let hit = is_waiting_line(&l);
        seen.push(l);
        if hit {
            return (true, seen);
        }
    }
    (false, seen)
}

#[test]
fn s4_waiting_line_for_both_documents() {
    for doc in DOCS {
        let port = common::free_port();
        let (mut child, rx) = spawn(&[&port.to_string(), "--document", doc]);
        let (ready, seen) = wait_waiting(&rx, 10);
        println!("S4 document={doc} lines={seen:?}");
        assert!(ready, "no waiting line for {doc}");
        assert!(
            probe_connect(port, Duration::from_secs(2)),
            "probe failed for {doc}"
        );
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[test]
fn s4_busy_port_fails_before_ready() {
    let held = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = held.local_addr().expect("addr").port();
    let (mut child, rx) = spawn(&[&port.to_string()]);
    let (ready, seen) = wait_waiting(&rx, 3);
    let status = child.wait().expect("wait");
    println!("S4 busy port={port} ready={ready} exit={status:?} lines={seen:?}");
    assert!(!ready, "Ready reported on a busy port");
    assert!(!status.success());
    assert!(seen.iter().any(|l| l.starts_with("STDERR ERROR")));
}

#[test]
fn s4_probe_fallback_when_line_absent() {
    let port = common::free_port();
    let (mut child, rx) = spawn(&[&port.to_string(), "--silent"]);
    let (ready, seen) = wait_waiting(&rx, 2);
    println!("S4 silent lines={seen:?}");
    assert!(!ready);
    let mut ok = false;
    for _ in 0..40 {
        if probe_connect(port, Duration::from_millis(200)) {
            ok = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(ok, "probe did not detect the listener");
}
