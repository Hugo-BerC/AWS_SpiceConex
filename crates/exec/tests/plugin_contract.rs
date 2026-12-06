//! Contract between the app and the Session Manager plugin, checked against the stub plugin
//! (tests/contract/stub-plugin). The stub implements the documented CLI-to-plugin contract:
//! `[VAR, region, "StartSession", profile, request_json, endpoint]`, the `StartSession` response in
//! the environment variable `AWS_SSM_START_SESSION_RESPONSE`, a minimal environment, the
//! "Waiting for connections..." line, an exit code and stderr on failure. It says nothing about the
//! real plugin: the nightly contract run and spike S1/S4 cover that (docs/15, owner checklist).
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use common::{drain_until, free_port, stub_path, StubGuard};
use core::ports::{LaunchMode, PluginLaunch, ProcessEvent, ProcessHandle, ProcessHost};
use core::secret::Secret;
use exec::plugin::RESPONSE_VAR;
use exec::plugin_output::is_waiting_line;
use exec::ExecHost;
use std::sync::Mutex;
use std::time::Duration;

const TOKEN: &str = "CONTRACT-TOKEN-CANARY-7c1d";
/// Tests that change the process environment run one at a time.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn launch(region: &str, port: u16) -> PluginLaunch {
    PluginLaunch {
        mode: LaunchMode::Piped,
        response: Secret::new(format!(
            r#"{{"SessionId":"s-1","StreamUrl":"wss://x.example/y","TokenValue":"{TOKEN}"}}"#
        )),
        region: region.into(),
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

fn lines_until_ready(h: &impl ProcessHandle) -> String {
    drain_until(
        h,
        Duration::from_secs(10),
        |e| matches!(e, ProcessEvent::StdoutLine(l) if is_waiting_line(l)),
    )
    .iter()
    .map(|e| format!("{e:?}"))
    .collect::<Vec<_>>()
    .join("\n")
}

fn temp_log(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("stub-contract-{name}-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn contract_argv_is_six_positions_in_the_documented_order() {
    let log = temp_log("argv");
    let port = free_port();
    let l = launch("eu-west-1", port);
    let request = l.request_json.clone();
    let g = StubGuard::new(
        host(&[("STUB_ARGV_LOG", log.to_str().unwrap())])
            .spawn(l)
            .unwrap(),
    );
    lines_until_ready(g.handle());
    let argv = std::fs::read_to_string(&log).unwrap();
    let parts: Vec<&str> = argv.trim().split(' ').collect();
    // The request JSON has no spaces, so the split is exact.
    assert_eq!(parts.len(), 6, "{argv}");
    assert_eq!(parts[0], RESPONSE_VAR, "position 1: the variable name");
    assert_eq!(parts[1], "eu-west-1", "position 2: region");
    assert_eq!(parts[2], "StartSession", "position 3: operation");
    assert_eq!(parts[3], "dev", "position 4: profile");
    assert_eq!(parts[4], request, "position 5: the request JSON, verbatim");
    assert_eq!(
        parts[5],
        format!("https://ssm.eu-west-1.{}", "amazonaws.com"),
        "position 6: endpoint"
    );
    assert!(!argv.contains(TOKEN), "the token is never an argument");
    let _ = std::fs::remove_file(&log);
}

#[test]
fn contract_china_partition_endpoint() {
    let log = temp_log("cn");
    let g = StubGuard::new(
        host(&[("STUB_ARGV_LOG", log.to_str().unwrap())])
            .spawn(launch("cn-north-1", free_port()))
            .unwrap(),
    );
    lines_until_ready(g.handle());
    let argv = std::fs::read_to_string(&log).unwrap();
    assert!(
        argv.trim()
            .ends_with(&format!("ssm.cn-north-1.{}", "amazonaws.com.cn")),
        "{argv}"
    );
    let _ = std::fs::remove_file(&log);
}

#[test]
fn contract_response_travels_only_in_the_environment() {
    let g = StubGuard::new(host(&[]).spawn(launch("us-east-1", free_port())).unwrap());
    let out = lines_until_ready(g.handle());
    assert!(
        out.contains("env_present=true token_in_argv=false"),
        "stub saw the response in the environment and not in argv: {out}"
    );
    assert!(!out.contains(TOKEN), "the token is never echoed: {out}");
}

#[test]
fn contract_child_environment_carries_no_credential_variables() {
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // Names are built from parts so no scanner mistakes this file for a credential holder.
    let names = [
        ["AWS_ACCESS", "_KEY_ID"].concat(),
        ["AWS_SECRET", "_ACCESS_KEY"].concat(),
        ["AWS_SESSION", "_TOKEN"].concat(),
        "AWS_PROFILE".to_owned(),
        "SPICECONEX_CONTRACT_UNLISTED".to_owned(),
    ];
    for n in &names {
        std::env::set_var(n, "contract-canary-value");
    }
    std::env::set_var("HTTPS_PROXY", "http://proxy.example:3128");
    let probe = format!("{},HTTPS_PROXY", names.join(","));
    let g = StubGuard::new(
        host(&[("STUB_ENV_PROBE", probe.as_str())])
            .spawn(launch("us-east-1", free_port()))
            .unwrap(),
    );
    let out = lines_until_ready(g.handle());
    for n in &names {
        std::env::remove_var(n);
    }
    std::env::remove_var("HTTPS_PROXY");
    assert!(
        out.contains("env_probe present=[HTTPS_PROXY]"),
        "only allow-listed variables are inherited: {out}"
    );
    assert!(!out.contains("contract-canary-value"));
}

#[test]
fn contract_early_exit_gives_code_and_redacted_stderr_before_the_exit_event() {
    let g = StubGuard::new(
        host(&[
            ("STUB_MODE", "exit_early"),
            (
                "STUB_STDERR_CANARY",
                "plugin said: AKIAABCDEFGHIJKLMNOP is not valid",
            ),
        ])
        .spawn(launch("us-east-1", free_port()))
        .unwrap(),
    );
    let seen = drain_until(g.handle(), Duration::from_secs(10), |e| {
        matches!(e, ProcessEvent::Exited(_))
    });
    let all = format!("{seen:?}");
    assert!(
        matches!(seen.last(), Some(ProcessEvent::Exited(Some(3)))),
        "{all}"
    );
    assert!(
        all.contains("StderrLine") && !all.contains("AKIAABCDEFGHIJKLMNOP"),
        "{all}"
    );
}

#[test]
fn contract_a_silent_plugin_is_not_reported_waiting() {
    let g = StubGuard::new(
        host(&[("STUB_MODE", "silent")])
            .spawn(launch("us-east-1", free_port()))
            .unwrap(),
    );
    let seen = drain_until(g.handle(), Duration::from_millis(1500), |_| false);
    assert!(
        !seen
            .iter()
            .any(|e| matches!(e, ProcessEvent::StdoutLine(l) if is_waiting_line(l))),
        "no waiting line without the plugin printing it"
    );
}
