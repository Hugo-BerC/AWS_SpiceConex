//! M5 canary: text that comes back from the AWS service (error messages, request ids, resource
//! names) is free text. Seeded secrets in it must not survive in any field of the mapped
//! `AppError`, in its `Debug` or `Display` output, or in its serialised form (the error dialog).
//! No network: recorded responses only.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use aws::SdkAws;
use aws_smithy_http_client::test_util::{ReplayEvent, StaticReplayClient};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::body::SdkBody;
use core::domain::{context::Generation, region::Region};
use core::error::AppError;
use core::ports::{AwsApi, Credentials, Scope, StartSessionRequest};
use core::secret::Secret;
use std::collections::BTreeMap;
const JSON: &str = "application/x-amz-json-1.1";
const AKID: &str = "AKIACANARY0000000001";
const SECRET: &str = "canary-secret-access-key-0001";
const TOKEN: &str = "canary-session-token-0001";
const TOKEN_VALUE: &str = "canary-token-value-0001";
const STREAM_URL: &str = "wss://ssmmessages.example/v1/data-channel/canary-stream-url-0001";
const B64: &str = "QUJDREVGR0hJSktMTU5PUFFSU1RVVldYWVowMTIzNDU2Nzg5";
fn canaries() -> [&'static str; 6] {
    [AKID, SECRET, TOKEN, TOKEN_VALUE, STREAM_URL, B64]
}
/// Service text that carries every secret shape in the key=value form tools print.
fn leaky() -> String {
    format!(
        "AccessKeyId={AKID} SecretAccessKey={SECRET} SessionToken={TOKEN} TokenValue={TOKEN_VALUE} StreamUrl={STREAM_URL} blob {B64}"
    )
}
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
fn adapter(events: Vec<ReplayEvent>) -> SdkAws {
    SdkAws::with_http_client(SharedHttpClient::new(StaticReplayClient::new(events)))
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
/// Every place an error can reach a user or a log: dialog fields, `Debug`, `Display`, JSON and
/// the parsed denied action.
fn assert_clean(label: &str, e: &AppError) {
    let mut seen = format!("{e:?}|{e}|{}|{}", e.user_message, e.detail_redacted);
    seen.push_str(&serde_json::to_string(e).unwrap());
    if let Some(d) = e.denied_action() {
        seen.push_str(&d.action);
        seen.push_str(d.resource.as_deref().unwrap_or_default());
        seen.push_str(&serde_json::to_string(&d).unwrap());
    }
    for c in canaries() {
        assert!(!seen.contains(c), "{label}: canary {c} leaked in {seen}");
    }
}
fn json_error(code: &str, message: &str) -> ReplayEvent {
    event(
        400,
        JSON,
        format!(r#"{{"__type":"{code}","message":"{message}","Message":"{message}"}}"#),
    )
}
fn xml_error(code: &str, message: &str) -> ReplayEvent {
    event(
        400,
        "text/xml",
        format!(
            "<Response><Errors><Error><Code>{code}</Code><Message>{message}</Message></Error></Errors><RequestID>{AKID}</RequestID></Response>"
        ),
    )
}
fn sts_error(code: &str, message: &str) -> ReplayEvent {
    event(
        400,
        "text/xml",
        format!(
            "<ErrorResponse><Error><Type>Sender</Type><Code>{code}</Code><Message>{message}</Message></Error><RequestId>r-1</RequestId></ErrorResponse>"
        ),
    )
}
fn request() -> StartSessionRequest {
    StartSessionRequest {
        target: "i-0123456789abcdef0".to_owned(),
        document: None,
        parameters: BTreeMap::new(),
        reason: "SpiceConex 0.0.0; test".to_owned(),
    }
}
#[test]
fn canary_sdk_error_text_absent_from_every_mapped_error() {
    scope!(c, r, scope);
    let denied = format!(
        "User: arn:aws:sts::123456789012:assumed-role/Dev/alice is not authorized to perform: ssm:StartSession on resource: arn:aws:ec2:us-east-1:123456789012:instance/{AKID} because {}",
        leaky()
    );
    let cases: Vec<(&str, AppError)> = vec![
        (
            "ssm describe denied",
            run(adapter(vec![json_error("AccessDeniedException", &denied)])
                .describe_instance_information(&scope, None))
            .err()
            .unwrap(),
        ),
        (
            "ssm describe throttled",
            run(adapter(
                (0..3)
                    .map(|_| json_error("ThrottlingException", &leaky()))
                    .collect(),
            )
            .describe_instance_information(&scope, None))
            .err()
            .unwrap(),
        ),
        (
            "ssm describe server error",
            run(adapter(vec![event(
                500,
                JSON,
                format!(
                    r#"{{"__type":"InternalServerError","message":"{}"}}"#,
                    leaky()
                ),
            )])
            .describe_instance_information(&scope, None))
            .err()
            .unwrap(),
        ),
        (
            "ssm describe unparseable body",
            run(adapter(vec![event(
                502,
                "text/html",
                format!("<html>{}</html>", leaky()),
            )])
            .describe_instance_information(&scope, None))
            .err()
            .unwrap(),
        ),
        (
            "ec2 describe denied (xml)",
            run(adapter(vec![xml_error("UnauthorizedOperation", &denied)])
                .describe_instances(&scope, &["i-0123456789abcdef0".to_owned()]))
            .err()
            .unwrap(),
        ),
        (
            "ec2 describe other (xml)",
            run(adapter(vec![xml_error("SomethingElse", &leaky())])
                .describe_instances(&scope, &["i-0123456789abcdef0".to_owned()]))
            .err()
            .unwrap(),
        ),
        (
            "sts expired",
            run(adapter(vec![sts_error("ExpiredToken", &leaky())]).caller_identity(&scope))
                .err()
                .unwrap(),
        ),
        (
            "sts other",
            run(adapter(vec![sts_error("Other", &leaky())]).caller_identity(&scope))
                .err()
                .unwrap(),
        ),
        (
            "start session denied",
            run(adapter(vec![json_error("AccessDeniedException", &denied)])
                .start_session(&scope, &request()))
            .err()
            .unwrap(),
        ),
        (
            "start session target not connected",
            run(adapter(vec![json_error("TargetNotConnected", &leaky())])
                .start_session(&scope, &request()))
            .err()
            .unwrap(),
        ),
        (
            "start session invalid document",
            run(adapter(vec![json_error("InvalidDocument", &leaky())])
                .start_session(&scope, &request()))
            .err()
            .unwrap(),
        ),
        (
            "start session internal",
            run(adapter(vec![json_error("InternalServerError", &leaky())])
                .start_session(&scope, &request()))
            .err()
            .unwrap(),
        ),
        (
            "terminate session denied",
            run(adapter(vec![json_error("AccessDeniedException", &denied)])
                .terminate_session(&scope, "user-0abc"))
            .err()
            .unwrap(),
        ),
        (
            "terminate session other",
            run(adapter(vec![json_error("Whatever", &leaky())])
                .terminate_session(&scope, "user-0abc"))
            .err()
            .unwrap(),
        ),
    ];
    for (label, e) in &cases {
        assert_clean(label, e);
    }
    let _ = (&c, &r);
}
#[test]
fn canary_sdk_incomplete_start_response_does_not_echo_the_token() {
    scope!(c, r, scope);
    // A response with a token but no stream URL is an error. The token must not be echoed.
    let body = format!(r#"{{"SessionId":"user-0abc","TokenValue":"{TOKEN_VALUE}"}}"#);
    let e = run(adapter(vec![event(200, JSON, body)]).start_session(&scope, &request()))
        .err()
        .unwrap();
    assert_clean("incomplete start response", &e);
    let _ = (&c, &r);
}
