//! `PreflightService`: AWS CLI and Session Manager plugin checks (MVP criterion 11).
//!
//! The probes run once per process and are cached. `refresh` runs them again. The service only
//! reports and links: it downloads and installs nothing. Its `ConnectGate` is closed while the
//! report has findings, and `SessionService` and `TunnelService` check it before any AWS call.
use crate::domain::preflight::{check_tool, ConnectGate, PreflightReport, Tool};
use crate::error::AppError;
use crate::ports::ToolProbe;
use crate::redact::redact;
use std::sync::{Arc, Mutex, MutexGuard};

pub struct PreflightService<T> {
    probe: Arc<T>,
    gate: ConnectGate,
    cached: Mutex<Option<PreflightReport>>,
}

impl<T: ToolProbe> PreflightService<T> {
    pub fn new(probe: Arc<T>, gate: ConnectGate) -> Self {
        Self {
            probe,
            gate,
            cached: Mutex::new(None),
        }
    }

    fn cache(&self) -> MutexGuard<'_, Option<PreflightReport>> {
        self.cached.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The cached report, running the probes on the first call. Blocking: call it from
    /// `spawn_blocking` in async code.
    pub fn report(&self) -> PreflightReport {
        if let Some(r) = self.cache().clone() {
            return r;
        }
        self.refresh()
    }

    /// Run both probes again and update the gate.
    pub fn refresh(&self) -> PreflightReport {
        let report = self.run();
        match connect_block_reason(&report) {
            Some(reason) => self.gate.close(reason),
            None => self.gate.open(),
        }
        *self.cache() = Some(report.clone());
        report
    }

    fn run(&self) -> PreflightReport {
        let mut findings = Vec::new();
        let mut versions = [None, None];
        for (slot, tool) in [Tool::AwsCli, Tool::Plugin].into_iter().enumerate() {
            let output = self.probe.run_version(tool);
            let (version, finding) = check_tool(tool, output.as_deref().map_err(|_: &AppError| ()));
            versions[slot] = version.map(|v| redact(&v.to_string()));
            findings.extend(finding);
        }
        let [cli_version, plugin_version] = versions;
        PreflightReport {
            findings,
            cli_version,
            plugin_version,
        }
    }
}

fn connect_block_reason(report: &PreflightReport) -> Option<String> {
    if report.connect_allowed() {
        return None;
    }
    Some(
        report
            .findings
            .iter()
            .map(|f| f.message())
            .collect::<Vec<_>>()
            .join("; "),
    )
}
