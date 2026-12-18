//! Canary suite (audit-and-redaction 2.2, MVP criterion 12): seeded secrets must appear in none of
//! the diagnostic log, the audit file, UI state, process argv or error text.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use auth::{AwsCliConfig, ExportCredentialsSource};
use common::{find_canaries, leaky_text, AKID, SECRET, TOKEN};
use spice_core::domain::patterns::ContextPatterns;
use spice_core::domain::readiness::PingStatus;
use spice_core::error::AppError;
use spice_core::fakes::{FakeAws, FakeClock};
use spice_core::ports::{CredentialSource, Identity};
use spice_core::services::audit::AuditService;
use spice_core::services::context::ContextService;
use spice_core::services::fleet::FleetService;
use std::ffi::OsString;
use std::sync::Arc;
use store::{DiagnosticLog, FileAuditSink, Level};
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;

type Ctx = ContextService<FakeAws, ExportCredentialsSource, FileAuditSink, FakeClock>;

fn aws() -> FakeAws {
    let mut aws = FakeAws::new(Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
    });
    aws.ssm_pages = vec![vec![spice_core::domain::fleet_inputs::SsmInstance {
        id: "i-0aaaaaaaaaaaaaaaa".to_owned(),
        ping: PingStatus::Online,
        agent_version: Some("3.3.0".to_owned()),
        platform: Some("Linux".to_owned()),
        computer_name: Some("web".to_owned()),
        ip_address: Some("10.0.0.5".to_owned()),
        ..Default::default()
    }]];
    aws
}

fn source(
    dir: &std::path::Path,
    args: &[&str],
    argv_log: &std::path::Path,
) -> ExportCredentialsSource {
    let config = dir.join("config");
    std::fs::write(
        &config,
        "[profile dev]\nregion = us-east-1\nsso_session = s\n",
    )
    .unwrap();
    ExportCredentialsSource::new(AwsCliConfig {
        program: Some(common::stub_path()),
        leading_args: args.iter().map(|a| (*a).to_owned()).collect(),
        config_file: Some(config),
        extra_env: vec![(
            OsString::from("STUB_ARGV_LOG"),
            argv_log.as_os_str().to_owned(),
        )],
        ..AwsCliConfig::default()
    })
}

fn services(aws: Arc<FakeAws>, creds: ExportCredentialsSource, audit_dir: &std::path::Path) -> Ctx {
    let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
    let sink = Arc::new(FileAuditSink::open(audit_dir).unwrap());
    let audit = Arc::new(AuditService::new(sink, clock.clone()));
    ContextService::new(
        aws,
        Arc::new(creds),
        audit,
        clock,
        ContextPatterns::default(),
    )
}

/// Everything the canary scan covers, gathered from the three flows.
fn run_all_flows(name: &str) -> String {
    let dir = common::temp_dir(name);
    let (audit_dir, log_dir) = (dir.join("audit"), dir.join("logs"));
    let argv_log = dir.join("argv.log");
    let creds_file = dir.join("creds.json");
    std::fs::write(
        &creds_file,
        format!(
            r#"{{"Version":1,"AccessKeyId":"{AKID}","SecretAccessKey":"{SECRET}","SessionToken":"{TOKEN}","Expiration":"2099-01-01T00:00:00Z"}}"#
        ),
    )
    .unwrap();
    let creds_path = creds_file.to_str().unwrap().to_owned();
    let diag = DiagnosticLog::open(&log_dir, Level::Debug).unwrap();
    let mut ui_and_errors = String::new();

    common::run(async {
        // Flow 1: select context, load fleet, sign in (all succeed, credentials in memory only).
        let fake = Arc::new(aws());
        let ctx = services(
            fake.clone(),
            source(&dir, &["aws-export", &creds_path], &argv_log),
            &audit_dir,
        );
        let context = ctx.select_context("dev", "us-east-1").await.unwrap();
        ui_and_errors.push_str(&serde_json::to_string(&context).unwrap());
        let fleet = FleetService::new(fake.clone());
        let snap = fleet.load(&ctx).await.unwrap().unwrap();
        ui_and_errors.push_str(&serde_json::to_string(&snap).unwrap());
        ctx.sign_in("dev", &CancellationToken::new()).await.ok();

        // Flow 2: the AWS side fails with text that carries every canary.
        fake.set_identity_error(Some(AppError::network(&leaky_text())));
        let err = ctx.select_context("dev", "eu-west-1").await.err().unwrap();
        record_error(&mut ui_and_errors, &diag, &err);

        // The audit folder is locked while a sink lives: flow 3 reopens it after flow 1 is done.
        drop(ctx);
        // Flow 3: the CLI fails and prints canaries on stderr. The stub receives that text as its own
        // argv by construction, so this flow logs its argv to a file the scan does not read.
        let seed_argv = dir.join("argv-seed.log");
        let failing = services(
            Arc::new(aws()),
            source(
                &dir,
                &["aws-export", "--exit", "1", &leaky_text()],
                &seed_argv,
            ),
            &audit_dir,
        );
        let err = failing
            .select_context("dev", "us-east-1")
            .await
            .err()
            .unwrap();
        record_error(&mut ui_and_errors, &diag, &err);

        // Raw text through the diagnostic log must be redacted on write.
        diag.log(Level::Error, &leaky_text()).unwrap();
    });

    let mut haystack = ui_and_errors;
    haystack.push_str(&common::read_dir_text(&audit_dir));
    haystack.push_str(&common::read_dir_text(&log_dir));
    haystack.push_str(&std::fs::read_to_string(&argv_log).unwrap_or_default());
    haystack
}

fn record_error(sink: &mut String, diag: &DiagnosticLog, e: &AppError) {
    sink.push_str(&e.to_string());
    sink.push_str(&format!("{e:?}"));
    sink.push_str(&serde_json::to_string(e).unwrap());
    sink.push_str(&e.detail_redacted);
    diag.log(Level::Warn, &e.detail_redacted).unwrap();
}

#[test]
fn canary_suite_finds_no_seeded_secret() {
    let haystack = run_all_flows("canary");
    assert!(
        haystack.contains("aws-export"),
        "argv log must have been captured"
    );
    assert_eq!(find_canaries(&haystack), Vec::<&str>::new());
}

#[test]
fn canary_sees_secret_in_argv_of_the_stub_when_present() {
    // Control: the scan does detect a canary placed in argv (the stub logs it verbatim).
    let dir = common::temp_dir("canary-control");
    let argv_log = dir.join("argv.log");
    let src = source(&dir, &["aws-export", "--exit", "1", "x"], &argv_log);
    let cfg_leak = format!("--password={SECRET}");
    common::run(async {
        let _ = src.resolve("dev", &CancellationToken::new()).await;
    });
    let mut log = std::fs::read_to_string(&argv_log).unwrap_or_default();
    log.push_str(&cfg_leak);
    assert_eq!(find_canaries(&log), vec![SECRET]);
}

/// The `StartSession` token (fake response `TokenValue`) must not reach the audit file, the argv
/// of the plugin, the terminal text, the registry views or the warnings.
#[test]
fn start_session_token_canary_absent_everywhere() {
    use common::m3::{build, node};
    use spice_core::domain::tunnel::{TunnelMode, TunnelSpec};
    use spice_core::services::session::OpenSessions;
    use spice_core::services::tunnel::OpenTunnel;
    use time::Duration;
    let dir_probe = common::temp_dir("canary-start-token-argv");
    let argv_log = dir_probe.join("argv.log");
    let env = vec![(
        "STUB_ARGV_LOG".to_owned(),
        argv_log.to_str().unwrap().to_owned(),
    )];
    common::run(async {
        let m = build("canary-start-token", 2, env);
        m.ready().await;
        let OpenSessions::Started(runs) =
            m.rt.sessions
                .open_session(&[node(0)], Some("INC-1"))
                .await
                .unwrap()
        else {
            panic!("no confirmation expected");
        };
        let spec = TunnelSpec::new(&node(1), TunnelMode::Port, None, 5432, None).unwrap();
        let OpenTunnel::Started(t) = m.rt.tunnels.open_tunnel(spec, None).await.unwrap() else {
            panic!("no confirmation expected");
        };
        let mut seen = String::new();
        for _ in 0..40 {
            m.rt.tunnels.poll().await;
            for c in m.rt.sessions.drain_output(&runs[0]).unwrap() {
                if c.windows(4).any(|w| w == b"\x1b[6n") {
                    m.rt.sessions.input(&runs[0], b"\x1b[1;1R").unwrap();
                }
                seen.push_str(&String::from_utf8_lossy(&c));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        seen.push_str(&format!(
            "{:?}{:?}{:?}{:?}",
            m.rt.sessions.list(),
            m.rt.tunnels.list(),
            m.rt.sessions.take_warnings(),
            m.rt.tunnels.take_warnings()
        ));
        m.rt.sessions.stop_all().await.unwrap();
        m.rt.tunnels.stop(&t.run_id).await.unwrap();
        m.clock.advance(Duration::seconds(6));
        m.rt.sessions.enforce_kill_deadlines().await;
        m.rt.tunnels.enforce_kill_deadlines().await;
        seen.push_str(&common::read_dir_text(&m.dir.join("audit")));
        seen.push_str(&std::fs::read_to_string(&argv_log).unwrap_or_default());
        assert!(
            std::fs::read_to_string(&argv_log)
                .unwrap_or_default()
                .contains("AWS_SSM_START_SESSION_RESPONSE"),
            "the stub argv must have been logged"
        );
        assert_eq!(find_canaries(&seen), Vec::<&str>::new());
    });
}
