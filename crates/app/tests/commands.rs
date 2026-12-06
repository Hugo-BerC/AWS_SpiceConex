//! The command logic behind the Tauri handlers, called through `AppState` over the demo
//! composition (fakes, no network). These are the same functions the handlers forward to.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::demo::{demo_runtime, DEMO_PROFILE};
use app::dto::{
    AppErrorDto, OpenResultDto, SettingsInput, TerminalDataEvent, TunnelRequest, EVENT_NAMES,
};
use app::state::{AppState, Backend};
use serde::Serialize;
use spice_core::domain::patterns::ContextPatterns;
use spice_core::error::AppError;
use spice_core::fakes::FakeAws;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use store::{FileFavouritesStore, FileSettingsStore, Settings};

struct Fixture {
    state: AppState,
    aws: Arc<FakeAws>,
    audit_dir: PathBuf,
    root: PathBuf,
}

fn fixture(name: &str, production: &[&str], read_only: &[&str]) -> Fixture {
    let root = common::temp_dir(name);
    let patterns = ContextPatterns {
        production: production.iter().map(|s| (*s).to_owned()).collect(),
        read_only: read_only.iter().map(|s| (*s).to_owned()).collect(),
    };
    let d = demo_runtime(&root.join("audit"), &root.join("demo-audit"), patterns).unwrap();
    let api = Api::new(
        d.runtime,
        Settings::default(),
        FileSettingsStore::new(root.join("settings.toml")),
        FileFavouritesStore::new(root.join("favourites.toml")),
        Vec::new(),
    );
    Fixture {
        state: AppState::new(Backend::Demo(Box::new(api))),
        aws: d.aws,
        audit_dir: d.audit_dir,
        root,
    }
}

impl Fixture {
    async fn ready(&self) -> Vec<String> {
        self.state
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .unwrap();
        let fleet = self.state.load_fleet(true).await.unwrap().unwrap();
        fleet
            .rows
            .iter()
            .filter(|r| r.readiness == "Ready")
            .map(|r| r.id.clone())
            .collect()
    }

    fn audit_lines(&self) -> usize {
        common::read_dir_text(&self.audit_dir).lines().count()
    }
}

fn kind<T: std::fmt::Debug>(r: Result<T, AppErrorDto>) -> String {
    r.expect_err("an error was expected").kind
}

fn port_request(node: &str, remote: u32, local: Option<u32>) -> TunnelRequest {
    TunnelRequest {
        node_id: node.to_owned(),
        mode: "Port".to_owned(),
        remote_host: None,
        remote_port: remote,
        local_port: local,
    }
}

#[test]
fn boundary_validation_table_rejects_before_any_aws_call() {
    common::run(async {
        let f = fixture("cmd-validation", &[], &[]);
        let nodes = f.ready().await;
        let node = nodes[0].clone();
        let start_before = f.aws.calls().start_session;

        // select_context: profile must be discovered, region must match the pattern.
        for region in [
            "",
            "US-EAST-1",
            "us-east-1; calc",
            "us_east_1",
            "us-east-11",
        ] {
            assert_eq!(
                kind(f.state.select_context(DEMO_PROFILE, region).await),
                "Validation"
            );
        }
        for profile in ["", "nope", "dem\u{0}o", "demo\n"] {
            assert_eq!(
                kind(f.state.select_context(profile, "us-east-1").await),
                "Validation"
            );
        }
        // The failed attempts cleared the context. Select it again.
        f.ready().await;

        // open_session: 1 to 20 valid, unique nodes from the loaded fleet, reason 1 to 256.
        assert_eq!(kind(f.state.open_session(vec![], None).await), "Validation");
        let too_many: Vec<String> = nodes.iter().take(21).cloned().collect();
        assert_eq!(
            kind(f.state.open_session(too_many, None).await),
            "Validation"
        );
        for bad in ["i-xyz", "i-0123456789abcdef0; calc", "mi-1", "../etc", ""] {
            assert_eq!(
                kind(f.state.open_session(vec![bad.to_owned()], None).await),
                "Validation"
            );
        }
        assert_eq!(
            kind(
                f.state
                    .open_session(vec![node.clone(), node.clone()], None)
                    .await
            ),
            "Validation"
        );
        assert_eq!(
            kind(
                f.state
                    .open_session(vec!["i-ffffffffffffffff0".to_owned()], None)
                    .await
            ),
            "Validation",
            "a well-formed id that is not in the loaded fleet"
        );
        for reason in ["", "bad\u{1b}[2J", &"x".repeat(257)] {
            assert_eq!(
                kind(
                    f.state
                        .open_session(vec![node.clone()], Some(reason.to_owned()))
                        .await
                ),
                "Validation"
            );
        }

        // open_tunnel: ports 1 to 65535, port 0 refused, mode and host rules.
        for (remote, local) in [
            (0, None),
            (65536, None),
            (5432, Some(0)),
            (5432, Some(65536)),
        ] {
            assert_eq!(
                kind(
                    f.state
                        .open_tunnel(port_request(&node, remote, local))
                        .await
                ),
                "Validation",
                "{remote} {local:?}"
            );
        }
        let mut req = port_request(&node, 5432, None);
        req.mode = "Shell".to_owned();
        assert_eq!(kind(f.state.open_tunnel(req).await), "Validation");
        let mut req = port_request(&node, 5432, None);
        req.mode = "RemoteHost".to_owned();
        assert_eq!(kind(f.state.open_tunnel(req.clone()).await), "Validation");
        for host in ["db host", "db\u{1b}[2J", ""] {
            req.remote_host = Some(host.to_owned());
            assert_eq!(
                kind(f.state.open_tunnel(req.clone()).await),
                "Validation",
                "{host:?}"
            );
        }
        let mut req = port_request(&node, 5432, None);
        req.remote_host = Some("db.internal".to_owned());
        assert_eq!(
            kind(f.state.open_tunnel(req).await),
            "Validation",
            "host without remote mode"
        );

        // terminal, run ids, confirm token.
        assert_eq!(
            kind(
                f.state
                    .terminal_input("s-run-1", &"x".repeat(64 * 1024 + 1))
            ),
            "Validation"
        );
        for id in ["run-1", "x-run-1", "s-run-", "s-run-1;", "", "t-run-1"] {
            assert_eq!(kind(f.state.terminal_input(id, "a")), "Validation", "{id}");
        }
        for (rows, cols) in [(0, 80), (24, 0), (1001, 80), (24, 1001)] {
            assert_eq!(
                kind(f.state.terminal_resize("s-run-1", rows, cols)),
                "Validation"
            );
        }
        for id in ["run-1", "s-run-9999", "t-run-9999", "../x", "sign-in"] {
            assert_eq!(kind(f.state.stop(id).await), "Validation", "{id}");
        }
        for token in ["", "short", &"g".repeat(32), &"a".repeat(33)] {
            assert_eq!(
                kind(f.state.confirm(token, None).await),
                "ConfirmationInvalid",
                "{token}"
            );
        }
        assert_eq!(
            kind(f.state.confirm(&"a".repeat(32), None).await),
            "ConfirmationInvalid"
        );

        // settings: known keys only, bounds, absolute paths.
        let extra = r#"{"production_patterns":[],"read_only_patterns":[],"device_code":false,"aws_cli_path":null,"plugin_path":null,"refresh_minutes":5,"update_notice":false,"shell":"cmd"}"#;
        assert!(
            serde_json::from_str::<SettingsInput>(extra).is_err(),
            "unknown keys are rejected"
        );
        let base = || SettingsInput {
            production_patterns: vec![],
            read_only_patterns: vec![],
            device_code: false,
            aws_cli_path: None,
            plugin_path: None,
            refresh_minutes: 5,
            update_notice: false,
        };
        let mut s = base();
        s.refresh_minutes = 0;
        assert_eq!(kind(f.state.set_settings(s).await), "Validation");
        let mut s = base();
        s.production_patterns = vec!["has space".to_owned()];
        assert_eq!(kind(f.state.set_settings(s).await), "Validation");
        let mut s = base();
        s.plugin_path = Some("relative/plugin".to_owned());
        assert_eq!(kind(f.state.set_settings(s).await), "Validation");
        let mut s = base();
        s.aws_cli_path = Some("C:\\x\u{1b}[2J".to_owned());
        assert_eq!(kind(f.state.set_settings(s).await), "Validation");

        // favourites: name rules.
        assert_eq!(
            kind(
                f.state
                    .save_favourite(&"n".repeat(65), port_request(&node, 80, None))
            ),
            "Validation"
        );
        assert_eq!(
            kind(f.state.save_favourite("  ", port_request(&node, 80, None))),
            "Validation"
        );

        assert_eq!(
            f.aws.calls().start_session,
            start_before,
            "no StartSession for any rejected input"
        );
        assert!(f.state.running().is_empty());
    });
}

#[test]
fn read_only_context_is_refused_with_no_audit_record_and_no_aws_call() {
    common::run(async {
        let f = fixture("cmd-read-only", &[], &["demo"]);
        let nodes = f.ready().await;
        let ctx = f.state.current_context().unwrap();
        assert!(ctx.read_only);
        let audit_before = f.audit_lines();
        let calls_before = f.aws.calls();
        assert_eq!(
            kind(f.state.open_session(vec![nodes[0].clone()], None).await),
            "ReadOnlyContext"
        );
        assert_eq!(
            kind(
                f.state
                    .open_session(nodes.iter().take(5).cloned().collect(), None)
                    .await
            ),
            "ReadOnlyContext"
        );
        assert_eq!(
            kind(
                f.state
                    .open_tunnel(port_request(&nodes[0], 5432, None))
                    .await
            ),
            "ReadOnlyContext"
        );
        let after = f.aws.calls();
        assert_eq!(after.start_session, calls_before.start_session);
        assert_eq!(after.identity, calls_before.identity, "no AWS call at all");
        assert_eq!(after.ssm, calls_before.ssm);
        assert_eq!(
            f.audit_lines(),
            audit_before,
            "no audit record for a refused request"
        );
        assert!(f.state.running().is_empty());
    });
}

#[test]
fn production_needs_the_last_four_digits_and_a_token_works_once() {
    common::run(async {
        let f = fixture("cmd-production", &["demo"], &[]);
        let nodes = f.ready().await;
        let ctx = f.state.current_context().unwrap();
        assert!(ctx.production);
        assert_eq!(ctx.matched_pattern.as_deref(), Some("demo"));
        let r = f
            .state
            .open_session(vec![nodes[0].clone()], None)
            .await
            .unwrap();
        assert!(r.runs.is_empty());
        let c = r.confirmation.expect("confirmation");
        assert_eq!(c.prompt.requirement.kind, "type_last4");
        assert_eq!(c.prompt.requirement.last4.as_deref(), Some("9012"));
        assert_eq!(c.prompt.account_id, "123456789012");
        assert_eq!(c.prompt.region, "us-east-1");
        assert_eq!(c.prompt.operation, "shell session");
        assert_eq!(
            f.aws.calls().start_session,
            0,
            "nothing starts before the confirmation"
        );

        for wrong in [
            None,
            Some("".to_owned()),
            Some("0000".to_owned()),
            Some("123456789012".to_owned()),
        ] {
            assert_eq!(
                kind(f.state.confirm(&c.token, wrong).await),
                "ConfirmationInvalid"
            );
        }
        assert_eq!(f.aws.calls().start_session, 0, "wrong digits start nothing");

        let ok = f
            .state
            .confirm(&c.token, Some("9012".to_owned()))
            .await
            .unwrap();
        assert_eq!(ok.runs.len(), 1);
        assert!(ok.runs[0].run_id.starts_with("s-run-"));
        assert!(ok.runs[0].production);
        assert_eq!(f.aws.calls().start_session, 1);
        assert_eq!(
            kind(f.state.confirm(&c.token, Some("9012".to_owned())).await),
            "ConfirmationInvalid",
            "a token works once"
        );

        // A tunnel in production asks for the same confirmation and routes by token.
        let t = f
            .state
            .open_tunnel(port_request(&nodes[1], 5432, None))
            .await
            .unwrap();
        let c = t.confirmation.expect("tunnel confirmation");
        assert!(c.prompt.operation.starts_with("tunnel"));
        assert_eq!(
            kind(f.state.confirm(&c.token, Some("1111".to_owned())).await),
            "ConfirmationInvalid"
        );
        let ok = f
            .state
            .confirm(&c.token, Some("9012".to_owned()))
            .await
            .unwrap();
        assert_eq!(ok.runs[0].kind, "tunnel");
        assert!(ok.runs[0].run_id.starts_with("t-run-"));
        f.state.stop_all().await.unwrap();
    });
}

#[test]
fn more_than_three_nodes_needs_a_button_naming_the_count() {
    common::run(async {
        let f = fixture("cmd-count", &[], &[]);
        let nodes = f.ready().await;
        let three = f
            .state
            .open_session(nodes.iter().take(3).cloned().collect(), None)
            .await
            .unwrap();
        assert_eq!(three.runs.len(), 3);
        assert!(three.confirmation.is_none());
        let four = f
            .state
            .open_session(nodes.iter().skip(3).take(4).cloned().collect(), None)
            .await
            .unwrap();
        let c = four.confirmation.expect("confirmation for 4 nodes");
        assert_eq!(c.prompt.requirement.kind, "button");
        assert_eq!(c.prompt.requirement.count, Some(4));
        assert_eq!(c.prompt.targets.len(), 4);
        assert_eq!(f.aws.calls().start_session, 3);
        let ok = f.state.confirm(&c.token, None).await.unwrap();
        assert_eq!(ok.runs.len(), 4);
        assert_eq!(f.state.running().len(), 7);
        f.state.stop_all().await.unwrap();
    });
}

fn tick_until<F: Fn(&[TerminalDataEvent]) -> bool>(f: &Fixture, done: F) -> Vec<TerminalDataEvent> {
    let end = Instant::now() + Duration::from_secs(5);
    let mut out = Vec::new();
    while Instant::now() < end {
        out.extend(common::run(f.state.tick()).terminal);
        if done(&out) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    out
}

#[test]
fn tick_delivers_terminal_bytes_and_run_changes_then_stop_ends_the_run() {
    let f = fixture("cmd-tick", &[], &[]);
    let nodes = common::run(f.ready());
    let r = common::run(f.state.open_session(vec![nodes[0].clone()], None)).unwrap();
    let id = r.runs[0].run_id.clone();
    let first = common::run(f.state.tick());
    assert!(first.runs.is_some(), "the first tick reports the run list");
    let data = tick_until(&f, |d| !d.is_empty())
        .into_iter()
        .chain(first.terminal)
        .collect::<Vec<_>>();
    assert!(data.iter().all(|e| e.run_id == id));
    let text: String = data.iter().map(|e| e.data.clone()).collect();
    assert!(!text.is_empty());
    assert!(
        common::run(f.state.tick()).runs.is_none(),
        "an unchanged list is not re-sent"
    );
    assert!(common::run(f.state.stop(&id)).unwrap());
    let runs = common::run(f.state.tick())
        .runs
        .expect("the stop changed the run list");
    assert!(runs.iter().any(|r| r.run_id == id && r.state != "Active"));
}

#[test]
fn context_change_resets_the_run_list_for_the_ui() {
    common::run(async {
        let f = fixture("cmd-reset", &[], &[]);
        let nodes = f.ready().await;
        f.state
            .open_session(vec![nodes[0].clone()], None)
            .await
            .unwrap();
        assert!(f.state.tick().await.runs.is_some());
        assert!(f.state.tick().await.runs.is_none());
        f.state
            .select_context(DEMO_PROFILE, "eu-west-1")
            .await
            .unwrap();
        let again = f
            .state
            .tick()
            .await
            .runs
            .expect("the list is re-sent after a context change");
        assert_eq!(again.len(), 1);
        assert_eq!(
            again[0].region, "us-east-1",
            "a run keeps the context it was started in"
        );
        f.state.stop_all().await.unwrap();
    });
}

#[test]
fn preflight_settings_favourites_and_audit_verify() {
    common::run(async {
        let f = fixture("cmd-misc", &[], &[]);
        let nodes = f.ready().await;
        let p = f.state.preflight().await.unwrap();
        assert!(p.connect_allowed && p.findings.is_empty());

        assert!(f.state.get_settings().patterns_empty);
        let s = f
            .state
            .set_settings(SettingsInput {
                production_patterns: vec!["prod-*".to_owned()],
                read_only_patterns: vec![],
                device_code: true,
                aws_cli_path: None,
                plugin_path: None,
                refresh_minutes: 10,
                update_notice: false,
            })
            .await
            .unwrap();
        assert_eq!(s.production_patterns, vec!["prod-*".to_owned()]);
        assert!(!s.patterns_empty && s.device_code && s.demo_enabled);
        assert!(std::fs::read_to_string(f.root.join("settings.toml"))
            .unwrap()
            .contains("prod-*"));
        let warnings = f.state.tick().await.warnings;
        assert!(
            warnings.iter().any(|w| w.contains("restart")),
            "{warnings:?}"
        );

        f.state
            .save_favourite("db", port_request(&nodes[0], 5432, Some(15432)))
            .unwrap();
        let favs = f.state.list_favourites().unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].request.local_port, Some(15432));
        f.state.delete_favourite("db").unwrap();
        assert!(f.state.list_favourites().unwrap().is_empty());

        let v = f.state.verify_audit().await.unwrap();
        assert!(v.ok && v.first_bad.is_none());
        let audit = common::read_dir_text(&f.audit_dir);
        assert!(audit.contains("settings_changed"));
        assert!(audit.contains("context_selected"));
    });
}

#[test]
fn favourites_and_context_dependent_commands_need_a_context() {
    common::run(async {
        let f = fixture("cmd-noctx", &[], &[]);
        assert!(f.state.list_favourites().unwrap().is_empty());
        assert_eq!(
            kind(
                f.state
                    .save_favourite("x", port_request("i-0123456789abcdef0", 80, None))
            ),
            "Validation"
        );
        assert_eq!(kind(f.state.delete_favourite("x")), "Validation");
        assert_eq!(kind(f.state.load_fleet(true).await), "Validation");
        assert!(f.state.current_context().is_none());
        assert_eq!(f.aws.calls().identity, 0);
    });
}

#[derive(Serialize)]
struct Everything<'a> {
    context: Option<app::dto::ContextDto>,
    fleet: Option<app::dto::FleetDto>,
    runs: Vec<app::dto::RunDto>,
    open: &'a OpenResultDto,
    settings: app::dto::SettingsDto,
    preflight: app::dto::PreflightDto,
    errors: Vec<AppErrorDto>,
    terminal: Vec<TerminalDataEvent>,
}

#[test]
fn canary_secrets_appear_in_no_ui_payload() {
    let f = fixture("cmd-canary", &["demo"], &[]);
    let nodes = common::run(f.ready());
    let open = common::run(f.state.open_session(vec![nodes[0].clone()], None)).unwrap();
    let c = open.confirmation.clone().unwrap();
    let started = common::run(f.state.confirm(&c.token, Some("9012".to_owned()))).unwrap();
    let data = tick_until(&f, |d| !d.is_empty());
    let leaky = common::leaky_text();
    let errors = vec![
        AppErrorDto::from(AppError::network(&leaky)),
        AppErrorDto::from(AppError::credential_error(&leaky, &leaky)),
        AppErrorDto::from(AppError::access_denied_with_resource(
            "ssm:StartSession",
            &format!(
                "arn:aws:ec2:us-east-1:123456789012:instance/{}",
                common::AKID
            ),
            &leaky,
        )),
        AppErrorDto::from(AppError::launch_failed(&leaky)),
    ];
    for e in &errors {
        assert!(common::find_canaries(&e.user_message).is_empty());
        assert!(common::find_canaries(&e.detail_redacted).is_empty());
        if let Some(d) = &e.denied_action {
            assert!(common::find_canaries(&d.action).is_empty());
            assert!(common::find_canaries(d.resource.as_deref().unwrap_or("")).is_empty());
        }
    }
    let all = Everything {
        context: f.state.current_context(),
        fleet: common::run(f.state.load_fleet(false)).unwrap(),
        runs: started.runs.clone(),
        open: &open,
        settings: f.state.get_settings(),
        preflight: common::run(f.state.preflight()).unwrap(),
        errors,
        terminal: data,
    };
    let json = serde_json::to_string(&all).unwrap();
    assert_eq!(common::find_canaries(&json), Vec::<&str>::new(), "{json}");
    common::run(f.state.stop_all()).unwrap();
}

#[test]
fn the_event_list_is_the_documented_one() {
    assert_eq!(
        EVENT_NAMES,
        [
            "context_changed",
            "fleet_loaded",
            "run_state_changed",
            "terminal_data",
            "signin_progress",
            "warning",
            "quit_requested",
        ]
    );
}

#[test]
fn demo_state_reports_demo_and_never_the_real_audit_directory() {
    let f = fixture("cmd-demo", &[], &[]);
    assert!(f.state.is_demo());
    assert!(f.state.get_settings().demo_enabled);
    common::run(f.ready());
    let ctx = f.state.current_context().unwrap();
    assert!(ctx.demo);
    assert!(Path::new(&f.audit_dir).starts_with(&f.root));
    assert!(
        !f.root.join("audit").exists(),
        "the real audit directory was never created"
    );
}
