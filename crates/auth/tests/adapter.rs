//! Adapter tests against the stub `aws` (tests/contract/stub-plugin). No real AWS, no `~/.aws`.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;

use auth::{AwsCliConfig, ExportCredentialsSource};
use core::error::ErrorKind;
use core::ports::{CredentialSource, ProfileKind};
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
        let listing = dir.join("list.txt");
        std::fs::write(&listing, "mfa\nmfa|mfa_serial\n").unwrap();
        // Credentials fail (stub exits 1 for every mode but the listing), then `get mfa_serial` finds a value.
        let src = source(&["aws-list", listing.to_str().unwrap()]);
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

fn listing_source(lines: &str, name: &str) -> ExportCredentialsSource {
    let dir = common::temp_dir(name);
    let listing = dir.join("list.txt");
    std::fs::write(&listing, lines).unwrap();
    source(&["aws-list", listing.to_str().unwrap()])
}

/// Synthetic Identity Center layout as the CLI would list it: `default` and many
/// `<prefix>-<12 digits>-<PermissionSet>` profiles. `sso-session` blocks never appear in the listing.
fn synthetic_listing() -> String {
    let mut out = String::new();
    for set in [
        "PowerUserAccess",
        "AWSReadOnlyAccess",
        "AWSAdministratorAccess",
    ] {
        for n in [3, 1, 2] {
            let name = format!("spiceconex-12345678{n:04}-{set}");
            out.push_str(&format!("{name}\n{name}|sso_session\n"));
        }
    }
    out.push_str("default\nzeta\nAlpha\nrole-one\nrole-one|role_arn\n");
    out
}

#[test]
fn profile_list_is_the_cli_names_sorted_case_insensitively_with_default_first() {
    common::run(async {
        let list = listing_source(&synthetic_listing(), "cli-list")
            .list_profiles()
            .await
            .unwrap();
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        let mut expected: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        expected.sort_by_key(|n| (n != "default", n.to_lowercase()));
        assert_eq!(names, expected);
        assert_eq!(names.len(), 13);
        assert_eq!(names[0], "default");
        assert_eq!(names[1], "Alpha");
        assert_eq!(names[2], "role-one");
        assert_eq!(names[3], "spiceconex-123456780001-AWSAdministratorAccess");
        assert!(names.iter().all(|n| !n.contains("REDACTED")));
        let kind = |n: &str| list.iter().find(|p| p.name == n).unwrap().kind;
        assert_eq!(
            kind("spiceconex-123456780002-PowerUserAccess"),
            ProfileKind::Sso
        );
        assert_eq!(kind("role-one"), ProfileKind::Role);
        assert_eq!(kind("zeta"), ProfileKind::Static);
    });
}

#[test]
fn profile_list_does_not_read_the_config_file() {
    common::run(async {
        let dir = common::temp_dir("no-file");
        let config = dir.join("config");
        std::fs::write(&config, "[profile from-file]\nregion = x\n").unwrap();
        let listing = dir.join("list.txt");
        std::fs::write(&listing, "from-cli\n").unwrap();
        let mut cfg = stub_config(&["aws-list", listing.to_str().unwrap()]);
        cfg.config_file = Some(config);
        let list = ExportCredentialsSource::new(cfg)
            .list_profiles()
            .await
            .unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "from-cli");
    });
}

#[test]
fn failing_list_profiles_is_an_error_with_redacted_stderr_not_default() {
    common::run(async {
        let dir = common::temp_dir("list-fails");
        let listing = dir.join("list.txt");
        std::fs::write(&listing, "default\nother\n").unwrap();
        let mut cfg = stub_config(&["aws-list", listing.to_str().unwrap()]);
        cfg.extra_env.push((
            OsString::from("STUB_LIST_FAIL"),
            OsString::from("boom AKIAABCDEFGHIJKLMNOP"),
        ));
        let e = ExportCredentialsSource::new(cfg)
            .profile_report()
            .await
            .err()
            .unwrap();
        assert_eq!(e.kind, ErrorKind::CredentialError);
        assert!(e.detail_redacted.contains("boom"));
        assert!(!e.detail_redacted.contains("AKIAABCDEFGHIJKLMNOP"));
    });
}
#[test]
fn only_default_with_no_config_file_reports_where_the_cli_looked() {
    common::run(async {
        let dir = common::temp_dir("only-default");
        let listing = dir.join("list.txt");
        std::fs::write(&listing, "default\n").unwrap();
        let mut cfg = stub_config(&["aws-list", listing.to_str().unwrap()]);
        cfg.config_file = Some(dir.join("missing-config"));
        let r = ExportCredentialsSource::new(cfg)
            .profile_report()
            .await
            .unwrap();
        assert_eq!(r.profiles.len(), 1);
        assert_eq!(r.state, core::ports::ConfigFileState::NotFound);
        assert!(r.path.unwrap().ends_with("missing-config"));
    });
}
#[test]
fn profile_list_without_the_cli_is_an_error_not_a_file_fallback() {
    common::run(async {
        let cfg = AwsCliConfig {
            program: Some(std::path::PathBuf::from("/nonexistent/aws")),
            ..AwsCliConfig::default()
        };
        let e = ExportCredentialsSource::new(cfg)
            .list_profiles()
            .await
            .err()
            .unwrap();
        assert_eq!(e.kind, ErrorKind::CredentialError);
    });
}

/// Each `--profile` value the stub saw, in order (argv joined by spaces; names have no spaces).
fn profiles_in_log(log: &std::path::Path) -> Vec<String> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let mut out = Vec::new();
    for line in text.lines() {
        let t: Vec<&str> = line.split(' ').collect();
        for w in t.windows(2) {
            if w[0] == "--profile" {
                out.push(w[1].to_owned());
            }
        }
    }
    out
}

#[test]
fn argv_profile_is_exactly_the_selected_list_profiles_entry() {
    common::run(async {
        let dir = common::temp_dir("argv-profile");
        let long = "spiceconex-123456789012-AWSAdministratorAccess-eu-west-1-x";
        assert!(long.len() > 40);
        let listing = dir.join("list.txt");
        std::fs::write(
            &listing,
            format!("default\nteam-a-2\n{long}\n{long}|sso_session\nZ9_profile.v2\n"),
        )
        .unwrap();
        let log = dir.join("argv.log");
        let _ = std::fs::remove_file(&log);
        let mut cfg = stub_config(&["aws-list", listing.to_str().unwrap()]);
        cfg.extra_env = vec![(
            OsString::from("STUB_ARGV_LOG"),
            log.clone().into_os_string(),
        )];
        let src = ExportCredentialsSource::new(cfg);
        let list = src.list_profiles().await.unwrap();
        let names: Vec<String> = list.iter().map(|p| p.name.clone()).collect();
        assert!(names.contains(&long.to_owned()));
        for name in &names {
            std::fs::write(&log, "").unwrap();
            // The stub has no export-credentials or sso login for aws-list: both fail, after
            // the CLI was started with the profile.
            let _ = src.resolve(name, &token()).await;
            let _ = src.sign_in(name, &token()).await;
            let seen = profiles_in_log(&log);
            assert!(!seen.is_empty());
            assert!(seen.iter().all(|p| p == name), "{name}: {seen:?}");
            let text = std::fs::read_to_string(&log).unwrap();
            assert!(text.contains(&format!(
                "export-credentials --profile {name} --format process"
            )));
            assert!(text.contains(&format!("sso login --profile {name}")));
        }
    });
}

#[test]
fn missing_sso_token_with_exit_253_asks_to_sign_in_and_shows_full_names() {
    common::run(async {
        let dir = common::temp_dir("sso-253");
        let profile = "spiceconex-123456789012-AWSAdministratorAccess";
        let session = "my-company-identity-center-session-0123456789";
        let config = dir.join("config");
        std::fs::write(
            &config,
            format!("[profile {profile}]\nsso_session = {session}\n[sso-session {session}]\nsso_region = eu-west-1\n"),
        )
        .unwrap();
        let stderr = format!(
            "\nUnable to retrieve credentials: Error loading SSO Token: Token for {session} does not exist AKIAABCDEFGHIJKLMNOP"
        );
        for (code, marked) in [("253", true), ("255", true), ("253", false)] {
            let text = if marked {
                stderr.clone()
            } else {
                "Unable to retrieve credentials: no credentials found".to_owned()
            };
            let mut cfg = stub_config(&["aws-export", "--exit", code, &text]);
            cfg.config_file = Some(config.clone());
            let e = ExportCredentialsSource::new(cfg)
                .resolve(profile, &token())
                .await
                .err()
                .unwrap();
            if marked {
                assert_eq!(e.kind, ErrorKind::SignInRequired, "exit {code}");
                assert!(
                    e.detail_redacted
                        .contains(&format!("Token for {session} does not exist")),
                    "{}",
                    e.detail_redacted
                );
                assert!(!e.detail_redacted.contains("AKIAABCDEFGHIJKLMNOP"));
                assert!(!e.detail_redacted.contains('*'));
            } else {
                assert_eq!(e.kind, ErrorKind::CredentialError);
            }
        }
    });
}

#[test]
fn expired_token_wording_of_newer_cli_asks_to_sign_in() {
    common::run(async {
        for text in [
            "Unable to retrieve credentials: Error when retrieving token from sso: Token has expired and refresh failed",
            "The SSO session associated with this profile has expired or is otherwise invalid. To refresh this SSO session run aws sso login with the corresponding profile.",
        ] {
            let e = source(&["aws-export", "--exit", "253", text])
                .resolve("p", &token())
                .await
                .err()
                .unwrap();
            assert_eq!(e.kind, ErrorKind::SignInRequired, "{text}");
        }
    });
}

#[test]
fn missing_sso_session_section_says_so_with_full_names_for_resolve_and_sign_in() {
    common::run(async {
        let dir = common::temp_dir("missing-session");
        let profile = "w-sdlc-pre-cc-ibcom-platform";
        let session = "spiceconex-29f3b1fd56aa";
        let config = dir.join("config");
        // The profile names an sso-session whose section is missing, as the legacy tool left it.
        std::fs::write(
            &config,
            format!(
                "[profile {profile}]\nsso_session = {session}\nsso_account_id = 123456789012\n"
            ),
        )
        .unwrap();
        let stderr = format!(
            "\naws: [ERROR]: An error occurred (Configuration): Unable to retrieve credentials: The specified sso-session does not exist: \"{session}\""
        );
        let mut cfg = stub_config(&["aws-export", "--exit", "253", &stderr]);
        cfg.config_file = Some(config.clone());
        let src = ExportCredentialsSource::new(cfg);
        let resolve = src.resolve(profile, &token()).await.err().unwrap();
        // The message names the file the CLI read, so a different file than the terminal's shows.
        assert!(
            resolve
                .user_message
                .contains(&format!("the AWS CLI read {}", config.display())),
            "{}",
            resolve.user_message
        );
        let sign_in = src.sign_in(profile, &token()).await.err().unwrap();
        for e in [resolve, sign_in] {
            assert_eq!(e.kind, ErrorKind::CredentialError);
            assert!(
                e.user_message.contains(&format!(
                    "Profile \"{profile}\" uses sso-session \"{session}\", which is not defined in your AWS config file"
                )),
                "{}",
                e.user_message
            );
            assert!(e.user_message.contains("aws configure sso"));
            assert!(e
                .user_message
                .contains("does not change the AWS config file"));
            assert!(e.detail_redacted.contains(session));
        }
    });
}
