//! Create config file (ADR-0019) through `AppState` with the demo composition: fake
//! Organizations (six accounts, one suspended) and the demo config file in a temp directory.
//! No AWS call, no process, never the real AWS config.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::compose::SystemClock;
use app::config_api::ConfigApi;
use app::config_dto::{ConfigSetupInput, CUSTOM_URL_WARNING};
use app::demo::demo_runtime;
use app::demo_config::DemoConfigFile;
use app::state::{AppState, Backend, ConfigBackend};
use spice_core::domain::patterns::ContextPatterns;
use spice_core::fakes::FakeOrganizations;
use spice_core::services::config_setup::ConfigSetupService;
use std::path::PathBuf;
use std::sync::Arc;
use store::{FileFavouritesStore, FileSettingsStore, Settings};

struct Fixture {
    state: AppState,
    org: Arc<FakeOrganizations>,
    config_file: PathBuf,
    audit_dir: PathBuf,
}

fn fixture(name: &str) -> Fixture {
    let root = common::temp_dir(name);
    let d = demo_runtime(
        &root.join("audit"),
        &root.join("demo-audit"),
        ContextPatterns::default(),
    )
    .unwrap();
    let file = Arc::new(DemoConfigFile::new(root.join("aws").join("config")));
    let org = Arc::new(FakeOrganizations::demo());
    let config = ConfigApi::new(ConfigSetupService::new(
        org.clone(),
        file.clone(),
        file.clone(),
        d.runtime.audit.clone(),
        Arc::new(SystemClock),
    ));
    let api = Api::new(
        d.runtime,
        Settings::default(),
        FileSettingsStore::new(root.join("settings.toml")),
        FileFavouritesStore::new(root.join("favourites.toml")),
        Vec::new(),
    );
    Fixture {
        state: AppState::new(Backend::Demo(Box::new(api)))
            .with_config(ConfigBackend::Demo(Box::new(config))),
        org,
        config_file: file.file().to_path_buf(),
        audit_dir: d.audit_dir,
    }
}

fn input() -> ConfigSetupInput {
    ConfigSetupInput {
        start_url: "https://demo.awsapps.com/start".to_owned(),
        sso_region: "eu-west-1".to_owned(),
        region: "eu-west-1".to_owned(),
        role_name: "AWSAdministratorAccess".to_owned(),
        org_account_id: "111111111111".to_owned(),
        org_profile: "demo-management".to_owned(),
    }
}

#[test]
fn discover_preview_write_and_audit() {
    common::run(async {
        let f = fixture("cfg-flow");
        let d = f.state.config_discover(&input(), None).await.unwrap();
        assert_eq!(d.accounts, 6);
        assert!(d.org_profile_written);
        assert_eq!(d.start_url_warning, None);
        let p = f.state.config_preview(&input(), false).await.unwrap();
        let status: Vec<(&str, &str)> = p
            .rows
            .iter()
            .map(|r| (r.name.as_str(), r.status.as_str()))
            .collect();
        assert_eq!(
            status,
            [
                ("demo-management", "Unchanged"),
                ("demo-shared-services", "New"),
                ("demo-dev", "New"),
                ("demo-stage", "New"),
                ("demo-prod", "New"),
                ("demo-old-sandbox", "Skipped"),
            ]
        );
        assert_eq!(p.path, Some(f.config_file.display().to_string()));
        let w = f
            .state
            .config_write(&["demo-dev".to_owned(), "demo-prod".to_owned()])
            .await
            .unwrap();
        assert_eq!(w.written, ["demo-dev", "demo-prod"]);
        let backup = w.backup_path.unwrap();
        assert!(backup.contains(".spiceconex-backup-"));
        let text = std::fs::read_to_string(&f.config_file).unwrap();
        assert!(text.contains("[profile demo-dev]\n"));
        assert!(text.contains("sso_start_url = https://demo.awsapps.com/start\n"));
        assert!(text.contains("sso_account_id = 333333333333\n"));
        assert!(!text.contains("sso_session"));
        assert!(!text.contains("demo-stage"));
        // The backup is the file before this write: the org profile only.
        let old = std::fs::read_to_string(&backup).unwrap();
        assert!(old.contains("demo-management") && !old.contains("demo-dev"));
        let audit = common::read_dir_text(&f.audit_dir);
        assert!(audit.contains("\"action\":\"config_written\""));
        assert!(audit.contains("\"sso_host\":\"demo.awsapps.com\""));
        assert!(!audit.contains("/start"));
        assert!(common::find_canaries(&audit).is_empty());
    });
}

#[test]
fn access_denied_then_manual_fallback() {
    common::run(async {
        let f = fixture("cfg-denied");
        f.org.set_denied(true);
        let e = f.state.config_discover(&input(), None).await.unwrap_err();
        assert_eq!(e.kind, "AccessDenied");
        assert!(e
            .user_message
            .contains("management account or a delegated administrator"));
        assert_eq!(
            e.denied_action.map(|d| d.action).as_deref(),
            Some("organizations:ListAccounts")
        );
        let d = f
            .state
            .config_discover(&input(), Some("222222222222 Shared Services\n"))
            .await
            .unwrap();
        assert_eq!(d.accounts, 1);
        let p = f.state.config_preview(&input(), false).await.unwrap();
        assert!(p.manual);
        assert_eq!(p.rows[0].name, "Shared-Services");
    });
}

#[test]
fn boundary_validation_and_custom_url_warning() {
    common::run(async {
        let f = fixture("cfg-validate");
        let changes: [fn(&mut ConfigSetupInput); 6] = [
            |i: &mut ConfigSetupInput| i.start_url = "http://demo.awsapps.com/start".to_owned(),
            |i: &mut ConfigSetupInput| i.region = "mars-1".to_owned(),
            |i: &mut ConfigSetupInput| i.sso_region = String::new(),
            |i: &mut ConfigSetupInput| i.org_account_id = "1234".to_owned(),
            |i: &mut ConfigSetupInput| i.role_name = "bad role".to_owned(),
            |i: &mut ConfigSetupInput| i.org_profile = "-x".to_owned(),
        ];
        for change in changes {
            let mut i = input();
            change(&mut i);
            let e = f.state.config_discover(&i, Some("222222222222 a")).await;
            assert_eq!(e.unwrap_err().kind, "Validation");
        }
        let mut custom = input();
        custom.start_url = "https://sso.example.com/start".to_owned();
        let d = f
            .state
            .config_discover(&custom, Some("222222222222 a"))
            .await
            .unwrap();
        assert_eq!(d.start_url_warning.as_deref(), Some(CUSTOM_URL_WARNING));
        assert_eq!(
            f.state.config_write(&[]).await.unwrap_err().kind,
            "Validation"
        );
        assert_eq!(
            f.state
                .config_write(&["a b".to_owned()])
                .await
                .unwrap_err()
                .kind,
            "Validation"
        );
        assert!(!f.state.config_cancel().unwrap());
        assert_eq!(f.org.calls(), 0);
    });
}

#[test]
fn profile_region_is_validated() {
    common::run(async {
        let f = fixture("cfg-region");
        assert_eq!(f.state.profile_region("demo").await.unwrap(), None);
        assert_eq!(
            f.state.profile_region("").await.unwrap_err().kind,
            "Validation"
        );
    });
}
