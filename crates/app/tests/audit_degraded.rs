//! Degraded start (owner incident, polish PR): a broken audit log does not stop the app. The state
//! reports it, Access stays closed through the audit sink, and archiving starts a new chain whose
//! first record is `audit_reset`. The old folder is renamed, never deleted.
#![allow(clippy::unwrap_used, clippy::expect_used)]
mod common;
use app::paths::DirEnv;
use app::startup::build_state;
use spice_core::domain::audit::AuditAction;
use spice_core::ports::AuditSink;
use store::FileAuditSink;

fn env() -> DirEnv {
    DirEnv {
        local_app_data: None,
        xdg_data_home: None,
        home: None,
        user_profile: None,
    }
}

#[test]
fn a_broken_audit_log_starts_degraded_and_archiving_starts_a_new_chain() {
    let base = common::temp_dir("audit-degraded");
    let audit = base.join("audit");
    std::fs::create_dir_all(&audit).unwrap();
    std::fs::write(
        audit.join("audit-20261218-000000.jsonl"),
        b"this is not a record\n",
    )
    .unwrap();
    let state = build_state(false, &base, &env()).expect("the app starts");
    let status = state.audit_status();
    assert!(!status.ok);
    assert!(status.reason.is_some_and(|r| r.contains("corrupt")));
    assert_eq!(status.folder, audit.display().to_string());
    // Fail closed: the sink refuses every write while degraded.
    let sink = state
        .audit_file
        .clone()
        .expect("real composition has the sink");
    assert!(common::run(sink.read_all()).is_err());
    let after = state.archive_audit_log().expect("archived");
    assert!(after.ok);
    // The broken folder is still there, renamed.
    let archived: Vec<_> = std::fs::read_dir(&base)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("audit.broken-"))
        .collect();
    assert_eq!(archived.len(), 1, "{archived:?}");
    let records = common::run(sink.read_all()).unwrap();
    assert_eq!(records[0].entry.action, AuditAction::AuditReset);
    assert_eq!(records[0].entry.targets[0], archived[0]);
    // A working log cannot be archived again.
    assert!(state.archive_audit_log().is_err());
    drop(sink);
    drop(state);
    assert!(FileAuditSink::open(&audit).is_ok());
}
