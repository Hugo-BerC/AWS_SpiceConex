//! Test doubles for the ports. Enabled by the `fakes` cargo feature.
mod audit;
mod automation;
mod aws;
mod clock;
mod config;
mod containers;
mod credentials;
mod data_stores;
mod detail;
mod inventory;
mod probe;
mod process;
mod tool_probe;

pub use audit::MemoryAudit;
pub use automation::{
    FakeDoc, DEMO_DOC_PATCH, DEMO_DOC_RESTART, DEMO_EXEC_CHILD, DEMO_EXEC_FAILED,
    DEMO_EXEC_RUNNING, DEMO_EXEC_SUCCESS,
};
pub use aws::{
    CallCounts, ExecCallCounts, ExecOp, FakeAws, HistoryRun, CANARY_START_SESSION_TOKEN,
    DIAGNOSTIC_SCENARIO_NAMES,
};
pub use clock::FakeClock;
pub use config::{ConfigCall, FakeConfigFile, FakeOrganizations, DEMO_ORG_ACCOUNTS};
pub use credentials::{
    FakeCredentials, CANARY_ACCESS_KEY_ID, CANARY_SECRET_KEY, CANARY_SESSION_TOKEN,
};
pub use inventory::{FakeResource, DEMO_ACCOUNTS};
pub use probe::FakePortProbe;
pub use process::{FakeHandleControl, FakeProcess, RecordedLaunch, RESPONSE_ENV};
pub use tool_probe::FakeToolProbe;

use std::sync::{Mutex, MutexGuard};

/// Lock a mutex and keep going if a test thread panicked while holding it.
pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
