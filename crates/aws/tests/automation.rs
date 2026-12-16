//! Automation adapter tests (M20) with recorded, invented responses. No network, no credentials.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use aws::{SdkAws, AUTOMATION_ACTIONS};
use aws_smithy_http_client::test_util::{ReplayEvent, StaticReplayClient};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::body::SdkBody;
use core::domain::automation::DocOwner;
use core::domain::{context::Generation, region::Region};
use core::error::ErrorKind;
use core::ports::{
    AwsApi, Credentials, ListAutomationExecutionsRequest, Scope, StartAutomationRequest,
};
use core::secret::Secret;
use std::collections::BTreeMap;

const JSON: &str = "application/x-amz-json-1.1";
const EXEC: &str = "0aaaaaaa-0000-4000-8000-000000000003";
const TOKEN: &str = "0bbbbbbb-0000-4000-8000-000000000009";

fn event(status: u16, body: &str) -> ReplayEvent {
    ReplayEvent::new(
        http::Request::builder()
            .uri("http://localhost/")
            .body(SdkBody::empty())
            .unwrap(),
        http::Response::builder()
            .status(status)
            .header("content-type", JSON)
            .body(SdkBody::from(body.to_owned()))
            .unwrap(),
    )
}

fn adapter(events: Vec<ReplayEvent>) -> (SdkAws, StaticReplayClient) {
    let replay = StaticReplayClient::new(events);
    (
        SdkAws::with_http_client(SharedHttpClient::new(replay.clone())),
        replay,
    )
}

fn creds() -> Credentials {
    Credentials {
        access_key_id: Secret::new("ASIAEXAMPLE0000TEST".to_owned()),
        secret_access_key: Secret::new("secret".to_owned()),
        session_token: Some(Secret::new("token".to_owned())),
        expiration: None,
    }
}

fn run<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}

macro_rules! scope {
    ($c:ident, $r:ident, $s:ident) => {
        let $c = creds();
        let $r = Region::parse("us-east-1").unwrap();
        let $s = Scope {
            profile: "dev",
            region: &$r,
            generation: Generation(1),
            credentials: &$c,
        };
    };
}

fn bodies(replay: &StaticReplayClient) -> Vec<serde_json::Value> {
    replay
        .actual_requests()
        .map(|r| serde_json::from_slice(r.body().bytes().unwrap_or_default()).unwrap_or_default())
        .collect()
}

fn start_request() -> StartAutomationRequest {
    StartAutomationRequest {
        document_name: "SpiceConex-Demo-RestartInstance".to_owned(),
        document_version: "2".to_owned(),
        parameters: BTreeMap::from([(
            "InstanceId".to_owned(),
            vec!["i-0123456789abcdef0".to_owned()],
        )]),
        client_token: TOKEN.to_owned(),
    }
}

#[test]
fn start_sends_mode_auto_the_token_and_no_targets() {
    let (aws, replay) = adapter(vec![event(
        200,
        &format!(r#"{{"AutomationExecutionId":"{EXEC}"}}"#),
    )]);
    scope!(c, r, scope);
    let id = run(aws.start_automation_execution(&scope, &start_request())).unwrap();
    assert_eq!(id, EXEC);
    let b = bodies(&replay);
    assert_eq!(b.len(), 1);
    let mut keys: Vec<_> = b[0].as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "ClientToken",
            "DocumentName",
            "DocumentVersion",
            "Mode",
            "Parameters"
        ]
    );
    assert_eq!(b[0]["Mode"], "Auto");
    assert_eq!(b[0]["ClientToken"], TOKEN);
    assert_eq!(b[0]["DocumentVersion"], "2");
}

#[test]
fn start_makes_one_attempt_and_refuses_an_unresolved_version() {
    let (aws, replay) = adapter(vec![
        event(500, r#"{"__type":"InternalServerError","message":"oops"}"#),
        event(200, "{}"),
    ]);
    scope!(c, r, scope);
    assert!(run(aws.start_automation_execution(&scope, &start_request())).is_err());
    assert_eq!(replay.actual_requests().count(), 1);
    let mut req = start_request();
    req.document_version = "$LATEST".to_owned();
    let e = run(aws.start_automation_execution(&scope, &req)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
}

#[test]
fn describe_resolves_the_version_and_reads_the_content() {
    let describe = r#"{"Document":{"Name":"Doc-1","DocumentVersion":"7","Hash":"h","HashType":"Sha256","DocumentType":"Automation","Owner":"123456789012","Status":"Active","Description":"desc","PlatformTypes":["Linux"],"Parameters":[{"Name":"InstanceId","Type":"String","Description":"d"}]}}"#;
    let content = r#"{"Name":"Doc-1","DocumentVersion":"7","Content":"{\"schemaVersion\":\"0.3\",\"parameters\":{\"InstanceId\":{\"type\":\"AWS::EC2::Instance::Id\"}}}"}"#;
    let (aws, replay) = adapter(vec![event(200, describe), event(200, content)]);
    scope!(c, r, scope);
    let d = run(aws.describe_automation_document(&scope, "Doc-1", "$DEFAULT")).unwrap();
    assert_eq!(d.version, "7");
    assert_eq!(d.document_type, "Automation");
    assert!(d.content.unwrap().contains("AWS::EC2::Instance::Id"));
    let b = bodies(&replay);
    assert_eq!(b[0]["DocumentVersion"], "$DEFAULT");
    assert_eq!(b[1]["DocumentVersion"], "7");
    assert_eq!(b[1]["DocumentFormat"], "JSON");
    // GetDocument denied: the description is still returned, without content.
    let denied = r#"{"__type":"AccessDeniedException","message":"User: x is not authorized to perform: ssm:GetDocument"}"#;
    let (aws, _) = adapter(vec![event(200, describe), event(400, denied)]);
    let d = run(aws.describe_automation_document(&scope, "Doc-1", "$DEFAULT")).unwrap();
    assert!(d.content.is_none());
    assert_eq!(d.described_params.len(), 1);
}

#[test]
fn list_documents_filters_by_type_and_owner() {
    let page = r#"{"DocumentIdentifiers":[{"Name":"AWS-RestartEC2Instance","Owner":"Amazon","DocumentVersion":"1","PlatformTypes":["Linux","Windows"]}],"NextToken":"t2"}"#;
    let (aws, replay) = adapter(vec![event(200, page)]);
    scope!(c, r, scope);
    let p = run(aws.list_automation_documents(&scope, DocOwner::Amazon, Some("t1"))).unwrap();
    assert_eq!(p.items[0].name, "AWS-RestartEC2Instance");
    assert_eq!(p.next_token.as_deref(), Some("t2"));
    let b = bodies(&replay);
    assert_eq!(b[0]["NextToken"], "t1");
    let filters = b[0]["Filters"].as_array().unwrap();
    assert_eq!(filters[0]["Key"], "DocumentType");
    assert_eq!(filters[0]["Values"][0], "Automation");
    assert_eq!(filters[1]["Key"], "Owner");
    assert_eq!(filters[1]["Values"][0], "Amazon");
}

#[test]
fn shared_sends_private_and_all_sends_no_owner_filter() {
    let page = r#"{"DocumentIdentifiers":[]}"#;
    let (aws, replay) = adapter(vec![event(200, page), event(200, page)]);
    scope!(c, r, scope);
    run(aws.list_automation_documents(&scope, DocOwner::Shared, None)).unwrap();
    run(aws.list_automation_documents(&scope, DocOwner::All, None)).unwrap();
    let b = bodies(&replay);
    let shared = b[0]["Filters"].as_array().unwrap();
    assert_eq!(shared[1]["Key"], "Owner");
    assert_eq!(shared[1]["Values"][0], "Private");
    let all = b[1]["Filters"].as_array().unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["Key"], "DocumentType");
}
#[test]
fn an_invalid_filter_value_gets_a_clear_message() {
    let body = r#"{"__type":"InvalidFilterValue","message":"bad"}"#;
    let (aws, _replay) = adapter(vec![event(400, body)]);
    scope!(c, r, scope);
    let e = run(aws.list_automation_documents(&scope, DocOwner::Public, None)).unwrap_err();
    assert!(
        e.user_message.contains("refused the document filter"),
        "{e:?}"
    );
}
#[test]
fn executions_steps_and_stop_are_read_and_sent_as_designed() {
    let get = format!(
        r#"{{"AutomationExecution":{{"AutomationExecutionId":"{EXEC}","DocumentName":"Doc-1","DocumentVersion":"7","AutomationExecutionStatus":"InProgress","ParentAutomationExecutionId":"0aaaaaaa-0000-4000-8000-000000000001","Outputs":{{"a.b":["c"]}}}}}}"#
    );
    let steps = r#"{"StepExecutions":[{"StepName":"Stop","Action":"aws:changeInstanceState","StepStatus":"Failed","FailureMessage":"boom"}]}"#;
    let list = format!(
        r#"{{"AutomationExecutionMetadataList":[{{"AutomationExecutionId":"{EXEC}","DocumentName":"Doc-1","AutomationExecutionStatus":"CompletedWithFailure"}}]}}"#
    );
    let (aws, replay) = adapter(vec![
        event(200, &get),
        event(200, steps),
        event(200, &list),
        event(200, "{}"),
    ]);
    scope!(c, r, scope);
    let e = run(aws.get_automation_execution(&scope, EXEC)).unwrap();
    assert_eq!(e.status, "InProgress");
    assert!(e.parent_execution_id.is_some());
    assert_eq!(e.outputs["a.b"], ["c"]);
    let s = run(aws.describe_automation_step_executions(&scope, EXEC, None)).unwrap();
    assert_eq!(s.items[0].status, "Failed");
    assert_eq!(s.items[0].failure_message.as_deref(), Some("boom"));
    let l = run(aws.list_automation_executions(
        &scope,
        &ListAutomationExecutionsRequest {
            statuses: vec!["Failed".to_owned(), "TimedOut".to_owned()],
            document_prefix: Some("Doc".to_owned()),
            next_token: None,
        },
    ))
    .unwrap();
    assert_eq!(l.items[0].status, "CompletedWithFailure");
    run(aws.stop_automation_execution(&scope, EXEC)).unwrap();
    let b = bodies(&replay);
    assert_eq!(b[2]["Filters"][0]["Key"], "ExecutionStatus");
    assert_eq!(b[2]["Filters"][0]["Values"][1], "TimedOut");
    assert_eq!(b[2]["Filters"][1]["Key"], "DocumentNamePrefix");
    assert_eq!(b[3]["Type"], "Cancel");
    assert!(run(aws.stop_automation_execution(&scope, "bad")).is_err());
    assert_eq!(AUTOMATION_ACTIONS.len(), 8);
}
#[test]
fn list_documents_retries_throttling_up_to_five_attempts() {
    let throttled = r#"{"__type":"ThrottlingException","message":"Rate exceeded"}"#;
    let page = r#"{"DocumentIdentifiers":[{"Name":"AWS-RunPatchBaseline","Owner":"Amazon","DocumentVersion":"1"}]}"#;
    let mut events: Vec<ReplayEvent> = (0..4).map(|_| event(400, throttled)).collect();
    events.push(event(200, page));
    let (aws, replay) = adapter(events);
    scope!(c, r, scope);
    let p = run(aws.list_command_documents(&scope, DocOwner::Amazon, None)).unwrap();
    assert_eq!(p.items[0].name, "AWS-RunPatchBaseline");
    assert_eq!(replay.actual_requests().count(), 5);
    let events: Vec<ReplayEvent> = (0..6).map(|_| event(400, throttled)).collect();
    let (aws, replay) = adapter(events);
    let e = run(aws.list_command_documents(&scope, DocOwner::Amazon, None)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Throttled);
    assert_eq!(replay.actual_requests().count(), 5, "at most five attempts");
}
