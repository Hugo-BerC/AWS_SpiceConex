//! Run Command adapter tests with recorded (invented) responses. No network, no real endpoints,
//! no credentials (docs/aws/m8-run-command.md).
#![allow(clippy::unwrap_used, clippy::expect_used)]
use aws::{SdkAws, RUN_COMMAND_ACTIONS};
use aws_smithy_http_client::test_util::{ReplayEvent, StaticReplayClient};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::body::SdkBody;
use core::domain::{context::Generation, region::Region};
use core::error::{AppError, ErrorKind};
use core::ports::{AwsApi, Credentials, ListCommandsRequest, Scope, SendCommandRequest};
use core::secret::Secret;
use std::collections::BTreeMap;
use time::OffsetDateTime;

const JSON: &str = "application/x-amz-json-1.1";
const NODE: &str = "i-0123456789abcdef0";
const NODE2: &str = "mi-0123456789abcdef0";
const CMD: &str = "11111111-2222-3333-4444-555555555555";
const KEY_CANARY: &str = "AKIAABCDEFGHIJKLMNOP";

fn event(status: u16, body: String) -> ReplayEvent {
    ReplayEvent::new(
        http::Request::builder()
            .uri("http://localhost/")
            .body(SdkBody::empty())
            .unwrap(),
        http::Response::builder()
            .status(status)
            .header("content-type", JSON)
            .body(SdkBody::from(body))
            .unwrap(),
    )
}
fn ok(body: &str) -> ReplayEvent {
    event(200, body.to_owned())
}
fn err(code: &str, message: &str) -> ReplayEvent {
    event(
        400,
        format!(r#"{{"__type":"{code}","message":"{message}"}}"#),
    )
}
fn server_error() -> ReplayEvent {
    event(
        500,
        r#"{"__type":"InternalServerError","message":"oops"}"#.to_owned(),
    )
}
fn throttle() -> ReplayEvent {
    err("ThrottlingException", "Rate exceeded")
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
fn bodies(replay: &StaticReplayClient) -> Vec<String> {
    replay
        .actual_requests()
        .map(|r| String::from_utf8_lossy(r.body().bytes().unwrap_or_default()).into_owned())
        .collect()
}
fn send_request() -> SendCommandRequest {
    let mut parameters = BTreeMap::new();
    parameters.insert("commands".to_owned(), vec!["uptime".to_owned()]);
    SendCommandRequest {
        document_name: "AWS-RunShellScript".to_owned(),
        document_version: "3".to_owned(),
        document_hash: Some("abc123".to_owned()),
        document_hash_type: Some("Sha256".to_owned()),
        instance_ids: vec![NODE.to_owned(), NODE2.to_owned()],
        parameters,
        comment: "spiceconex:1a2b3c4d".to_owned(),
        max_concurrency: "5".to_owned(),
        max_errors: "0".to_owned(),
        timeout_seconds: 600,
    }
}
const SEND_OK: &str = r#"{"Command":{"CommandId":"11111111-2222-3333-4444-555555555555","Status":"Pending","StatusDetails":"Pending","Comment":"spiceconex:1a2b3c4d","TargetCount":0,"CompletedCount":0,"ErrorCount":0,"DeliveryTimedOutCount":0,"DocumentName":"AWS-RunShellScript","InstanceIds":[],"Targets":[{"Key":"InstanceIds","Values":["i-0123456789abcdef0"]}]}}"#;

#[test]
fn send_command_sends_the_designed_fields_and_nothing_else() {
    let (aws, replay) = adapter(vec![ok(SEND_OK)]);
    scope!(c, r, scope);
    let out = run(aws.send_command(&scope, &send_request())).unwrap();
    assert_eq!(out.command_id, CMD);
    assert_eq!(out.status, "Pending");
    assert_eq!(out.comment, "spiceconex:1a2b3c4d");
    let b = bodies(&replay);
    assert_eq!(b.len(), 1);
    let v: serde_json::Value = serde_json::from_str(&b[0]).unwrap();
    assert_eq!(v["DocumentName"], "AWS-RunShellScript");
    assert_eq!(v["DocumentVersion"], "3");
    assert_eq!(v["DocumentHash"], "abc123");
    assert_eq!(v["DocumentHashType"], "Sha256");
    assert_eq!(v["InstanceIds"], serde_json::json!([NODE, NODE2]));
    assert_eq!(v["Parameters"]["commands"], serde_json::json!(["uptime"]));
    assert_eq!(v["Comment"], "spiceconex:1a2b3c4d");
    assert_eq!(v["MaxConcurrency"], "5");
    assert_eq!(v["MaxErrors"], "0");
    assert_eq!(v["TimeoutSeconds"], 600);
    for absent in [
        "Targets",
        "ServiceRoleArn",
        "NotificationConfig",
        "OutputS3BucketName",
        "OutputS3KeyPrefix",
        "CloudWatchOutputConfig",
        "AlarmConfiguration",
    ] {
        assert!(v.get(absent).is_none(), "{absent} must not be sent: {v}");
    }
    let _ = (&c, &r);
}

#[test]
fn send_command_is_never_retried() {
    for first in [throttle(), server_error()] {
        let (aws, replay) = adapter(vec![first, ok(SEND_OK)]);
        scope!(c, r, scope);
        let e = run(aws.send_command(&scope, &send_request())).unwrap_err();
        assert!(matches!(e.kind, ErrorKind::Throttled | ErrorKind::Internal));
        assert_eq!(replay.actual_requests().count(), 1, "one attempt only");
        let _ = (&c, &r);
    }
}

#[test]
fn send_command_refuses_bad_input_before_any_call() {
    type Mutation = Box<dyn Fn(&mut SendCommandRequest)>;
    let cases: Vec<Mutation> = vec![
        Box::new(|r| r.document_version = "$LATEST".to_owned()),
        Box::new(|r| r.document_version = "$DEFAULT".to_owned()),
        Box::new(|r| r.document_version = "0".to_owned()),
        Box::new(|r| r.document_name = "bad name!".to_owned()),
        Box::new(|r| r.instance_ids = vec![]),
        Box::new(|r| r.instance_ids = vec!["not-a-node".to_owned()]),
        Box::new(|r| r.instance_ids = vec![NODE.to_owned(), NODE.to_owned()]),
        Box::new(|r| {
            r.instance_ids = (0..51).map(|i| format!("i-{i:017x}")).collect();
        }),
        Box::new(|r| r.comment = "x".repeat(101)),
        Box::new(|r| r.comment = String::new()),
        Box::new(|r| r.max_concurrency = "0".to_owned()),
        Box::new(|r| r.max_concurrency = "101%".to_owned()),
        Box::new(|r| r.max_errors = "-1".to_owned()),
        Box::new(|r| r.timeout_seconds = 29),
        Box::new(|r| r.timeout_seconds = 2_592_001),
        Box::new(|r| r.document_hash_type = None),
        Box::new(|r| r.document_hash_type = Some("Sha1".to_owned())),
    ];
    for (i, mutate) in cases.iter().enumerate() {
        let (aws, replay) = adapter(vec![ok(SEND_OK)]);
        scope!(c, r, scope);
        let mut req = send_request();
        mutate(&mut req);
        let e = run(aws.send_command(&scope, &req)).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Validation, "case {i}");
        assert_eq!(replay.actual_requests().count(), 0, "case {i} made a call");
        let _ = (&c, &r);
    }
}

#[test]
fn send_command_accepts_percent_limits_and_no_hash() {
    let (aws, replay) = adapter(vec![ok(SEND_OK)]);
    scope!(c, r, scope);
    let mut req = send_request();
    req.max_concurrency = "10%".to_owned();
    req.max_errors = "100%".to_owned();
    req.document_hash = None;
    req.document_hash_type = None;
    run(aws.send_command(&scope, &req)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&bodies(&replay)[0]).unwrap();
    assert_eq!(v["MaxConcurrency"], "10%");
    assert!(v.get("DocumentHash").is_none());
    let _ = (&c, &r);
}

#[test]
fn send_response_without_a_valid_command_id_is_internal_and_not_recoverable() {
    for body in [r#"{}"#, r#"{"Command":{"CommandId":"short"}}"#] {
        let (aws, _) = adapter(vec![ok(body)]);
        scope!(c, r, scope);
        let e = run(aws.send_command(&scope, &send_request())).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Internal);
        assert!(!e.recoverable);
        let _ = (&c, &r);
    }
}

fn kind_of(code: &str, call: &str) -> AppError {
    let (aws, _) = adapter(vec![err(code, "synthetic")]);
    scope!(c, r, scope);
    let out = match call {
        "send" => run(aws.send_command(&scope, &send_request())).unwrap_err(),
        "describe" => run(aws.describe_document(&scope, "AWS-RunShellScript")).unwrap_err(),
        "invocation" => run(aws.get_command_invocation(&scope, CMD, NODE)).unwrap_err(),
        "list" => run(aws.list_command_invocations(&scope, CMD, None)).unwrap_err(),
        _ => run(aws.cancel_command(&scope, CMD, None)).unwrap_err(),
    };
    let _ = (&c, &r);
    out
}

#[test]
fn error_codes_map_per_contract_section_9() {
    let table: &[(&str, &str, ErrorKind, &str, bool)] = &[
        (
            "InvalidDocument",
            "send",
            ErrorKind::Unsupported,
            "The document is not available in this account or Region",
            true,
        ),
        (
            "InvalidDocumentVersion",
            "describe",
            ErrorKind::Validation,
            "The document version no longer exists",
            true,
        ),
        (
            "InvalidInstanceId",
            "send",
            ErrorKind::Validation,
            "A target is not a valid managed node",
            true,
        ),
        (
            "InvalidParameters",
            "send",
            ErrorKind::Validation,
            "Parameters do not match the document",
            true,
        ),
        (
            "UnsupportedPlatformType",
            "send",
            ErrorKind::Validation,
            "The document does not support the platform of a target",
            true,
        ),
        (
            "MaxDocumentSizeExceeded",
            "send",
            ErrorKind::Validation,
            "The document is too large (64 KB limit)",
            true,
        ),
        (
            "DuplicateInstanceId",
            "cancel",
            ErrorKind::Validation,
            "A target was listed twice",
            true,
        ),
        (
            "InvalidNotificationConfig",
            "send",
            ErrorKind::Internal,
            "Unexpected request error",
            false,
        ),
        (
            "InvalidOutputFolder",
            "send",
            ErrorKind::Internal,
            "Unexpected request error",
            false,
        ),
        (
            "InvalidRole",
            "send",
            ErrorKind::Internal,
            "Unexpected request error",
            false,
        ),
        (
            "InvalidFilterKey",
            "list",
            ErrorKind::Internal,
            "Unexpected request error",
            false,
        ),
        (
            "InvalidNextToken",
            "list",
            ErrorKind::Internal,
            "Unexpected request error",
            true,
        ),
        (
            "InvalidCommandId",
            "cancel",
            ErrorKind::Validation,
            "Unknown command ID",
            true,
        ),
        (
            "InvocationDoesNotExist",
            "invocation",
            ErrorKind::Validation,
            "No invocation for this node yet",
            true,
        ),
        (
            "InvalidPluginName",
            "invocation",
            ErrorKind::Validation,
            "Unknown step name",
            true,
        ),
        (
            "InternalServerError",
            "send",
            ErrorKind::Internal,
            "AWS reported an internal error",
            true,
        ),
    ];
    for (code, call, kind, message, recoverable) in table {
        let e = kind_of(code, call);
        assert_eq!(e.kind, *kind, "{code}");
        assert_eq!(e.user_message, *message, "{code}");
        assert_eq!(e.recoverable, *recoverable, "{code}");
        assert!(
            e.detail_redacted.contains(code),
            "{code}: {}",
            e.detail_redacted
        );
    }
}

#[test]
fn access_denied_keeps_the_action_for_each_call() {
    for (call, action) in [
        ("send", "ssm:SendCommand"),
        ("describe", "ssm:DescribeDocument"),
        ("invocation", "ssm:GetCommandInvocation"),
        ("list", "ssm:ListCommandInvocations"),
        ("cancel", "ssm:CancelCommand"),
    ] {
        let e = kind_of("AccessDeniedException", call);
        assert_eq!(e.kind, ErrorKind::AccessDenied, "{call}");
        assert_eq!(e.denied_action().unwrap().action, action, "{call}");
    }
}

#[test]
fn error_text_with_a_key_canary_is_redacted() {
    let (aws, _) = adapter(vec![err("InvalidInstanceId", KEY_CANARY)]);
    scope!(c, r, scope);
    let e = run(aws.send_command(&scope, &send_request())).unwrap_err();
    assert!(!e.detail_redacted.contains(KEY_CANARY));
    assert!(!e.user_message.contains(KEY_CANARY));
    let _ = (&c, &r);
}

#[test]
fn describe_document_reads_the_resolved_version_and_hash() {
    let body = r#"{"Document":{"Name":"AWS-RunShellScript","DocumentVersion":"7","Hash":"deadbeef","HashType":"Sha256","DocumentType":"Command","Owner":"Amazon","Status":"Active","PlatformTypes":["Linux","MacOS"],"Parameters":[{"Name":"commands","Type":"StringList"},{"Name":"workingDirectory","Type":"String"}]}}"#;
    let (aws, replay) = adapter(vec![ok(body)]);
    scope!(c, r, scope);
    let d = run(aws.describe_document(&scope, "AWS-RunShellScript")).unwrap();
    assert_eq!(d.version, "7");
    assert_eq!(d.hash, "deadbeef");
    assert_eq!(d.hash_type, "Sha256");
    assert_eq!(d.document_type, "Command");
    assert_eq!(d.status, "Active");
    assert_eq!(d.owner, "Amazon");
    assert_eq!(d.platform_types, vec!["Linux", "MacOS"]);
    assert_eq!(d.parameter_names, vec!["commands", "workingDirectory"]);
    let v: serde_json::Value = serde_json::from_str(&bodies(&replay)[0]).unwrap();
    assert_eq!(v["Name"], "AWS-RunShellScript");
    assert_eq!(v["DocumentVersion"], "$DEFAULT");
    let _ = (&c, &r);
}

#[test]
fn describe_document_rejects_a_bad_name_and_an_empty_response() {
    let (aws, replay) = adapter(vec![ok("{}")]);
    scope!(c, r, scope);
    let e = run(aws.describe_document(&scope, "no spaces")).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert_eq!(replay.actual_requests().count(), 0);
    let e = run(aws.describe_document(&scope, "AWS-RunShellScript")).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Internal);
    let _ = (&c, &r);
}

#[test]
fn reads_retry_up_to_three_attempts() {
    let (aws, replay) = adapter(vec![throttle(), throttle(), ok(r#"{"Commands":[]}"#)]);
    scope!(c, r, scope);
    let page = run(aws.list_commands(&scope, &ListCommandsRequest::default())).unwrap();
    assert!(page.items.is_empty());
    assert_eq!(replay.actual_requests().count(), 3);
    let (aws, replay) = adapter(vec![throttle(), throttle(), throttle(), ok("{}")]);
    let e = run(aws.list_command_invocations(&scope, CMD, None)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Throttled);
    assert_eq!(replay.actual_requests().count(), 3);
    let _ = (&c, &r);
}

#[test]
fn list_commands_sends_filters_page_size_and_token() {
    let body = r#"{"Commands":[{"CommandId":"11111111-2222-3333-4444-555555555555","Status":"InProgress","StatusDetails":"In Progress","Comment":"spiceconex:1a2b3c4d","TargetCount":2,"CompletedCount":1,"ErrorCount":0,"DeliveryTimedOutCount":0}],"NextToken":"tok-2"}"#;
    let (aws, replay) = adapter(vec![ok(body)]);
    scope!(c, r, scope);
    let when = OffsetDateTime::from_unix_timestamp(1_720_310_400).unwrap();
    let page = run(aws.list_commands(
        &scope,
        &ListCommandsRequest {
            command_id: None,
            invoked_after: Some(when),
            document_name: Some("AWS-RunShellScript".to_owned()),
            next_token: Some("tok-1".to_owned()),
            ..ListCommandsRequest::default()
        },
    ))
    .unwrap();
    assert_eq!(page.next_token.as_deref(), Some("tok-2"));
    assert_eq!(page.items[0].comment, "spiceconex:1a2b3c4d");
    assert_eq!(page.items[0].target_count, 2);
    assert_eq!(page.items[0].completed_count, 1);
    let v: serde_json::Value = serde_json::from_str(&bodies(&replay)[0]).unwrap();
    assert_eq!(v["MaxResults"], 50);
    assert_eq!(v["NextToken"], "tok-1");
    let filters = v["Filters"].as_array().unwrap();
    assert_eq!(filters.len(), 2);
    assert!(filters
        .iter()
        .any(|f| f["key"] == "InvokedAfter" && f["value"] == "2024-07-07T00:00:00Z"));
    assert!(filters
        .iter()
        .any(|f| f["key"] == "DocumentName" && f["value"] == "AWS-RunShellScript"));
    let _ = (&c, &r);
}

#[test]
fn list_commands_history_filters_and_fields() {
    let body = r#"{"Commands":[{"CommandId":"11111111-1111-4111-8111-111111111111","DocumentName":"AWS-RunPatchBaseline","Status":"Failed","RequestedDateTime":1720310400,"Parameters":{"Operation":["Install"]},"TargetCount":3,"CompletedCount":3,"ErrorCount":1}]}"#;
    let (aws, replay) = adapter(vec![ok(body)]);
    scope!(c, r, scope);
    let when = OffsetDateTime::from_unix_timestamp(1_720_310_400).unwrap();
    let page = run(aws.list_commands(
        &scope,
        &ListCommandsRequest {
            invoked_before: Some(when),
            status: Some("Failed".to_owned()),
            ..ListCommandsRequest::default()
        },
    ))
    .unwrap();
    let c0 = &page.items[0];
    assert_eq!(c0.document_name, "AWS-RunPatchBaseline");
    assert_eq!(c0.requested_at, Some(when));
    assert_eq!(c0.parameters["Operation"], vec!["Install".to_owned()]);
    let v: serde_json::Value = serde_json::from_str(&bodies(&replay)[0]).unwrap();
    let filters = v["Filters"].as_array().unwrap();
    assert!(filters
        .iter()
        .any(|f| f["key"] == "InvokedBefore" && f["value"] == "2024-07-07T00:00:00Z"));
    assert!(filters
        .iter()
        .any(|f| f["key"] == "Status" && f["value"] == "Failed"));
    let bad = ListCommandsRequest {
        status: Some("Bogus".to_owned()),
        ..ListCommandsRequest::default()
    };
    assert!(run(aws.list_commands(&scope, &bad)).is_err());
    let _ = (&c, &r);
}
#[test]
fn list_commands_by_id_validates_the_id() {
    let (aws, replay) = adapter(vec![ok(r#"{"Commands":[]}"#)]);
    scope!(c, r, scope);
    let bad = ListCommandsRequest {
        command_id: Some("nope".to_owned()),
        ..ListCommandsRequest::default()
    };
    assert_eq!(
        run(aws.list_commands(&scope, &bad)).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(replay.actual_requests().count(), 0);
    let good = ListCommandsRequest {
        command_id: Some(CMD.to_owned()),
        ..ListCommandsRequest::default()
    };
    run(aws.list_commands(&scope, &good)).unwrap();
    let v: serde_json::Value = serde_json::from_str(&bodies(&replay)[0]).unwrap();
    assert_eq!(v["CommandId"], CMD);
    assert!(v.get("Filters").is_none());
    let _ = (&c, &r);
}

#[test]
fn list_invocations_returns_nodes_without_details() {
    let body = r#"{"CommandInvocations":[{"InstanceId":"i-0123456789abcdef0","Status":"Success","StatusDetails":"Success"},{"InstanceId":"mi-0123456789abcdef0","Status":"InProgress","StatusDetails":"In Progress"}],"NextToken":"more"}"#;
    let (aws, replay) = adapter(vec![ok(body)]);
    scope!(c, r, scope);
    let page = run(aws.list_command_invocations(&scope, CMD, Some("t0"))).unwrap();
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[1].status_details, "In Progress");
    assert_eq!(page.next_token.as_deref(), Some("more"));
    let v: serde_json::Value = serde_json::from_str(&bodies(&replay)[0]).unwrap();
    assert_eq!(v["CommandId"], CMD);
    assert_eq!(v["Details"], false);
    assert_eq!(v["MaxResults"], 50);
    assert_eq!(v["NextToken"], "t0");
    let _ = (&c, &r);
}

#[test]
fn get_invocation_returns_output_and_omits_plugin_name() {
    let body = r#"{"CommandId":"11111111-2222-3333-4444-555555555555","InstanceId":"i-0123456789abcdef0","Status":"Failed","StatusDetails":"Failed","ResponseCode":2,"StandardOutputContent":"hello\n","StandardErrorContent":"boom\n"}"#;
    let (aws, replay) = adapter(vec![ok(body)]);
    scope!(c, r, scope);
    let out = run(aws.get_command_invocation(&scope, CMD, NODE)).unwrap();
    assert_eq!(out.status, "Failed");
    assert_eq!(out.stdout, "hello\n");
    assert_eq!(out.stderr, "boom\n");
    assert_eq!(out.response_code, Some(2));
    let v: serde_json::Value = serde_json::from_str(&bodies(&replay)[0]).unwrap();
    assert_eq!(v["CommandId"], CMD);
    assert_eq!(v["InstanceId"], NODE);
    assert!(v.get("PluginName").is_none());
    let _ = (&c, &r);
}

#[test]
fn get_invocation_refuses_bad_ids_before_any_call() {
    let (aws, replay) = adapter(vec![ok("{}")]);
    scope!(c, r, scope);
    assert!(run(aws.get_command_invocation(&scope, "x", NODE)).is_err());
    assert!(run(aws.get_command_invocation(&scope, CMD, "bad")).is_err());
    assert_eq!(replay.actual_requests().count(), 0);
    let _ = (&c, &r);
}

#[test]
fn cancel_sends_the_command_id_with_or_without_nodes_and_never_retries() {
    let (aws, replay) = adapter(vec![ok("{}"), ok("{}")]);
    scope!(c, r, scope);
    run(aws.cancel_command(&scope, CMD, None)).unwrap();
    run(aws.cancel_command(&scope, CMD, Some(&[NODE.to_owned()]))).unwrap();
    let b = bodies(&replay);
    let all: serde_json::Value = serde_json::from_str(&b[0]).unwrap();
    assert_eq!(all["CommandId"], CMD);
    assert!(all.get("InstanceIds").is_none());
    let some: serde_json::Value = serde_json::from_str(&b[1]).unwrap();
    assert_eq!(some["InstanceIds"], serde_json::json!([NODE]));

    let (aws, replay) = adapter(vec![server_error(), ok("{}")]);
    let e = run(aws.cancel_command(&scope, CMD, None)).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Internal);
    assert_eq!(replay.actual_requests().count(), 1);
    let _ = (&c, &r);
}

#[test]
fn cancel_refuses_bad_input_before_any_call() {
    let (aws, replay) = adapter(vec![ok("{}")]);
    scope!(c, r, scope);
    assert!(run(aws.cancel_command(&scope, "bad", None)).is_err());
    assert!(run(aws.cancel_command(&scope, CMD, Some(&[]))).is_err());
    assert!(run(aws.cancel_command(&scope, CMD, Some(&["x".to_owned()]))).is_err());
    assert_eq!(replay.actual_requests().count(), 0);
    let _ = (&c, &r);
}

#[test]
fn actions_list_has_the_six_run_command_calls() {
    assert_eq!(
        RUN_COMMAND_ACTIONS,
        &[
            "ssm:SendCommand",
            "ssm:DescribeDocument",
            "ssm:ListCommands",
            "ssm:ListCommandInvocations",
            "ssm:GetCommandInvocation",
            "ssm:CancelCommand"
        ]
    );
}
