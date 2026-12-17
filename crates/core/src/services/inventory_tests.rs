#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::audit::AuditService;
use super::context::ContextService;
use super::inventory::InventoryService;
use crate::domain::inventory::{CountFilter, CountGroup, QuerySpec};
use crate::domain::patterns::ContextPatterns;
use crate::error::{AppError, ErrorKind};
use crate::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit, DEMO_ACCOUNTS};
use crate::ports::{ProfileInfo, ProfileKind};
use std::sync::Arc;
use time::OffsetDateTime;

type Inv = InventoryService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

fn rig() -> (Arc<FakeAws>, Inv) {
    let aws = Arc::new(FakeAws::demo_fleet(10));
    let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
        name: "admin".to_owned(),
        kind: ProfileKind::Sso,
    }]));
    let clock = Arc::new(FakeClock::new(OffsetDateTime::UNIX_EPOCH));
    let audit = Arc::new(AuditService::new(
        Arc::new(MemoryAudit::new()),
        clock.clone(),
    ));
    let ctx = Arc::new(ContextService::new(
        aws.clone(),
        creds,
        audit,
        clock,
        ContextPatterns::default(),
    ));
    let inv = InventoryService::new(ctx, aws.clone());
    (aws, inv)
}

fn run<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(f)
}

fn ec2() -> QuerySpec {
    QuerySpec::new("AWS::EC2::Instance", None, None).unwrap()
}

#[test]
fn lists_aggregators_and_counts_from_the_selected_account() {
    let (_, inv) = rig();
    run(async {
        let ctx = inv.select_context("admin", "eu-west-1").await.unwrap();
        assert_eq!(inv.current().unwrap().generation, ctx.generation);
        let (aggs, _) = inv.aggregators().await.unwrap();
        let names: Vec<_> = aggs.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["org-aggregator", "workloads-aggregator"]);
        let (types, _) = inv
            .counts(
                "org-aggregator",
                CountGroup::ResourceType,
                &CountFilter::default(),
            )
            .await
            .unwrap();
        let ec2 = types
            .iter()
            .find(|t| t.key == "AWS::EC2::Instance")
            .unwrap();
        assert_eq!(ec2.count, 330);
        assert!(types.len() >= 6);
        let filter = CountFilter {
            resource_type: Some("AWS::EC2::Instance".to_owned()),
            ..CountFilter::default()
        };
        let (accounts, calls) = inv
            .counts("org-aggregator", CountGroup::AccountId, &filter)
            .await
            .unwrap();
        assert_eq!(accounts.len(), 3);
        assert!(accounts.iter().all(|a| a.count == 110));
        assert_eq!(accounts[0].key, DEMO_ACCOUNTS[0]);
        assert_eq!(calls, 3);
    });
}

#[test]
fn pages_by_100_until_the_last_page() {
    let (aws, inv) = rig();
    run(async {
        inv.select_context("admin", "eu-west-1").await.unwrap();
        let fields = vec!["configuration.instanceType".to_owned()];
        let v = inv
            .run("org-aggregator", &ec2(), None, &fields)
            .await
            .unwrap();
        assert_eq!(v.rows.len(), 100);
        assert!(v.more);
        assert!(v
            .query
            .contains("WHERE resourceType = 'AWS::EC2::Instance'"));
        assert!(v
            .field_keys
            .contains(&"configuration.state.name".to_owned()));
        assert!(v.rows[0].values[0].is_some());
        let mut v = v;
        while v.more {
            v = inv.more(&fields).await.unwrap();
        }
        assert_eq!(v.rows.len(), 330);
        assert!(!v.capped);
        assert_eq!(aws.inventory_queries().len(), 4);
        assert!(inv.more(&fields).await.is_err());
        // A new projection needs no AWS call.
        let calls = v.calls;
        let w = inv.view(&["configuration.state.name".to_owned()]).unwrap();
        assert_eq!(w.calls, calls);
        assert_eq!(w.rows[0].values.len(), 1);
    });
}

#[test]
fn the_row_limit_stops_loading_and_one_account_filters() {
    let (aws, inv) = rig();
    run(async {
        inv.select_context("admin", "eu-west-1").await.unwrap();
        inv.run("org-aggregator", &ec2(), Some(150), &[])
            .await
            .unwrap();
        let v = inv.more(&[]).await.unwrap();
        assert_eq!(v.rows.len(), 150);
        assert!(v.capped);
        assert!(!v.more);
        assert!(inv.more(&[]).await.is_err());
        assert!(inv
            .run("org-aggregator", &ec2(), Some(5), &[])
            .await
            .is_err());

        let one = QuerySpec::new(
            "AWS::EC2::Instance",
            Some(DEMO_ACCOUNTS[1]),
            Some("us-east-1"),
        )
        .unwrap();
        let v = inv.run("org-aggregator", &one, None, &[]).await.unwrap();
        assert_eq!(v.rows.len(), 55);
        assert!(v
            .rows
            .iter()
            .all(|r| r.key.account_id == DEMO_ACCOUNTS[1] && r.key.region == "us-east-1"));
        assert!(aws
            .inventory_queries()
            .last()
            .unwrap()
            .ends_with("AND accountId = '222222222222' AND awsRegion = 'us-east-1'"));
    });
}

#[test]
fn a_context_change_clears_every_loaded_row() {
    let (_, inv) = rig();
    run(async {
        inv.select_context("admin", "eu-west-1").await.unwrap();
        inv.run("org-aggregator", &ec2(), None, &[]).await.unwrap();
        inv.select_context("admin", "us-east-1").await.unwrap();
        let v = inv.view(&[]).unwrap();
        assert!(v.rows.is_empty());
        assert!(v.query.is_empty());
        assert_eq!(v.calls, 0);
        assert!(inv.item(0).await.is_err());
    });
}

#[test]
fn the_detail_is_the_full_item_or_the_row_with_a_reason() {
    let (aws, inv) = rig();
    run(async {
        inv.select_context("admin", "eu-west-1").await.unwrap();
        inv.run("org-aggregator", &ec2(), None, &[]).await.unwrap();
        let d = inv.item(3).await.unwrap();
        assert!(!d.from_query);
        assert_eq!(d.item["configurationItemStatus"], "OK");
        assert!(d.item["relationships"]
            .as_array()
            .is_some_and(|r| !r.is_empty()));
        aws.set_inventory_error(
            "config:GetAggregateResourceConfig",
            Some(AppError::access_denied(
                "config:GetAggregateResourceConfig",
                "denied",
            )),
        );
        let d = inv.item(3).await.unwrap();
        assert!(d.from_query);
        assert!(d
            .note
            .unwrap()
            .contains("cannot call config:GetAggregateResourceConfig"));
        assert_eq!(d.item["resourceType"], "AWS::EC2::Instance");
        assert!(inv.item(100_000).await.is_err());
    });
}

#[test]
fn errors_reach_the_step_that_made_the_call() {
    let (aws, inv) = rig();
    run(async {
        assert!(inv.aggregators().await.is_err(), "no context yet");
        inv.select_context("admin", "eu-west-1").await.unwrap();
        let e = inv.run("missing", &ec2(), None, &[]).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
        aws.set_inventory_error(
            "config:DescribeConfigurationAggregators",
            Some(AppError::access_denied(
                "config:DescribeConfigurationAggregators",
                "x",
            )),
        );
        assert_eq!(
            inv.aggregators().await.unwrap_err().kind,
            ErrorKind::AccessDenied
        );
        assert!(inv
            .run("org-aggregator", &ec2(), None, &["tags.Name".to_owned()])
            .await
            .is_err());
        assert!(inv
            .counts("bad name", CountGroup::AccountId, &CountFilter::default())
            .await
            .is_err());
    });
}
#[test]
fn several_listings_stay_open_and_activate_switches_between_them() {
    let (aws, inv) = rig();
    run(async {
        inv.select_context("admin", "eu-west-1").await.unwrap();
        let a = inv.run("org-aggregator", &ec2(), None, &[]).await.unwrap();
        let one = QuerySpec::new(
            "AWS::EC2::Instance",
            Some(DEMO_ACCOUNTS[1]),
            Some("us-east-1"),
        )
        .unwrap();
        let b = inv.run("org-aggregator", &one, None, &[]).await.unwrap();
        assert_ne!(a.id, b.id);
        let queries = aws.inventory_queries().len();
        let back = inv.activate(a.id, &[]).unwrap();
        assert_eq!(back.rows.len(), 100);
        assert_eq!(aws.inventory_queries().len(), queries);
        // `more` now pages the first listing.
        assert_eq!(inv.more(&[]).await.unwrap().rows.len(), 200);
        assert_eq!(inv.activate(b.id, &[]).unwrap().rows.len(), 55);
        assert!(inv.activate(999, &[]).is_err());
        inv.select_context("admin", "eu-west-1").await.unwrap();
        assert!(inv.activate(a.id, &[]).is_err());
    });
}
