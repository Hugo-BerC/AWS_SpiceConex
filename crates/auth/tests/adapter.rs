//! Adapter tests against the stub `aws` (tests/contract/stub-plugin). No real AWS, no `~/.aws`.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

use auth::{AwsCliConfig, ExportCredentialsSource};
use core::error::ErrorKind;
use core::ports::{ConfigFileState, CredentialSource, ProfileKind, SkipReason};
use std::ffi::OsString;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

fn stub_config(args: &[&str]) -> AwsCliConfig {
    AwsCliConfig {
        program: Some(common::stub_path()),
        leading_args: args.iter().map(|a| (*a).to_owned()).collect(),
        ..AwsCliConfig::default()
    }
}

fn source(args: &[&str]) -> ExportCredentialsSource {
    ExportCredentialsSource::new(stub_config(args))
}

fn token() -> CancellationToken {
    CancellationToken::new()
}

#[test]
fn export_parses_credentials() {
    common::run(async {
        let dir = common::temp_dir("export-ok");
        let file = dir.join("creds.json");
        std::fs::write(
        &file,
        r#"{"Version":1,"AccessKeyId":"ASIAEXAMPLE0000TEST","SecretAccessKey":"s3cret","SessionToken":"tok","Expiration":"2099-01-01T00:00:00Z"}"#,
    )
    .unwrap();
        let src = source(&["aws-export", file.to_str().unwrap()]);
        let c = src.resolve("p", &token()).await.unwrap();
        assert_eq!(c.access_key_id.expose(), "ASIAEXAMPLE0000TEST");
        assert_eq!(c.secret_access_key.expose(), "s3cret");
        assert_eq!(
            c.session_token.as_ref().map(|s| s.expose().as_str()),
            Some("tok")
        );
        assert_eq!(
            c.expiration.map(|e| e.unix_timestamp()),
            Some(4_070_908_800)
        );
    });
}

#[test]
fn expired_sso_maps_to_sign_in_required() {
    common::run(async {
        let src = source(&[
            "aws-export",
            "--exit",
            "255",
            "Error loading SSO Token: Token has expired",
        ]);
        let e = src.resolve("p", &token()).await.err().unwrap();
        assert_eq!(e.kind, ErrorKind::SignInRequired);
    });
}

#[test]
fn exit_255_without_sso_mark_is_credential_error() {
    common::run(async {
        let src = source(&["aws-export", "--exit", "255", "something else"]);
        let e = src.resolve("p", &token()).await.err().unwrap();
        assert_eq!(e.kind, ErrorKind::CredentialError);
    });
}

#[test]
fn invalid_json_is_credential_error_without_leaking_output() {
    common::run(async {
        let dir = common::temp_dir("export-bad");
        let file = dir.join("bad.json");
        std::fs::write(&file, "not json AKIAABCDEFGHIJKLMNOP").unwrap();
        let src = source(&["aws-export", file.to_str().unwrap()]);
        let e = src.resolve("p", &token()).await.err().unwrap();
        assert_eq!(e.kind, ErrorKind::CredentialError);
        assert!(!format!("{e:?}").contains("AKIAABCDEFGHIJKLMNOP"));
    });
}

#[test]
fn failure_stderr_is_redacted() {
    common::run(async {
        let src = source(&["aws-export", "--exit", "1", "boom AKIAABCDEFGHIJKLMNOP"]);
        let e = src.resolve("p", &token()).await.err().unwrap();
        assert!(!e.detail_redacted.contains("AKIAABCDEFGHIJKLMNOP"));
    });
}

#[test]
fn export_timeout_30s() {
    common::run(async {
        // The production default is 30 s; the test shortens it through the config.
        assert_eq!(
            AwsCliConfig::default().export_timeout,
            Duration::from_secs(30)
        );
        let mut cfg = stub_config(&["aws-export", "--sleep"]);
        cfg.export_timeout = Duration::from_millis(300);
        let started = Instant::now();
        let e = ExportCredentialsSource::new(cfg)
            .resolve("p", &token())
            .await
            .err()
            .unwrap();
        assert_eq!(e.kind, ErrorKind::CredentialError);
        assert!(started.elapsed() < Duration::from_secs(5));
    });
}

#[test]
fn export_cancel_returns_cancelled() {
    common::run(async {
        let src = source(&["aws-export", "--sleep"]);
        let cancel = token();
        let c2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            c2.cancel();
        });
        let e = src.resolve("p", &cancel).await.err().unwrap();
        assert_eq!(e.kind, ErrorKind::Cancelled);
    });
}

#[test]
fn child_environment_is_cleaned() {
    common::run(async {
        // CARGO_MANIFEST_DIR is set by cargo for this test process and is not on the allow-list.
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        let src = source(&["aws-export", "--env-probe", "CARGO_MANIFEST_DIR"]);
        let e = src.resolve("p", &token()).await.err().unwrap();
        assert!(e.detail_redacted.contains("ENV CARGO_MANIFEST_DIR absent"));
    });
}

#[test]
fn missing_cli_is_credential_error() {
    common::run(async {
        let cfg = AwsCliConfig {
            program: Some(std::env::temp_dir().join("spiceconex-no-such-aws-binary")),
            ..AwsCliConfig::default()
        };
        let e = ExportCredentialsSource::new(cfg)
            .resolve("p", &token())
            .await
            .err()
            .unwrap();
        assert_eq!(e.kind, ErrorKind::CredentialError);
    });
}

#[test]
fn mfa_profile_unsupported() {
    common::run(async {
        let dir = common::temp_dir("mfa");
        let config = dir.join("config");
        std::fs::write(
        &config,
        "[profile mfa]\nrole_arn = arn:aws:iam::123456789012:role/Dev\nmfa_serial = arn:aws:iam::123456789012:mfa/me\n",
    )
    .unwrap();
        let mut cfg = stub_config(&["aws-export", "--exit", "1", "must not run"]);
        cfg.config_file = Some(config);
        let src = ExportCredentialsSource::new(cfg);
        let e = src.resolve("mfa", &token()).await.err().unwrap();
        assert_eq!(e.kind, ErrorKind::Unsupported);
        let profiles = src.list_profiles().await.unwrap();
        assert_eq!(profiles[0].kind, ProfileKind::MfaUnsupported);
    });
}

#[test]
fn sign_in_succeeds_and_fails_by_exit_code() {
    common::run(async {
        assert!(source(&["aws-login", "--exit", "0"])
            .sign_in("p", &token())
            .await
            .is_ok());
        let e = source(&["aws-login", "--exit", "3"])
            .sign_in("p", &token())
            .await
            .err()
            .unwrap();
        assert_eq!(e.kind, ErrorKind::CredentialError);
    });
}

#[test]
fn sign_in_cancel_kills_child() {
    common::run(async {
        let src = source(&["aws-login", "--sleep"]);
        let cancel = token();
        let c2 = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            c2.cancel();
        });
        let started = Instant::now();
        let e = src.sign_in("p", &cancel).await.err().unwrap();
        assert_eq!(e.kind, ErrorKind::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(2));
    });
}

/// Runs the real AWS CLI when present, against a temporary config with a fake `credential_process`.
#[test]
fn real_cli_with_fake_credential_process() {
    common::run(async {
        let Some(aws) = std::env::var_os("PATH").and_then(|p| auth::find_in_path(&p)) else {
            return; // CLI not installed here: skipped.
        };
        let dir = common::temp_dir("real-cli");
        let stub = common::stub_path();
        let config = dir.join("config");
        std::fs::write(
            &config,
            format!(
                "[profile proc]\nregion = us-east-1\ncredential_process = \"{}\" cred\n",
                stub.display()
            ),
        )
        .unwrap();
        let creds_file = dir.join("credentials");
        std::fs::write(&creds_file, "").unwrap();
        let cfg = AwsCliConfig {
            program: Some(aws),
            config_file: Some(config),
            extra_env: vec![
                (
                    OsString::from("AWS_SHARED_CREDENTIALS_FILE"),
                    creds_file.into_os_string(),
                ),
                (
                    OsString::from("AWS_EC2_METADATA_DISABLED"),
                    OsString::from("true"),
                ),
            ],
            export_timeout: Duration::from_secs(120), // cold CLI start on CI runners can exceed 30 s
            ..AwsCliConfig::default()
        };
        let c = ExportCredentialsSource::new(cfg)
            .resolve("proc", &token())
            .await
            .unwrap();
        assert_eq!(c.access_key_id.expose(), "ASIASTUBSTUBSTUB0000");
    });
}

fn report_for(config_text: Option<&[u8]>, name: &str) -> core::ports::ProfileReport {
    // A macOS-style layout under a temporary directory: <tmp>/Users/test/.aws/config
    let dir = common::temp_dir(name)
        .join("Users")
        .join("test")
        .join(".aws");
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config");
    if let Some(bytes) = config_text {
        std::fs::write(&config, bytes).unwrap();
    }
    let mut cfg = stub_config(&[]);
    cfg.config_file = Some(config);
    common::run(async {
        ExportCredentialsSource::new(cfg)
            .profile_report()
            .await
            .unwrap()
    })
}

const SSO_CONFIG: &str = "[default]\nregion = us-east-1\n\n[profile dev]\nsso_session = corp\nsso_account_id = 123456789012\nsso_role_name = Dev\n\n[sso-session corp]\nsso_start_url = https://example.invalid/start\nsso_region = us-east-1\n";

#[test]
fn report_for_a_sso_session_config_in_a_mac_layout() {
    for text in [
        SSO_CONFIG.to_owned(),
        SSO_CONFIG.replace('\n', "\r\n"),
        format!("\u{feff}{SSO_CONFIG}"),
    ] {
        let r = report_for(Some(text.as_bytes()), "report-sso");
        assert_eq!(r.state, ConfigFileState::Read);
        assert!(r.path.as_deref().unwrap().ends_with("config"));
        let got: Vec<_> = r
            .profiles
            .iter()
            .map(|p| (p.name.as_str(), p.kind))
            .collect();
        assert_eq!(
            got,
            [("default", ProfileKind::Static), ("dev", ProfileKind::Sso)]
        );
        assert_eq!(r.skipped.len(), 1);
        assert_eq!(r.skipped[0].reason, SkipReason::SsoSession);
    }
}

#[test]
fn report_for_missing_and_unreadable_files_names_the_path() {
    let r = report_for(None, "report-missing");
    assert_eq!(r.state, ConfigFileState::NotFound);
    assert!(r.profiles.is_empty());
    assert!(r.path.is_some());
    // A directory where the file should be: exists, cannot be read as a file.
    let dir = common::temp_dir("report-dir");
    std::fs::create_dir_all(dir.join("config")).unwrap();
    let mut cfg = stub_config(&[]);
    cfg.config_file = Some(dir.join("config"));
    let r = common::run(async {
        ExportCredentialsSource::new(cfg)
            .profile_report()
            .await
            .unwrap()
    });
    assert_eq!(r.state, ConfigFileState::Unreadable);
}

#[test]
fn report_never_carries_secret_values_from_the_file() {
    let text = "[profile a]\naws_access_key_id = AKIACANARY0000000001\naws_secret_access_key = canary-secret-access-key-0001\n[weird AKIACANARY0000000001]\n";
    let r = report_for(Some(text.as_bytes()), "report-canary");
    assert_eq!(r.profiles.len(), 1);
    let dump = format!("{:?}", r.profiles);
    assert!(!dump.contains("canary-secret") && !dump.contains("AKIACANARY0000000001"));
}
