//! Automation commands over the demo composition (fakes, no network): boundary validation, the
//! shared execute mode and the plan, execute and monitor flow (M20, ADR-0018).
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::automation_dto::{AutomationListRequest, AutomationParamInput, AutomationPlanRequest};
use app::demo::{demo_runtime, DEMO_PROFILE};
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

fn plan_request(document: &str) -> AutomationPlanRequest {
    AutomationPlanRequest {
        document: document.to_owned(),
        version: "$DEFAULT".to_owned(),
        parameters: vec![AutomationParamInput {
            name: "InstanceId".to_owned(),
            value: "i-0123456789abcdef0".to_owned(),
        }],
    }
}

#[test]
fn the_automation_flow_in_demo_mode() {
    let s = state("automation-flow");
    run(async {
        s.select_context(DEMO_PROFILE, "us-east-1").await.unwrap();
        let docs = s.automation_list_documents("self", "", None).await.unwrap();
        assert_eq!(docs.items.len(), 2);
        let doc = s
            .automation_describe_document(&docs.items[0].api_name, "$DEFAULT")
            .await
            .unwrap();
        assert!(doc.assume_role_declared);
        // Execute mode is the Run Command switch and starts off.
        let off = s
            .automation_plan(plan_request(&doc.name))
            .await
            .unwrap_err();
        assert_eq!(off.kind, "ExecuteModeOff");
        s.set_execute_mode(true).await.unwrap();
        let plan = s.automation_plan(plan_request(&doc.name)).await.unwrap();
        assert_eq!(plan.mode, "Auto");
        assert!(plan.assume_role.is_none());
        let started = s.automation_execute(&plan.plan_id).await.unwrap();
        let id = started.execution_id.unwrap();
        let v = s.automation_poll(&id).await.unwrap();
        assert!(v.started_here);
        assert_eq!(v.status, "InProgress");
        let list = s
            .automation_list_executions(AutomationListRequest {
                status: None,
                document_prefix: None,
                problems_only: true,
                next_token: None,
            })
            .await
            .unwrap();
        assert!(list.items.iter().all(|e| e.chip == "failed"));
    });
}

#[test]
fn the_boundary_refuses_bad_input_before_any_call() {
    let s = state("automation-bad");
    run(async {
        s.select_context(DEMO_PROFILE, "us-east-1").await.unwrap();
        assert!(s.automation_list_documents("mine", "", None).await.is_err());
        assert!(s
            .automation_list_documents("self", "a\u{7}b", None)
            .await
            .is_err());
        assert!(s
            .automation_describe_document("bad name", "$DEFAULT")
            .await
            .is_err());
        assert!(s.automation_describe_document("Doc-1", "01").await.is_err());
        let mut many = plan_request("Doc-1");
        many.parameters = (0..60)
            .map(|i| AutomationParamInput {
                name: format!("P{i}"),
                value: String::new(),
            })
            .collect();
        assert!(s.automation_plan(many).await.is_err());
        assert!(s.automation_execute("not-a-plan").await.is_err());
        assert!(s.automation_poll("x").await.is_err());
        assert!(s.automation_stop("x").await.is_err());
        let bad_status = AutomationListRequest {
            status: Some("Bogus".to_owned()),
            document_prefix: None,
            problems_only: false,
            next_token: None,
        };
        assert!(s.automation_list_executions(bad_status).await.is_err());
    });
}
