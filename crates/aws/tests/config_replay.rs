//! AWS Config adapter tests with recorded (invented) responses. No network, no credentials.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use aws::SdkAws;
use aws_smithy_http_client::test_util::{ReplayEvent, StaticReplayClient};
use aws_smithy_runtime_api::client::http::SharedHttpClient;
use aws_smithy_types::body::SdkBody;
use core::domain::inventory::{AggregatorSource, CountFilter, CountGroup, ResourceKey};
use core::domain::{context::Generation, region::Region};
use core::error::ErrorKind;
use core::ports::{AwsApi, Credentials, Scope};
use core::secret::Secret;

const JSON: &str = "application/x-amz-json-1.1";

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

fn body(replay: &StaticReplayClient, i: usize) -> String {
    let reqs = replay.actual_requests().collect::<Vec<_>>();
    String::from_utf8(reqs[i].body().bytes().unwrap().to_vec()).unwrap()
}

macro_rules! scope {
    ($c:ident, $r:ident, $s:ident) => {
        let $c = creds();
        let $r = Region::parse("eu-west-1").unwrap();
        let $s = Scope {
            profile: "admin",
            region: &$r,
            generation: Generation(1),
            credentials: &$c,
        };
    };
}

#[test]
fn aggregators_are_read_across_pages() {
    let (aws, replay) = adapter(vec![
        event(
            200,
            r#"{"ConfigurationAggregators":[{"ConfigurationAggregatorName":"org-agg",
                "OrganizationAggregationSource":{"RoleArn":"arn:aws:iam::123456789012:role/x","AllAwsRegions":true}}],
                "NextToken":"t1"}"#,
        ),
        event(
            200,
            r#"{"ConfigurationAggregators":[{"ConfigurationAggregatorName":"accts",
                "AccountAggregationSources":[{"AccountIds":["222222222222","111111111111"],"AwsRegions":["eu-west-1"]}]}]}"#,
        ),
    ]);
    scope!(c, r, scope);
    let aggs = run(aws.describe_config_aggregators(&scope)).unwrap();
    assert_eq!(aggs.len(), 2);
    assert_eq!(aggs[0].source, AggregatorSource::Organization);
    assert!(aggs[0].all_regions);
    assert_eq!(aggs[1].accounts, ["111111111111", "222222222222"]);
    assert_eq!(aggs[1].regions, ["eu-west-1"]);
    assert!(body(&replay, 1).contains(r#""NextToken":"t1""#));
}

#[test]
fn counts_follow_next_token_and_send_the_filter() {
    let (aws, replay) = adapter(vec![
        event(
            200,
            r#"{"TotalDiscoveredResources":3,"GroupByKey":"ACCOUNT_ID",
                "GroupedResourceCounts":[{"GroupName":"111111111111","ResourceCount":2}],"NextToken":"n"}"#,
        ),
        event(
            200,
            r#"{"TotalDiscoveredResources":3,"GroupByKey":"ACCOUNT_ID",
                "GroupedResourceCounts":[{"GroupName":"222222222222","ResourceCount":1}]}"#,
        ),
    ]);
    scope!(c, r, scope);
    let filter = CountFilter {
        resource_type: Some("AWS::EC2::Instance".to_owned()),
        ..CountFilter::default()
    };
    let counts =
        run(aws.aggregate_resource_counts(&scope, "org-agg", CountGroup::AccountId, &filter))
            .unwrap();
    assert_eq!(counts.len(), 2);
    assert_eq!(counts[1].count, 1);
    let first = body(&replay, 0);
    assert!(first.contains(r#""GroupByKey":"ACCOUNT_ID""#), "{first}");
    assert!(
        first.contains(r#""ResourceType":"AWS::EC2::Instance""#),
        "{first}"
    );
}

#[test]
fn query_pages_return_results_and_the_token() {
    let (aws, replay) = adapter(vec![event(
        200,
        r#"{"Results":["{\"resourceId\":\"i-1\"}","{\"resourceId\":\"i-2\"}"],"NextToken":"p2",
            "QueryInfo":{"SelectFields":[{"Name":"resourceId"}]}}"#,
    )]);
    scope!(c, r, scope);
    let page = run(aws.select_aggregate_resource_config(
        &scope,
        "org-agg",
        "SELECT resourceId WHERE resourceType = 'AWS::EC2::Instance'",
        100,
        None,
    ))
    .unwrap();
    assert_eq!(page.results.len(), 2);
    assert_eq!(page.next_token.as_deref(), Some("p2"));
    let sent = body(&replay, 0);
    assert!(sent.contains(r#""Limit":100"#), "{sent}");
    assert!(
        sent.contains(r#""ConfigurationAggregatorName":"org-agg""#),
        "{sent}"
    );
}

#[test]
fn config_errors_get_clear_messages() {
    let (aws, _) = adapter(vec![event(
        400,
        r#"{"__type":"NoSuchConfigurationAggregatorException","message":"not found"}"#,
    )]);
    scope!(c, r, scope);
    let e = run(aws.select_aggregate_resource_config(&scope, "x", "SELECT resourceId", 100, None))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
    assert!(e.user_message.contains("aggregator was not found"));

    let (aws, _) = adapter(vec![event(
        400,
        r#"{"__type":"OversizedConfigurationItemException","message":"too big"}"#,
    )]);
    let key = ResourceKey {
        account_id: "111111111111".to_owned(),
        region: "eu-west-1".to_owned(),
        resource_id: "i-1".to_owned(),
        resource_type: "AWS::EC2::Instance".to_owned(),
        resource_name: None,
    };
    let e = run(aws.get_aggregate_resource_config(&scope, "x", &key)).unwrap_err();
    assert!(e.user_message.contains("too large"));
}

#[test]
fn the_item_keeps_tags_relationships_and_parsed_configuration() {
    let (aws, _) = adapter(vec![event(
        200,
        r#"{"ConfigurationItem":{"version":"1.3","accountId":"111111111111","configurationItemStatus":"OK",
            "resourceType":"AWS::EC2::Instance","resourceId":"i-1","awsRegion":"eu-west-1",
            "tags":{"Name":"web"},"relationships":[{"resourceType":"AWS::EC2::Subnet","resourceId":"subnet-1","relationshipName":"Is contained in Subnet"}],
            "configuration":"{\"instanceType\":\"t3.micro\"}",
            "supplementaryConfiguration":{"Tags":"[]"}}}"#,
    )]);
    scope!(c, r, scope);
    let key = ResourceKey {
        account_id: "111111111111".to_owned(),
        region: "eu-west-1".to_owned(),
        resource_id: "i-1".to_owned(),
        resource_type: "AWS::EC2::Instance".to_owned(),
        resource_name: None,
    };
    let v = run(aws.get_aggregate_resource_config(&scope, "agg", &key)).unwrap();
    assert_eq!(v["configuration"]["instanceType"], "t3.micro");
    assert_eq!(v["tags"]["Name"], "web");
    assert_eq!(v["relationships"][0]["resourceId"], "subnet-1");
    assert!(v["supplementaryConfiguration"]["Tags"].is_array());
    assert_eq!(v["configurationItemStatus"], "OK");
}
