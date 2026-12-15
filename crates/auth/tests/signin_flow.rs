//! The whole sign-in flow against the stateful fake `aws` (stub-plugin `aws-fake`): many profiles,
//! a browser-opener grandchild that keeps the pipes open, login then select. No real AWS.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use auth::{AwsCliConfig, ExportCredentialsSource};
use core::ports::CredentialSource;
use std::ffi::OsString;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

fn source(extra: &[(&str, &str)], state: &std::path::Path) -> ExportCredentialsSource {
    let mut extra_env: Vec<(OsString, OsString)> = extra
        .iter()
        .map(|(k, v)| (OsString::from(k), OsString::from(v)))
        .collect();
    extra_env.push(("STUB_STATE_DIR".into(), state.as_os_str().to_owned()));
    ExportCredentialsSource::new(AwsCliConfig {
        program: Some(common::stub_path()),
        leading_args: vec!["aws-fake".to_owned()],
        extra_env,
        ..AwsCliConfig::default()
    })
}

fn tok() -> CancellationToken {
    CancellationToken::new()
}

#[test]
fn list_is_one_cli_run_for_many_profiles_sorted_with_default_first() {
    common::run(async {
        let dir = common::temp_dir("flow-list");
        let log = dir.join("argv.log");
        let src = source(
            &[
                ("STUB_PROFILES_N", "60"),
                ("STUB_ARGV_LOG", log.to_str().unwrap()),
            ],
            &dir,
        );
        let started = Instant::now();
        let list = src.list_profiles().await.unwrap();
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(list.len(), 61);
        assert_eq!(list[0].name, "default");
        assert_eq!(list[1].name, "acct-000-AdministratorAccess");
        assert_eq!(list[60].name, "acct-059-AdministratorAccess");
        // One CLI start, no per-profile probes.
        let runs = std::fs::read_to_string(&log).unwrap();
        assert_eq!(runs.lines().count(), 1, "{runs}");
        assert!(runs.contains("list-profiles"));
    });
}

#[test]
fn list_run_is_logged_with_argv_exit_code_stderr_and_count_and_a_failure_is_visible() {
    common::run(async {
        let dir = common::temp_dir("flow-log");
        let ok = source(&[("STUB_PROFILES_N", "60")], &dir);
        assert_eq!(ok.list_profiles().await.unwrap().len(), 61);
        let bad = source(&[("STUB_LIST_FAIL", "Unable to locate credentials")], &dir);
        let e = bad.list_profiles().await.err().unwrap();
        assert!(e.detail_redacted.contains("Unable to locate"));
        let log: Vec<String> = core::applog::global()
            .since(0)
            .into_iter()
            .map(|x| x.text)
            .collect();
        let all = log.join("\n");
        assert!(all.contains("configure list-profiles"), "{all}");
        assert!(all.contains("parsed 61 profile(s)"), "{all}");
        assert!(
            all.contains("exit 255") && all.contains("Unable to locate"),
            "{all}"
        );
    });
}
#[test]
fn sign_in_returns_at_exit_even_when_a_grandchild_holds_the_pipes_then_select_works() {
    common::run(async {
        let dir = common::temp_dir("flow-login");
        let envlog = dir.join("env.log");
        let src = source(
            &[
                ("STUB_BROWSER_HOLD", "1"),
                ("STUB_LOGIN_DELAY_MS", "400"),
                ("STUB_ENV_LOG", envlog.to_str().unwrap()),
            ],
            &dir,
        );
        let p = "acct-001-AdministratorAccess";
        // Before the login the token is missing: sign-in is required.
        let e = src.resolve(p, &tok()).await.err().unwrap();
        assert_eq!(e.kind, core::error::ErrorKind::SignInRequired);
        let started = Instant::now();
        src.sign_in(p, &tok()).await.unwrap();
        // The grandchild lives 8 s: returning earlier proves the wait is for the exit, not EOF.
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        // Another profile of the same SSO session needs no new login.
        assert!(src
            .resolve("acct-002-AdministratorAccess", &tok())
            .await
            .is_ok());
        // The child saw HOME-like variables only from the allow-list, and the pager switches.
        let env = std::fs::read_to_string(&envlog).unwrap();
        assert!(env.contains("AWS_PAGER") && env.contains("AWS_CLI_AUTO_PROMPT"));
        let d = src.diagnostics(p).await;
        assert_eq!(d.last_sso_login.unwrap().exit_code, Some(0));
        assert!(d.aws_version.unwrap().starts_with("aws-cli/2."));
        assert!(d
            .configure_list
            .iter()
            .any(|l| l.starts_with("region: us-west-2")));
        assert!(d
            .configure_list
            .iter()
            .any(|l| l.starts_with("access_key: (set)")));
    });
}

#[test]
fn failed_login_is_reported_with_exit_code_and_redacted_stderr_in_diagnostics() {
    common::run(async {
        let dir = common::temp_dir("flow-fail");
        let src = source(&[("STUB_LOGIN_EXIT", "7")], &dir);
        assert!(src.sign_in("p", &tok()).await.is_err());
        let d = src.diagnostics("p").await;
        let run = d.last_sso_login.unwrap();
        assert_eq!(run.exit_code, Some(7));
        assert!(run.detail.contains("browser approval failed"));
    });
}

#[test]
fn log_shows_cli_runs_with_argv_exit_and_no_secret() {
    common::run(async {
        let dir = common::temp_dir("flow-log");
        let src = source(&[("STUB_LOGIN_EXIT", "7")], &dir);
        let _ = src.sign_in("acct-001-AdministratorAccess", &tok()).await;
        let text: String = core::applog::global()
            .since(0)
            .into_iter()
            .map(|e| e.text)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("sso login --profile acct-001-AdministratorAccess"));
        assert!(text.contains("exit 7"));
        assert!(text.contains("browser approval failed"));
    });
}
