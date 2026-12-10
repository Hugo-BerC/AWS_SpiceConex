//! Demo composition (docs/10 section 10, spec demo-mode): `FakeAws` with a synthetic fleet,
//! `FakeCredentials`, `FakeProcess`, `FakePortProbe` and `FakeToolProbe`. No adapter that
//! touches the network or spawns a process is named here (`scripts/check-demo-no-network.mjs`
//! enforces that). Audit records go to a demo directory that is never the real audit directory.
use crate::compose::{wire, Runtime, SystemClock};
use spice_core::domain::patterns::ContextPatterns;
use spice_core::error::AppError;
use spice_core::fakes::{FakeAws, FakeCredentials, FakePortProbe, FakeProcess, FakeToolProbe};
use spice_core::ports::{ProcessEvent, ProfileInfo, ProfileKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use store::FileAuditSink;

/// Number of synthetic nodes in the demo fleet.
pub const DEMO_NODES: usize = 1000;
/// Number of diagnosis scenario nodes (B3) among the demo nodes. They replace the last eight
/// nodes of the base fleet, so the fleet size and the page count do not change.
pub const DEMO_SCENARIOS: usize = 8;
/// Profile name offered in demo mode.
pub const DEMO_PROFILE: &str = "demo";
/// Text the scripted terminal prints (shown in the first terminal tab).
pub const DEMO_BANNER: &str = "SpiceConex demo session: no AWS connection is made.\r\n$ ";

pub type DemoRuntime = Runtime<
    FakeAws,
    FakeCredentials,
    FileAuditSink,
    SystemClock,
    FakeProcess,
    FakePortProbe,
    FakeToolProbe,
>;

/// What the demo wiring keeps besides the services, so tests can inspect the fakes.
pub struct Demo {
    pub runtime: DemoRuntime,
    pub aws: Arc<FakeAws>,
    pub process: FakeProcess,
    pub audit_dir: PathBuf,
}

/// Refuse a demo audit directory that equals the real one or is inside it (or contains it), so
/// demo records can never mix with real ones. Compared lexically, case-insensitively.
pub fn check_audit_dirs(real: &Path, demo: &Path) -> Result<(), AppError> {
    let norm = |p: &Path| -> Vec<String> {
        p.components()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect()
    };
    let (r, d) = (norm(real), norm(demo));
    if r.starts_with(&d) || d.starts_with(&r) {
        return Err(AppError::validation(
            "The demo audit directory must be separate from the real audit directory",
        ));
    }
    Ok(())
}

/// Build the demo services. `real_audit_dir` is only compared, never opened.
pub fn demo_runtime(
    real_audit_dir: &Path,
    demo_audit_dir: &Path,
    patterns: ContextPatterns,
) -> Result<Demo, AppError> {
    check_audit_dirs(real_audit_dir, demo_audit_dir)?;
    let mut fake = FakeAws::demo_fleet(DEMO_NODES);
    fake.add_diagnostic_scenarios();
    let aws = Arc::new(fake);
    let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
        name: DEMO_PROFILE.to_owned(),
        kind: ProfileKind::Sso,
    }]));
    let process = FakeProcess::new();
    process.script(vec![
        ProcessEvent::Terminal(DEMO_BANNER.as_bytes().to_vec()),
        ProcessEvent::StdoutLine("Waiting for connections...".to_owned()),
    ]);
    let sink = Arc::new(FileAuditSink::open(demo_audit_dir)?);
    let mut runtime = wire(
        aws.clone(),
        creds,
        sink,
        Arc::new(SystemClock),
        Arc::new(process.clone()),
        Arc::new(FakePortProbe::new()),
        Arc::new(FakeToolProbe::all_ok()),
        patterns,
    );
    runtime.demo = true;
    Ok(Demo {
        runtime,
        aws,
        process,
        audit_dir: demo_audit_dir.to_path_buf(),
    })
}
