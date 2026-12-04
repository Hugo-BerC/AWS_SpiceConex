//! Locates (building if needed) the stub plugin binary, plus helpers for host tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]
use core::ports::{ProcessEvent, ProcessHandle};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
static STUB: OnceLock<PathBuf> = OnceLock::new();
pub fn stub_path() -> PathBuf {
    STUB.get_or_init(|| {
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let status = Command::new(cargo)
            .args(["build", "-p", "stub-plugin", "--quiet"])
            .status()
            .expect("run cargo build for stub-plugin");
        assert!(status.success(), "stub-plugin build failed");
        let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
            PathBuf::from,
        );
        let p = target
            .join("debug")
            .join(format!("stub-plugin{}", std::env::consts::EXE_SUFFIX));
        assert!(p.exists(), "stub missing at {}", p.display());
        p.canonicalize().unwrap_or(p)
    })
    .clone()
}
pub fn free_port() -> u16 {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    l.local_addr().expect("addr").port()
}
/// Kills the child when the test ends, even on panic, so no stub outlives its test.
pub struct StubGuard<H: ProcessHandle>(H);
impl<H: ProcessHandle> StubGuard<H> {
    pub fn new(handle: H) -> Self {
        Self(handle)
    }
    pub fn handle(&self) -> &H {
        &self.0
    }
}
impl<H: ProcessHandle> Drop for StubGuard<H> {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}
/// Poll events until `done` returns true for one of them, or the timeout passes. Returns every
/// event seen, in order, including the one that satisfied `done`.
pub fn drain_until(
    h: &impl ProcessHandle,
    timeout: Duration,
    mut done: impl FnMut(&ProcessEvent) -> bool,
) -> Vec<ProcessEvent> {
    let deadline = Instant::now() + timeout;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        match h.poll_event() {
            Some(e) => {
                let stop = done(&e);
                seen.push(e);
                if stop {
                    break;
                }
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    seen
}
