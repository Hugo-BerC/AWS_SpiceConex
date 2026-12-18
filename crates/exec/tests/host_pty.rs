//! `ExecHost` in a PTY against the stub plugin (shell mode), including the bounded terminal
//! buffer. Stub only: this says nothing about the real plugin.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::{drain_until, stub_path, StubGuard};
use core::ports::{LaunchMode, PluginLaunch, ProcessEvent, ProcessHandle, ProcessHost};
use core::secret::Secret;
use exec::host::{buffer_limit_bytes, EVENT_CAPACITY};
use exec::ExecHost;
use std::time::{Duration, Instant};
const TOKEN: &str = "TOKEN-CANARY-1a2b3c4d5e6f";
fn launch() -> PluginLaunch {
    PluginLaunch {
        mode: LaunchMode::Pty { rows: 24, cols: 80 },
        response: Secret::new(format!(
            r#"{{"SessionId":"s-1","StreamUrl":"wss://x.example/y","TokenValue":"{TOKEN}"}}"#
        )),
        region: "us-east-1".into(),
        profile: "dev".into(),
        request_json: r#"{"Target":"i-0123456789abcdef0"}"#.into(),
    }
}
fn host(extra: &[(&str, &str)]) -> ExecHost {
    ExecHost::new()
        .with_plugin_path(stub_path())
        .with_extra_env(
            extra
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        )
}
/// Terminal text so far. Answers the cursor-position query ConPTY sends, as xterm.js would.
fn pump(h: &impl ProcessHandle, acc: &mut String, timeout: Duration, needle: &str) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match h.poll_event() {
            Some(ProcessEvent::Terminal(b)) => {
                if b.windows(4).any(|w| w == b"\x1b[6n") {
                    let _ = h.write(b"\x1b[1;1R");
                }
                acc.push_str(&String::from_utf8_lossy(&b));
                if acc.contains(needle) {
                    return true;
                }
            }
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    false
}
#[test]
fn token_in_env_not_argv_in_a_pty() {
    let h = host(&[]).spawn(launch()).unwrap();
    let guard = StubGuard::new(h);
    let mut acc = String::new();
    assert!(
        pump(
            guard.handle(),
            &mut acc,
            Duration::from_secs(15),
            "token_in_argv=false"
        ),
        "stub output: {acc}"
    );
    assert!(acc.contains("env_present=true"), "{acc}");
    assert!(!acc.contains(TOKEN), "the token is never printed");
}
#[test]
fn pty_is_created_with_the_real_size_and_follows_every_resize() {
    let mut l = launch();
    l.mode = LaunchMode::Pty {
        rows: 50,
        cols: 132,
    };
    let h = host(&[]).spawn(l).unwrap();
    let guard = StubGuard::new(h);
    let mut acc = String::new();
    assert!(
        pump(
            guard.handle(),
            &mut acc,
            Duration::from_secs(15),
            "SIZE rows=50 cols=132"
        ),
        "{acc}"
    );
    // Several resizes in a row (container, collapse, font load): the last one wins.
    for (r, c) in [(40, 120), (41, 121), (45, 150)] {
        guard.handle().resize(r, c).unwrap();
    }
    assert!(
        pump(
            guard.handle(),
            &mut acc,
            Duration::from_secs(10),
            "SIZE rows=45 cols=150"
        ),
        "{acc}"
    );
}
#[test]
fn resize_input_and_exit_work() {
    let h = host(&[]).spawn(launch()).unwrap();
    let guard = StubGuard::new(h);
    let mut acc = String::new();
    assert!(
        pump(
            guard.handle(),
            &mut acc,
            Duration::from_secs(15),
            "SIZE rows=24 cols=80"
        ),
        "{acc}"
    );
    guard.handle().resize(30, 100).unwrap();
    assert!(
        pump(
            guard.handle(),
            &mut acc,
            Duration::from_secs(10),
            "SIZE rows=30 cols=100"
        ),
        "{acc}"
    );
    assert!(guard.handle().resize(0, 10).is_err());
    // A console reads input by line: the stub sees `q` after Enter.
    guard.handle().write(b"q\r").unwrap();
    let seen = drain_until(guard.handle(), Duration::from_secs(10), |e| {
        matches!(e, ProcessEvent::Exited(_))
    });
    assert!(
        matches!(seen.last(), Some(ProcessEvent::Exited(Some(0)))),
        "{seen:?}"
    );
}
#[test]
fn early_exit_in_a_pty_reports_the_exit_after_the_output() {
    let h = host(&[
        ("STUB_MODE", "exit_early"),
        ("STUB_STDERR_CANARY", "early-exit-text"),
    ])
    .spawn(launch())
    .unwrap();
    let guard = StubGuard::new(h);
    let mut text = String::new();
    let mut exit = None;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline && exit.is_none() {
        match guard.handle().poll_event() {
            Some(ProcessEvent::Terminal(b)) => {
                if b.windows(4).any(|w| w == b"\x1b[6n") {
                    let _ = guard.handle().write(b"\x1b[1;1R");
                }
                text.push_str(&String::from_utf8_lossy(&b));
            }
            Some(ProcessEvent::Exited(c)) => exit = Some(c),
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    assert_eq!(exit, Some(Some(3)), "output so far: {text}");
    assert!(text.contains("early-exit-text"), "{text}");
}
/// Bytes the stub writes. 100 MiB, as the plan asks for.
const FLOOD_BYTES: usize = 100 * 1024 * 1024;
#[test]
fn flood_with_a_slow_consumer_stays_bounded() {
    let bytes = FLOOD_BYTES.to_string();
    let h = host(&[("STUB_MODE", "flood"), ("STUB_FLOOD_BYTES", bytes.as_str())])
        .spawn(launch())
        .unwrap();
    let guard = StubGuard::new(h);
    let mut received_x: usize = 0;
    let mut done = false;
    let mut tail = String::new();
    let mut events: u64 = 0;
    let deadline = Instant::now() + Duration::from_secs(300);
    while Instant::now() < deadline && !done {
        match guard.handle().poll_event() {
            Some(ProcessEvent::Terminal(b)) => {
                events += 1;
                if b.windows(4).any(|w| w == b"\x1b[6n") {
                    let _ = guard.handle().write(b"\x1b[1;1R");
                }
                received_x += b.iter().filter(|c| **c == b'x').count();
                tail.push_str(&String::from_utf8_lossy(&b));
                if tail.len() > 64 {
                    tail = tail[tail.len() - 32..].to_owned();
                }
                done = tail.contains("FLOOD_DONE");
                // Slow consumer: a pause every few events lets the channel fill.
                if events.is_multiple_of(8) {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            Some(ProcessEvent::Exited(_)) => break,
            Some(_) => {}
            None => std::thread::sleep(Duration::from_millis(2)),
        }
    }
    let high = guard.handle().buffer_high_water();
    assert!(done, "marker not seen; got {received_x} x bytes");
    // Unix delivers exactly the bytes written. ConPTY repaints wrapped lines, so it may deliver
    // more `x` characters than were written, never fewer.
    assert!(
        received_x >= FLOOD_BYTES,
        "every byte arrived: {received_x}"
    );
    #[cfg(unix)]
    assert_eq!(received_x, FLOOD_BYTES);
    assert!(
        high <= buffer_limit_bytes(),
        "in-flight high water {high} exceeds the limit {} ({EVENT_CAPACITY} events)",
        buffer_limit_bytes()
    );
    assert!(high > 0);
}
