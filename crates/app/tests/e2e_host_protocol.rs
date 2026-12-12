//! The stdio host used by the end-to-end driver (ADR-0012): it answers only the closed command
//! list, refuses to run outside demo mode and emits the shell's events.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// The `e2e_host` example built by the same cargo invocation as this test (`cargo test` builds the
/// package's examples into `<target>/<profile>/examples`). Spawning `cargo run` from inside a test
/// re-resolves features for `-p app` and can rebuild the dependency graph, which outlived the wait.
fn host_binary() -> std::path::PathBuf {
    let name = format!("e2e_host{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|d| d.join("examples").join(&name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| {
            panic!("{name} not found next to {exe:?}: run `cargo build -p app --example e2e_host`")
        })
}
struct Host {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Value>,
    backlog: std::cell::RefCell<Vec<Value>>,
}

impl Host {
    fn start(demo: bool, dir: &std::path::Path) -> Host {
        let mut cmd = Command::new(host_binary());
        cmd.arg("--data-dir")
            .arg(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env_remove("SPICECONEX_DEMO");
        if demo {
            cmd.arg("--demo");
        }
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(v) = serde_json::from_str::<Value>(&l) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        Host {
            child,
            stdin,
            lines: rx,
            backlog: std::cell::RefCell::new(Vec::new()),
        }
    }

    fn send(&mut self, v: &Value) {
        let stdin = self.stdin.as_mut().unwrap();
        writeln!(stdin, "{v}").unwrap();
        stdin.flush().unwrap();
    }

    /// Next line for which `pick` is true, within `secs` seconds. Other lines are kept for later waits.
    fn wait(&self, secs: u64, pick: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(secs);
        {
            let mut b = self.backlog.borrow_mut();
            if let Some(i) = b.iter().position(&pick) {
                return b.remove(i);
            }
        }
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let v = self
                .lines
                .recv_timeout(left)
                .expect("host line within the timeout");
            if pick(&v) {
                return v;
            }
            self.backlog.borrow_mut().push(v);
        }
    }

    fn call(&mut self, id: u64, req: Value) -> Value {
        let mut req = req;
        req["id"] = json!(id);
        self.send(&req);
        self.wait(120, |v| v["id"] == json!(id))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stdin = None;
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn host_refuses_to_run_without_demo_mode() {
    let dir = common::temp_dir("e2e-host-nodemo");
    let mut h = Host::start(false, &dir);
    let status = h.child.wait().unwrap();
    assert!(!status.success());
    assert!(h.lines.try_recv().is_err(), "no line is printed");
    assert!(
        !dir.join("demo").exists() && !dir.join("audit").exists(),
        "nothing is created"
    );
}

#[test]
fn host_answers_known_command() {
    let dir = common::temp_dir("e2e-host-known");
    let mut h = Host::start(true, &dir);
    h.wait(120, |v| v["event"] == "ready");
    let r = h.call(1, json!({"cmd": "list_profiles"}));
    assert_eq!(r["ok"]["profiles"][0]["name"], "demo", "{r}");
    let r = h.call(
        2,
        json!({"cmd": "select_context", "args": {"profile": "demo", "region": "us-east-1"}}),
    );
    assert_eq!(r["ok"]["account_id"], "123456789012", "{r}");
    assert_eq!(r["ok"]["demo"], true);
    let info = h.call(3, json!({"op": "info"}));
    assert_eq!(info["ok"]["demo"], true);
    assert_eq!(info["ok"]["commands"].as_array().unwrap().len(), 34);
}

#[test]
fn host_rejects_unknown_command_name() {
    let dir = common::temp_dir("e2e-host-unknown");
    let mut h = Host::start(true, &dir);
    h.wait(120, |v| v["event"] == "ready");
    for name in [
        "run_process",
        "read_file",
        "plugin:event|listen",
        "__close",
        "",
    ] {
        let r = h.call(7, json!({"cmd": name}));
        assert_eq!(r["err"]["kind"], "Validation", "{name}: {r}");
        assert!(r.get("ok").is_none());
    }
    let r = h.call(8, json!({"op": "shell"}));
    assert!(r.get("err").is_some(), "{r}");
    h.send(&json!("not an object"));
    let r = h.wait(30, |v| v["id"].is_null() && v.get("err").is_some());
    assert!(r["err"].is_object());
}

#[test]
fn host_emits_run_state_changed_after_open_tunnel() {
    let dir = common::temp_dir("e2e-host-tunnel");
    let mut h = Host::start(true, &dir);
    h.wait(120, |v| v["event"] == "ready");
    h.call(
        1,
        json!({"cmd": "select_context", "args": {"profile": "demo", "region": "us-east-1"}}),
    );
    let fleet = h.call(2, json!({"cmd": "load_fleet", "args": {"refresh": true}}));
    let node = fleet["ok"]["rows"][0]["id"].as_str().unwrap().to_owned();
    let req = json!({"node_id": node, "mode": "Port", "remote_host": null, "remote_port": 5432, "local_port": null});
    let r = h.call(3, json!({"cmd": "open_tunnel", "args": {"request": req}}));
    assert!(r["ok"]["confirmation"].is_null(), "{r}");
    let ev = h.wait(30, |v| {
        v["event"] == "run_state_changed" && v["payload"][0]["state"] == "Ready"
    });
    assert_eq!(ev["payload"][0]["kind"], "tunnel");
    // The first tunnel started: the stop request is answered and the quit path is reported.
    let run = ev["payload"][0]["run_id"].as_str().unwrap().to_owned();
    let c = h.call(4, json!({"op": "close"}));
    assert_eq!(c["ok"], 1);
    h.wait(30, |v| v["event"] == "quit_requested");
    let s = h.call(5, json!({"cmd": "stop_all", "args": {"quit": true}}));
    assert!(s.get("ok").is_some(), "{s}");
    h.wait(30, |v| v["event"] == "app_exit");
    assert!(!run.is_empty());
}
