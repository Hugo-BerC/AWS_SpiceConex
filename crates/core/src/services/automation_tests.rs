#![allow(clippy::unwrap_used, clippy::expect_used)]
//! M20: `AutomationService` against `FakeAws` with the demo Automation data. No AWS call.
use super::audit::AuditService;
use super::automation::{AutomationPlanInput, AutomationService};
use super::context::ContextService;
use super::fleet::FleetService;
use super::remote_exec::RemoteExecService;
use crate::domain::audit::{verify_chain, AuditAction, Outcome};
use crate::domain::patterns::ContextPatterns;
use crate::error::{AppError, ErrorKind};
use crate::fakes::{
    FakeAws, FakeClock, FakeCredentials, MemoryAudit, DEMO_DOC_PATCH, DEMO_DOC_RESTART,
    DEMO_EXEC_CHILD, DEMO_EXEC_FAILED, DEMO_EXEC_RUNNING,
};
use crate::ports::{Identity, ProfileInfo, ProfileKind};
use std::sync::Arc;
use time::{Duration, OffsetDateTime};

type Ctx = ContextService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
type Exec = RemoteExecService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
type Svc = AutomationService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

const SECRET_VALUE: &str = "value-marker-4417";
const INSTANCE: &str = "i-0123456789abcdef0";

struct Rig {
    aws: Arc<FakeAws>,
    sink: Arc<MemoryAudit>,
    clock: Arc<FakeClock>,
    ctx: Arc<Ctx>,
    exec: Arc<Exec>,
    svc: Svc,
}

fn rig(read_only: bool) -> Rig {
    let aws = Arc::new(FakeAws::new(Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
    }));
    aws.use_demo_automation();
    let creds = Arc::new(FakeCredentials::new(vec![
        ProfileInfo {
            name: "dev".to_owned(),
            kind: ProfileKind::Sso,
        },
        ProfileInfo {
            name: "other".to_owned(),
            kind: ProfileKind::Sso,
        },
    ]));
    let sink = Arc::new(MemoryAudit::new());
    let clock = Arc::new(FakeClock::new(
        OffsetDateTime::UNIX_EPOCH + Duration::days(1),
    ));
    let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
    let patterns = ContextPatterns {
        production: Vec::new(),
        read_only: if read_only {
            vec!["dev".to_owned()]
        } else {
            Vec::new()
        },
    };
    let ctx = Arc::new(ContextService::new(
        aws.clone(),
        creds,
        audit.clone(),
        clock.clone(),
        patterns,
    ));
    let fleet = Arc::new(FleetService::new(aws.clone()));
    let exec = Arc::new(RemoteExecService::new(
        ctx.clone(),
        fleet,
        aws.clone(),
        audit.clone(),
        clock.clone(),
    ));
    let svc = AutomationService::new(ctx.clone(), exec.clone(), aws.clone(), audit, clock.clone());
    Rig {
        aws,
        sink,
        clock,
        ctx,
        exec,
        svc,
    }
}

async fn ready(on: bool) -> Rig {
    let r = rig(false);
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    if on {
        r.exec.set_execute_mode(true).await.unwrap();
    }
    r
}

fn restart_input(role: &str) -> AutomationPlanInput {
    AutomationPlanInput {
        document: DEMO_DOC_RESTART.to_owned(),
        version: "$DEFAULT".to_owned(),
        parameters: vec![
            ("InstanceId".to_owned(), INSTANCE.to_owned()),
            ("AutomationAssumeRole".to_owned(), role.to_owned()),
        ],
    }
}

fn patch_input(operation: &str) -> AutomationPlanInput {
    AutomationPlanInput {
        document: DEMO_DOC_PATCH.to_owned(),
        version: "$LATEST".to_owned(),
        parameters: vec![
            ("Operation".to_owned(), operation.to_owned()),
            ("RebootOption".to_owned(), "NoReboot".to_owned()),
            ("Environments".to_owned(), format!("dev\n{SECRET_VALUE}")),
        ],
    }
}

fn actions(r: &Rig) -> Vec<AuditAction> {
    r.sink.snapshot().iter().map(|x| x.entry.action).collect()
}

#[tokio::test]
async fn documents_are_listed_by_owner_with_search_and_pages() {
    let r = ready(false).await;
    let own = r.svc.list_documents("self", "", None).await.unwrap();
    let names: Vec<_> = own.items.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, [DEMO_DOC_RESTART, DEMO_DOC_PATCH]);
    let amazon = r.svc.list_documents("amazon", "", None).await.unwrap();
    assert_eq!(amazon.items.len(), 3);
    // Shared with me: another account's documents only, as an ARN.
    let shared = r.svc.list_documents("shared", "", None).await.unwrap();
    assert_eq!(shared.items.len(), 1);
    assert!(shared.items[0]
        .api_name
        .starts_with("arn:aws:ssm:us-east-1:210987654321:document/"));
    let all = r.svc.list_documents("all", "", None).await.unwrap();
    assert_eq!(all.items.len(), 6);
    let found = r.svc.list_documents("self", "PATCH", None).await.unwrap();
    assert_eq!(found.items.len(), 1);
    // Without a search one call reads one page; the caller follows the token to the end.
    r.aws.set_automation_page_size(1);
    let mut token: Option<String> = None;
    let (mut seen, mut calls) = (0, 0);
    loop {
        let page = r
            .svc
            .list_documents("all", "", token.as_deref())
            .await
            .unwrap();
        calls += 1;
        seen += page.items.len();
        token = page.next_token;
        if token.is_none() {
            break;
        }
    }
    assert_eq!((seen, calls), (6, 6));
    // A search spans all pages: the Amazon patch runbooks are found.
    let searched = r.svc.list_documents("amazon", "patch", None).await.unwrap();
    let names: Vec<_> = searched.items.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(
        names,
        ["AWS-PatchInstanceWithRollback", "AWS-PatchAsgInstance"]
    );
    assert!(r.svc.list_documents("everyone", "", None).await.is_err());
}

#[tokio::test]
async fn describe_reads_the_schema_and_degrades_without_get_document() {
    let r = ready(false).await;
    let d = r
        .svc
        .describe_document(DEMO_DOC_RESTART, "$DEFAULT")
        .await
        .unwrap();
    assert_eq!(d.version, "2");
    assert!(d.assume_role_declared);
    assert_eq!(d.parameters[0].name, "AutomationAssumeRole");
    assert!(d.parameters[0].allowed_pattern.is_some());
    assert!(!d.schema_limited);
    let kinds: Vec<_> = d.parameters.iter().map(|p| p.kind.as_str()).collect();
    assert_eq!(kinds, ["string", "boolean", "instance_id"]);
    r.aws.set_automation_error(
        "ssm:GetDocument",
        Some(AppError::access_denied("ssm:GetDocument", "x")),
    );
    let d = r
        .svc
        .describe_document(DEMO_DOC_PATCH, "$DEFAULT")
        .await
        .unwrap();
    assert!(d.schema_limited);
    assert!(d.parameters.iter().all(|p| p.allowed_values.is_empty()));
}

#[tokio::test]
async fn plan_needs_execute_mode_and_a_writable_context() {
    let r = ready(false).await;
    let e = r.svc.plan(&restart_input("")).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ExecuteModeOff);
    let ro = rig(true);
    ro.ctx.select_context("dev", "us-east-1").await.unwrap();
    let e = ro.svc.plan(&restart_input("")).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ReadOnlyContext);
    assert!(ro
        .svc
        .execute("0a1b2c3d-0000-4000-8000-0123456789ab")
        .await
        .is_err());
}

#[tokio::test]
async fn plan_resolves_the_version_and_validates_parameters() {
    let r = ready(true).await;
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    assert_eq!(p.document_version, "2");
    assert_eq!(p.mode, "Auto");
    assert!(p.assume_role_declared);
    assert_eq!(p.assume_role, None);
    assert_eq!(p.expires_in_seconds, 300);
    assert_eq!(p.client_token.len(), 36);
    let role = "arn:aws:iam::123456789012:role/AutomationRole";
    let p = r.svc.plan(&restart_input(role)).await.unwrap();
    assert_eq!(p.assume_role.as_deref(), Some(role));
    let force = p.parameters.iter().find(|q| q.name == "Force").unwrap();
    assert!(force.from_default);
    // Pattern of the role parameter.
    let e = r.svc.plan(&restart_input("not-an-arn")).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    // Allowed values, a required parameter, a list and the review showing values in full.
    assert!(r.svc.plan(&patch_input("Delete")).await.is_err());
    let mut missing = patch_input("Scan");
    missing.parameters.retain(|(n, _)| n != "RebootOption");
    assert!(r
        .svc
        .plan(&missing)
        .await
        .unwrap_err()
        .user_message
        .contains("RebootOption"));
    let ok = r.svc.plan(&patch_input("Install")).await.unwrap();
    let envs = ok
        .parameters
        .iter()
        .find(|q| q.name == "Environments")
        .unwrap();
    assert_eq!(envs.values, ["dev", SECRET_VALUE]);
    assert_ne!(ok.client_token, p.client_token);
}

#[tokio::test]
async fn plans_expire_after_five_minutes_and_are_single_use() {
    let r = ready(true).await;
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    r.clock.advance(Duration::minutes(5));
    assert_eq!(
        r.svc.execute(&p.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanExpired
    );
    // Single use: gone even after a failure.
    assert_eq!(
        r.svc.execute(&p.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanNotFound
    );
    assert!(r.aws.automation_starts().is_empty());
}

#[tokio::test]
async fn execute_audits_first_and_never_stores_values() {
    let r = ready(true).await;
    let p = r.svc.plan(&patch_input("Scan")).await.unwrap();
    let out = r.svc.execute(&p.plan_id).await.unwrap();
    let id = out.execution_id.unwrap();
    assert!(!out.retried);
    let starts = r.aws.automation_starts();
    assert_eq!(starts.len(), 1);
    assert_eq!(starts[0].document_version, "2");
    assert_eq!(starts[0].client_token, p.client_token);
    let acts = actions(&r);
    let i = acts
        .iter()
        .position(|a| *a == AuditAction::ExecuteConfirmed)
        .unwrap();
    assert_eq!(acts[i + 1], AuditAction::CommandSent);
    let records = r.sink.snapshot();
    let sent = records
        .iter()
        .find(|x| x.entry.action == AuditAction::CommandSent)
        .unwrap();
    assert_eq!(sent.entry.session_id.as_deref(), Some(id.as_str()));
    let exec = sent.entry.exec.clone().unwrap();
    assert_eq!(
        exec.parameter_names,
        ["Environments", "Operation", "RebootOption"]
    );
    assert_eq!(exec.document_version.as_deref(), Some("2"));
    let text = serde_json::to_string(&records).unwrap();
    assert!(!text.contains(SECRET_VALUE));
    assert!(verify_chain(&records).is_ok());
}

#[tokio::test]
async fn audit_failure_sends_nothing() {
    let r = ready(true).await;
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    r.sink.set_failing(true);
    let e = r.svc.execute(&p.plan_id).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuditUnavailable);
    assert!(r.aws.automation_starts().is_empty());
}

#[tokio::test]
async fn a_network_failure_is_retried_once_with_the_same_token() {
    let r = ready(true).await;
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    // The first request reached AWS, the response was lost.
    r.aws
        .push_start_automation_failure(AppError::network("reset"), true);
    let out = r.svc.execute(&p.plan_id).await.unwrap();
    assert!(out.retried);
    let starts = r.aws.automation_starts();
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[0].client_token, starts[1].client_token);
    assert!(out.execution_id.is_some());
    // Two failures in a row: outcome unknown, no third attempt.
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    r.aws
        .push_start_automation_failure(AppError::network("a"), false);
    r.aws
        .push_start_automation_failure(AppError::network("b"), false);
    let out = r.svc.execute(&p.plan_id).await.unwrap();
    assert!(out.outcome_unknown && out.execution_id.is_none());
    assert_eq!(r.aws.automation_starts().len(), 4);
    // A refusal is not retried.
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    r.aws.push_start_automation_failure(
        AppError::access_denied("ssm:StartAutomationExecution", "x"),
        false,
    );
    assert_eq!(
        r.svc.execute(&p.plan_id).await.unwrap_err().kind,
        ErrorKind::AccessDenied
    );
    assert_eq!(r.aws.automation_starts().len(), 5);
}

#[tokio::test]
async fn monitor_polls_on_schedule_until_terminal_and_audits_the_end() {
    let r = ready(true).await;
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    let id = r
        .svc
        .execute(&p.plan_id)
        .await
        .unwrap()
        .execution_id
        .unwrap();
    let v = r.svc.poll(&id).await.unwrap();
    assert_eq!(v.status, "InProgress");
    assert!(!v.terminal);
    assert_eq!(v.steps.len(), 1);
    // Too early: the stored view, no call.
    let again = r.svc.poll(&id).await.unwrap();
    assert_eq!(again.calls, v.calls);
    r.clock.advance(Duration::seconds(3));
    let done = r.svc.poll(&id).await.unwrap();
    assert_eq!(done.status, "Success");
    assert!(done.terminal);
    let finished: Vec<_> = r
        .sink
        .snapshot()
        .into_iter()
        .filter(|x| x.entry.action == AuditAction::ExecutionFinished)
        .collect();
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0].entry.outcome, Outcome::Success);
    r.clock.advance(Duration::seconds(30));
    let calls = done.calls;
    assert_eq!(r.svc.poll(&id).await.unwrap().calls, calls);
}

#[tokio::test]
async fn failed_steps_child_executions_and_panel_errors_are_shown() {
    let r = ready(false).await;
    let failed = r.svc.poll(DEMO_EXEC_FAILED).await.unwrap();
    assert_eq!(failed.chip, "failed");
    assert!(failed.failure_message.is_some());
    let step = failed.steps.iter().find(|s| s.status == "Failed").unwrap();
    assert!(step
        .failure_message
        .as_deref()
        .unwrap()
        .contains("did not return"));
    let child = r.svc.poll(DEMO_EXEC_CHILD).await.unwrap();
    assert_eq!(child.parent_execution_id.as_deref(), Some(DEMO_EXEC_FAILED));
    r.aws.set_automation_error(
        "ssm:DescribeAutomationStepExecutions",
        Some(AppError::access_denied(
            "ssm:DescribeAutomationStepExecutions",
            "x",
        )),
    );
    let running = r.svc.poll(DEMO_EXEC_RUNNING).await.unwrap();
    assert_eq!(running.status, "InProgress");
    assert!(running.steps_error.is_some());
    // The running demo execution advances over polls.
    r.aws
        .set_automation_error("ssm:DescribeAutomationStepExecutions", None);
    for _ in 0..3 {
        r.clock.advance(Duration::seconds(20));
        r.svc.poll(DEMO_EXEC_RUNNING).await.unwrap();
    }
    assert_eq!(
        r.svc.poll(DEMO_EXEC_RUNNING).await.unwrap().status,
        "Success"
    );
}

#[tokio::test]
async fn recent_executions_are_filtered() {
    let r = ready(false).await;
    let all = r
        .svc
        .list_executions(None, None, false, None)
        .await
        .unwrap();
    assert_eq!(all.items.len(), 4);
    let problems = r.svc.list_executions(None, None, true, None).await.unwrap();
    assert!(problems.items.iter().all(|e| e.status == "Failed"));
    let ok = r
        .svc
        .list_executions(Some("Success"), None, false, None)
        .await
        .unwrap();
    assert!(ok.items.iter().all(|e| e.status == "Success"));
    let by_doc = r
        .svc
        .list_executions(None, Some("SpiceConex-Demo-Patch"), false, None)
        .await
        .unwrap();
    assert_eq!(by_doc.items.len(), 1);
    assert!(r
        .svc
        .list_executions(Some("Bogus"), None, false, None)
        .await
        .is_err());
    assert!(r
        .svc
        .list_executions(None, Some("a b"), false, None)
        .await
        .is_err());
    r.aws.set_automation_error(
        "ssm:DescribeAutomationExecutions",
        Some(AppError::access_denied(
            "ssm:DescribeAutomationExecutions",
            "x",
        )),
    );
    let e = r
        .svc
        .list_executions(None, None, false, None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::AccessDenied);
    // The rest keeps working.
    assert!(r.svc.list_documents("self", "", None).await.is_ok());
}

#[tokio::test]
async fn stop_is_a_cancel_request_until_aws_reports_the_end() {
    let r = ready(false).await;
    assert!(
        r.svc.stop(DEMO_EXEC_RUNNING).await.is_err(),
        "not opened yet"
    );
    r.svc.poll(DEMO_EXEC_RUNNING).await.unwrap();
    let v = r.svc.stop(DEMO_EXEC_RUNNING).await.unwrap();
    assert!(v.cancel_requested);
    assert_eq!(r.aws.automation_stops(), [DEMO_EXEC_RUNNING]);
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll(DEMO_EXEC_RUNNING).await.unwrap();
    assert_eq!(v.status, "Cancelling");
    assert!(v.cancel_requested);
    r.clock.advance(Duration::seconds(5));
    let v = r.svc.poll(DEMO_EXEC_RUNNING).await.unwrap();
    assert_eq!(v.status, "Cancelled");
    assert!(!v.cancel_requested);
    assert!(
        r.svc.stop(DEMO_EXEC_RUNNING).await.is_err(),
        "already finished"
    );
    let acts = actions(&r);
    assert_eq!(
        acts.iter()
            .filter(|a| **a == AuditAction::CancelRequested)
            .count(),
        2
    );
}

#[tokio::test]
async fn a_context_switch_clears_plans_and_opened_executions() {
    let r = ready(true).await;
    let p = r.svc.plan(&restart_input("")).await.unwrap();
    r.svc.poll(DEMO_EXEC_RUNNING).await.unwrap();
    r.ctx.select_context("other", "us-east-1").await.unwrap();
    assert_eq!(
        r.svc.execute(&p.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanNotFound
    );
    assert!(r.svc.stop(DEMO_EXEC_RUNNING).await.is_err());
    // Execute mode went off with the switch.
    assert_eq!(
        r.svc.plan(&restart_input("")).await.unwrap_err().kind,
        ErrorKind::ExecuteModeOff
    );
}

#[test]
fn canary_secrets_in_failure_text_and_outputs_are_redacted() {
    use super::automation::execution_view;
    use crate::fakes::{CANARY_ACCESS_KEY_ID, CANARY_SECRET_KEY, CANARY_SESSION_TOKEN};
    use crate::ports::AutomationExecution;
    let text = format!(
        "key {CANARY_ACCESS_KEY_ID} SecretAccessKey={CANARY_SECRET_KEY} SessionToken={CANARY_SESSION_TOKEN}"
    );
    let e = AutomationExecution {
        execution_id: "0aaaaaaa-0000-4000-8000-000000000001".to_owned(),
        status: "Failed".to_owned(),
        failure_message: Some(text.clone()),
        executed_by: Some(text.clone()),
        outputs: std::collections::BTreeMap::from([("out".to_owned(), vec![text.clone()])]),
        ..AutomationExecution::default()
    };
    let shown = serde_json::to_string(&execution_view(&e)).unwrap();
    for c in [
        CANARY_ACCESS_KEY_ID,
        CANARY_SECRET_KEY,
        CANARY_SESSION_TOKEN,
    ] {
        assert!(!shown.contains(c), "{c} leaked");
    }
}
