//! `diagnose_node` (B3): boundary validation, Inspect class (no audit record, no AWS call, works in
//! read-only and production contexts) and the shared validator. Runs over the demo composition.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::api::Api;
use app::demo::{demo_runtime, DEMO_PROFILE};
use app::dto::{AppErrorDto, DiagnosisDto};
use app::state::{AppState, Backend};
use spice_core::domain::patterns::ContextPatterns;
use spice_core::fakes::FakeAws;
use std::path::PathBuf;
use std::sync::Arc;
use store::{FileFavouritesStore, FileSettingsStore, Settings};

struct Fixture {
    state: AppState,
    aws: Arc<FakeAws>,
    audit_dir: PathBuf,
}

fn fixture(name: &str, production: &[&str], read_only: &[&str]) -> Fixture {
    let root = common::temp_dir(name);
    let patterns = ContextPatterns {
        production: production.iter().map(|s| (*s).to_owned()).collect(),
        read_only: read_only.iter().map(|s| (*s).to_owned()).collect(),
    };
    let d = demo_runtime(&root.join("audit"), &root.join("demo-audit"), patterns).unwrap();
    let api = Api::new(
        d.runtime,
        Settings::default(),
        FileSettingsStore::new(root.join("settings.toml")),
        FileFavouritesStore::new(root.join("favourites.toml")),
        Vec::new(),
    );
    Fixture {
        state: AppState::new(Backend::Demo(Box::new(api))),
        aws: d.aws,
        audit_dir: d.audit_dir,
    }
}

struct Ids {
    ec2_lost: String,
    hybrid: String,
    ready: String,
}

impl Fixture {
    async fn loaded(&self) -> Ids {
        self.state
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .unwrap();
        let fleet = self.state.load_fleet(true).await.unwrap().unwrap();
        let pick = |f: &dyn Fn(&app::dto::NodeDto) -> bool| {
            fleet.rows.iter().find(|r| f(r)).unwrap().id.clone()
        };
        Ids {
            ec2_lost: pick(&|r| {
                r.kind == "Ec2" && r.not_ready_cause.as_deref() == Some("ConnectionLost")
            }),
            hybrid: pick(&|r| r.kind == "Hybrid"),
            ready: pick(&|r| r.kind == "Ec2" && r.readiness == "Ready"),
        }
    }
    fn audit_text(&self) -> String {
        common::read_dir_text(&self.audit_dir)
    }
}

fn kind<T: std::fmt::Debug>(r: Result<T, AppErrorDto>) -> String {
    r.expect_err("an error was expected").kind
}

#[test]
fn nine_inputs_are_rejected_with_no_aws_call() {
    common::run(async {
        let f = fixture("diag-reject", &[], &[]);
        f.loaded().await;
        let before = (f.aws.calls(), f.aws.call_log());
        let long = "i-".to_owned() + &"a".repeat(298);
        let cases: [(&str, &str); 9] = [
            ("empty", ""),
            ("one character", "i"),
            ("300 characters", &long),
            ("trailing space", "i-01234567890000003 "),
            ("newline", "i-01234567890000003\n"),
            ("i- plus 9", "i-123456789"),
            ("mi- plus 16", "mi-0123456789abcdef"),
            ("absent from the fleet", "i-0aaaaaaaaaaaaaaaa"),
            ("the text null", "null"),
        ];
        for (name, input) in cases {
            assert_eq!(kind(f.state.diagnose_node(input)), "Validation", "{name}");
        }
        assert_eq!((f.aws.calls(), f.aws.call_log()), before);
    });
}

#[test]
fn a_valid_id_of_the_fleet_is_accepted_for_ec2_and_hybrid_nodes() {
    common::run(async {
        let f = fixture("diag-accept", &[], &[]);
        let ids = f.loaded().await;
        let d: DiagnosisDto = f.state.diagnose_node(&ids.ec2_lost).unwrap();
        assert_eq!(d.node_id, ids.ec2_lost);
        assert_eq!(d.headline.kind, "ProblemsFound");
        assert_eq!(
            d.findings.first().map(|x| x.check.as_str()),
            Some("ssm_read")
        );
        assert_eq!(
            d.findings.last().map(|x| x.check.as_str()),
            Some("start_permission")
        );
        assert_eq!(d.not_checked.len(), 7);
        let h = f.state.diagnose_node(&ids.hybrid).unwrap();
        assert!(h
            .findings
            .iter()
            .any(|x| x.check == "hybrid_scope" && x.status == "Note"));
        assert!(h.findings.iter().all(|x| x.check != "ec2_state"));
        let r = f.state.diagnose_node(&ids.ready).unwrap();
        assert_eq!(r.headline.kind, "NodeIsReady");
    });
}

#[test]
fn without_a_loaded_fleet_the_user_is_told_to_load_it() {
    common::run(async {
        let f = fixture("diag-nofleet", &[], &[]);
        let before = f.aws.calls();
        let e = f.state.diagnose_node("i-01234567890000003").unwrap_err();
        assert_eq!(e.kind, "Validation");
        assert_eq!(e.user_message, "Load the fleet first");
        assert_eq!(f.aws.calls(), before);
        // A context is selected but the fleet is still not loaded.
        f.state
            .select_context(DEMO_PROFILE, "us-east-1")
            .await
            .unwrap();
        let e = f.state.diagnose_node("i-01234567890000003").unwrap_err();
        assert_eq!(e.user_message, "Load the fleet first");
    });
}

#[test]
fn a_context_change_makes_old_ids_not_found() {
    common::run(async {
        let f = fixture("diag-generation", &[], &[]);
        let ids = f.loaded().await;
        f.state
            .select_context(DEMO_PROFILE, "eu-west-1")
            .await
            .unwrap();
        assert_eq!(kind(f.state.diagnose_node(&ids.ec2_lost)), "NotFound");
    });
}

#[test]
fn the_command_uses_the_validator_that_open_session_uses() {
    let api = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/api.rs"),
    )
    .unwrap();
    let diag = &api[api.find("pub fn diagnose_node").unwrap()..];
    let diag = &diag[..diag.find("pub async fn open_session").unwrap()];
    assert!(diag.contains("validate_node_id(node_id)"));
    assert!(api.contains("validate_node_ids(&node_ids)?;"));
    // The list validator is the single-ID validator applied to each entry.
    let validate = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/src/domain/validate.rs"),
    )
    .unwrap();
    assert!(validate.contains("ids.iter().try_for_each(|i| validate_node_id(i))"));
}

#[test]
fn inspect_class_writes_no_audit_record_and_makes_no_aws_call() {
    common::run(async {
        let f = fixture("diag-inspect", &[], &[]);
        let ids = f.loaded().await;
        let (audit, calls, log) = (f.audit_text(), f.aws.calls(), f.aws.call_log());
        for _ in 0..5 {
            f.state.diagnose_node(&ids.ec2_lost).unwrap();
        }
        assert_eq!(f.audit_text(), audit);
        assert_eq!((f.aws.calls(), f.aws.call_log()), (calls, log));
        assert!(!f.audit_text().contains(&ids.ec2_lost));
    });
}

#[test]
fn works_in_a_read_only_context() {
    common::run(async {
        let f = fixture("diag-readonly", &[], &["123456789012"]);
        let ids = f.loaded().await;
        let ctx = f.state.current_context().unwrap();
        assert!(ctx.read_only);
        assert!(f.state.diagnose_node(&ids.ec2_lost).is_ok());
    });
}

#[test]
fn works_in_a_production_context_without_confirmation() {
    common::run(async {
        let f = fixture("diag-production", &["123456789012"], &[]);
        let ids = f.loaded().await;
        assert!(f.state.current_context().unwrap().production);
        assert!(f.state.diagnose_node(&ids.ec2_lost).is_ok());
    });
}

#[test]
fn no_source_calls_the_operations_that_b3_does_not_use() {
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for c in ["core", "aws", "auth", "exec", "store", "app"] {
        walk(&crates.join(c).join("src"), &mut files);
    }
    assert!(files.len() > 30);
    for f in files {
        for (n, line) in std::fs::read_to_string(&f).unwrap().lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for banned in [
                "GetConnectionStatus",
                "GetServiceSetting",
                "DescribeVpcEndpoints",
            ] {
                assert!(
                    !line.contains(banned),
                    "{}:{} uses {banned}",
                    f.display(),
                    n + 1
                );
            }
        }
    }
}
