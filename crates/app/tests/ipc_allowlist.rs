//! The UI can call exactly the closed list of commands (docs/10 section 6) and nothing else:
//! the handler registration, the handler functions, the app manifest and the capability file all
//! name the same 44 commands, the capability grants no shell, fs, http, opener or process
//! permission, and the CSP and window settings are the strict ones from ADR-0007.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use app::command_names::COMMAND_NAMES;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;

const EXPECTED: [&str; 94] = [
    "list_profiles",
    "select_context",
    "sign_in",
    "load_fleet",
    "open_session",
    "open_tunnel",
    "confirm",
    "stop",
    "stop_all",
    "test_tunnel",
    "open_tunnel_in_browser",
    "terminal_input",
    "terminal_resize",
    "list_favourites",
    "save_favourite",
    "delete_favourite",
    "preflight",
    "get_settings",
    "set_settings",
    "verify_audit",
    "get_audit_status",
    "archive_audit_log",
    "execute_mode_status",
    "set_execute_mode",
    "plan_command",
    "execute_plan",
    "poll_command",
    "get_invocation_output",
    "cancel_command",
    "find_command",
    "plan_connectivity_check",
    "get_connectivity_result",
    "list_command_history",
    "get_command_history",
    "get_command_history_output",
    "diagnose_node",
    "list_volumes",
    "get_volume_sizing",
    "create_dashboard",
    "delete_dashboard",
    "import_disk_csv",
    "list_databases",
    "list_storage",
    "get_storage_detail",
    "list_dns_zones",
    "get_dns_zone_detail",
    "list_dns_regional",
    "list_ecs_clusters",
    "list_ecs_services",
    "list_ecs_tasks",
    "list_eks_clusters",
    "get_eks_detail",
    "inventory_select_context",
    "inventory_list_aggregators",
    "inventory_counts",
    "inventory_run",
    "inventory_more",
    "inventory_activate",
    "inventory_view",
    "inventory_get_item",
    "automation_list_documents",
    "automation_describe_document",
    "automation_plan",
    "automation_execute",
    "automation_poll",
    "automation_list_executions",
    "automation_stop",
    "profile_region",
    "get_diagnostics",
    "read_log",
    "config_discover",
    "config_preview",
    "config_write",
    "config_cancel",
    "get_instance_detail",
    "get_instance_recommendations",
    "preview_dashboard",
    "list_cloudfront_distributions",
    "list_acm_certificates",
    "get_acm_certificate",
    "set_collapsed_groups",
    "plan_patch_baseline",
    "log_picker",
    "get_metrics",
    "list_ebs_volumes",
    "create_volume_dashboard",
    "list_dynamodb_tables",
    "get_dynamodb_table",
    "list_s3_buckets",
    "get_s3_bucket",
    "command_list_documents",
    "command_describe_document",
    "plan_document",
    "preview_volume_dashboard",
];

fn path(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn text(rel: &str) -> String {
    std::fs::read_to_string(path(rel)).unwrap()
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&text(rel)).unwrap()
}

#[test]
fn the_command_list_is_the_fixed_one() {
    assert_eq!(COMMAND_NAMES, EXPECTED);
}

#[test]
fn execute_plan_takes_only_the_plan_id_and_there_is_no_resend() {
    let src = text("src/commands.rs");
    let start = src
        .find("pub async fn execute_plan(")
        .expect("execute_plan");
    let end = start + src[start..].find(')').unwrap();
    assert_eq!(
        &src[start..end],
        "pub async fn execute_plan(state: S<'_>, plan_id: String"
    );
    for name in EXPECTED {
        assert!(!name.contains("resend"), "{name}");
    }
    // No Execute command takes a confirmation token or typed text (ADR-0014).
    for name in [
        "set_execute_mode",
        "plan_command",
        "execute_plan",
        "cancel_command",
    ] {
        let at = src.find(&format!("pub async fn {name}(")).expect(name);
        let sig = &src[at..at + src[at..].find(") -> R").unwrap()];
        assert!(
            !sig.contains("token") && !sig.contains("typed") && !sig.contains("confirm"),
            "{name}"
        );
    }
}

#[test]
fn the_registered_handlers_are_exactly_the_list() {
    let shell = text("src/shell.rs");
    let start = shell.find("generate_handler![").expect("handler list");
    let body = &shell[start + "generate_handler![".len()..];
    let body = &body[..body.find(']').unwrap()];
    let registered: Vec<&str> = body
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.strip_prefix("commands::").expect("commands:: prefix"))
        .collect();
    assert_eq!(registered, EXPECTED);
}

#[test]
fn every_tauri_command_function_is_in_the_list() {
    let src = text("src/commands.rs");
    let mut found = BTreeSet::new();
    let mut next_is_command = false;
    for line in src.lines() {
        let l = line.trim();
        if l.starts_with("#[tauri::command") {
            next_is_command = true;
        } else if next_is_command {
            let sig = l
                .strip_prefix("pub async fn ")
                .or_else(|| l.strip_prefix("pub fn "))
                .expect("a pub fn after #[tauri::command]");
            found.insert(sig.split('(').next().unwrap().to_owned());
            next_is_command = false;
        }
    }
    let expected: BTreeSet<String> = EXPECTED.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(found, expected);
    // No other public function hides in the handler module.
    let pub_fns = src
        .lines()
        .filter(|l| l.contains("pub fn ") || l.contains("pub async fn "))
        .count();
    assert_eq!(pub_fns, EXPECTED.len());
}

#[test]
fn the_capability_grants_only_core_defaults_and_the_listed_commands() {
    let cap = json("capabilities/default.json");
    assert_eq!(cap["identifier"], "default");
    assert_eq!(cap["windows"], serde_json::json!(["main"]));
    assert!(
        cap.get("remote").is_none(),
        "no remote origin may call commands"
    );
    assert!(cap.get("webviews").is_none());
    let perms: Vec<String> = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().expect("string permission").to_owned())
        .collect();
    let mut want = vec!["core:default".to_owned()];
    want.extend(
        EXPECTED
            .iter()
            .map(|c| format!("allow-{}", c.replace('_', "-"))),
    );
    assert_eq!(perms, want);
    for p in &perms {
        for banned in [
            "shell",
            "fs",
            "http",
            "opener",
            "process",
            "dialog",
            "clipboard",
            "updater",
            "os:",
            "global-shortcut",
            "notification",
            "deep-link",
            "websocket",
            "sql",
            "store",
        ] {
            assert!(
                !p.contains(banned),
                "permission {p} must not mention {banned}"
            );
        }
        assert!(
            p == "core:default" || p.starts_with("allow-"),
            "only core:default and the app's own allow- permissions: {p}"
        );
    }
}

#[test]
fn only_the_default_capability_file_exists() {
    let files: Vec<String> = std::fs::read_dir(path("capabilities"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(files, vec!["default.json".to_owned()]);
}

#[test]
fn the_csp_and_window_settings_are_strict() {
    let conf = json("tauri.conf.json");
    let app = &conf["app"];
    assert_eq!(app["withGlobalTauri"], false);
    assert_eq!(app["security"]["freezePrototype"], true);
    assert_eq!(
        app["security"]["capabilities"],
        serde_json::json!(["default"])
    );
    assert!(app["security"]
        .get("dangerousDisableAssetCspModification")
        .is_none());
    assert!(app["security"].get("devCsp").is_none());
    let csp = app["security"]["csp"].as_object().expect("csp object");
    let get = |k: &str| csp[k].as_str().unwrap_or_else(|| panic!("csp {k}"));
    assert_eq!(get("default-src"), "'self'");
    assert_eq!(get("script-src"), "'self'");
    assert!(!get("script-src").contains("unsafe"));
    assert_eq!(get("connect-src"), "ipc: http://ipc.localhost");
    assert_eq!(get("object-src"), "'none'");
    assert_eq!(get("frame-ancestors"), "'none'");
    assert_eq!(get("base-uri"), "'none'");
    assert_eq!(get("form-action"), "'none'");
    assert_eq!(get("img-src"), "'self' data:");
    // xterm.js adds <style> elements at run time, so styles allow inline. Scripts never do.
    assert_eq!(get("style-src"), "'self' 'unsafe-inline'");
    // No remote content anywhere in the configuration.
    let raw = text("tauri.conf.json");
    assert!(!raw.contains("https://"));
    assert_eq!(
        raw.matches("http://").count(),
        1,
        "only http://ipc.localhost"
    );
    assert!(conf["build"].get("devUrl").is_none());
    assert_eq!(conf["build"]["frontendDist"], "../../ui/dist");
    assert!(conf.get("plugins").is_none(), "no plugin configuration");
    assert_eq!(
        conf["bundle"]["active"], false,
        "no bundling or updater here (M7)"
    );
}

#[test]
fn no_tauri_plugin_is_a_dependency() {
    let manifest = text("Cargo.toml");
    assert!(
        !manifest.contains("tauri-plugin"),
        "no Tauri plugin is allowed"
    );
    let build = text("build.rs");
    assert!(
        build.contains("app_manifest"),
        "the app manifest enforces per-command permissions"
    );
}

#[test]
fn the_shell_registers_no_plugin() {
    let shell = text("src/shell.rs");
    assert!(!shell.contains(".plugin("));
}
