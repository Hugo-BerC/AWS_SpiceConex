//! `ExecHost` with piped stdio against the stub plugin (tunnel mode). Stub only: nothing here
//! says anything about the real plugin's output (S4 is pending).
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::{drain_until, free_port, stub_path, StubGuard};
use core::error::ErrorKind;
use core::ports::{LaunchMode, PluginLaunch, PortProbe, ProcessEvent, ProcessHandle, ProcessHost};
use core::secret::Secret;
use exec::plugin::RESPONSE_VAR;
use exec::plugin_output::is_waiting_line;
use exec::{ExecHost, TcpPortProbe};
use std::time::Duration;
const TOKEN: &str = "TOKEN-CANARY-9f8e7d6c5b4a";
fn launch(port: u16) -> PluginLaunch {
    PluginLaunch {
        mode: LaunchMode::Piped,
        response: Secret::new(format!(
            r#"{{"SessionId":"s-1","StreamUrl":"wss://x.example/y","TokenValue":"{TOKEN}"}}"#
        )),
        region: "us-east-1".into(),
        profile: "dev".into(),
        request_json: format!(
            r#"{{"Target":"i-0123456789abcdef0","DocumentName":"AWS-StartPortForwardingSession","Parameters":{{"portNumber":["22"],"localPortNumber":["{port}"]}}}}"#
        ),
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
fn text(events: &[ProcessEvent]) -> String {
    events
        .iter()
        .map(|e| format!("{e:?}"))
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn token_in_env_not_argv() {
    let log = std::env::temp_dir().join(format!("stub-argv-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    let port = free_port();
    let h = host(&[("STUB_ARGV_LOG", log.to_str().unwrap())])
        .spawn(launch(port))
        .unwrap();
    let guard = StubGuard::new(h);
    let seen = drain_until(
        guard.handle(),
        Duration::from_secs(10),
        |e| matches!(e, ProcessEvent::StdoutLine(l) if is_waiting_line(l)),
    );
    let all = text(&seen);
    assert!(
        all.contains("env_present=true token_in_argv=false"),
        "stub saw the token in env and not in argv: {all}"
    );
    assert!(!all.contains(TOKEN), "token never reaches the output");
    let argv = std::fs::read_to_string(&log).unwrap();
    assert!(
        argv.starts_with(RESPONSE_VAR),
        "argv[1] is the variable name: {argv}"
    );
    assert!(!argv.contains(TOKEN), "token is not in argv: {argv}");
    let _ = std::fs::remove_file(&log);
}
#[test]
fn ready_line_then_connect_probe_succeeds() {
    let port = free_port();
    let h = host(&[]).spawn(launch(port)).unwrap();
    let guard = StubGuard::new(h);
    let seen = drain_until(
        guard.handle(),
        Duration::from_secs(10),
        |e| matches!(e, ProcessEvent::StdoutLine(l) if is_waiting_line(l)),
    );
    assert!(text(&seen).contains("Waiting for connections"));
    assert!(
        TcpPortProbe.connect(port),
        "the stub listens on the local port"
    );
}
#[test]
fn silent_plugin_prints_no_waiting_line() {
    let port = free_port();
    let h = host(&[("STUB_MODE", "silent")])
        .spawn(launch(port))
        .unwrap();
    let guard = StubGuard::new(h);
    let seen = drain_until(guard.handle(), Duration::from_millis(1500), |_| false);
    assert!(!text(&seen).contains("Waiting for connections"));
}
#[test]
fn early_exit_reports_exit_code_and_redacted_stderr() {
    let canary = "boom AKIAABCDEFGHIJKLMNOP and a very sensitive tail";
    let h = host(&[("STUB_MODE", "exit_early"), ("STUB_STDERR_CANARY", canary)])
        .spawn(launch(free_port()))
        .unwrap();
    let guard = StubGuard::new(h);
    let seen = drain_until(guard.handle(), Duration::from_secs(10), |e| {
        matches!(e, ProcessEvent::Exited(_))
    });
    let all = text(&seen);
    assert!(all.contains("Exited(Some(3))"), "{all}");
    assert!(all.contains("StderrLine"), "{all}");
    assert!(
        !all.contains("AKIAABCDEFGHIJKLMNOP"),
        "stderr is redacted: {all}"
    );
    // Output arrives before the exit event.
    assert!(matches!(seen.last(), Some(ProcessEvent::Exited(Some(3)))));
    assert_eq!(guard.handle().try_exit(), Some(Some(3)));
}
#[test]
fn busy_local_port_makes_the_plugin_fail() {
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    assert!(!TcpPortProbe.is_free(port));
    let h = host(&[]).spawn(launch(port)).unwrap();
    let guard = StubGuard::new(h);
    let seen = drain_until(guard.handle(), Duration::from_secs(10), |e| {
        matches!(e, ProcessEvent::Exited(_))
    });
    let all = text(&seen);
    assert!(all.contains("cannot bind local port"), "{all}");
    assert!(all.contains("Exited(Some(1))"), "{all}");
}
#[test]
fn kill_ends_the_process_within_the_deadline() {
    let h = host(&[]).spawn(launch(free_port())).unwrap();
    let guard = StubGuard::new(h);
    let _ = drain_until(
        guard.handle(),
        Duration::from_secs(10),
        |e| matches!(e, ProcessEvent::StdoutLine(l) if is_waiting_line(l)),
    );
    assert!(guard.handle().try_exit().is_none());
    guard.handle().kill().unwrap();
    let seen = drain_until(guard.handle(), Duration::from_secs(5), |e| {
        matches!(e, ProcessEvent::Exited(_))
    });
    assert!(matches!(seen.last(), Some(ProcessEvent::Exited(_))));
    assert!(guard.handle().try_exit().is_some());
    // Killing an ended process is not an error.
    assert!(guard.handle().kill().is_ok());
}
#[test]
fn missing_or_relative_plugin_is_launch_failed() {
    let missing = std::env::temp_dir().join("spiceconex-no-such-plugin.exe");
    let e = ExecHost::new()
        .with_plugin_path(missing)
        .spawn(launch(1))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::LaunchFailed);
    let e = ExecHost::new()
        .with_plugin_path("relative/plugin")
        .spawn(launch(1))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::LaunchFailed);
}
#[test]
fn piped_handle_rejects_resize() {
    let h = host(&[]).spawn(launch(free_port())).unwrap();
    let guard = StubGuard::new(h);
    assert_eq!(
        guard.handle().resize(24, 80).err().map(|e| e.kind),
        Some(ErrorKind::Unsupported)
    );
}
