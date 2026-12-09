//! Connectivity check commands (spec connectivity-preset, requirements 1.3, 1.4, 4.8, 5.2, 5.4,
//! 5.8, 5.9, 6.6): boundary validation, the closed request type, the canary scans and the demo
//! story, all over the demo composition (fakes, no network).
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::connectivity_dto::{ConnectivityPlanRequest, ConnectivityRowDto};
use app::demo::{demo_runtime, DEMO_PROFILE};
use app::dto::AppErrorDto;
use app::exec_dto::PlanRequest;
use app::state::{AppState, Backend};
use serde_json::json;
use spice_core::domain::patterns::ContextPatterns;
use spice_core::fakes::FakeAws;
use std::path::PathBuf;
use std::sync::Arc;
use store::{FileFavouritesStore, FileSettingsStore, Settings};

struct Fixture {
    state: AppState,
    aws: Arc<FakeAws>,
    audit_dir: PathBuf,
    root: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let root = common::temp_dir(name);
    let d = demo_runtime(
        &root.join("audit"),
        &root.join("demo-audit"),
        ContextPatterns::default(),
    )
    .unwrap();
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
            .filter(|r| r.readiness == "Ready" && r.managed)
            .map(|r| r.id.clone())
            .collect()
    }
    async fn ready_with_mode(&self) -> Vec<String> {
        let ids = self.ready().await;
        self.state.set_execute_mode(true).await.unwrap();
        ids
    }
    fn exec_calls(&self) -> usize {
        let c = self.aws.exec_calls();
        c.describe_document
            + c.send_command
            + c.list_commands
            + c.list_command_invocations
            + c.get_command_invocation
            + c.cancel_command
    }
}

fn row(host: &str, port: u16) -> ConnectivityRowDto {
    ConnectivityRowDto {
        host: host.to_owned(),
        port,
    }
}

fn request(ids: &[String], rows: Vec<ConnectivityRowDto>) -> ConnectivityPlanRequest {
    ConnectivityPlanRequest {
        node_ids: ids.to_vec(),
        rows,
        max_concurrency: None,
        max_errors: None,
        timeout_seconds: None,
    }
}

fn kind<T: std::fmt::Debug>(r: Result<T, AppErrorDto>) -> String {
    r.expect_err("an error was expected").kind
}

#[test]
fn ipc_rejects_port_0_65536_negative_float_string_null() {
    // The type refuses everything that is not an integer from 0 to 65535 before any handler runs.
    for bad in [
        json!(65536),
        json!(-1),
        json!(1.5),
        json!("80"),
        json!(null),
    ] {
        let v = json!({"node_ids": [], "rows": [{"host": "a", "port": bad}]});
        assert!(
            serde_json::from_value::<ConnectivityPlanRequest>(v).is_err(),
            "{bad}"
        );
    }
    // 0 reaches the handler and is refused there, with no AWS call. 1 and 65535 pass.
    common::run(async {
        let f = fixture("conn-ports");
        let ids = f.ready_with_mode().await;
        let before = f.exec_calls();
        let e = f
            .state
            .plan_connectivity_check(request(&ids[..1], vec![row("a.example", 0)]))
            .await;
        assert_eq!(kind(e), "Validation");
        assert_eq!(f.exec_calls(), before);
        for p in [1u16, 65535] {
            f.state
                .plan_connectivity_check(request(&ids[..1], vec![row("a.example", p)]))
                .await
                .unwrap();
        }
    });
}

#[test]
fn ipc_rejects_0_and_21_rows_with_zero_aws_calls() {
    common::run(async {
        let f = fixture("conn-rows");
        let ids = f.ready_with_mode().await;
        let identity = f.aws.calls().identity;
        let before = f.exec_calls();
        for n in [0usize, 21] {
            let rows = (0..n).map(|i| row(&format!("h{i}.example"), 80)).collect();
            let e = f
                .state
                .plan_connectivity_check(request(&ids[..1], rows))
                .await;
            assert_eq!(kind(e), "Validation", "{n} rows");
        }
        for bad_host in ["; id", "$(id)", "a b", "é.example", ""] {
            let e = f
                .state
                .plan_connectivity_check(request(&ids[..1], vec![row(bad_host, 80)]))
                .await;
            assert_eq!(kind(e), "Validation", "{bad_host:?}");
        }
        for ids in [vec![], vec!["i-1; rm".to_owned()]] {
            let e = f
                .state
                .plan_connectivity_check(request(&ids, vec![row("a.example", 80)]))
                .await;
            assert_eq!(kind(e), "Validation");
        }
        assert_eq!(f.exec_calls(), before);
        assert_eq!(f.aws.calls().identity, identity);
        // 1 and 20 rows, and duplicates, are fine.
        let twenty = (0..20).map(|_| row("dup.example", 80)).collect();
        let plan = f
            .state
            .plan_connectivity_check(request(&ids[..1], twenty))
            .await
            .unwrap();
        assert_eq!(plan.preset.unwrap().rows.len(), 20);
    });
}

#[test]
fn plan_connectivity_has_no_script_or_document_parameter() {
    // The request type has exactly these fields.
    let v = serde_json::to_value(request(&[], vec![row("a", 1)])).unwrap();
    let mut keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "max_concurrency",
            "max_errors",
            "node_ids",
            "rows",
            "timeout_seconds"
        ]
    );
    // An unknown field that would carry script text is not part of the type: it is ignored by the
    // deserialiser and never reaches the plan. The generated TypeScript type has no such name.
    let src =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/commands.rs"))
            .unwrap();
    for name in ["plan_connectivity_check", "get_connectivity_result"] {
        let at = src.find(&format!("pub async fn {name}(")).unwrap();
        let sig = &src[at..at + src[at..].find("{\n").unwrap()];
        for forbidden in ["commands", "script", "document", "parameters"] {
            assert!(!sig.contains(forbidden), "{name} has {forbidden}: {sig}");
        }
    }
    // The stored plan always uses the shell document and a command built by the backend.
    common::run(async {
        let f = fixture("conn-closed");
        let ids = f.ready_with_mode().await;
        let plan = f
            .state
            .plan_connectivity_check(request(&ids[..1], vec![row("db.example", 5432)]))
            .await
            .unwrap();
        assert_eq!(plan.document_name, "AWS-RunShellScript");
        assert_eq!(plan.platform_types, ["Linux"]);
        let preset = plan.preset.as_ref().unwrap();
        assert_eq!(preset.id, "connectivity-linux-v1");
        assert_eq!(preset.script_sha256.len(), 64);
        assert_eq!(preset.rows, [row("db.example", 5432)]);
        assert_eq!(
            preset.fixed_script_text,
            "Fixed script. It cannot be edited."
        );
        // Execute takes only the plan id: one call, no confirmation token, no typed text.
        let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
        assert_eq!(run.state, "Sent");
        assert_eq!(f.aws.exec_calls().send_command, 1);
        let sent = &f.aws.send_requests()[0];
        assert_eq!(sent.document_name, "AWS-RunShellScript");
        assert_eq!(sent.parameters.len(), 1);
        assert!(sent.parameters["commands"][0].starts_with("DATA='"));
        assert!(!sent.parameters["commands"]
            .join("\n")
            .contains("db.example"));
        // A custom plan has no preset block.
        let plain = f
            .state
            .plan_command(PlanRequest {
                document: "shell".to_owned(),
                node_ids: ids[..1].to_vec(),
                commands: "uptime".to_owned(),
                max_concurrency: None,
                max_errors: None,
                timeout_seconds: None,
            })
            .await
            .unwrap();
        assert!(plain.preset.is_none());
    });
}

#[test]
fn canary_in_raw_output_is_redacted() {
    common::run(async {
        let f = fixture("conn-canary-out");
        let ids = f.ready_with_mode().await;
        let plan = f
            .state
            .plan_connectivity_check(request(&ids[..1], vec![row("a.example", 80)]))
            .await
            .unwrap();
        let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
        f.aws.set_output(
            &format!("SCX1|TOOL|nc\nSCX1|0|OK\n{}\n", common::leaky_text()),
            &format!("err {} SecretAccessKey={}", common::AKID, common::SECRET),
        );
        f.aws.set_command_status("Success", "Success");
        let r = f
            .state
            .get_connectivity_result(&run.run_id, &ids[0])
            .await
            .unwrap();
        let dump = serde_json::to_string(&json!({
            "stdout": r.raw_stdout, "stderr": r.raw_stderr, "status": r.status
        }))
        .unwrap();
        assert_eq!(common::find_canaries(&dump), Vec::<&str>::new(), "{dump}");
        assert_eq!(r.results[0].kind, "OK");
        assert!(r.raw_stdout.contains("SCX1|0|OK"));
    });
}

#[test]
fn canary_host_absent_from_audit_and_diagnostic_log() {
    common::run(async {
        let f = fixture("conn-canary-host");
        let ids = f.ready_with_mode().await;
        let plan = f
            .state
            .plan_connectivity_check(request(&ids[..1], vec![row("canary-host.example", 4433)]))
            .await
            .unwrap();
        let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
        f.state.poll_command(&run.run_id).await.unwrap();
        let mut all = common::read_dir_text(&f.audit_dir);
        for entry in std::fs::read_dir(&f.root).unwrap().flatten() {
            if entry.path().is_dir() {
                all.push_str(&common::read_dir_text(&entry.path()));
            } else {
                all.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
            }
        }
        assert!(
            all.contains("connectivity-linux-v1"),
            "the audit names the preset"
        );
        assert!(!all.contains("canary-host"), "a host reached a file");
        assert!(!all.contains("4433"), "a port reached a file");
    });
}

#[test]
fn result_command_accepts_only_connectivity_runs_of_this_session() {
    common::run(async {
        let f = fixture("conn-result");
        let ids = f.ready_with_mode().await;
        let preset = f
            .state
            .plan_connectivity_check(request(&ids[..2], vec![row("a.example", 80)]))
            .await
            .unwrap();
        let preset_run = f.state.execute_plan(&preset.plan_id).await.unwrap().run_id;
        let plain = f
            .state
            .plan_command(PlanRequest {
                document: "shell".to_owned(),
                node_ids: ids[2..3].to_vec(),
                commands: "uptime".to_owned(),
                max_concurrency: None,
                max_errors: None,
                timeout_seconds: None,
            })
            .await
            .unwrap();
        let plain_run = f.state.execute_plan(&plain.plan_id).await.unwrap().run_id;
        let before = f.aws.exec_calls().get_command_invocation;
        for (run, node) in [
            ("0123abcd-0123-4abc-8def-0123456789ab", ids[0].as_str()),
            (plain_run.as_str(), ids[2].as_str()),
            (preset_run.as_str(), ids[5].as_str()),
            ("not-a-run", ids[0].as_str()),
        ] {
            let e = f.state.get_connectivity_result(run, node).await;
            assert_eq!(kind(e), "Validation", "{run} {node}");
        }
        assert_eq!(f.aws.exec_calls().get_command_invocation, before);
        f.state
            .get_connectivity_result(&preset_run, &ids[0])
            .await
            .unwrap();
        assert_eq!(f.aws.exec_calls().get_command_invocation, before + 1);
    });
}

#[test]
fn demo_connectivity_three_nodes_mixed_results() {
    common::run(async {
        let f = fixture("conn-demo");
        let ids = f.ready_with_mode().await;
        let rows = vec![
            row("db.internal.example", 5432),
            row("10.0.0.5", 443),
            row("cache.internal.example", 6379),
            row("api.internal.example", 8080),
            row("10.0.4.12", 22),
        ];
        let plan = f
            .state
            .plan_connectivity_check(request(&ids[..3], rows))
            .await
            .unwrap();
        let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
        let mut targets: Vec<String> = plan.targets.iter().map(|t| t.id.clone()).collect();
        targets.sort();
        let mut story = Vec::new();
        for t in &targets {
            let r = f
                .state
                .get_connectivity_result(&run.run_id, t)
                .await
                .unwrap();
            story.push((
                r.tool_missing,
                r.results.iter().map(|c| c.kind.clone()).collect::<Vec<_>>(),
            ));
        }
        let all = |k: &str| vec![k.to_owned(); 5];
        assert_eq!(
            story,
            [
                (
                    false,
                    ["OK", "REFUSED", "TIMEOUT", "UNREACHABLE", "UNKNOWN"]
                        .map(str::to_owned)
                        .to_vec()
                ),
                (false, all("OK")),
                (true, all("NO_RESULT")),
            ]
        );
    });
}
