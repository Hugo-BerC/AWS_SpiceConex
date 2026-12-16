//! Inventory commands over the demo composition (fakes, no network): boundary validation, the
//! separate inventory context, paging and the detail.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::demo::{demo_runtime, DEMO_PROFILE};
use app::inventory_dto::InventoryRunRequest;
use app::state::{AppState, Backend};
use spice_core::domain::patterns::ContextPatterns;
use store::{FileFavouritesStore, FileSettingsStore, Settings};

fn state(name: &str) -> AppState {
    let root = common::temp_dir(name);
    let d = demo_runtime(
        &root.join("audit"),
        &root.join("demo-audit"),
        ContextPatterns::default(),
    )
    .unwrap();
    AppState::new(Backend::Demo(Box::new(Api::new(
        d.runtime,
        Settings::default(),
        FileSettingsStore::new(root.join("settings.toml")),
        FileFavouritesStore::new(root.join("favourites.toml")),
        Vec::new(),
    ))))
}

fn run<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}

fn request(resource_type: &str, account: Option<&str>) -> InventoryRunRequest {
    InventoryRunRequest {
        aggregator: "org-aggregator".to_owned(),
        resource_type: resource_type.to_owned(),
        search: None,
        account_id: account.map(str::to_owned),
        region: None,
        limit: None,
        fields: vec!["configuration.instanceType".to_owned()],
    }
}

#[test]
fn the_inventory_flow_in_demo_mode() {
    let s = state("inventory-flow");
    run(async {
        let ctx = s
            .inventory_select_context(DEMO_PROFILE, "eu-west-1")
            .await
            .unwrap();
        assert_eq!(ctx.region, "eu-west-1");
        assert!(
            s.current_context().is_none(),
            "the main context is untouched"
        );
        let aggs = s.inventory_list_aggregators().await.unwrap();
        assert_eq!(aggs.items.len(), 2);
        let types = s
            .inventory_counts("org-aggregator", "resource_type", None, None)
            .await
            .unwrap();
        assert!(types
            .items
            .iter()
            .any(|t| t.key == "AWS::EC2::Instance" && t.count == 330));
        let accounts = s
            .inventory_counts(
                "org-aggregator",
                "account_id",
                Some("AWS::EC2::Instance"),
                None,
            )
            .await
            .unwrap();
        assert_eq!(accounts.items.len(), 3);
        let first = s
            .inventory_run(&request("AWS::EC2::Instance", None))
            .await
            .unwrap();
        assert_eq!(first.rows.len(), 100);
        assert!(first.more);
        assert!(first.query.starts_with("SELECT resourceId"));
        let fields = vec!["configuration.state.name".to_owned()];
        let more = s.inventory_more(&fields).await.unwrap();
        assert_eq!(more.rows.len(), 200);
        assert_eq!(more.rows[150].values.len(), 1);
        let item = s.inventory_get_item(150).await.unwrap();
        assert!(!item.from_query);
        let v: serde_json::Value = serde_json::from_str(&item.json).unwrap();
        assert_eq!(v["configurationItemStatus"], "OK");
    });
}

#[test]
fn the_boundary_refuses_injection_shaped_input() {
    let s = state("inventory-boundary");
    run(async {
        s.inventory_select_context(DEMO_PROFILE, "eu-west-1")
            .await
            .unwrap();
        for t in ["AWS::EC2::Instance' OR '1'='1", "SELECT *", "AWS::EC2::%"] {
            let e = s.inventory_run(&request(t, None)).await.unwrap_err();
            assert_eq!(e.kind, "Validation", "{t}");
        }
        let e = s
            .inventory_run(&request("AWS::EC2::Instance", Some("1234' OR 1=1")))
            .await
            .unwrap_err();
        assert_eq!(e.kind, "Validation");
        let mut r = request("AWS::EC2::Instance", None);
        r.fields = vec!["configuration.x') --".to_owned()];
        assert!(s.inventory_run(&r).await.is_err());
        r = request("AWS::EC2::Instance", None);
        r.aggregator = "org aggregator".to_owned();
        assert!(s.inventory_run(&r).await.is_err());
        assert!(s
            .inventory_counts("org-aggregator", "RESOURCE_TYPE; x", None, None)
            .await
            .is_err());
        assert!(s.inventory_select_context("", "eu-west-1").await.is_err());
        assert!(s
            .inventory_select_context(DEMO_PROFILE, "eu-west-1'")
            .await
            .is_err());
    });
}
