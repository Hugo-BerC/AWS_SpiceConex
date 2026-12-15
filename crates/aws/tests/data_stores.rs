//! DynamoDB and S3 adapter tests with recorded, invented responses. No network, no credentials.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use aws::SdkAws;
use aws_smithy_http_client::test_util::{ReplayEvent, StaticReplayClient};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::body::SdkBody;
use core::domain::{context::Generation, region::Region};
use core::ports::{AwsApi, Credentials, Scope};
use core::secret::Secret;

fn event(status: u16, content_type: &str, body: &str) -> ReplayEvent {
    ReplayEvent::new(
        http::Request::builder()
            .uri("http://localhost/")
            .body(SdkBody::empty())
            .unwrap(),
        http::Response::builder()
            .status(status)
            .header("content-type", content_type)
            .body(SdkBody::from(body.to_owned()))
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
        let $r = Region::parse("eu-west-1").unwrap();
        let $s = Scope {
            profile: "dev",
            region: &$r,
            generation: Generation(1),
            credentials: &$c,
        };
    };
}

const JSON: &str = "application/x-amz-json-1.0";
const XML: &str = "application/xml";

#[test]
fn dynamodb_tables_are_paged_and_described() {
    let aws = adapter(vec![
        event(
            200,
            JSON,
            r#"{"TableNames":["orders"],"LastEvaluatedTableName":"orders"}"#,
        ),
        event(200, JSON, r#"{"TableNames":["sessions"]}"#),
        event(
            200,
            JSON,
            r#"{"Table":{"TableName":"orders","TableStatus":"ACTIVE","ItemCount":12,"TableSizeBytes":3400,
            "KeySchema":[{"AttributeName":"pk","KeyType":"HASH"},{"AttributeName":"sk","KeyType":"RANGE"}],
            "BillingModeSummary":{"BillingMode":"PAY_PER_REQUEST"},
            "ProvisionedThroughput":{"ReadCapacityUnits":0,"WriteCapacityUnits":0},
            "GlobalSecondaryIndexes":[{"IndexName":"gsi1","KeySchema":[{"AttributeName":"s","KeyType":"HASH"}],"IndexStatus":"ACTIVE"}],
            "StreamSpecification":{"StreamEnabled":true,"StreamViewType":"NEW_IMAGE"},
            "DeletionProtectionEnabled":true,
            "Replicas":[{"RegionName":"us-east-1","ReplicaStatus":"ACTIVE"}]}}"#,
        ),
    ]);
    scope!(c, r, scope);
    let names = run(aws.list_dynamodb_tables(&scope)).unwrap();
    assert_eq!(names, ["orders", "sessions"]);
    let t = run(aws.describe_dynamodb_table(&scope, "orders")).unwrap();
    assert_eq!(t.keys, "pk (HASH), sk (RANGE)");
    assert_eq!(t.billing_mode, "PAY_PER_REQUEST");
    // On-demand tables report no provisioned capacity.
    assert_eq!(t.read_capacity, None);
    assert_eq!(t.gsis[0].name, "gsi1");
    assert_eq!(t.stream.as_deref(), Some("NEW_IMAGE"));
    assert_eq!(t.encryption, "AWS owned key");
    assert_eq!(t.replicas, ["us-east-1 (ACTIVE)"]);
}

#[test]
fn s3_buckets_are_listed_with_their_region() {
    let aws = adapter(vec![event(
        200,
        XML,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ListAllMyBucketsResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">
  <Owner><ID>owner</ID></Owner>
  <Buckets>
    <Bucket><Name>logs.example</Name><CreationDate>2024-01-01T00:00:00.000Z</CreationDate><BucketRegion>eu-west-1</BucketRegion></Bucket>
    <Bucket><Name>site-example</Name><CreationDate>2024-02-01T00:00:00.000Z</CreationDate></Bucket>
  </Buckets>
</ListAllMyBucketsResult>"#,
    )]);
    scope!(c, r, scope);
    let b = run(aws.list_s3_buckets(&scope)).unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(b[0].name, "logs.example");
    assert_eq!(b[0].region.as_deref(), Some("eu-west-1"));
    assert_eq!(b[1].region, None);
}
