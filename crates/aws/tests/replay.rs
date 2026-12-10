//! Adapter tests with recorded (invented) responses. No network, no real endpoints, no credentials.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use aws::SdkAws;
use aws_smithy_http_client::test_util::{ReplayEvent, StaticReplayClient};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::body::SdkBody;
use core::domain::readiness::PingStatus;
use core::domain::{context::Generation, region::Region};
use core::error::ErrorKind;
use core::ports::{AwsApi, Credentials, Scope, StartSessionRequest};
use core::secret::Secret;
use std::collections::BTreeMap;

const JSON: &str = "application/x-amz-json-1.1";

fn event(status: u16, content_type: &str, body: String) -> ReplayEvent {
    ReplayEvent::new(
        http::Request::builder()
            .uri("http://localhost/")
            .body(SdkBody::empty())
            .unwrap(),
        http::Response::builder()
            .status(status)
            .header("content-type", content_type)
            .body(SdkBody::from(body))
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

fn ssm_page(page: usize, size: usize, next: Option<String>) -> String {
    let items: Vec<String> = (0..size)
        .map(|i| {
            let n = page * size + i;
            format!(
                r#"{{"InstanceId":"i-{n:017x}","PingStatus":"{}","AgentVersion":"3.3.0","PlatformName":"Amazon Linux","ComputerName":"host-{n}","IPAddress":"10.0.{}.{}"}}"#,
                if n.is_multiple_of(10) { "ConnectionLost" } else { "Online" },
                n / 250,
                n % 250
            )
        })
        .collect();
    let token = next.map_or(String::new(), |t| format!(r#","NextToken":"{t}""#));
    format!(
        r#"{{"InstanceInformationList":[{}]{token}}}"#,
        items.join(",")
    )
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

#[test]
fn fleet_paginates_1000_in_20_pages() {
    let events: Vec<ReplayEvent> = (0..20)
        .map(|p| {
            let next = (p < 19).then(|| format!("page-{}", p + 1));
            event(200, JSON, ssm_page(p, 50, next))
        })
        .collect();
    let (aws, replay) = adapter(events);
    scope!(c, r, scope);
    let all = run(async {
        let mut token: Option<String> = None;
        let mut all = Vec::new();
        loop {
            let page = aws
                .describe_instance_information(&scope, token.as_deref())
                .await
                .unwrap();
            all.extend(page.items);
            token = page.next_token;
            if token.is_none() {
                return all;
            }
        }
    });
    assert_eq!(all.len(), 1000);
    assert_eq!(all[0].ping, PingStatus::ConnectionLost);
    assert_eq!(all[1].ping, PingStatus::Online);
    assert_eq!(replay.actual_requests().count(), 20);
    let _ = (&c, &r);
}

#[test]
fn standard_retry_max_3() {
    let throttle = || {
        event(
            400,
            JSON,
            r#"{"__type":"ThrottlingException","message":"Rate exceeded"}"#.to_owned(),
        )
    };
    let (aws, replay) = adapter(vec![throttle(), throttle(), throttle()]);
    scope!(c, r, scope);
    let e = run(aws.describe_instance_information(&scope, None))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::Throttled);
    assert_eq!(replay.actual_requests().count(), 3);
    let _ = (&c, &r);
}

#[test]
fn access_denied_keeps_action_ssm() {
    let (aws, _) = adapter(vec![event(
        400,
        JSON,
        r#"{"__type":"AccessDeniedException","Message":"User is not authorized to perform: ssm:DescribeInstanceInformation"}"#
            .to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.describe_instance_information(&scope, None))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::AccessDenied);
    assert!(e
        .detail_redacted
        .contains("action=ssm:DescribeInstanceInformation"));
    let _ = (&c, &r);
}

#[test]
fn access_denied_keeps_action_ec2() {
    let (aws, _) = adapter(vec![event(
        403,
        "text/xml",
        "<Response><Errors><Error><Code>UnauthorizedOperation</Code><Message>You are not authorized</Message></Error></Errors><RequestID>r-1</RequestID></Response>".to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.describe_instances(&scope, &["i-0123456789abcdef0".to_owned()]))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::AccessDenied);
    assert!(e.detail_redacted.contains("action=ec2:DescribeInstances"));
    let _ = (&c, &r);
}

#[test]
fn describe_instances_maps_tags_and_state() {
    let body = "<DescribeInstancesResponse><requestId>r-1</requestId><reservationSet><item><reservationId>r-1</reservationId><instancesSet><item><instanceId>i-0123456789abcdef0</instanceId><instanceState><code>16</code><name>running</name></instanceState><privateIpAddress>10.0.0.5</privateIpAddress><tagSet><item><key>Name</key><value>web-1</value></item><item><key>Env</key><value>dev</value></item></tagSet></item></instancesSet></item></reservationSet></DescribeInstancesResponse>";
    let (aws, _) = adapter(vec![event(200, "text/xml", body.to_owned())]);
    scope!(c, r, scope);
    let found = run(aws.describe_instances(&scope, &["i-0123456789abcdef0".to_owned()])).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].state, "running");
    assert_eq!(found[0].private_ip.as_deref(), Some("10.0.0.5"));
    assert_eq!(found[0].name(), Some("web-1"));
    let _ = (&c, &r);
}

#[test]
fn describe_instances_without_ids_lists_the_region() {
    let body = "<DescribeInstancesResponse><requestId>r-1</requestId><reservationSet><item><reservationId>r-1</reservationId><instancesSet><item><instanceId>i-0123456789abcdef0</instanceId><instanceState><code>16</code><name>running</name></instanceState></item></instancesSet></item></reservationSet></DescribeInstancesResponse>";
    let (aws, replay) = adapter(vec![event(200, "text/xml", body.to_owned())]);
    scope!(c, r, scope);
    let found = run(aws.describe_instances(&scope, &[])).unwrap();
    assert_eq!(found.len(), 1);
    let sent = replay
        .actual_requests()
        .next()
        .map(|r| String::from_utf8_lossy(r.body().bytes().unwrap_or_default()).into_owned())
        .unwrap_or_default();
    assert!(!sent.contains("InstanceId"), "no ID filter is sent: {sent}");
    let _ = (&c, &r);
}

#[test]
fn describe_instances_rejects_more_than_100_ids_before_any_call() {
    let (aws, replay) = adapter(vec![]);
    scope!(c, r, scope);
    let ids: Vec<String> = (0..101).map(|n| format!("i-{n:017x}")).collect();
    let e = run(aws.describe_instances(&scope, &ids)).err().unwrap();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert_eq!(replay.actual_requests().count(), 0);
    let _ = (&c, &r);
}

#[test]
fn caller_identity_comes_from_sts_response() {
    let body = "<GetCallerIdentityResponse><GetCallerIdentityResult><Arn>arn:aws:sts::123456789012:assumed-role/Dev/me</Arn><UserId>AROAEXAMPLE:me</UserId><Account>123456789012</Account></GetCallerIdentityResult><ResponseMetadata><RequestId>r-1</RequestId></ResponseMetadata></GetCallerIdentityResponse>";
    let (aws, _) = adapter(vec![event(200, "text/xml", body.to_owned())]);
    scope!(c, r, scope);
    let id = run(aws.caller_identity(&scope)).unwrap();
    assert_eq!(id.account_id, "123456789012");
    assert_eq!(
        id.principal_arn,
        "arn:aws:sts::123456789012:assumed-role/Dev/me"
    );
    let _ = (&c, &r);
}

#[test]
fn expired_token_maps_to_credential_error_and_redacts() {
    let body = "<ErrorResponse><Error><Type>Sender</Type><Code>ExpiredToken</Code><Message>token AKIAABCDEFGHIJKLMNOP expired</Message></Error><RequestId>r-1</RequestId></ErrorResponse>";
    let (aws, _) = adapter(vec![event(400, "text/xml", body.to_owned())]);
    scope!(c, r, scope);
    let e = run(aws.caller_identity(&scope)).err().unwrap();
    assert_eq!(e.kind, ErrorKind::CredentialError);
    assert!(!e.detail_redacted.contains("AKIAABCDEFGHIJKLMNOP"));
    let _ = (&c, &r);
}

const NODE: &str = "i-0123456789abcdef0";
const TOKEN_CANARY: &str = "TOKEN-CANARY-0123456789";
fn start_ok() -> ReplayEvent {
    event(
        200,
        JSON,
        format!(
            r#"{{"SessionId":"user-0abc","StreamUrl":"wss://ssmmessages.example/v1/data-channel/user-0abc","TokenValue":"{TOKEN_CANARY}"}}"#
        ),
    )
}
fn shell_request() -> StartSessionRequest {
    StartSessionRequest {
        target: NODE.to_owned(),
        document: None,
        parameters: BTreeMap::new(),
        reason: "SpiceConex 0.0.0; test".to_owned(),
    }
}
fn sent_body(replay: &StaticReplayClient) -> String {
    replay
        .actual_requests()
        .next()
        .map(|r| String::from_utf8_lossy(r.body().bytes().unwrap_or_default()).into_owned())
        .unwrap_or_default()
}
fn throttle() -> ReplayEvent {
    event(
        400,
        JSON,
        r#"{"__type":"ThrottlingException","message":"Rate exceeded"}"#.to_owned(),
    )
}
#[test]
fn start_session_shell_omits_document_and_parameters() {
    let (aws, replay) = adapter(vec![start_ok()]);
    scope!(c, r, scope);
    let out = run(aws.start_session(&scope, &shell_request())).unwrap();
    assert_eq!(out.session_id, "user-0abc");
    let body = sent_body(&replay);
    assert!(body.contains(NODE) && body.contains("SpiceConex 0.0.0; test"));
    assert!(!body.contains("DocumentName"), "{body}");
    assert!(!body.contains("Parameters"), "{body}");
    let json = out.response.expose();
    assert!(
        json.contains("SessionId") && json.contains("StreamUrl") && json.contains(TOKEN_CANARY)
    );
    let _ = (&c, &r);
}
#[test]
fn start_session_tunnel_sends_document_and_parameters() {
    let (aws, replay) = adapter(vec![start_ok()]);
    scope!(c, r, scope);
    let mut parameters = BTreeMap::new();
    parameters.insert("portNumber".to_owned(), vec!["5432".to_owned()]);
    parameters.insert("localPortNumber".to_owned(), vec!["15432".to_owned()]);
    parameters.insert("host".to_owned(), vec!["db.internal".to_owned()]);
    let req = StartSessionRequest {
        document: Some("AWS-StartPortForwardingSessionToRemoteHost".to_owned()),
        parameters,
        ..shell_request()
    };
    run(aws.start_session(&scope, &req)).unwrap();
    let body = sent_body(&replay);
    for needle in [
        "AWS-StartPortForwardingSessionToRemoteHost",
        "portNumber",
        "localPortNumber",
        "db.internal",
        "Reason",
    ] {
        assert!(body.contains(needle), "{needle} missing in {body}");
    }
    let _ = (&c, &r);
}
#[test]
fn start_session_refuses_unknown_document_and_bad_target_before_any_call() {
    let (aws, replay) = adapter(vec![]);
    scope!(c, r, scope);
    let bad_doc = StartSessionRequest {
        document: Some("AWS-RunShellScript".to_owned()),
        ..shell_request()
    };
    assert_eq!(
        run(aws.start_session(&scope, &bad_doc)).err().unwrap().kind,
        ErrorKind::Validation
    );
    let bad_target = StartSessionRequest {
        target: "web-1".to_owned(),
        ..shell_request()
    };
    assert!(run(aws.start_session(&scope, &bad_target)).is_err());
    assert_eq!(replay.actual_requests().count(), 0);
    let _ = (&c, &r);
}
#[test]
fn no_retry_on_start_session() {
    // Three throttles are queued. A retrying client would consume more than one.
    let (aws, replay) = adapter(vec![throttle(), throttle(), throttle()]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::Throttled);
    assert_eq!(replay.actual_requests().count(), 1);
    let _ = (&c, &r);
}
#[test]
fn no_retry_on_server_error_for_start_and_terminate() {
    let fail = || {
        event(
            500,
            JSON,
            r#"{"__type":"InternalServerError","message":"boom"}"#.to_owned(),
        )
    };
    let (aws, replay) = adapter(vec![fail(), fail(), fail()]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::Internal);
    assert_eq!(replay.actual_requests().count(), 1);
    let (aws, replay) = adapter(vec![fail(), fail(), fail()]);
    let e = run(aws.terminate_session(&scope, "user-0abc"))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::Internal);
    assert_eq!(replay.actual_requests().count(), 1);
    let _ = (&c, &r);
}
#[test]
fn start_session_access_denied_keeps_action() {
    let (aws, _) = adapter(vec![event(
        400,
        JSON,
        r#"{"__type":"AccessDeniedException","message":"not authorized to perform ssm:StartSession"}"#.to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::AccessDenied);
    assert!(e.detail_redacted.contains("action=ssm:StartSession"));
    let _ = (&c, &r);
}
#[test]
fn target_not_connected_maps_to_validation() {
    let (aws, _) = adapter(vec![event(
        400,
        JSON,
        r#"{"__type":"TargetNotConnected","message":"not connected"}"#.to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::Validation);
    assert!(e.detail_redacted.contains("code=TargetNotConnected"));
    let _ = (&c, &r);
}
#[test]
fn incomplete_start_response_is_internal_and_not_recoverable() {
    let (aws, _) = adapter(vec![event(
        200,
        JSON,
        r#"{"SessionId":"user-0abc"}"#.to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::Internal);
    assert!(!e.recoverable);
    let _ = (&c, &r);
}
#[test]
fn debug_output_never_shows_the_token() {
    let (aws, _) = adapter(vec![start_ok()]);
    scope!(c, r, scope);
    let out = run(aws.start_session(&scope, &shell_request())).unwrap();
    let shown = format!("{out:?}");
    assert!(shown.contains("user-0abc"));
    assert!(!shown.contains(TOKEN_CANARY) && !shown.contains("StreamUrl"));
    let _ = (&c, &r);
}
#[test]
fn terminate_session_sends_the_session_id() {
    let (aws, replay) = adapter(vec![event(
        200,
        JSON,
        r#"{"SessionId":"user-0abc"}"#.to_owned(),
    )]);
    scope!(c, r, scope);
    run(aws.terminate_session(&scope, "user-0abc")).unwrap();
    assert!(sent_body(&replay).contains("user-0abc"));
    assert!(run(aws.terminate_session(&scope, "")).is_err());
    let _ = (&c, &r);
}
#[test]
fn actions_used_lists_all_four_calls() {
    assert_eq!(
        aws::ACTIONS_USED,
        &[
            "ssm:DescribeInstanceInformation",
            "ec2:DescribeInstances",
            "ssm:StartSession",
            "ssm:TerminateSession"
        ]
    );
}

const DENIED_START: &str = "User: arn:aws:sts::123456789012:assumed-role/Dev/alice is not authorized to perform: ssm:StartSession on resource: arn:aws:ec2:us-east-1:123456789012:instance/i-0123456789abcdef0 because no identity-based policy allows the ssm:StartSession action";

#[test]
fn start_session_denied_has_action_and_resource() {
    let (aws, _) = adapter(vec![event(
        400,
        JSON,
        format!(r#"{{"__type":"AccessDeniedException","Message":"{DENIED_START}"}}"#),
    )]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    let d = e.denied_action().unwrap();
    assert_eq!(d.action, "ssm:StartSession");
    assert_eq!(
        d.resource.as_deref(),
        Some("arn:aws:ec2:us-east-1:123456789012:instance/i-0123456789abcdef0")
    );
    let _ = (&c, &r);
}

#[test]
fn describe_instance_information_denied_has_action() {
    let (aws, _) = adapter(vec![event(
        400,
        JSON,
        r#"{"__type":"AccessDeniedException","Message":"User: arn:aws:sts::123456789012:assumed-role/Dev/alice is not authorized to perform: ssm:DescribeInstanceInformation because no identity-based policy allows the ssm:DescribeInstanceInformation action"}"#.to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.describe_instance_information(&scope, None))
        .err()
        .unwrap();
    let d = e.denied_action().unwrap();
    assert_eq!(d.action, "ssm:DescribeInstanceInformation");
    assert_eq!(d.resource, None);
    let _ = (&c, &r);
}

#[test]
fn describe_instances_denied_drops_encoded_message() {
    let (aws, _) = adapter(vec![event(
        403,
        "text/xml",
        "<Response><Errors><Error><Code>UnauthorizedOperation</Code><Message>You are not authorized to perform this operation. User: arn:aws:sts::123456789012:assumed-role/Dev/alice is not authorized to perform: ec2:DescribeInstances because no identity-based policy allows the ec2:DescribeInstances action. Encoded authorization failure message: ZW5jb2RlZGJsb2I</Message></Error></Errors><RequestID>r-1</RequestID></Response>".to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.describe_instances(&scope, &["i-0123456789abcdef0".to_owned()]))
        .err()
        .unwrap();
    let d = e.denied_action().unwrap();
    assert_eq!(d.action, "ec2:DescribeInstances");
    assert!(!e.detail_redacted.contains("ZW5jb2RlZGJsb2I"));
    let _ = (&c, &r);
}

#[test]
fn denied_unknown_format_is_generic_denied_with_call_action() {
    let (aws, _) = adapter(vec![event(
        400,
        JSON,
        r#"{"__type":"AccessDeniedException","Message":"Something unexpected happened"}"#
            .to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    assert_eq!(e.kind, ErrorKind::AccessDenied);
    let d = e.denied_action().unwrap();
    assert_eq!(d.action, "ssm:StartSession");
    assert_eq!(d.resource, None);
    let _ = (&c, &r);
}

#[test]
fn denied_message_with_access_key_canary_is_redacted() {
    let (aws, _) = adapter(vec![event(
        400,
        JSON,
        r#"{"__type":"AccessDeniedException","Message":"User: AKIAABCDEFGHIJKLMNOP is not authorized to perform: ssm:StartSession on resource: arn:aws:ec2:us-east-1:123456789012:instance/AKIAABCDEFGHIJKLMNOP"}"#.to_owned(),
    )]);
    scope!(c, r, scope);
    let e = run(aws.start_session(&scope, &shell_request()))
        .err()
        .unwrap();
    let all = format!(
        "{} {} {:?}",
        e.user_message,
        e.detail_redacted,
        e.denied_action()
    );
    assert!(!all.contains("AKIAABCDEFGHIJKLMNOP"));
    let _ = (&c, &r);
}

#[test]
fn ssm_maps_last_ping_and_platform_type_when_present() {
    let body = r#"{"InstanceInformationList":[{"InstanceId":"i-0123456789abcdef0","PingStatus":"ConnectionLost","LastPingDateTime":1799990000.0,"PlatformType":"Linux"}]}"#;
    let (aws, _) = adapter(vec![event(200, JSON, body.to_owned())]);
    scope!(c, r, scope);
    let page = run(aws.describe_instance_information(&scope, None)).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].last_ping, Some(1_799_990_000));
    assert_eq!(page.items[0].platform_type.as_deref(), Some("Linux"));
    let _ = (&c, &r);
}

#[test]
fn ssm_maps_none_when_the_extra_fields_are_absent_or_out_of_range() {
    let body = r#"{"InstanceInformationList":[{"InstanceId":"i-0123456789abcdef0","PingStatus":"Online"},{"InstanceId":"i-0123456789abcdef1","PingStatus":"Online","LastPingDateTime":-5.0},{"InstanceId":"i-0123456789abcdef2","PingStatus":"Online","LastPingDateTime":9999999999999.0}]}"#;
    let (aws, _) = adapter(vec![event(200, JSON, body.to_owned())]);
    scope!(c, r, scope);
    let page = run(aws.describe_instance_information(&scope, None)).unwrap();
    assert_eq!(page.items.len(), 3);
    for item in &page.items {
        assert_eq!(item.last_ping, None);
        assert_eq!(item.platform_type, None);
    }
    let _ = (&c, &r);
}

#[test]
fn ec2_maps_profile_name_reason_and_launch_time_when_present() {
    let body = "<DescribeInstancesResponse><requestId>r-1</requestId><reservationSet><item><reservationId>r-1</reservationId><instancesSet><item><instanceId>i-0123456789abcdef0</instanceId><instanceState><code>80</code><name>stopped</name></instanceState><reason>User initiated (2026-12-01 10:00:00 GMT)</reason><launchTime>2026-11-01T10:00:00.000Z</launchTime><iamInstanceProfile><arn>arn:aws:iam::123456789012:instance-profile/path/web-role</arn><id>AIPAEXAMPLE</id></iamInstanceProfile></item></instancesSet></item></reservationSet></DescribeInstancesResponse>";
    let (aws, _) = adapter(vec![event(200, "text/xml", body.to_owned())]);
    scope!(c, r, scope);
    let found = run(aws.describe_instances(&scope, &[])).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].state, "stopped");
    assert_eq!(found[0].instance_profile.as_deref(), Some("web-role"));
    assert_eq!(
        found[0].state_reason.as_deref(),
        Some("User initiated (2026-12-01 10:00:00 GMT)")
    );
    assert_eq!(found[0].launch_time, Some(1_793_527_200));
    let _ = (&c, &r);
}

#[test]
fn ec2_maps_none_when_the_extra_fields_are_absent() {
    let body = "<DescribeInstancesResponse><requestId>r-1</requestId><reservationSet><item><reservationId>r-1</reservationId><instancesSet><item><instanceId>i-0123456789abcdef0</instanceId><instanceState><code>16</code><name>running</name></instanceState></item></instancesSet></item></reservationSet></DescribeInstancesResponse>";
    let (aws, _) = adapter(vec![event(200, "text/xml", body.to_owned())]);
    scope!(c, r, scope);
    let found = run(aws.describe_instances(&scope, &[])).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].instance_profile, None);
    assert_eq!(found[0].state_reason, None);
    assert_eq!(found[0].launch_time, None);
    let _ = (&c, &r);
}
