#![allow(clippy::unwrap_used, clippy::expect_used)]
//! M8 phase 2: `RemoteExecService` against `FakeAws`. No AWS call, no credential, no process.
use super::audit::AuditService;
use super::context::ContextService;
use super::fleet::FleetService;
use super::remote_exec::{
    ConnectivityPlanInput, DocumentPlanInput, PatchPlanInput, PlanInput, RemoteExecService,
    NOT_FOUND_TEXT,
};
use crate::domain::audit::{verify_chain, AuditAction, AuditRecord, Outcome};
use crate::domain::connectivity::ConnectivityKind;
use crate::domain::fleet_inputs::{Ec2Instance, SsmInstance};
use crate::domain::patterns::ContextPatterns;
use crate::domain::readiness::PingStatus;
use crate::domain::remote_exec::{
    DocumentClass, ExcludeReason, InvocationState, ModeStatus, RunState, INVOCATION_DOES_NOT_EXIST,
};
use crate::error::{AppError, ErrorKind};
use crate::fakes::{
    ExecOp, FakeAws, FakeClock, FakeCredentials, MemoryAudit, CANARY_ACCESS_KEY_ID,
    CANARY_SECRET_KEY, CANARY_SESSION_TOKEN,
};
use crate::ports::{CommandInfo, Identity, ProfileInfo, ProfileKind};
use std::collections::BTreeMap;
use std::sync::Arc;
use time::{Duration, OffsetDateTime};

type Ctx = ContextService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
type Svc = RemoteExecService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

const SCRIPT_MARKER: &str = "echo script-marker-7731";
const OFFLINE: usize = 100;
const WINDOWS: usize = 101;
const UNMANAGED: usize = 102;

struct Rig {
    aws: Arc<FakeAws>,
    sink: Arc<MemoryAudit>,
    clock: Arc<FakeClock>,
    ctx: Arc<Ctx>,
    fleet: Arc<FleetService<FakeAws>>,
    svc: Svc,
}

fn id(i: usize) -> String {
    format!("i-{i:017x}")
}

fn ssm(i: usize, ping: PingStatus, platform: &str) -> SsmInstance {
    SsmInstance {
        id: id(i),
        ping,
        agent_version: None,
        platform: Some(platform.to_owned()),
        computer_name: None,
        ip_address: None,
        ..Default::default()
    }
}

fn fleet_nodes() -> Vec<SsmInstance> {
    let mut v: Vec<SsmInstance> = (0..60)
        .map(|i| ssm(i, PingStatus::Online, "Linux"))
        .collect();
    v.push(ssm(OFFLINE, PingStatus::ConnectionLost, "Linux"));
    v.push(ssm(WINDOWS, PingStatus::Online, "Windows"));
    v
}

fn pages(nodes: &[SsmInstance]) -> Vec<Vec<SsmInstance>> {
    nodes.chunks(50).map(<[SsmInstance]>::to_vec).collect()
}

fn aws_fixture() -> FakeAws {
    let mut aws = FakeAws::new(Identity {
        account_id: "123456789012".to_owned(),
        principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".to_owned(),
    });
    let nodes = fleet_nodes();
    aws.ec2_instances = nodes
        .iter()
        .map(|s| Ec2Instance {
            id: s.id.clone(),
            state: "running".to_owned(),
            private_ip: Some("10.0.0.1".to_owned()),
            tags: BTreeMap::from([("Name".to_owned(), format!("node-{}", &s.id[2..]))]),
            ..Default::default()
        })
        .chain([Ec2Instance {
            id: id(UNMANAGED),
            state: "running".to_owned(),
            private_ip: None,
            tags: BTreeMap::new(),
            ..Default::default()
        }])
        .collect();
    aws.ssm_pages = pages(&nodes);
    aws
}

fn rig_with(patterns: ContextPatterns) -> Rig {
    let aws = Arc::new(aws_fixture());
    let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
        name: "dev".to_owned(),
        kind: ProfileKind::Sso,
    }]));
    let sink = Arc::new(MemoryAudit::new());
    let clock = Arc::new(FakeClock::new(
        OffsetDateTime::UNIX_EPOCH + Duration::days(1),
    ));
    let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
    let ctx = Arc::new(ContextService::new(
        aws.clone(),
        creds,
        audit.clone(),
        clock.clone(),
        patterns,
    ));
    let fleet = Arc::new(FleetService::new(aws.clone()));
    let svc = RemoteExecService::new(
        ctx.clone(),
        fleet.clone(),
        aws.clone(),
        audit,
        clock.clone(),
    );
    Rig {
        aws,
        sink,
        clock,
        ctx,
        fleet,
        svc,
    }
}

fn patterns(production: bool, read_only: bool) -> ContextPatterns {
    let v = |on: bool| {
        if on {
            vec!["dev".to_owned()]
        } else {
            Vec::new()
        }
    };
    ContextPatterns {
        production: v(production),
        read_only: v(read_only),
    }
}

async fn ready(production: bool, read_only: bool) -> Rig {
    let r = rig_with(patterns(production, read_only));
    r.ctx.select_context("dev", "us-east-1").await.unwrap();
    r.fleet.load(&r.ctx).await.unwrap();
    r
}

async fn ready_on() -> Rig {
    let r = ready(false, false).await;
    r.svc.set_execute_mode(true).await.unwrap();
    r
}

fn input(ids: &[usize]) -> PlanInput {
    PlanInput {
        document: "shell".to_owned(),
        node_ids: ids.iter().map(|i| id(*i)).collect(),
        commands: SCRIPT_MARKER.to_owned(),
        max_concurrency: None,
        max_errors: None,
        timeout_seconds: None,
    }
}

fn actions(r: &Rig) -> Vec<AuditAction> {
    r.sink.snapshot().iter().map(|x| x.entry.action).collect()
}

fn records(r: &Rig, a: AuditAction) -> Vec<AuditRecord> {
    r.sink
        .snapshot()
        .into_iter()
        .filter(|x| x.entry.action == a)
        .collect()
}

async fn plan_and_run(r: &Rig, ids: &[usize]) -> String {
    let plan = r.svc.plan_command(&input(ids)).await.unwrap();
    r.svc.execute_plan(&plan.plan_id).await.unwrap().run_id
}

fn zero_exec_calls(r: &Rig) -> bool {
    let c = r.aws.exec_calls();
    c.describe_document + c.send_command + c.list_commands + c.cancel_command == 0
}

// ---------------------------------------------------------------- requirement 1

#[tokio::test]
async fn mode_is_off_at_start_and_after_every_context_switch() {
    let r = ready(false, false).await;
    assert_eq!(r.svc.execute_mode_status().await, ModeStatus::Off);
    let e = r.svc.plan_command(&input(&[0])).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ExecuteModeOff);
    assert!(zero_exec_calls(&r));
    for region in ["eu-west-1", "us-east-2", "us-west-2"] {
        r.svc.set_execute_mode(true).await.unwrap();
        assert!(matches!(
            r.svc.execute_mode_status().await,
            ModeStatus::On { .. }
        ));
        r.ctx.select_context("dev", region).await.unwrap();
        assert_eq!(r.svc.execute_mode_status().await, ModeStatus::Off);
        let e = r.svc.plan_command(&input(&[0])).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::ExecuteModeOff);
    }
    assert!(zero_exec_calls(&r));
    let changes = records(&r, AuditAction::ExecuteModeChanged);
    let modes: Vec<_> = changes
        .iter()
        .filter_map(|c| c.entry.exec.as_ref().and_then(|e| e.mode.clone()))
        .collect();
    assert_eq!(
        modes,
        [
            "on",
            "context_changed",
            "on",
            "context_changed",
            "on",
            "context_changed"
        ]
    );
}

#[tokio::test]
async fn mode_expires_at_900_and_300_seconds() {
    for (production, ttl) in [(false, 900), (true, 300)] {
        let r = ready(production, false).await;
        r.svc.set_execute_mode(true).await.unwrap();
        r.clock.advance(Duration::seconds(ttl - 1));
        assert_eq!(
            r.svc.execute_mode_status().await,
            ModeStatus::On { seconds_left: 1 }
        );
        r.clock.advance(Duration::seconds(1));
        assert_eq!(r.svc.execute_mode_status().await, ModeStatus::Off);
        let modes: Vec<_> = records(&r, AuditAction::ExecuteModeChanged)
            .iter()
            .filter_map(|c| c.entry.exec.as_ref().and_then(|e| e.mode.clone()))
            .collect();
        assert_eq!(modes, ["on", "expired"]);
    }
}

#[tokio::test]
async fn enabling_is_audited_first_and_fails_closed() {
    let r = ready(false, false).await;
    r.sink.set_failing(true);
    let e = r.svc.set_execute_mode(true).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuditUnavailable);
    assert_eq!(r.svc.execute_mode_status().await, ModeStatus::Off);
    r.sink.set_failing(false);
    r.svc.set_execute_mode(true).await.unwrap();
    // Turning off with a failing sink still turns it off and raises a warning.
    r.sink.set_failing(true);
    assert_eq!(
        r.svc.set_execute_mode(false).await.unwrap(),
        ModeStatus::Off
    );
    assert_eq!(r.svc.execute_mode_status().await, ModeStatus::Off);
    assert_eq!(r.svc.take_warnings().len(), 1);
}

#[tokio::test]
async fn read_only_context_refuses_every_execute_operation() {
    let r = ready(false, true).await;
    let base = r.aws.call_log().len();
    let some_run = "00000000-0000-4000-8000-000000000001";
    let errs = [
        r.svc.set_execute_mode(true).await.unwrap_err(),
        r.svc.plan_command(&input(&[0])).await.unwrap_err(),
        r.svc.execute_plan(some_run).await.unwrap_err(),
        r.svc.cancel_command(some_run, None).await.unwrap_err(),
    ];
    assert!(
        errs.iter().all(|e| e.kind == ErrorKind::ReadOnlyContext),
        "{errs:?}"
    );
    assert_eq!(r.aws.call_log().len(), base, "0 AWS calls");
}

#[tokio::test]
async fn a_new_service_starts_off() {
    let r = ready_on().await;
    let fresh = RemoteExecService::new(
        r.ctx.clone(),
        r.fleet.clone(),
        r.aws.clone(),
        Arc::new(AuditService::new(r.sink.clone(), r.clock.clone())),
        r.clock.clone(),
    );
    assert_eq!(fresh.execute_mode_status().await, ModeStatus::Off);
}

#[tokio::test]
async fn mode_off_before_execute_sends_nothing_but_monitoring_continues() {
    let r = ready_on().await;
    let plan = r.svc.plan_command(&input(&[0])).await.unwrap();
    r.svc.set_execute_mode(false).await.unwrap();
    let e = r.svc.execute_plan(&plan.plan_id).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ExecuteModeOff);
    assert_eq!(r.aws.exec_calls().send_command, 0);
    // A command already sent keeps being monitored after the mode ended.
    r.svc.set_execute_mode(true).await.unwrap();
    let run = plan_and_run(&r, &[0]).await;
    r.clock.advance(Duration::seconds(1000));
    assert_eq!(r.svc.execute_mode_status().await, ModeStatus::Off);
    r.svc.poll_command(&run).await.unwrap();
    assert_eq!(r.aws.exec_calls().list_commands, 1);
}

// ---------------------------------------------------------------- requirement 2

#[tokio::test]
async fn plan_resolves_document_and_builds_the_review_model() {
    let r = ready(false, false).await;
    r.svc.set_execute_mode(true).await.unwrap();
    let mut inp = input(&[0, 1, OFFLINE, WINDOWS]);
    inp.max_concurrency = Some(7);
    inp.max_errors = Some(2);
    inp.timeout_seconds = Some(90);
    let v = r.svc.plan_command(&inp).await.unwrap();
    assert_eq!(v.account_id, "123456789012");
    assert_eq!(v.region, "us-east-1");
    assert!(v.principal_arn.ends_with("alice"));
    assert!(!v.production);
    assert_eq!(v.document_name, "AWS-RunShellScript");
    assert_eq!(v.document_version, "7");
    assert_eq!(v.document_hash_type, "Sha256");
    assert_eq!(v.document_hash.len(), 64);
    assert_eq!(v.platform_types, ["Linux"]);
    assert_eq!(v.parameters[0].name, "commands");
    assert_eq!(v.parameters[0].values, [SCRIPT_MARKER]);
    assert_eq!(v.targets.len(), 2);
    assert!(v.targets[0]
        .name
        .as_deref()
        .is_some_and(|n| n.starts_with("node-")));
    assert_eq!(v.excluded.len(), 2);
    assert_eq!(
        (
            v.limits.max_concurrency,
            v.limits.max_errors,
            v.limits.timeout_seconds
        ),
        (7, 2, 90)
    );
    assert_eq!(v.expires_in_seconds, 300);
    assert_eq!(v.comment.len(), 19);
    assert!(v.cancel_text.contains("no guarantee"));
    assert!(v.delivery_timeout_text.contains("Delivery timeout"));
    let json = serde_json::to_string(&v).unwrap();
    for key in [
        "account_id",
        "region",
        "principal_arn",
        "production",
        "document_version",
        "document_hash",
        "effect_class",
        "parameters",
        "targets",
        "excluded",
        "limits",
    ] {
        assert!(json.contains(&format!("\"{key}\"")), "{key}");
    }
    assert!(json.contains("arbitrary_code"));
    assert_eq!(r.aws.exec_calls().describe_document, 1);
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn plan_rejects_bad_input_with_no_aws_call() {
    let r = ready_on().await;
    let base = r.aws.call_log().len();
    let mut bad: Vec<PlanInput> = Vec::new();
    for doc in ["AWS-RunShellScript", "", &"a".repeat(129)] {
        bad.push(PlanInput {
            document: doc.to_owned(),
            ..input(&[0])
        });
    }
    bad.push(input(&[]));
    bad.push(input(&(0..51).collect::<Vec<_>>()));
    bad.push(PlanInput {
        node_ids: vec!["nope".to_owned()],
        ..input(&[0])
    });
    bad.push(PlanInput {
        node_ids: vec![id(5000)],
        ..input(&[0])
    }); // not in the fleet
    for commands in ["", "a\0b", &"x\n".repeat(101), &"a".repeat(32 * 1024 + 1)] {
        bad.push(PlanInput {
            commands: commands.to_owned(),
            ..input(&[0])
        });
    }
    for (c, e, t) in [
        (Some(0), None, None),
        (Some(51), None, None),
        (None, Some(2), None),
        (None, None, Some(29)),
        (None, None, Some(2_592_001)),
    ] {
        bad.push(PlanInput {
            max_concurrency: c,
            max_errors: e,
            timeout_seconds: t,
            ..input(&[0])
        });
    }
    for inp in &bad {
        let e = r.svc.plan_command(inp).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Validation, "{inp:?}");
    }
    assert_eq!(r.aws.call_log().len(), base, "0 AWS calls");
}

#[tokio::test]
async fn production_caps_concurrency_at_ten_without_override() {
    let r = ready(true, false).await;
    r.svc.set_execute_mode(true).await.unwrap();
    let mut inp = input(&[0]);
    inp.max_concurrency = Some(11);
    assert_eq!(
        r.svc.plan_command(&inp).await.unwrap_err().kind,
        ErrorKind::Validation
    );
    inp.max_concurrency = Some(10);
    let v = r.svc.plan_command(&inp).await.unwrap();
    assert!(v.production);
    assert_eq!(v.matched_pattern.as_deref(), Some("dev"));
}

#[tokio::test]
async fn plan_uses_numeric_version_and_refuses_unusable_documents() {
    let r = ready_on().await;
    for _ in 0..10 {
        let v = r.svc.plan_command(&input(&[0])).await.unwrap();
        r.svc.execute_plan(&v.plan_id).await.unwrap();
    }
    for req in r.aws.send_requests() {
        assert_eq!(req.document_version, "7");
        assert_ne!(req.document_version, "$LATEST");
        assert_ne!(req.document_version, "$DEFAULT");
    }
    for (status, ty, version) in [
        ("Inactive", "Command", "7"),
        ("Active", "Automation", "7"),
        ("Active", "Command", "$LATEST"),
    ] {
        let mut d = crate::ports::DocumentInfo {
            name: "AWS-RunShellScript".to_owned(),
            version: version.to_owned(),
            hash: "h".repeat(64),
            hash_type: "Sha256".to_owned(),
            document_type: ty.to_owned(),
            owner: "Amazon".to_owned(),
            status: status.to_owned(),
            platform_types: vec!["Linux".to_owned()],
            parameter_names: vec!["commands".to_owned()],
        };
        d.hash = "0".repeat(64);
        r.aws.set_document(d);
        let e = r.svc.plan_command(&input(&[0])).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Unsupported, "{status}/{ty}/{version}");
    }
}

#[tokio::test]
async fn exclusions_by_reason_and_empty_result() {
    let r = ready_on().await;
    let v = r
        .svc
        .plan_command(&input(&[0, OFFLINE, WINDOWS, UNMANAGED]))
        .await
        .unwrap();
    let reasons: BTreeMap<String, String> = v
        .excluded
        .iter()
        .map(|e| (e.id.clone(), serde_json::to_string(&e.reason).unwrap()))
        .collect();
    assert_eq!(reasons[&id(OFFLINE)], "\"not_online\"");
    assert_eq!(reasons[&id(WINDOWS)], "\"platform_mismatch\"");
    assert_eq!(reasons[&id(UNMANAGED)], "\"not_managed\"");
    assert_eq!(v.targets.len(), 1);
    let e = r
        .svc
        .plan_command(&input(&[OFFLINE, WINDOWS]))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert!(e.detail_redacted.contains("not_online"));
}

#[tokio::test]
async fn plan_ids_and_comments_are_unique_and_shaped() {
    let r = ready_on().await;
    let mut seen = std::collections::HashSet::new();
    for _ in 0..1000 {
        let v = r.svc.plan_command(&input(&[0])).await.unwrap();
        assert!(seen.insert(v.plan_id));
        assert!(v.comment.starts_with("spiceconex:"));
        assert_eq!(v.comment.len(), 19);
    }
}

#[tokio::test]
async fn plan_account_mismatch_makes_only_the_identity_call() {
    let r = ready_on().await;
    r.aws.set_identity(Identity {
        account_id: "999999999999".to_owned(),
        principal_arn: "arn:aws:sts::999999999999:assumed-role/X/y".to_owned(),
    });
    let base = r.aws.call_log().len();
    let e = r.svc.plan_command(&input(&[0])).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ContextInvalidated);
    assert_eq!(r.aws.call_log()[base..], ["identity"]);
    assert_eq!(r.aws.exec_calls().describe_document, 0);
}

#[tokio::test]
async fn plan_expires_is_single_use_bound_to_context_and_capped() {
    let r = ready_on().await;
    let a = r.svc.plan_command(&input(&[0])).await.unwrap();
    r.clock.advance(Duration::seconds(299));
    r.svc.execute_plan(&a.plan_id).await.unwrap();
    assert_eq!(
        r.svc.execute_plan(&a.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanNotFound
    );
    let b = r.svc.plan_command(&input(&[1])).await.unwrap();
    r.clock.advance(Duration::seconds(300));
    assert_eq!(
        r.svc.execute_plan(&b.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanExpired
    );
    // A context change voids the plan.
    r.svc.set_execute_mode(true).await.unwrap();
    let c = r.svc.plan_command(&input(&[2])).await.unwrap();
    r.ctx.select_context("dev", "eu-west-1").await.unwrap();
    r.svc.set_execute_mode(true).await.unwrap();
    assert_eq!(
        r.svc.execute_plan(&c.plan_id).await.unwrap_err().kind,
        ErrorKind::ContextInvalidated
    );
    // At most 5 plans: the sixth drops the oldest.
    r.fleet.load(&r.ctx).await.unwrap();
    let mut ids = Vec::new();
    for _ in 0..6 {
        ids.push(r.svc.plan_command(&input(&[3])).await.unwrap().plan_id);
    }
    assert_eq!(
        r.svc.execute_plan(&ids[0]).await.unwrap_err().kind,
        ErrorKind::PlanNotFound
    );
    r.svc.execute_plan(&ids[5]).await.unwrap();
}

// ---------------------------------------------------------------- requirement 3

#[tokio::test]
async fn one_press_runs_the_plan_in_every_cell_of_the_matrix() {
    for production in [false, true] {
        for count in [1usize, 6, 50] {
            let r = ready(production, false).await;
            r.svc.set_execute_mode(true).await.unwrap();
            let ids: Vec<usize> = (0..count).collect();
            let plan = r.svc.plan_command(&input(&ids)).await.unwrap();
            assert_eq!(plan.targets.len(), count);
            let run = r.svc.execute_plan(&plan.plan_id).await.unwrap();
            assert_eq!(run.state, RunState::Sent, "{production} {count}");
            assert_eq!(r.aws.exec_calls().send_command, 1);
        }
    }
}

#[tokio::test]
async fn request_sent_equals_the_stored_plan() {
    let r = ready_on().await;
    let mut inp = input(&[3, 1, 2]);
    inp.max_concurrency = Some(4);
    inp.max_errors = Some(1);
    inp.timeout_seconds = Some(120);
    let v = r.svc.plan_command(&inp).await.unwrap();
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    let reqs = r.aws.send_requests();
    assert_eq!(reqs.len(), 1);
    let q = &reqs[0];
    assert_eq!(q.document_name, v.document_name);
    assert_eq!(q.document_version, v.document_version);
    assert_eq!(q.document_hash.as_deref(), Some(v.document_hash.as_str()));
    assert_eq!(q.document_hash_type.as_deref(), Some("Sha256"));
    let mut want: Vec<String> = v.targets.iter().map(|t| t.id.clone()).collect();
    want.sort_unstable();
    let mut got = q.instance_ids.clone();
    got.sort_unstable();
    assert_eq!(got, want);
    assert_eq!(q.parameters["commands"], [SCRIPT_MARKER]);
    assert_eq!(q.comment, v.comment);
    assert_eq!(
        (
            q.max_concurrency.as_str(),
            q.max_errors.as_str(),
            q.timeout_seconds
        ),
        ("4", "1", 120)
    );
}

#[tokio::test]
async fn account_change_before_send_voids_the_plan() {
    let r = ready_on().await;
    let v = r.svc.plan_command(&input(&[0])).await.unwrap();
    r.aws.set_identity(Identity {
        account_id: "999999999999".to_owned(),
        principal_arn: "arn:aws:sts::999999999999:assumed-role/X/y".to_owned(),
    });
    let e = r.svc.execute_plan(&v.plan_id).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ContextInvalidated);
    assert_eq!(r.aws.exec_calls().send_command, 0);
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanNotFound
    );
}

#[tokio::test]
async fn changed_target_set_voids_the_plan() {
    // (name, edit of the fleet between plan and execute)
    type Edit = fn(&mut Vec<SsmInstance>);
    let cases: [(&str, Edit); 3] = [
        ("node offline", |v| v[0].ping = PingStatus::ConnectionLost),
        ("node removed", |v| {
            v.remove(0);
        }),
        ("platform changed", |v| {
            v[0].platform = Some("Windows".to_owned())
        }),
    ];
    for (name, edit) in cases {
        let r = ready_on().await;
        let v = r.svc.plan_command(&input(&[0, 1])).await.unwrap();
        let mut nodes = fleet_nodes();
        edit(&mut nodes);
        r.aws.set_ssm_pages(pages(&nodes));
        let e = r.svc.execute_plan(&v.plan_id).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::TargetsChanged, "{name}");
        assert!(e.detail_redacted.contains("planned="), "{name}");
        assert_eq!(r.aws.exec_calls().send_command, 0, "{name}");
    }
}

#[tokio::test]
async fn an_excluded_node_that_comes_online_also_voids_the_plan() {
    let r = ready_on().await;
    let v = r.svc.plan_command(&input(&[0, OFFLINE])).await.unwrap();
    let mut nodes = fleet_nodes();
    nodes[60].ping = PingStatus::Online;
    r.aws.set_ssm_pages(pages(&nodes));
    let e = r.svc.execute_plan(&v.plan_id).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::TargetsChanged);
}

#[tokio::test]
async fn audit_intent_fails_closed() {
    let r = ready_on().await;
    let v = r.svc.plan_command(&input(&[0])).await.unwrap();
    r.sink.set_failing(true);
    let e = r.svc.execute_plan(&v.plan_id).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuditUnavailable);
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn network_error_is_one_attempt_and_outcome_unknown() {
    let r = ready_on().await;
    r.aws.set_exec_error(
        ExecOp::SendCommand,
        Some(AppError::network("timeout talking to ssm")),
    );
    let v = r.svc.plan_command(&input(&[0])).await.unwrap();
    let run = r.svc.execute_plan(&v.plan_id).await.unwrap();
    assert_eq!(run.state, RunState::OutcomeUnknown);
    assert!(run.find_available);
    assert_eq!(run.command_id, None);
    assert_eq!(r.aws.exec_calls().send_command, 1);
    let sent = records(&r, AuditAction::CommandSent);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].entry.outcome, Outcome::Failure);
    assert_eq!(sent[0].entry.error_kind, Some(ErrorKind::OutcomeUnknown));
    // No resend: polling does nothing and a second send never happens by itself.
    r.clock.advance(Duration::seconds(60));
    r.svc.poll_command(&run.run_id).await.unwrap();
    assert_eq!(r.aws.exec_calls().send_command, 1);
    assert_eq!(r.aws.exec_calls().list_commands, 0);
}

#[tokio::test]
async fn definite_send_errors_are_reported_with_one_attempt() {
    let r = ready_on().await;
    r.aws.set_exec_error(
        ExecOp::SendCommand,
        Some(AppError::access_denied("ssm:SendCommand", "no")),
    );
    let v = r.svc.plan_command(&input(&[0])).await.unwrap();
    let e = r.svc.execute_plan(&v.plan_id).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AccessDenied);
    assert_eq!(
        e.denied_action().map(|d| d.action).as_deref(),
        Some("ssm:SendCommand")
    );
    assert_eq!(r.aws.exec_calls().send_command, 1);
    let sent = records(&r, AuditAction::CommandSent);
    assert_eq!(sent[0].entry.error_kind, Some(ErrorKind::AccessDenied));
}

#[tokio::test]
async fn stale_generation_after_send_still_audits_the_command_id() {
    let r = ready_on().await;
    let v = r.svc.plan_command(&input(&[0])).await.unwrap();
    r.aws.advance_generation_on_send(r.ctx.gate());
    let e = r.svc.execute_plan(&v.plan_id).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ContextInvalidated);
    let sent = records(&r, AuditAction::CommandSent);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].entry.outcome, Outcome::Success);
    assert_eq!(sent[0].entry.session_id.as_deref().map(str::len), Some(36));
}

#[tokio::test]
async fn double_press_sends_once() {
    let r = ready_on().await;
    let v = r.svc.plan_command(&input(&[0])).await.unwrap();
    let (a, b) = tokio::join!(
        r.svc.execute_plan(&v.plan_id),
        r.svc.execute_plan(&v.plan_id)
    );
    let kinds: Vec<_> = [a, b]
        .into_iter()
        .map(|x| x.map(|_| ()).map_err(|e| e.kind))
        .collect();
    assert_eq!(kinds.iter().filter(|k| k.is_ok()).count(), 1);
    assert!(kinds.contains(&Err(ErrorKind::PlanNotFound)));
    assert_eq!(r.aws.exec_calls().send_command, 1);
}

// ---------------------------------------------------------------- requirement 4

#[tokio::test]
async fn poll_schedule_never_goes_below_three_seconds() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    let mut times = Vec::new();
    let mut last = 0;
    for s in 1..=100 {
        r.clock.advance(Duration::seconds(1));
        r.svc.poll_command(&run).await.unwrap();
        let n = r.aws.exec_calls().list_commands;
        if n > last {
            times.push(s);
            last = n;
        }
    }
    assert_eq!(times[..8], [3, 6, 11, 19, 31, 46, 61, 76]);
    assert!(times.windows(2).all(|w| w[1] - w[0] >= 3));
    // Asking again at once never calls again.
    let before = r.aws.exec_calls().list_commands;
    r.svc.poll_command(&run).await.unwrap();
    r.svc.poll_command(&run).await.unwrap();
    assert_eq!(r.aws.exec_calls().list_commands, before);
}

#[tokio::test]
async fn one_poll_costs_two_calls_or_six_with_endless_pages() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    let c = r.aws.exec_calls();
    assert_eq!((c.list_commands, c.list_command_invocations), (1, 1));
    assert_eq!(v.calls, 2);
    assert_eq!(v.nodes.len(), 2);
    r.aws.set_endless_invocations(true);
    r.clock.advance(Duration::seconds(60));
    let v = r.svc.poll_command(&run).await.unwrap();
    let c = r.aws.exec_calls();
    assert_eq!((c.list_commands, c.list_command_invocations), (2, 6));
    assert_eq!(v.calls, 2 + 6);
    assert_eq!(
        v.calls as usize,
        c.list_commands + c.list_command_invocations + c.get_command_invocation
    );
}

#[tokio::test]
async fn invalid_command_id_stops_the_monitor() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    r.aws.set_exec_error(
        ExecOp::ListCommands,
        Some(AppError::new(
            ErrorKind::Validation,
            "Unknown command ID",
            "InvalidCommandId",
            true,
        )),
    );
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::MonitorError);
    r.clock.advance(Duration::seconds(60));
    r.svc.poll_command(&run).await.unwrap();
    assert_eq!(r.aws.exec_calls().list_commands, 1);
}

#[tokio::test]
async fn terminal_state_ends_the_monitor_and_audits_once() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.aws.set_command_status("Success", "Success");
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::Finished);
    assert!(v.nodes.iter().all(|n| n.state == InvocationState::Success));
    r.clock.advance(Duration::seconds(60));
    r.svc.poll_command(&run).await.unwrap();
    assert_eq!(r.aws.exec_calls().list_commands, 1);
    let fin = records(&r, AuditAction::ExecutionFinished);
    assert_eq!(fin.len(), 1);
    let exec = fin[0].entry.exec.as_ref().unwrap();
    assert_eq!(exec.command_status.as_deref(), Some("Success"));
    assert_eq!(exec.command_status_details.as_deref(), Some("Success"));
    assert_eq!(fin[0].entry.outcome, Outcome::Success);
}

#[tokio::test]
async fn a_running_node_keeps_the_run_monitoring() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.aws.set_command_status("Success", "Success");
    r.aws.set_node_status(&id(1), "InProgress", "In Progress");
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::Monitoring);
    assert!(records(&r, AuditAction::ExecutionFinished).is_empty());
}

#[tokio::test]
async fn output_is_on_demand_cut_and_validated() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    r.clock.advance(Duration::seconds(3));
    r.svc.poll_command(&run).await.unwrap();
    assert_eq!(
        r.aws.exec_calls().get_command_invocation,
        0,
        "0 calls while polling"
    );
    r.aws.set_output(&"o ".repeat(12_000), &"e ".repeat(4_000));
    let o = r.svc.get_invocation_output(&run, &id(0)).await.unwrap();
    assert_eq!((o.stdout.len(), o.stderr.len()), (24_000, 8_000));
    assert!(o.stdout_truncated && o.stderr_truncated);
    r.aws.set_output("short", "");
    let o = r.svc.get_invocation_output(&run, &id(0)).await.unwrap();
    assert!(!o.stdout_truncated && !o.stderr_truncated);
    // A node that is not a target of the run.
    let calls = r.aws.exec_calls().get_command_invocation;
    let e = r.svc.get_invocation_output(&run, &id(1)).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert_eq!(r.aws.exec_calls().get_command_invocation, calls);
}

#[tokio::test]
async fn invocation_not_visible_yet_then_an_error() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    r.aws.set_exec_error(
        ExecOp::GetInvocation,
        Some(AppError::new(
            ErrorKind::Validation,
            "No invocation",
            INVOCATION_DOES_NOT_EXIST,
            true,
        )),
    );
    r.clock.advance(Duration::seconds(29));
    let o = r.svc.get_invocation_output(&run, &id(0)).await.unwrap();
    assert!(o.not_visible_yet);
    assert_eq!(o.state, InvocationState::NotVisibleYet);
    r.clock.advance(Duration::seconds(2));
    assert!(r.svc.get_invocation_output(&run, &id(0)).await.is_err());
}

#[tokio::test]
async fn denied_read_keeps_command_id_and_data() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.clock.advance(Duration::seconds(3));
    r.svc.poll_command(&run).await.unwrap();
    r.aws.set_exec_error(
        ExecOp::ListInvocations,
        Some(AppError::access_denied("ssm:ListCommandInvocations", "no")),
    );
    r.clock.advance(Duration::seconds(60));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(
        v.denied_action.map(|d| d.action).as_deref(),
        Some("ssm:ListCommandInvocations")
    );
    assert!(v.command_id.is_some());
    assert_eq!(v.nodes.len(), 2, "other nodes keep their data");
}

#[tokio::test]
async fn context_change_stops_monitoring_and_never_cancels() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    let command_id = records(&r, AuditAction::CommandSent)[0]
        .entry
        .session_id
        .clone();
    r.ctx.select_context("dev", "eu-west-1").await.unwrap();
    r.clock.advance(Duration::seconds(30));
    let e = r.svc.poll_command(&run).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert_eq!(r.aws.exec_calls().list_commands, 0);
    assert_eq!(r.aws.exec_calls().cancel_command, 0);
    assert!(command_id.is_some());
    assert_eq!(
        records(&r, AuditAction::CommandSent)[0].entry.session_id,
        command_id
    );
}

// ---------------------------------------------------------------- requirement 5

#[tokio::test]
async fn cancel_is_a_request_and_works_with_mode_off() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.svc.set_execute_mode(false).await.unwrap();
    let v = r.svc.cancel_command(&run, Some(&[id(1)])).await.unwrap();
    assert_eq!(v.state, RunState::CancelRequested);
    assert!(v.cancel_text.contains("no guarantee"));
    let c = r.aws.cancel_requests();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].1.as_deref(), Some(&[id(1)][..]));
    let rec = records(&r, AuditAction::CancelRequested);
    assert_eq!(rec.len(), 2, "intent then outcome");
    assert_eq!(rec[0].entry.outcome, Outcome::Intent);
    // It stays requested until a poll reports a terminal state.
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::CancelRequested);
    r.aws.set_command_status("Cancelled", "Cancelled");
    r.clock.advance(Duration::seconds(60));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::Finished);
}

#[tokio::test]
async fn cancel_validates_targets_and_fails_closed() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    for bad in [
        Some(vec![id(1)]),
        Some(vec!["x".to_owned()]),
        Some(Vec::new()),
    ] {
        let e = r
            .svc
            .cancel_command(&run, bad.as_deref())
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Validation);
    }
    let e = r
        .svc
        .cancel_command("00000000-0000-4000-8000-0000000000aa", None)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert_eq!(r.aws.exec_calls().cancel_command, 0);
    r.sink.set_failing(true);
    let e = r.svc.cancel_command(&run, None).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::AuditUnavailable);
    assert_eq!(r.aws.exec_calls().cancel_command, 0);
}

#[tokio::test]
async fn cancel_error_is_not_confirmed_and_state_is_unchanged() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    r.aws.set_exec_error(
        ExecOp::CancelCommand,
        Some(AppError::network("connection reset")),
    );
    let e = r.svc.cancel_command(&run, None).await.unwrap_err();
    assert_eq!(e.user_message, "Cancel not confirmed");
    assert_eq!(r.aws.exec_calls().cancel_command, 1);
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::Monitoring, "monitoring continues");
}

#[tokio::test]
async fn the_app_never_cancels_by_itself() {
    let r = ready_on().await;
    plan_and_run(&r, &[0]).await;
    r.clock.advance(Duration::seconds(3600));
    r.svc.execute_mode_status().await;
    r.ctx.select_context("dev", "eu-west-1").await.unwrap();
    r.svc.execute_mode_status().await;
    assert_eq!(r.aws.exec_calls().cancel_command, 0);
}

// ---------------------------------------------------------------- requirement 6

fn found(comment: &str) -> CommandInfo {
    CommandInfo {
        command_id: "11111111-1111-4111-8111-111111111111".to_owned(),
        status: "InProgress".to_owned(),
        status_details: "In Progress".to_owned(),
        comment: comment.to_owned(),
        target_count: 1,
        completed_count: 0,
        error_count: 0,
        delivery_timed_out_count: 0,
        ..CommandInfo::default()
    }
}

async fn unknown_run(r: &Rig) -> (String, String) {
    r.aws
        .set_exec_error(ExecOp::SendCommand, Some(AppError::network("x")));
    let v = r.svc.plan_command(&input(&[0])).await.unwrap();
    let run = r.svc.execute_plan(&v.plan_id).await.unwrap();
    r.aws.set_exec_error(ExecOp::SendCommand, None);
    (run.run_id, v.comment)
}

#[tokio::test]
async fn find_command_pages_and_matches_the_comment() {
    // found on page 1
    let r = ready_on().await;
    let (run, comment) = unknown_run(&r).await;
    r.aws.set_find_pages(vec![vec![found(&comment)]]);
    let v = r.svc.find_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::Monitoring);
    assert!(v.command_id.is_some());
    assert_eq!(r.aws.exec_calls().list_commands, 1);
    let sent = records(&r, AuditAction::CommandSent);
    assert_eq!(sent.last().unwrap().entry.outcome, Outcome::Success);
    // found on page 5
    let r = ready_on().await;
    let (run, comment) = unknown_run(&r).await;
    let mut pages = vec![vec![found("other")]; 4];
    pages.push(vec![found(&comment)]);
    r.aws.set_find_pages(pages);
    assert!(r.svc.find_command(&run).await.unwrap().command_id.is_some());
    assert_eq!(r.aws.exec_calls().list_commands, 5);
    // not found after 5 pages
    let r = ready_on().await;
    let (run, _) = unknown_run(&r).await;
    r.aws.set_endless_pages(true);
    let v = r.svc.find_command(&run).await.unwrap();
    assert_eq!(v.state, RunState::OutcomeUnknown);
    assert_eq!(v.notice.as_deref(), Some(NOT_FOUND_TEXT));
    assert_eq!(r.aws.exec_calls().list_commands, 5);
    assert_eq!(r.aws.exec_calls().send_command, 1, "never resends");
}

#[tokio::test]
async fn find_command_is_only_for_unknown_outcomes() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    let e = r.svc.find_command(&run).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert_eq!(r.aws.exec_calls().list_commands, 0);
}

// ---------------------------------------------------------------- requirement 7

#[tokio::test]
async fn full_flow_writes_the_six_records_and_the_chain_verifies() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0]).await;
    r.svc.cancel_command(&run, None).await.unwrap();
    r.aws.set_command_status("Cancelled", "Cancelled");
    r.clock.advance(Duration::seconds(3));
    r.svc.poll_command(&run).await.unwrap();
    let a = actions(&r);
    for want in [
        AuditAction::ExecuteModeChanged,
        AuditAction::PlanCreated,
        AuditAction::ExecuteConfirmed,
        AuditAction::CommandSent,
        AuditAction::CancelRequested,
        AuditAction::ExecutionFinished,
    ] {
        assert!(a.contains(&want), "{want:?}");
    }
    assert_eq!(verify_chain(&r.sink.snapshot()), Ok(()));
    let plan = &records(&r, AuditAction::PlanCreated)[0];
    let exec = plan.entry.exec.as_ref().unwrap();
    assert_eq!(exec.plan_hash.as_deref().map(str::len), Some(64));
    assert_eq!(exec.parameters_sha256.as_deref().map(str::len), Some(64));
    assert_eq!(exec.parameter_names, ["commands"]);
    assert_eq!(exec.document_version.as_deref(), Some("7"));
    // Intent comes before the call, outcome after.
    let confirmed = records(&r, AuditAction::ExecuteConfirmed);
    assert_eq!(confirmed[0].entry.outcome, Outcome::Intent);
    let all = serde_json::to_string(&r.sink.snapshot()).unwrap();
    assert!(
        !all.contains(SCRIPT_MARKER),
        "no script text in the audit file"
    );
}

#[tokio::test]
async fn unknown_outcome_and_cancel_keep_the_chain_valid() {
    let r = ready_on().await;
    unknown_run(&r).await;
    assert_eq!(verify_chain(&r.sink.snapshot()), Ok(()));
}

const CANARY_SCRIPT_LINE: &str = "aws_secret_access_key=canary-secret-access-key-0001";

#[tokio::test]
async fn canary_secrets_reach_no_sink() {
    let r = ready_on().await;
    let secrets = [
        CANARY_ACCESS_KEY_ID,
        CANARY_SECRET_KEY,
        CANARY_SESSION_TOKEN,
    ];
    let mut inp = input(&[0]);
    inp.commands = format!(
        "export K={CANARY_ACCESS_KEY_ID}\n{CANARY_SCRIPT_LINE}\nSessionToken: {CANARY_SESSION_TOKEN}"
    );
    let plan = r.svc.plan_command(&inp).await.unwrap();
    assert!(
        plan.parameters[0].redacted,
        "the screen says it masked something"
    );
    let mut dumps = vec![serde_json::to_string(&plan).unwrap()];
    // What is sent is the real text. Nothing else carries it.
    let run = r.svc.execute_plan(&plan.plan_id).await.unwrap();
    assert!(r.aws.send_requests()[0].parameters["commands"][0].contains(CANARY_ACCESS_KEY_ID));
    r.aws.set_command_status(
        "Failed",
        &format!("Failed SessionToken={CANARY_SESSION_TOKEN} {CANARY_ACCESS_KEY_ID}"),
    );
    r.aws.set_output(
        &format!("out {CANARY_ACCESS_KEY_ID}\n{CANARY_SCRIPT_LINE}\nSessionToken: {CANARY_SESSION_TOKEN}"),
        &format!("err {CANARY_ACCESS_KEY_ID} SecretAccessKey={CANARY_SECRET_KEY}"),
    );
    r.clock.advance(Duration::seconds(3));
    dumps.push(serde_json::to_string(&r.svc.poll_command(&run.run_id).await.unwrap()).unwrap());
    let out = r
        .svc
        .get_invocation_output(&run.run_id, &id(0))
        .await
        .unwrap();
    dumps.push(serde_json::to_string(&out).unwrap());
    // An SDK error message that carries a secret is redacted in the error and the audit file.
    r.aws.set_exec_error(
        ExecOp::CancelCommand,
        Some(AppError::network(&format!(
            "failed {CANARY_ACCESS_KEY_ID} SessionToken={CANARY_SESSION_TOKEN}"
        ))),
    );
    let e = r.svc.cancel_command(&run.run_id, None).await.unwrap_err();
    dumps.push(format!(
        "{} {} {}",
        e.user_message,
        e.detail_redacted,
        serde_json::to_string(&e).unwrap()
    ));
    dumps.push(serde_json::to_string(&r.sink.snapshot()).unwrap());
    dumps.push(r.svc.take_warnings().join(" "));
    for (n, d) in dumps.iter().enumerate() {
        for s in secrets {
            assert!(!d.contains(s), "sink {n} leaks {s}");
        }
    }
    assert!(out.stdout.contains("[REDACTED]"));
}

#[tokio::test]
async fn counters_come_from_the_invocation_statuses() {
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.aws.set_command_status("Success", "Success");
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(
        (
            v.target_count,
            v.completed_count,
            v.error_count,
            v.delivery_timed_out_count
        ),
        (2, 2, 0, 0)
    );
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.aws.set_command_status("Failed", "Failed");
    r.aws.set_node_status(&id(0), "Success", "Success");
    r.aws.set_node_status(&id(1), "Failed", "Failed");
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(
        (v.completed_count, v.error_count, v.delivery_timed_out_count),
        (1, 1, 0)
    );
    let r = ready_on().await;
    let run = plan_and_run(&r, &[0, 1]).await;
    r.aws.set_command_status("Failed", "Delivery Timed Out");
    r.aws.set_node_status(&id(0), "Success", "Success");
    r.aws
        .set_node_status(&id(1), "Failed", "Delivery Timed Out");
    r.clock.advance(Duration::seconds(3));
    let v = r.svc.poll_command(&run).await.unwrap();
    assert_eq!(
        (v.completed_count, v.error_count, v.delivery_timed_out_count),
        (1, 0, 1)
    );
}

// ---------------------------------------------------------------- connectivity preset (B2)
const CANARY_HOST: &str = "canary-host.example";
const PRESET_ID_TEXT: &str = "connectivity-linux-v1";

fn crows(n: usize) -> Vec<(String, u16)> {
    (0..n)
        .map(|i| (format!("h{i}.example"), 1000 + u16::try_from(i).unwrap()))
        .collect()
}

fn cinput(ids: &[usize]) -> ConnectivityPlanInput {
    ConnectivityPlanInput {
        node_ids: ids.iter().map(|i| id(*i)).collect(),
        rows: crows(2),
        max_concurrency: None,
        max_errors: None,
        timeout_seconds: None,
    }
}

async fn cplan_and_run(r: &Rig, ids: &[usize]) -> String {
    let plan = r.svc.plan_connectivity(&cinput(ids)).await.unwrap();
    r.svc.execute_plan(&plan.plan_id).await.unwrap().run_id
}

#[tokio::test]
async fn preset_targets_use_the_run_command_validator() {
    let r = ready_on().await;
    let too_many: Vec<usize> = (0..51).collect();
    let cases: [Vec<usize>; 2] = [vec![], too_many];
    for ids in cases {
        let a = r.svc.plan_command(&input(&ids)).await.unwrap_err();
        let b = r.svc.plan_connectivity(&cinput(&ids)).await.unwrap_err();
        assert_eq!((a.kind, &a.user_message), (b.kind, &b.user_message));
    }
    let mut bad = cinput(&[0]);
    bad.node_ids = vec!["i-nope".to_owned()];
    assert_eq!(
        r.svc.plan_connectivity(&bad).await.unwrap_err().kind,
        ErrorKind::Validation
    );
    // A node that is not in the loaded fleet.
    let e = r.svc.plan_connectivity(&cinput(&[999])).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert!(zero_exec_calls(&r));
}

#[tokio::test]
async fn plan_sequence_equals_plan_command_sequence() {
    let r = ready_on().await;
    let base = r.aws.call_log().len();
    r.svc.plan_command(&input(&[0])).await.unwrap();
    let plain: Vec<_> = r.aws.call_log()[base..].to_vec();
    let base = r.aws.call_log().len();
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    assert_eq!(r.aws.call_log()[base..], plain[..]);
    assert_eq!(plain, ["identity", "describe_document"]);
    let p = v.preset.as_ref().unwrap();
    assert_eq!(p.id, PRESET_ID_TEXT);
    assert_eq!(p.script_sha256.len(), 64);
    assert_eq!(p.rows.len(), 2);
    assert_eq!(v.document_name, "AWS-RunShellScript");
    assert_eq!(v.platform_types, ["Linux"]);
    // The review shows the exact text that is sent, with the data line unmasked.
    let text = v.parameters[0].values.join("\n");
    assert!(text.starts_with("DATA='"));
    assert!(!v.parameters[0].redacted);
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    assert_eq!(
        r.aws.send_requests()[0].parameters["commands"].join("\n"),
        text
    );
}

#[tokio::test]
async fn preset_execute_mode_off() {
    let r = ready(false, false).await;
    let e = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ExecuteModeOff);
    assert!(zero_exec_calls(&r));
    // Mode expired between plan and execute.
    r.svc.set_execute_mode(true).await.unwrap();
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    r.svc.set_execute_mode(false).await.unwrap();
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::ExecuteModeOff
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn preset_read_only_plan() {
    let r = ready(false, true).await;
    assert_eq!(
        r.svc.set_execute_mode(true).await.unwrap_err().kind,
        ErrorKind::ReadOnlyContext
    );
    let e = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::ReadOnlyContext);
    assert!(zero_exec_calls(&r));
}

#[tokio::test]
async fn preset_read_only_execute() {
    let r = ready(false, true).await;
    let e = r
        .svc
        .execute_plan("00000000-0000-4000-8000-000000000001")
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::ReadOnlyContext);
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn preset_plan_expired() {
    let r = ready_on().await;
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    r.clock.advance(Duration::seconds(300));
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanExpired
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn preset_generation_changed() {
    let r = ready_on().await;
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    r.ctx.select_context("dev", "eu-west-1").await.unwrap();
    r.svc.set_execute_mode(true).await.unwrap();
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::ContextInvalidated
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn preset_second_execute_plan_not_found() {
    let r = ready_on().await;
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::PlanNotFound
    );
    assert_eq!(r.aws.exec_calls().send_command, 1);
}

#[tokio::test]
async fn preset_context_invalidated() {
    let r = ready_on().await;
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    r.aws.set_identity(Identity {
        account_id: "999999999999".to_owned(),
        principal_arn: "arn:aws:sts::999999999999:assumed-role/X/y".to_owned(),
    });
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::ContextInvalidated
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn preset_targets_changed() {
    let r = ready_on().await;
    let v = r.svc.plan_connectivity(&cinput(&[0, 1])).await.unwrap();
    let mut nodes = fleet_nodes();
    nodes[0].ping = PingStatus::ConnectionLost;
    r.aws.set_ssm_pages(pages(&nodes));
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::TargetsChanged
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
    // A macOS node excluded at plan time stays excluded: no false "targets changed".
    let r = ready_on().await;
    let mut nodes = fleet_nodes();
    nodes[1].platform = Some("MacOS".to_owned());
    r.aws.set_ssm_pages(pages(&nodes));
    r.fleet.load(&r.ctx).await.unwrap();
    let v = r.svc.plan_connectivity(&cinput(&[0, 1])).await.unwrap();
    assert_eq!(v.targets.len(), 1);
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    assert_eq!(r.aws.exec_calls().send_command, 1);
}

#[tokio::test]
async fn preset_audit_unavailable_sends_zero() {
    let r = ready_on().await;
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    r.sink.set_failing(true);
    assert_eq!(
        r.svc.execute_plan(&v.plan_id).await.unwrap_err().kind,
        ErrorKind::AuditUnavailable
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn preset_ambiguous_send_not_retried() {
    let r = ready_on().await;
    r.aws.set_exec_error(
        ExecOp::SendCommand,
        Some(AppError::network("timeout talking to ssm")),
    );
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    let run = r.svc.execute_plan(&v.plan_id).await.unwrap();
    assert_eq!(run.state, RunState::OutcomeUnknown);
    assert_eq!(r.aws.exec_calls().send_command, 1);
    r.clock.advance(Duration::seconds(60));
    r.svc.poll_command(&run.run_id).await.unwrap();
    assert_eq!(r.aws.exec_calls().send_command, 1);
}

#[tokio::test]
async fn preset_excludes_windows_macos_unknown_platform() {
    let r = ready_on().await;
    let mut nodes = fleet_nodes();
    nodes[1].platform = Some("MacOS".to_owned());
    nodes[2].platform = None;
    r.aws.set_ssm_pages(pages(&nodes));
    r.fleet.load(&r.ctx).await.unwrap();
    let v = r
        .svc
        .plan_connectivity(&cinput(&[0, 1, 2, WINDOWS]))
        .await
        .unwrap();
    assert_eq!(v.targets.len(), 1);
    assert_eq!(v.targets[0].id, id(0));
    let mut ex: Vec<_> = v
        .excluded
        .iter()
        .map(|e| (e.id.clone(), e.reason))
        .collect();
    ex.sort_by(|a, b| a.0.cmp(&b.0));
    let mut want = vec![
        (id(1), ExcludeReason::PresetPlatform),
        (id(2), ExcludeReason::PresetPlatform),
        (id(WINDOWS), ExcludeReason::PresetPlatform),
    ];
    want.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(ex, want);
}

#[tokio::test]
async fn preset_refuses_when_no_linux_target() {
    let r = ready_on().await;
    let e = r
        .svc
        .plan_connectivity(&cinput(&[WINDOWS]))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert!(
        e.detail_redacted.contains("preset_platform"),
        "{}",
        e.detail_redacted
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
}

#[tokio::test]
async fn preset_defaults_and_ceiling_and_max_text_accepted() {
    let r = ready_on().await;
    let v = r.svc.plan_connectivity(&cinput(&[0])).await.unwrap();
    assert_eq!(
        (
            v.limits.max_concurrency,
            v.limits.max_errors,
            v.limits.timeout_seconds
        ),
        (5, 0, 600)
    );
    // Production ceiling of 10.
    let p = ready(true, false).await;
    p.svc.set_execute_mode(true).await.unwrap();
    let mut inp = cinput(&[0]);
    inp.max_concurrency = Some(11);
    assert_eq!(
        p.svc.plan_connectivity(&inp).await.unwrap_err().kind,
        ErrorKind::Validation
    );
    inp.max_concurrency = Some(10);
    assert!(p.svc.plan_connectivity(&inp).await.is_ok());
    // 20 rows of 253 characters.
    let mut big = cinput(&[0]);
    big.rows = (0..20).map(|_| ("a".repeat(253), 65535)).collect();
    assert!(r.svc.plan_connectivity(&big).await.is_ok());
}

#[tokio::test]
async fn preset_audit_carries_the_constant_id_and_no_host() {
    let r = ready_on().await;
    let mut inp = cinput(&[0]);
    inp.rows = vec![(CANARY_HOST.to_owned(), 5432)];
    let plan = r.svc.plan_connectivity(&inp).await.unwrap();
    let run = r.svc.execute_plan(&plan.plan_id).await.unwrap();
    r.aws.set_command_status("Success", "Success");
    r.clock.advance(Duration::seconds(3));
    r.svc.poll_command(&run.run_id).await.unwrap();
    for a in [
        AuditAction::PlanCreated,
        AuditAction::ExecuteConfirmed,
        AuditAction::CommandSent,
        AuditAction::ExecutionFinished,
    ] {
        let recs = records(&r, a);
        assert!(!recs.is_empty(), "{a:?}");
        for rec in recs {
            let exec = rec.entry.exec.as_ref().unwrap();
            assert_eq!(exec.preset.as_deref(), Some(PRESET_ID_TEXT), "{a:?}");
        }
    }
    let all = serde_json::to_string(&r.sink.snapshot()).unwrap();
    assert!(!all.contains(CANARY_HOST), "no host in the audit file");
    assert!(
        !all.contains("DATA="),
        "no script or data in the audit file"
    );
    // A custom command carries no preset field at all.
    let r2 = ready_on().await;
    plan_and_run(&r2, &[0]).await;
    let all2 = serde_json::to_string(&r2.sink.snapshot()).unwrap();
    assert!(!all2.contains("preset"));
    assert_eq!(verify_chain(&r.sink.snapshot()), Ok(()));
}

#[tokio::test]
async fn non_success_invocation_gives_no_result_with_status_verbatim() {
    for status in ["Delayed", "Failed", "TimedOut", "DeliveryTimedOut"] {
        let r = ready_on().await;
        let run = cplan_and_run(&r, &[0]).await;
        r.aws.set_command_status(status, status);
        r.aws.set_output("", "");
        let out = r.svc.get_connectivity_result(&run, &id(0)).await.unwrap();
        assert_eq!(out.status, status);
        assert_eq!(out.results.len(), 2);
        assert!(
            out.results
                .iter()
                .all(|x| x.kind == ConnectivityKind::NoResult),
            "{status}"
        );
    }
    // Partial output of a failed run keeps what the node did report.
    let r = ready_on().await;
    let run = cplan_and_run(&r, &[0]).await;
    r.aws.set_command_status("Failed", "Failed");
    r.aws.set_output("SCX1|TOOL|nc\nSCX1|0|OK\n", "");
    let out = r.svc.get_connectivity_result(&run, &id(0)).await.unwrap();
    assert_eq!(out.results[0].kind, ConnectivityKind::Ok);
    assert_eq!(out.results[1].kind, ConnectivityKind::NoResult);
}

#[tokio::test]
async fn result_command_accepts_only_connectivity_runs_of_this_session() {
    let r = ready_on().await;
    let preset_run = cplan_and_run(&r, &[0, 1]).await;
    let plain_run = plan_and_run(&r, &[2]).await;
    r.aws
        .set_output("SCX1|TOOL|nc\nSCX1|0|OK\nSCX1|1|REFUSED\n", "");
    r.aws.set_command_status("Success", "Success");
    let before = r.aws.exec_calls().get_command_invocation;
    // 1. Unknown run, 2. a run that is not a connectivity run, 3. a node that is not a target,
    // 4. a malformed run id: all refused with no AWS call.
    for (run, node) in [
        ("00000000-0000-4000-8000-0000000000ff", id(0)),
        (plain_run.as_str(), id(2)),
        (preset_run.as_str(), id(5)),
        ("not-a-run-id", id(0)),
    ] {
        let e = r.svc.get_connectivity_result(run, &node).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Validation, "{run} {node}");
    }
    assert_eq!(r.aws.exec_calls().get_command_invocation, before);
    // The accepted case makes exactly one call, and polling makes none.
    r.clock.advance(Duration::seconds(3));
    r.svc.poll_command(&preset_run).await.unwrap();
    assert_eq!(r.aws.exec_calls().get_command_invocation, before);
    let ok = r
        .svc
        .get_connectivity_result(&preset_run, &id(1))
        .await
        .unwrap();
    assert_eq!(r.aws.exec_calls().get_command_invocation, before + 1);
    assert_eq!(ok.tool.as_deref(), Some("nc"));
    assert_eq!(
        ok.results.iter().map(|x| x.kind).collect::<Vec<_>>(),
        [ConnectivityKind::Ok, ConnectivityKind::Refused]
    );
    assert_eq!(ok.state, InvocationState::Success);
}

#[tokio::test]
async fn review_rows_equal_rows_decoded_from_the_sent_text() {
    let r = ready_on().await;
    let mut inp = cinput(&[0]);
    inp.rows = vec![
        ("db.internal.example".to_owned(), 5432),
        ("::1".to_owned(), 22),
        ("10.0.0.5".to_owned(), 65535),
    ];
    let v = r.svc.plan_connectivity(&inp).await.unwrap();
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    let sent = r.aws.send_requests()[0].parameters["commands"].clone();
    let decoded = crate::domain::connectivity::rows_from_command(&sent).unwrap();
    assert_eq!(v.preset.unwrap().rows, decoded);
    assert_eq!(decoded, inp.rows);
}

#[tokio::test]
async fn raw_output_loses_escape_and_bidi_controls_and_keeps_the_protocol_lines() {
    let r = ready_on().await;
    let run = cplan_and_run(&r, &[0]).await;
    r.aws.set_command_status("Success", "Success");
    r.aws.set_output(
        "SCX1|TOOL|nc\r\nSCX1|0|OK\n\x1b[2J\x1b[31mred\u{202e}evil\u{2066}\nSCX1|1|REFUSED\n",
        "err\x1b]0;title\x07\u{200f}x",
    );
    let out = r.svc.get_connectivity_result(&run, &id(0)).await.unwrap();
    assert_eq!(out.results[0].kind, ConnectivityKind::Ok);
    assert_eq!(out.results[1].kind, ConnectivityKind::Refused);
    for text in [&out.raw_stdout, &out.raw_stderr] {
        assert!(!text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t'));
        assert!(
            !text.contains('\u{202e}') && !text.contains('\u{2066}') && !text.contains('\u{200f}')
        );
    }
    assert!(out.raw_stdout.contains("SCX1|0|OK\n"));
}

// ---------------------------------------------------------------- AWS-RunPatchBaseline
fn patch_input(ids: &[usize], operation: &str) -> PatchPlanInput {
    PatchPlanInput {
        node_ids: ids.iter().map(|i| id(*i)).collect(),
        operation: operation.to_owned(),
        reboot_option: "NoReboot".to_owned(),
        install_override_list: None,
        baseline_override: None,
        max_concurrency: None,
        max_errors: None,
        timeout_seconds: None,
    }
}
#[tokio::test]
async fn patch_scan_is_read_only_and_sends_only_its_parameters() {
    let r = ready_on().await;
    let v = r
        .svc
        .plan_patch(&patch_input(&[0, WINDOWS], "Scan"))
        .await
        .unwrap();
    assert_eq!(v.document_name, "AWS-RunPatchBaseline");
    assert_eq!(v.effect_class, DocumentClass::ReadOnly);
    assert_eq!(v.targets.len(), 2);
    let names: Vec<&str> = v.parameters.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Operation", "RebootOption"]);
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    let sent = r.aws.send_requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].document_name, "AWS-RunPatchBaseline");
    assert_eq!(sent[0].parameters["Operation"], ["Scan"]);
    assert_eq!(sent[0].parameters["RebootOption"], ["NoReboot"]);
    assert!(!sent[0].parameters.contains_key("commands"));
}
#[tokio::test]
async fn patch_install_is_mutating_and_carries_the_overrides() {
    let r = ready_on().await;
    let mut inp = patch_input(&[0], "Install");
    inp.reboot_option = "RebootIfNeeded".to_owned();
    inp.install_override_list = Some("s3://bucket/list.txt".to_owned());
    let v = r.svc.plan_patch(&inp).await.unwrap();
    assert_eq!(v.effect_class, DocumentClass::Mutating);
    assert!(v.parameters.iter().any(|p| p.name == "InstallOverrideList"));
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    let sent = r.aws.send_requests();
    assert_eq!(sent[0].parameters["Operation"], ["Install"]);
    assert_eq!(sent[0].parameters["RebootOption"], ["RebootIfNeeded"]);
}
#[tokio::test]
async fn patch_needs_execute_mode_and_valid_values_and_the_generic_plan_refuses_it() {
    let r = ready(false, false).await;
    let e = r
        .svc
        .plan_patch(&patch_input(&[0], "Scan"))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::ExecuteModeOff);
    r.svc.set_execute_mode(true).await.unwrap();
    let e = r
        .svc
        .plan_patch(&patch_input(&[0], "Remove"))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    let mut generic = input(&[0]);
    generic.document = "patch_baseline".to_owned();
    assert!(r.svc.plan_command(&generic).await.is_err());
    assert_eq!(r.aws.exec_calls().send_command, 0);
}
// ---------------------------------------------------------------- any Command document (ADR-0014 amendment 2)
fn doc_input(document: &str, ids: &[usize], params: &[(&str, &str)]) -> DocumentPlanInput {
    DocumentPlanInput {
        document: document.to_owned(),
        version: "$DEFAULT".to_owned(),
        node_ids: ids.iter().map(|i| id(*i)).collect(),
        parameters: params
            .iter()
            .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
            .collect(),
        max_concurrency: None,
        max_errors: None,
        timeout_seconds: None,
    }
}
#[tokio::test]
async fn command_documents_are_listed_by_owner_and_described_with_their_schema() {
    let r = ready_on().await;
    r.aws.use_demo_automation();
    let amazon = r
        .svc
        .list_command_documents("amazon", "", None)
        .await
        .unwrap();
    let names: Vec<&str> = amazon.items.iter().map(|d| d.name.as_str()).collect();
    for n in [
        "AWS-RunPatchBaseline",
        "AWS-RunShellScript",
        "AWS-ConfigureAWSPackage",
        "AWS-UpdateSSMAgent",
    ] {
        assert!(names.contains(&n), "{n} listed");
    }
    let mine = r
        .svc
        .list_command_documents("self", "", None)
        .await
        .unwrap();
    assert_eq!(mine.items.len(), 1);
    assert_eq!(mine.items[0].name, "SpiceConex-Demo-Maintenance");
    let found = r
        .svc
        .list_command_documents("all", "patch", None)
        .await
        .unwrap();
    assert_eq!(found.items.len(), 1);
    assert!(r
        .svc
        .list_command_documents("mine", "", None)
        .await
        .is_err());
    let d = r
        .svc
        .describe_command_document("SpiceConex-Demo-Maintenance", "$DEFAULT")
        .await
        .unwrap();
    let task = d.parameters.iter().find(|p| p.name == "Task").unwrap();
    assert_eq!(task.allowed_values.len(), 3);
    assert!(task.required);
    assert_eq!(d.platform_types, ["Linux"]);
}
#[tokio::test]
async fn a_document_plan_resolves_the_version_filters_platforms_and_sends_only_given_values() {
    let r = ready_on().await;
    r.aws.use_demo_automation();
    let v = r
        .svc
        .plan_document(&doc_input(
            "SpiceConex-Demo-Maintenance",
            &[0, WINDOWS],
            &[("Task", "Clear cache"), ("Environments", "dev\nqa")],
        ))
        .await
        .unwrap();
    assert_eq!(v.document_name, "SpiceConex-Demo-Maintenance");
    assert_eq!(v.document_version, "3");
    assert_eq!(v.effect_class, DocumentClass::Unknown);
    assert_eq!(v.targets.len(), 1);
    assert_eq!(v.excluded.len(), 1);
    assert_eq!(v.excluded[0].reason, ExcludeReason::PlatformMismatch);
    let names: Vec<&str> = v.parameters.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Environments", "Task"]);
    r.svc.execute_plan(&v.plan_id).await.unwrap();
    let sent = r.aws.send_requests();
    assert_eq!(sent[0].document_name, "SpiceConex-Demo-Maintenance");
    assert_eq!(sent[0].document_version, "3");
    assert_eq!(sent[0].parameters["Task"], ["Clear cache"]);
    assert_eq!(sent[0].parameters["Environments"], ["dev", "qa"]);
    assert!(!sent[0].parameters.contains_key("Service"));
    // The audit records carry the parameter names and the digest, never a value.
    let plan = &records(&r, AuditAction::PlanCreated)[0];
    let all = format!("{:?}", r.sink.snapshot());
    assert!(
        !all.contains("Clear cache"),
        "no parameter value in the audit"
    );
    assert!(plan
        .entry
        .exec
        .as_ref()
        .unwrap()
        .parameters_sha256
        .is_some());
    assert_eq!(
        plan.entry.exec.as_ref().unwrap().parameter_names,
        ["Environments", "Task"]
    );
}
#[tokio::test]
async fn a_document_plan_checks_values_against_the_schema_and_needs_execute_mode() {
    let r = ready(false, false).await;
    r.aws.use_demo_automation();
    let e = r
        .svc
        .plan_document(&doc_input(
            "AWS-RunPatchBaseline",
            &[0],
            &[("Operation", "Scan")],
        ))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::ExecuteModeOff);
    r.svc.set_execute_mode(true).await.unwrap();
    for (name, params) in [
        ("AWS-RunPatchBaseline", vec![("Operation", "Remove")]),
        ("AWS-RunPatchBaseline", vec![]),
        (
            "AWS-RunPatchBaseline",
            vec![("Operation", "Scan"), ("Nope", "x")],
        ),
        (
            "SpiceConex-Demo-Maintenance",
            vec![("Task", "Clear cache"), ("Service", "Bad Name")],
        ),
    ] {
        let e = r
            .svc
            .plan_document(&doc_input(name, &[0], &params))
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Validation, "{name} {params:?}");
    }
    let ok = r
        .svc
        .plan_document(&doc_input(
            "AWS-RunPatchBaseline",
            &[0, WINDOWS],
            &[("Operation", "Scan")],
        ))
        .await
        .unwrap();
    assert_eq!(
        ok.targets.len(),
        2,
        "a document for every platform keeps Windows"
    );
    assert_eq!(r.aws.exec_calls().send_command, 0);
}
#[tokio::test]
async fn a_document_plan_is_refused_in_a_read_only_context_and_for_other_document_types() {
    let r = ready(false, true).await;
    r.aws.use_demo_automation();
    let e = r
        .svc
        .plan_document(&doc_input("AWS-UpdateSSMAgent", &[0], &[]))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::ReadOnlyContext);
    let r = ready_on().await;
    r.aws.use_demo_automation();
    let e = r
        .svc
        .plan_document(&doc_input("AWS-NoSuchDocument", &[0], &[]))
        .await
        .unwrap_err();
    assert_ne!(e.kind, ErrorKind::ExecuteModeOff);
    assert!(r
        .svc
        .plan_document(&doc_input("a b", &[0], &[]))
        .await
        .is_err());
}

// ---------------------------------------------------------------- history and document list
fn history_run(
    n: u32,
    doc: &str,
    comment: &str,
    status: &str,
    ago: i64,
) -> crate::fakes::HistoryRun {
    crate::fakes::HistoryRun {
        info: CommandInfo {
            command_id: format!("5a0c0de0-0000-4000-8000-{n:012}"),
            status: status.to_owned(),
            status_details: status.to_owned(),
            comment: comment.to_owned(),
            target_count: 1,
            document_name: doc.to_owned(),
            requested_at: Some(
                OffsetDateTime::UNIX_EPOCH + Duration::days(1) - Duration::minutes(ago),
            ),
            ..CommandInfo::default()
        },
        nodes: vec![(
            id(1),
            status.to_owned(),
            status.to_owned(),
            format!(
                "InstalledCount: 7\nMissingCount: 1\nFailedCount: 0\naws_secret_access_key = {CANARY_SECRET_KEY}\nid {CANARY_ACCESS_KEY_ID}\n"
            ),
            String::new(),
        )],
    }
}
#[tokio::test]
async fn history_lists_newest_first_filters_and_redacts_output() {
    use super::remote_exec::HistoryFilter;
    let r = ready_on().await;
    r.aws.set_history(vec![
        history_run(1, "AWS-RunShellScript", "someone else", "Success", 50),
        history_run(
            2,
            "AWS-RunPatchBaseline",
            "spiceconex:ab12cd34",
            "Failed",
            5,
        ),
    ]);
    let all = r
        .svc
        .list_command_history(&HistoryFilter::default())
        .await
        .unwrap();
    assert_eq!(all.items.len(), 2);
    assert_eq!(all.items[0].document_name, "AWS-RunPatchBaseline");
    assert_eq!(all.items[0].preset, "patch");
    assert_eq!(all.items[0].origin, "spiceconex");
    assert_eq!(all.items[1].origin, "other");
    let mine = r
        .svc
        .list_command_history(&HistoryFilter {
            spiceconex_only: true,
            ..HistoryFilter::default()
        })
        .await
        .unwrap();
    assert_eq!((mine.items.len(), mine.hidden), (1, 1));
    let failed = r
        .svc
        .list_command_history(&HistoryFilter {
            status: Some("Failed".to_owned()),
            ..HistoryFilter::default()
        })
        .await
        .unwrap();
    assert_eq!(failed.items.len(), 1);
    assert!(r
        .svc
        .list_command_history(&HistoryFilter {
            status: Some("Bogus".to_owned()),
            ..HistoryFilter::default()
        })
        .await
        .is_err());
    let cid = all.items[0].command_id.clone();
    let d = r.svc.get_command_history(&cid).await.unwrap();
    assert_eq!(d.nodes.len(), 1);
    let out = r
        .svc
        .get_command_history_output(&cid, &id(1))
        .await
        .unwrap();
    assert_eq!(out.patch.as_ref().and_then(|p| p.installed), Some(7));
    assert!(!out.stdout.contains(CANARY_SECRET_KEY));
    assert!(!out.stdout.contains(CANARY_ACCESS_KEY_ID));
    assert!(r.svc.get_command_history("not-an-id").await.is_err());
}
#[tokio::test]
async fn document_list_is_one_call_per_page_and_survives_throttling_with_retry() {
    let r = ready_on().await;
    r.aws.use_demo_automation();
    r.aws.use_many_command_docs(5_000);
    r.aws.set_document_throttle(7);
    let mut token: Option<String> = None;
    let (mut docs, mut throttled, mut pages) = (0usize, 0usize, 0usize);
    loop {
        match r
            .svc
            .list_command_documents("amazon", "", token.as_deref())
            .await
        {
            Ok(p) => {
                pages += 1;
                docs += p.items.len();
                token = p.next_token;
                if token.is_none() {
                    break;
                }
            }
            Err(e) => {
                assert_eq!(e.kind, ErrorKind::Throttled);
                throttled += 1;
            }
        }
        assert!(pages + throttled < 400, "no endless loop");
    }
    assert_eq!(docs, 5_000);
    assert_eq!(pages, 100);
    assert!(throttled >= 10);
    let (list_calls, describe_calls) = r.aws.document_calls();
    assert_eq!(list_calls, pages + throttled, "one ListDocuments per call");
    assert_eq!(describe_calls, 0, "listing never describes a document");
}
