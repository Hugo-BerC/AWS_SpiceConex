//! Run Command commands (spec run-command, requirements 1, 2, 3, 5, 7, 8): the boundary
//! validation table, the one-call Execute in every production and target-count cell, the
//! read-only refusals, and the canary scan, all over the demo composition (fakes, no network).
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::automation_dto::AutomationParamInput;
use app::demo::{demo_runtime, DEMO_PROFILE};
use app::dto::AppErrorDto;
use app::exec_dto::{DocumentPlanRequest, PlanRequest};
use app::state::{AppState, Backend};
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
    /// Select the demo context, load the fleet and return Ready Linux nodes.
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

fn request(ids: &[String]) -> PlanRequest {
    PlanRequest {
        document: "shell".to_owned(),
        node_ids: ids.to_vec(),
        commands: "systemctl status nginx".to_owned(),
        max_concurrency: None,
        max_errors: None,
        timeout_seconds: None,
    }
}

fn kind<T: std::fmt::Debug>(r: Result<T, AppErrorDto>) -> String {
    r.expect_err("an error was expected").kind
}

const PLAN_ID: &str = "0123abcd-0123-4abc-8def-0123456789ab";

#[test]
fn every_validation_row_is_rejected_at_the_boundary_without_an_aws_call() {
    common::run(async {
        let f = fixture("exec-validation", &[], &[]);
        let ids = f.ready().await;
        let calls_before = f.aws.calls().identity;
        let ok = request(&ids[..1]);
        let rows: Vec<(&str, PlanRequest)> = vec![
            (
                "document name",
                PlanRequest {
                    document: "AWS-RunShellScript".into(),
                    ..ok.clone()
                },
            ),
            (
                "empty document",
                PlanRequest {
                    document: String::new(),
                    ..ok.clone()
                },
            ),
            (
                "long document",
                PlanRequest {
                    document: "x".repeat(129),
                    ..ok.clone()
                },
            ),
            (
                "no targets",
                PlanRequest {
                    node_ids: vec![],
                    ..ok.clone()
                },
            ),
            (
                "bad target id",
                PlanRequest {
                    node_ids: vec!["i-1; rm".into()],
                    ..ok.clone()
                },
            ),
            (
                "51 targets",
                PlanRequest {
                    node_ids: (0..51).map(|i| format!("i-{i:017x}")).collect(),
                    ..ok.clone()
                },
            ),
            (
                "empty script",
                PlanRequest {
                    commands: String::new(),
                    ..ok.clone()
                },
            ),
            (
                "101 lines",
                PlanRequest {
                    commands: "echo\n".repeat(101),
                    ..ok.clone()
                },
            ),
            (
                "32 KiB plus one",
                PlanRequest {
                    commands: "a".repeat(32 * 1024 + 1),
                    ..ok.clone()
                },
            ),
            (
                "NUL in script",
                PlanRequest {
                    commands: "a\u{0}b".into(),
                    ..ok.clone()
                },
            ),
            (
                "escape in script",
                PlanRequest {
                    commands: "a\u{1b}[2J".into(),
                    ..ok.clone()
                },
            ),
            (
                "concurrency 0",
                PlanRequest {
                    max_concurrency: Some(0),
                    ..ok.clone()
                },
            ),
            (
                "concurrency 51",
                PlanRequest {
                    max_concurrency: Some(51),
                    ..ok.clone()
                },
            ),
            (
                "errors 51",
                PlanRequest {
                    max_errors: Some(51),
                    ..ok.clone()
                },
            ),
            (
                "timeout 29",
                PlanRequest {
                    timeout_seconds: Some(29),
                    ..ok.clone()
                },
            ),
            (
                "timeout 2592001",
                PlanRequest {
                    timeout_seconds: Some(2_592_001),
                    ..ok.clone()
                },
            ),
        ];
        for (name, req) in rows {
            assert_eq!(
                kind(f.state.plan_command(req).await),
                "Validation",
                "{name}"
            );
        }
        for bad in [
            "",
            "x",
            "0123ABCD-0123-4abc-8def-0123456789ab",
            "0123abcd-0123-4abc-8def-0123456789a",
        ] {
            assert_eq!(
                kind(f.state.execute_plan(bad).await),
                "Validation",
                "execute {bad}"
            );
            assert_eq!(
                kind(f.state.poll_command(bad).await),
                "Validation",
                "poll {bad}"
            );
            assert_eq!(
                kind(f.state.find_command(bad).await),
                "Validation",
                "find {bad}"
            );
            assert_eq!(
                kind(f.state.cancel_command(bad, None).await),
                "Validation",
                "cancel {bad}"
            );
            assert_eq!(
                kind(f.state.get_invocation_output(bad, &ids[0]).await),
                "Validation",
                "output {bad}"
            );
        }
        assert_eq!(
            kind(f.state.get_invocation_output(PLAN_ID, "not-a-node").await),
            "Validation"
        );
        assert_eq!(
            kind(f.state.cancel_command(PLAN_ID, Some(vec![])).await),
            "Validation"
        );
        assert_eq!(
            kind(
                f.state
                    .cancel_command(PLAN_ID, Some(vec!["i-1; rm".into()]))
                    .await
            ),
            "Validation"
        );
        assert_eq!(
            f.exec_calls(),
            0,
            "no Run Command call for a rejected input"
        );
        assert_eq!(f.aws.calls().identity, calls_before, "no STS call either");
    });
}

#[test]
fn execute_mode_is_off_at_start_and_after_a_context_change() {
    common::run(async {
        let f = fixture("exec-mode", &[], &[]);
        let ids = f.ready().await;
        assert!(!f.state.execute_mode_status().await.on);
        assert_eq!(
            kind(f.state.plan_command(request(&ids[..1])).await),
            "ExecuteModeOff"
        );
        assert_eq!(f.exec_calls(), 0);
        let on = f.state.set_execute_mode(true).await.unwrap();
        assert!(on.on && on.seconds_left > 0 && on.seconds_left <= 900);
        // A new context turns it off again.
        f.state
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .unwrap();
        assert!(!f.state.execute_mode_status().await.on);
        // Never persisted.
        let files = common::read_dir_text(&f.root);
        assert!(!files.contains("execute"), "no execute-mode key on disk");
    });
}

#[test]
fn a_read_only_context_refuses_mode_plan_execute_and_cancel() {
    common::run(async {
        let f = fixture("exec-read-only", &[], &["demo"]);
        let ids = f.ready().await;
        assert_eq!(
            kind(f.state.set_execute_mode(true).await),
            "ReadOnlyContext"
        );
        assert_eq!(
            kind(f.state.plan_command(request(&ids[..1])).await),
            "ReadOnlyContext"
        );
        assert_eq!(kind(f.state.execute_plan(PLAN_ID).await), "ReadOnlyContext");
        assert_eq!(
            kind(f.state.cancel_command(PLAN_ID, None).await),
            "ReadOnlyContext"
        );
        assert_eq!(f.exec_calls(), 0);
    });
}

/// One `execute_plan` call, with the plan id as its only input, runs the plan in every cell:
/// production and not, with 1, 6 and 50 targets. No token, no typed text, no second call.
#[test]
fn one_execute_call_runs_the_plan_in_every_production_and_target_count_cell() {
    common::run(async {
        for (production, count) in [
            (false, 1),
            (false, 6),
            (false, 50),
            (true, 1),
            (true, 6),
            (true, 50),
        ] {
            let patterns: &[&str] = if production { &["demo"] } else { &[] };
            let f = fixture(&format!("exec-cell-{production}-{count}"), patterns, &[]);
            let ids: Vec<String> = f.ready().await.into_iter().take(count).collect();
            assert_eq!(ids.len(), count);
            f.state.set_execute_mode(true).await.unwrap();
            let plan = f.state.plan_command(request(&ids)).await.unwrap();
            assert_eq!(plan.production, production);
            assert_eq!(plan.targets.len(), count);
            assert_eq!(plan.effect_class, "ArbitraryCode");
            assert_eq!(plan.document_name, "AWS-RunShellScript");
            assert_eq!(f.aws.exec_calls().send_command, 0, "planning sends nothing");
            let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
            assert_eq!(run.run_id, plan.plan_id);
            assert_eq!(run.state, "Sent");
            assert_eq!(
                f.aws.exec_calls().send_command,
                1,
                "exactly one SendCommand"
            );
            let sent = f.aws.send_requests();
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].instance_ids.len(), count);
            // The plan is single use.
            assert_eq!(
                kind(f.state.execute_plan(&plan.plan_id).await),
                "PlanNotFound"
            );
            assert_eq!(f.aws.exec_calls().send_command, 1);
        }
    });
}

#[test]
fn plan_review_cancel_and_the_audit_chain_over_the_demo_backend() {
    common::run(async {
        let f = fixture("exec-flow", &["demo"], &[]);
        let ids = f.ready().await;
        f.state.set_execute_mode(true).await.unwrap();
        let mut req = request(&ids[..2]);
        req.max_concurrency = Some(10);
        let plan = f.state.plan_command(req).await.unwrap();
        assert_eq!(plan.account_id, "123456789012");
        assert_eq!(plan.region, "us-east-1");
        assert!(plan.production);
        assert_eq!(plan.matched_pattern.as_deref(), Some("demo"));
        assert_eq!(plan.limits.max_concurrency, 10);
        assert_eq!(plan.document_hash.len(), 64, "the review shows the hash");
        assert_eq!(plan.comment.len(), 19);
        assert!(plan.parameters.iter().any(|p| p.name == "commands"));
        assert!(!plan.cancel_text.is_empty() && !plan.delivery_timeout_text.is_empty());
        // Production ceiling, no override.
        let mut high = request(&ids[..1]);
        high.max_concurrency = Some(11);
        assert_eq!(kind(f.state.plan_command(high).await), "Validation");

        let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
        assert_eq!(plan.targets.len(), 2);
        let cancelled = f.state.cancel_command(&run.run_id, None).await.unwrap();
        assert_eq!(cancelled.state, "CancelRequested");
        assert_eq!(f.aws.exec_calls().cancel_command, 1);
        // A node that is not a target of the run is refused before AWS.
        assert_eq!(
            kind(
                f.state
                    .cancel_command(&run.run_id, Some(vec![ids[5].clone()]))
                    .await
            ),
            "Validation"
        );
        assert_eq!(f.aws.exec_calls().cancel_command, 1);
        // The audit chain verifies after the whole flow.
        assert!(f.state.verify_audit().await.unwrap().ok);
        let audit = common::read_dir_text(&f.audit_dir);
        for action in [
            "execute_mode_changed",
            "plan_created",
            "execute_confirmed",
            "command_sent",
            "cancel_requested",
        ] {
            assert!(audit.contains(action), "audit has {action}");
        }
        assert!(
            !audit.contains("systemctl status nginx"),
            "no script text in the audit file"
        );
    });
}

#[test]
fn canary_secrets_in_script_and_output_reach_no_payload_and_no_file() {
    common::run(async {
        let f = fixture("exec-canary", &[], &[]);
        let ids = f.ready().await;
        f.aws
            .set_output(&common::leaky_text(), &common::leaky_text());
        f.state.set_execute_mode(true).await.unwrap();
        let mut req = request(&ids[..1]);
        req.commands = format!("echo {}", common::leaky_text());
        let plan = f.state.plan_command(req).await.unwrap();
        let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
        let out = f
            .state
            .get_invocation_output(&run.run_id, &ids[0])
            .await
            .unwrap();
        let polled = f.state.poll_command(&run.run_id).await.unwrap();
        let payloads = [
            serde_json::to_string(&plan).unwrap(),
            serde_json::to_string(&run).unwrap(),
            serde_json::to_string(&out).unwrap(),
            serde_json::to_string(&polled).unwrap(),
        ]
        .join("\n");
        assert_eq!(common::find_canaries(&payloads), Vec::<&str>::new());
        let on_disk = common::read_dir_text(&f.audit_dir);
        assert_eq!(common::find_canaries(&on_disk), Vec::<&str>::new());
        assert!(!out.stdout.is_empty(), "output is shown, redacted");
    });
}
#[test]
fn any_command_document_is_listed_planned_and_executed_in_demo_mode() {
    let f = fixture("any-document", &[], &[]);
    common::run(async {
        let ids = f.ready().await;
        let amazon = f
            .state
            .command_list_documents("amazon", "", None)
            .await
            .unwrap();
        assert!(amazon.items.iter().any(|d| d.name == "AWS-UpdateSSMAgent"));
        assert!(f
            .state
            .command_list_documents("mine", "", None)
            .await
            .is_err());
        assert!(f
            .state
            .command_describe_document("bad name", "$DEFAULT")
            .await
            .is_err());
        let doc = f
            .state
            .command_describe_document("AWS-UpdateSSMAgent", "$DEFAULT")
            .await
            .unwrap();
        assert!(doc.parameters.iter().any(|p| p.name == "allowDowngrade"));
        let request = |params: Vec<(&str, &str)>| DocumentPlanRequest {
            document: "AWS-UpdateSSMAgent".to_owned(),
            version: "$DEFAULT".to_owned(),
            node_ids: ids.iter().take(2).cloned().collect(),
            parameters: params
                .into_iter()
                .map(|(name, value)| AutomationParamInput {
                    name: name.to_owned(),
                    value: value.to_owned(),
                })
                .collect(),
            max_concurrency: None,
            max_errors: None,
            timeout_seconds: None,
        };
        let off = f.state.plan_document(request(vec![])).await.unwrap_err();
        assert_eq!(off.kind, "ExecuteModeOff");
        f.state.set_execute_mode(true).await.unwrap();
        let bad = f
            .state
            .plan_document(request(vec![("allowDowngrade", "maybe")]))
            .await
            .unwrap_err();
        assert_eq!(bad.kind, "Validation");
        let plan = f
            .state
            .plan_document(request(vec![("allowDowngrade", "false")]))
            .await
            .unwrap();
        assert_eq!(plan.document_name, "AWS-UpdateSSMAgent");
        assert_eq!(plan.document_version, "3");
        assert_eq!(plan.effect_class, "Unknown");
        let run = f.state.execute_plan(&plan.plan_id).await.unwrap();
        assert_eq!(run.document_name, "AWS-UpdateSSMAgent");
    });
}
