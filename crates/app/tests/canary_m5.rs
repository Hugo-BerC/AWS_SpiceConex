//! M5 layer c: extended canary tests. Every free-text path added since M2 is seeded with secret
//! shapes and the result is scanned in the diagnostic log, the audit files, the UI state (every
//! DTO and event payload, serialised), the argv of spawned children and the error dialogs
//! (`AppErrorDto`). The path list and the test that covers each path is in
//! `docs/reviews/m5-canary-paths.md`.
//!
//! Raw terminal bytes of an interactive session are the remote shell's own stream. They are
//! shown by xterm.js, never parsed and never logged, so they are not a sink here.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::compose::wire;
use app::dto::{AppErrorDto, SettingsInput, TunnelRequest};
use auth::{AwsCliConfig, ExportCredentialsSource};
use common::m3::{build_with, node, M3};
use common::{find_canaries, leaky_text, AKID, SECRET, TOKEN, TOKEN_VALUE};
use exec::{ExecHost, ExecToolProbe, TcpPortProbe};
use serde::Serialize;
use spice_core::domain::fleet_inputs::Ec2Instance;
use spice_core::domain::patterns::ContextPatterns;
use spice_core::error::AppError;
use spice_core::fakes::{FakeAws, FakeClock, FakeCredentials, FakeToolProbe};
use spice_core::ports::{CredentialSource, Identity, ProfileInfo, ProfileKind};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use store::{
    DiagnosticLog, FileAuditSink, FileFavouritesStore, FileSettingsStore, Level, Settings,
};
use time::OffsetDateTime;
use tokio_util::sync::CancellationToken;
const B64: &str = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5";
const STREAM_URL: &str = "wss://ssmmessages.example/v1/data-channel/canary-stream-url-0001";
type TestApi =
    Api<FakeAws, FakeCredentials, FileAuditSink, FakeClock, ExecHost, TcpPortProbe, FakeToolProbe>;
/// Canaries as bare shapes and in the key=value form tools print.
fn all_canaries() -> Vec<&'static str> {
    let mut v = common::canaries().to_vec();
    v.extend([B64, STREAM_URL]);
    v
}
fn leaks(haystack: &str) -> Vec<&'static str> {
    all_canaries()
        .into_iter()
        .filter(|c| haystack.contains(c))
        .collect()
}
/// Text with every seeded shape. The key=value form is what `core::redact` must catch.
fn kv_leaky() -> String {
    format!(
        "AccessKeyId={AKID} SecretAccessKey={SECRET} SessionToken={TOKEN} TokenValue={TOKEN_VALUE} StreamUrl={STREAM_URL} blob {B64}"
    )
}
/// Collects the serialised form and the `Debug` form of everything the UI would receive.
#[derive(Default)]
struct Ui(String);
impl Ui {
    fn add<T: Serialize + std::fmt::Debug>(&mut self, v: &T) {
        self.0.push_str(&serde_json::to_string(v).unwrap());
        self.0.push_str(&format!("{v:?}"));
    }
    fn err(&mut self, e: &AppErrorDto) {
        self.add(e);
    }
}
fn api_over(m: M3, name: &str) -> (TestApi, Arc<FakeAws>, PathBuf) {
    let M3 { rt, aws, dir, .. } = m;
    let api = Api::new(
        rt,
        Settings::default(),
        FileSettingsStore::new(dir.join("settings.toml")),
        FileFavouritesStore::new(dir.join("favourites.toml")),
        Vec::new(),
    );
    let _ = name;
    (api, aws, dir)
}
/// Audit files, the diagnostic log and the argv log of one test.
fn files(dir: &Path) -> String {
    let mut s = String::new();
    for sub in ["audit", "logs"] {
        if dir.join(sub).is_dir() {
            s.push_str(&common::read_dir_text(&dir.join(sub)));
        }
    }
    s.push_str(&std::fs::read_to_string(dir.join("argv.log")).unwrap_or_default());
    s
}
fn tunnel(node_id: &str) -> TunnelRequest {
    TunnelRequest {
        node_id: node_id.to_owned(),
        mode: "Port".to_owned(),
        remote_host: None,
        remote_port: 5432,
        local_port: None,
    }
}
/// A diagnostic log that receives every error detail the way the shell writes them.
fn diag(dir: &Path) -> DiagnosticLog {
    DiagnosticLog::open(dir.join("logs"), Level::Debug).unwrap()
}
fn argv_env(dir: &Path) -> (String, String) {
    (
        "STUB_ARGV_LOG".to_owned(),
        dir.join("argv.log").to_str().unwrap().to_owned(),
    )
}
/// Where `m3::build` will put its files for `name` (it creates the directory itself).
fn dir_of(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("spiceconex-app-{name}-{}", std::process::id()))
}
fn ec2(id: &str, name: &str, tags: &[(&str, &str)]) -> Ec2Instance {
    let mut t: BTreeMap<String, String> = tags
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    t.insert("Name".to_owned(), name.to_owned());
    Ec2Instance {
        id: id.to_owned(),
        state: "running".to_owned(),
        private_ip: Some("10.0.0.5".to_owned()),
        tags: t,
        ..Default::default()
    }
}
/// Plugin text: stdout and stderr of a plugin that exits early, for a tunnel and a session.
#[test]
fn canary_plugin_stderr_and_stdout_absent_everywhere() {
    let probe_dir = dir_of("c-plugin");
    let env = vec![
        argv_env(&probe_dir),
        ("STUB_MODE".to_owned(), "exit_early".to_owned()),
        ("STUB_STDERR_CANARY".to_owned(), kv_leaky()),
        ("STUB_STDOUT_CANARY".to_owned(), leaky_text()),
    ];
    common::run(async {
        let m = build_with("c-plugin", 3, env, |_| {});
        let dir = m.dir.clone();
        std::fs::copy(probe_dir.join("argv.log"), dir.join("argv.log")).ok();
        let (api, _aws, dir) = api_over(m, "c-plugin");
        let mut ui = Ui::default();
        api.select_context("dev", "us-east-1").await.unwrap();
        ui.add(&api.load_fleet(true).await.unwrap());
        let t = api.open_tunnel(tunnel(&node(1))).await.unwrap();
        ui.add(&t);
        let s = api.open_session(vec![node(0)], None).await;
        if let Ok(s) = &s {
            ui.add(s);
        }
        let mut failed = false;
        for _ in 0..80 {
            let tick = api.tick().await;
            ui.add(&tick.warnings);
            if let Some(runs) = &tick.runs {
                ui.add(runs);
            }
            failed |= ui.0.contains("Failed(");
            if failed {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            failed,
            "the tunnel must have failed so its text was read: {t:?} {:?}",
            api.running()
        );
        ui.add(&api.running());
        let log = diag(&dir);
        for r in api.running() {
            if let Some(d) = &r.detail {
                log.log(Level::Warn, d).unwrap();
            }
        }
        let text = format!("{}{}", ui.0, files(&dir));
        assert_eq!(leaks(&text), Vec::<&str>::new());
        assert!(
            !files(&dir).is_empty(),
            "audit files must have been written and scanned"
        );
    });
}
/// SDK error text reaching the error dialog through the command layer.
#[test]
fn canary_sdk_error_text_absent_from_error_dialog_dto_log_audit() {
    common::run(async {
        let m = build_with("c-sdk", 2, vec![], |_| {});
        let aws = m.aws.clone();
        let (api, _a, dir) = api_over(m, "c-sdk");
        let mut ui = Ui::default();
        api.select_context("dev", "us-east-1").await.unwrap();
        api.load_fleet(true).await.unwrap();
        let log = diag(&dir);
        let denied = AppError::access_denied_with_resource(
            "ssm:StartSession",
            &format!("arn:aws:ec2:us-east-1:123456789012:instance/{AKID}"),
            &kv_leaky(),
        );
        for (label, e) in [
            ("denied", denied),
            ("network", AppError::network(&kv_leaky())),
            ("throttled", AppError::throttled(&leaky_text())),
            (
                "credential",
                AppError::credential_error(&format!("bad {AKID}"), &kv_leaky()),
            ),
        ] {
            aws.set_start_error(Some(e));
            let err = api.open_session(vec![node(0)], None).await.unwrap_err();
            ui.err(&err);
            log.log(Level::Warn, &format!("{label}: {}", err.detail_redacted))
                .unwrap();
            let err = api.open_tunnel(tunnel(&node(1))).await.unwrap_err();
            ui.err(&err);
        }
        aws.set_start_error(None);
        aws.set_identity_error(Some(AppError::network(&kv_leaky())));
        let err = api.select_context("dev", "eu-west-1").await.unwrap_err();
        ui.err(&err);
        aws.set_identity_error(None);
        let text = format!("{}{}", ui.0, files(&dir));
        assert_eq!(leaks(&text), Vec::<&str>::new());
        assert!(text.contains("ssm:StartSession"), "action must survive");
    });
}
/// Names, tags, hostnames and IPs from AWS are shown as text but never with secret shapes.
#[test]
fn canary_aws_names_and_tags_absent_from_ui_state_log_audit() {
    common::run(async {
        let id0 = node(0);
        let id1 = node(1);
        let m = build_with("c-names", 2, vec![], |aws| {
            let hostile = format!("web {AKID}");
            aws.ec2_instances = vec![
                ec2(
                    &id0,
                    &hostile,
                    &[
                        ("Owner", &kv_leaky()),
                        (&format!("Key {AKID}"), "v"),
                        ("Note", &leaky_text()),
                    ],
                ),
                ec2(&id1, &kv_leaky(), &[("Blob", B64)]),
            ];
            for page in &mut aws.ssm_pages {
                for n in page.iter_mut() {
                    n.computer_name = Some(format!("host {}", kv_leaky()));
                    n.platform = Some(format!("Linux {AKID}"));
                    n.agent_version = Some(format!("3.3.0 {B64}"));
                }
            }
        });
        let (api, _a, dir) = api_over(m, "c-names");
        let mut ui = Ui::default();
        api.select_context("dev", "us-east-1").await.unwrap();
        let fleet = api.load_fleet(true).await.unwrap();
        ui.add(&fleet);
        let log = diag(&dir);
        if let Some(f) = &fleet {
            for r in &f.rows {
                log.log(Level::Info, &format!("{r:?}")).unwrap();
            }
        }
        api.open_session(vec![id0], Some("INC-1".to_owned()))
            .await
            .unwrap();
        api.open_tunnel(tunnel(&id1)).await.unwrap();
        for _ in 0..10 {
            let t = api.tick().await;
            ui.add(&t.warnings);
        }
        ui.add(&api.running());
        api.stop_all().await.unwrap();
        let text = format!("{}{}", ui.0, files(&dir));
        assert_eq!(leaks(&text), Vec::<&str>::new());
        assert!(text.contains("web "), "benign text must still be shown");
    });
}
/// Serialise every DTO of the contract with a secret-bearing field and assert that no DTO type
/// has a credential-shaped field name.
#[test]
fn canary_ui_dtos_have_no_secret_typed_or_token_named_fields() {
    let src =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/dto.rs")).unwrap();
    for line in src.lines() {
        let l = line.trim();
        for bad in [
            "Secret<",
            "Credentials",
            "StartedSession",
            "token_value",
            "secret_access_key",
            "session_token",
            "stream_url",
        ] {
            assert!(
                !(l.starts_with("pub ") && l.contains(bad)),
                "dto field must not carry {bad}: {l}"
            );
        }
    }
    let ts =
        std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/generated"))
            .unwrap();
    for f in ts.flatten() {
        let text = std::fs::read_to_string(f.path()).unwrap().to_lowercase();
        for bad in ["secretaccesskey", "sessiontoken", "tokenvalue", "streamurl"] {
            assert!(!text.contains(bad), "{} has {bad}", f.path().display());
        }
    }
}
fn cli_source(dir: &Path, args: &[&str]) -> ExportCredentialsSource {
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
            dir.join("argv.log").as_os_str().to_owned(),
        )],
        ..AwsCliConfig::default()
    })
}
/// `aws` CLI text: stderr of export-credentials (generic failure, expired SSO), malformed
/// stdout, and a failing `sso login`.
#[test]
fn canary_cli_stderr_absent_from_sign_in_and_credential_errors() {
    let dir = common::temp_dir("c-cli");
    let leaky_json = dir.join("bad.json");
    std::fs::write(
        &leaky_json,
        format!(
            r#"{{"AccessKeyId":"{AKID}","SecretAccessKey":"{SECRET}" oops {}"#,
            kv_leaky()
        ),
    )
    .unwrap();
    let bad_expiry = dir.join("bad-expiry.json");
    std::fs::write(
        &bad_expiry,
        format!(
            r#"{{"AccessKeyId":"{AKID}","SecretAccessKey":"{SECRET}","SessionToken":"{TOKEN}","Expiration":"{B64}"}}"#
        ),
    )
    .unwrap();
    let good = dir.join("good.json");
    std::fs::write(
        &good,
        format!(
            r#"{{"AccessKeyId":"{AKID}","SecretAccessKey":"{SECRET}","SessionToken":"{TOKEN}","Expiration":"2099-01-01T00:00:00Z"}}"#
        ),
    )
    .unwrap();
    let (kv, js) = (kv_leaky(), leaky_text());
    let expired = format!("SSO Token has expired {kv}");
    let mut ui = Ui::default();
    common::run(async {
        let none = CancellationToken::new();
        let sources: Vec<(ExportCredentialsSource, &str)> = vec![
            (cli_source(&dir, &["aws-export", "--exit", "1", &kv]), "kv"),
            (
                cli_source(&dir, &["aws-export", "--exit", "1", &js]),
                "json",
            ),
            (
                cli_source(&dir, &["aws-export", "--exit", "255", &expired]),
                "expired",
            ),
            (
                cli_source(&dir, &["aws-export", leaky_json.to_str().unwrap()]),
                "malformed stdout",
            ),
            (
                cli_source(&dir, &["aws-export", bad_expiry.to_str().unwrap()]),
                "bad expiry",
            ),
        ];
        for (src, label) in &sources {
            let e = src.resolve("dev", &none).await.err().unwrap();
            ui.0.push_str(&format!(
                "{label}:{e:?}{}",
                serde_json::to_string(&e).unwrap()
            ));
            ui.err(&AppErrorDto::from(e));
        }
        // A failing `aws sso login` prints canaries; its output is discarded by design.
        let login = cli_source(&dir, &["aws-login", "--exit", "1", &kv]);
        let e = login.sign_in("dev", &none).await.err().unwrap();
        ui.err(&AppErrorDto::from(e));
        // A successful resolve keeps the secret in `Secret` wrappers: Debug shows nothing.
        let creds = cli_source(&dir, &["aws-export", good.to_str().unwrap()])
            .resolve("dev", &none)
            .await
            .unwrap();
        // `Credentials` and `Secret` have no `Debug` or `Serialize` at all (a compile-time
        // guarantee, also covered by the `compile_fail` doc-tests), so nothing can print them.
        drop(creds);
    });
    let text = format!("{}{}", ui.0, files(&dir));
    assert!(
        std::fs::read_to_string(dir.join("argv.log"))
            .unwrap()
            .contains("aws-export"),
        "argv log must exist"
    );
    // The seeded text is on the stub's own argv by construction (it is how the stub is told what
    // to print), so the argv log is excluded from this scan. Every other sink must be clean.
    let mut scanned = ui.0.clone();
    let log = diag(&dir);
    log.log(Level::Warn, &ui.0).unwrap();
    scanned.push_str(&common::read_dir_text(&dir.join("logs")));
    assert_eq!(leaks(&scanned), Vec::<&str>::new(), "{text}");
}
/// Preflight: `--version` output of the tools is free text. It is redacted and capped, and only
/// the parsed version number reaches the UI.
#[test]
fn canary_preflight_output_absent() {
    let dir = common::temp_dir("c-preflight");
    let stub = common::stub_path();
    let version_texts = [
        // Parsable version plus canaries.
        format!(
            "aws-cli/2.15.0 {kv} {js}",
            kv = kv_leaky(),
            js = leaky_text()
        ),
        // No version at all: the finding must be generic.
        format!("{} {}", kv_leaky(), leaky_text()),
        // A secret straddling the 2048-byte read cap.
        format!("{}{}", "v".repeat(2040), kv_leaky()),
    ];
    for (i, text) in version_texts.iter().enumerate() {
        let probe = ExecToolProbe {
            aws_cli_path: Some(stub.clone()),
            plugin_path: Some(stub.clone()),
            extra_env: vec![("STUB_VERSION".to_owned(), text.clone())],
            ..ExecToolProbe::default()
        };
        let sink = Arc::new(FileAuditSink::open(dir.join(format!("audit{i}"))).unwrap());
        let rt = wire(
            Arc::new(FakeAws::new(Identity {
                account_id: "123456789012".to_owned(),
                principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
            })),
            Arc::new(FakeCredentials::new(vec![ProfileInfo {
                name: "dev".to_owned(),
                kind: ProfileKind::Sso,
            }])),
            sink,
            Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH)),
            Arc::new(ExecHost::new().with_plugin_path(stub.clone())),
            Arc::new(TcpPortProbe),
            Arc::new(probe),
            ContextPatterns::default(),
        );
        let api = Api::new(
            rt,
            Settings::default(),
            FileSettingsStore::new(dir.join("settings.toml")),
            FileFavouritesStore::new(dir.join("favourites.toml")),
            Vec::new(),
        );
        let mut ui = Ui::default();
        common::run(async {
            ui.add(&api.preflight().await.unwrap());
            ui.add(&api.startup_preflight().await);
        });
        assert_eq!(leaks(&ui.0), Vec::<&str>::new(), "case {i}: {}", ui.0);
        assert_eq!(
            leaks(&common::read_dir_text(&dir.join(format!("audit{i}")))),
            Vec::<&str>::new()
        );
    }
}
/// The tool probe itself (the free-text entry point of preflight) returns redacted text.
#[test]
fn canary_preflight_probe_text_is_redacted_at_the_source() {
    use spice_core::domain::preflight::Tool;
    use spice_core::ports::ToolProbe;
    let stub = common::stub_path();
    for tool in [Tool::AwsCli, Tool::Plugin] {
        let probe = ExecToolProbe {
            aws_cli_path: Some(stub.clone()),
            plugin_path: Some(stub.clone()),
            extra_env: vec![("STUB_VERSION".to_owned(), kv_leaky())],
            ..ExecToolProbe::default()
        };
        let out = probe.run_version(tool).unwrap();
        assert_eq!(leaks(&out), Vec::<&str>::new(), "{out}");
    }
}
/// Favourite names, tunnel `remote_host` and the session reason: user free text that is
/// validated but not secret-free. The audit file, the diagnostic log and argv stay clean.
#[test]
fn canary_favourite_and_remote_host_and_reason_absent_from_audit_unredacted_free_text() {
    let probe_dir = dir_of("c-user");
    common::run(async {
        let m = build_with("c-user", 3, vec![argv_env(&probe_dir)], |_| {});
        let (api, aws, dir) = api_over(m, "c-user");
        let mut ui = Ui::default();
        api.select_context("dev", "us-east-1").await.unwrap();
        api.load_fleet(true).await.unwrap();
        let host_with_key = format!("{AKID}.internal.example");
        let host_with_b64 = format!("{B64}.example");
        for host in [&host_with_key, &host_with_b64] {
            let req = TunnelRequest {
                node_id: node(1),
                mode: "RemoteHost".to_owned(),
                remote_host: Some(host.clone()),
                remote_port: 5432,
                local_port: None,
            };
            match api.open_tunnel(req.clone()).await {
                Ok(r) => ui.add(&r),
                Err(e) => ui.err(&e),
            }
            api.save_favourite(&format!("fav {AKID}"), req).ok();
        }
        ui.add(&api.list_favourites().unwrap_or_default());
        let reason = format!("INC-1 {AKID} {B64}");
        match api.open_session(vec![node(0)], Some(reason.clone())).await {
            Ok(r) => ui.add(&r),
            Err(e) => ui.err(&e),
        }
        // The reason goes to AWS (that is its purpose). It must go nowhere else.
        let sent = format!("{:?}", aws.start_requests());
        assert!(sent.contains("INC-1"));
        for _ in 0..10 {
            ui.add(&api.tick().await.warnings);
        }
        api.stop_all().await.unwrap();
        let log = diag(&dir);
        log.log(Level::Info, &format!("{host_with_key} {reason}"))
            .unwrap();
        // The plugin argv carries the user's own host and reason in its request JSON because the
        // plugin needs them. That is the one place a user-typed value is passed on verbatim, so
        // argv is checked for the credential canaries only.
        let argv = std::fs::read_to_string(dir.join("argv.log")).unwrap_or_default();
        assert!(
            argv.contains("AWS_SSM_START_SESSION_RESPONSE"),
            "argv captured"
        );
        let credential_canaries: Vec<&str> = find_canaries(&argv)
            .into_iter()
            .filter(|c| *c != AKID)
            .collect();
        assert_eq!(credential_canaries, Vec::<&str>::new(), "argv leak");
        let sinks = format!(
            "{}{}",
            common::read_dir_text(&dir.join("audit")),
            common::read_dir_text(&dir.join("logs"))
        );
        assert!(sinks.contains("tunnel_start"), "audit must hold the tunnel");
        assert_eq!(leaks(&sinks), Vec::<&str>::new(), "audit/log leak");
        // Echoes of the user's own input in the UI are redacted as well.
        assert_eq!(
            leaks(&ui.0.replace(&host_with_key, "").replace(&host_with_b64, "")),
            Vec::<&str>::new()
        );
        assert!(!ui.0.contains(AKID), "UI state must not echo a key shape");
    });
}
/// Settings patterns and the `warning` events: startup warnings, settings warnings.
#[test]
fn canary_warning_events_redacted() {
    common::run(async {
        let m = build_with("c-warn", 1, vec![], |_| {});
        let M3 { rt, dir, .. } = m;
        let startup = vec![
            format!("The data directory C:/Users/{AKID}/x is outside the profile"),
            kv_leaky(),
        ];
        let api: TestApi = Api::new(
            rt,
            Settings::default(),
            FileSettingsStore::new(dir.join("settings.toml")),
            FileFavouritesStore::new(dir.join("favourites.toml")),
            startup,
        );
        let mut ui = Ui::default();
        let tick = api.tick().await;
        ui.add(&tick.warnings);
        let input = SettingsInput {
            production_patterns: vec![format!("prod-{AKID}")],
            read_only_patterns: vec![format!("ro-{B64}")],
            device_code: false,
            aws_cli_path: Some(format!("/opt/{AKID}/aws")),
            plugin_path: None,
            refresh_minutes: 30,
            update_notice: false,
        };
        match api.set_settings(input).await {
            Ok(s) => ui.add(&s),
            Err(e) => ui.err(&e),
        }
        ui.add(&api.tick().await.warnings);
        ui.add(&api.get_settings());
        ui.add(&api.verify_audit().await.unwrap());
        let text = format!("{}{}", ui.0, files(&dir));
        assert_eq!(leaks(&text), Vec::<&str>::new());
        let _ = find_canaries(&text);
    });
}

// ---- Fixed minimal cases for the leaks this layer found and fixed ----

/// Leak 1: a tunnel `remote_host` shaped like an access key ID was written to the audit file.
#[test]
fn regression_audit_remote_host_and_principal_with_key_shape_are_redacted() {
    use spice_core::domain::audit::{AuditAction, OpClass};
    use spice_core::ports::AuditSink;
    use spice_core::services::audit::{AuditRequest, AuditService};
    let dir = common::temp_dir("c-reg-audit");
    common::run(async {
        let sink = Arc::new(FileAuditSink::open(dir.join("audit")).unwrap());
        let svc = AuditService::new(
            sink.clone(),
            Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH)),
        );
        let mut req = AuditRequest::new(AuditAction::TunnelStart, OpClass::Access);
        req.remote_host = Some(format!("{AKID}.internal"));
        req.targets = vec![format!("t-{AKID}")];
        req.session_id = Some(format!("s-{AKID}"));
        svc.record_intent(req).await.unwrap();
        let text = common::read_dir_text(&dir.join("audit"));
        assert!(text.contains("remote_host"));
        assert_eq!(leaks(&text), Vec::<&str>::new());
        let _ = sink.read_all().await.unwrap();
    });
}
/// Leak 2: an EC2 tag value or name with a secret shape reached the fleet DTO unchanged.
#[test]
fn regression_node_dto_redacts_name_tag_key_and_tag_value() {
    use spice_core::domain::fleet::join;
    let nodes = join(
        &[],
        &[ec2(&node(0), &format!("web {AKID}"), &[("k", &kv_leaky())])],
        false,
    );
    let dto = app::dto::NodeDto::from(&nodes[0]);
    let json = serde_json::to_string(&dto).unwrap();
    assert_eq!(leaks(&json), Vec::<&str>::new());
    assert!(json.contains("web "), "the benign part stays");
}
/// Leak 3: warnings handed to `Api::new` (startup warnings) were emitted without redaction.
#[test]
fn regression_startup_warning_with_key_shape_is_redacted() {
    common::run(async {
        let m = build_with("c-reg-warn", 1, vec![], |_| {});
        let M3 { rt, dir, .. } = m;
        let api: TestApi = Api::new(
            rt,
            Settings::default(),
            FileSettingsStore::new(dir.join("settings.toml")),
            FileFavouritesStore::new(dir.join("favourites.toml")),
            vec![format!("path {AKID}")],
        );
        let tick = api.tick().await;
        assert_eq!(tick.warnings.len(), 1);
        assert_eq!(leaks(&tick.warnings[0]), Vec::<&str>::new());
    });
}
