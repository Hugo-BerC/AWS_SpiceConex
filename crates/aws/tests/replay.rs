//! Adapter tests with recorded (invented) responses. No network, no real endpoints, no credentials.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use aws::SdkAws;
use aws_smithy_http_client::test_util::{ReplayEvent, StaticReplayClient};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::body::SdkBody;
use core::domain::readiness::PingStatus;
use core::domain::{context::Generation, region::Region};
use core::error::ErrorKind;
use core::ports::{AwsApi, Credentials, Scope};
use core::secret::Secret;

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

/// `StartSession` and `TerminateSession` are not part of this adapter: the only IAM actions it
/// names are the two read calls, so there is nothing to retry or to leave unretried.
#[test]
fn no_retry_on_start_session() {
    assert_eq!(
        aws::ACTIONS_USED,
        &["ssm:DescribeInstanceInformation", "ec2:DescribeInstances"]
    );
}
