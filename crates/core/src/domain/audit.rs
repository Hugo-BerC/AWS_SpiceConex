//! Audit records and the hash chain (docs/10 section 8). Free text never enters a record.
use crate::error::{AppError, ErrorKind};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditAction {
    ContextSelected,
    SignIn,
    SessionStart,
    SessionEnd,
    TunnelStart,
    TunnelReady,
    TunnelEnd,
    Terminate,
    SettingsChanged,
    AuditVerify,
    ExecuteModeChanged,
    PlanCreated,
    ExecuteConfirmed,
    CommandSent,
    CancelRequested,
    ExecutionFinished,
    DashboardCreate,
    DashboardDelete,
    /// Profiles written to the AWS CLI config file by Create config file (ADR-0019).
    ConfigWritten,
    /// The audit log was archived and a new chain started (its first record). The targets are the
    /// archived folder name and the redacted reason.
    AuditReset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpClass {
    Inspect,
    Access,
    Execute,
    /// A CloudWatch write outside Run Command (dashboards, M9).
    Change,
    Local,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Intent,
    Success,
    Failure,
    Cancelled,
}

/// Context fields recorded with an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditContext {
    pub profile: String,
    pub account_id: String,
    pub region: String,
    pub principal_arn: String,
}

/// Allow-listed content of one audit record, before chaining.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub ts: String,
    pub app_version: String,
    pub context: Option<AuditContext>,
    pub action: AuditAction,
    pub class: OpClass,
    pub targets: Vec<String>,
    pub session_id: Option<String>,
    pub outcome: Outcome,
    pub error_kind: Option<ErrorKind>,
    /// Local port of a tunnel (tunnels only).
    pub local_port: Option<u16>,
    /// Remote host of a tunnel to a remote host (tunnels only).
    pub remote_host: Option<String>,
    /// Run Command fields (plan hash, document, parameter names, status strings). Never script
    /// text, parameter values or output. Absent for every other action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec: Option<ExecAudit>,
    /// Create config file detail (ADR-0019). Absent for every other action, so older records
    /// keep their hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<ConfigAudit>,
}

/// Allow-listed detail of a `config_written` record: no URL path, no values other than these.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigAudit {
    /// Number of profiles written (the names are the record's targets).
    pub profile_count: u32,
    /// Backup copy made before the write, when a config file existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_path: Option<String>,
    /// Host of the SSO start URL.
    pub sso_host: String,
}

/// Allow-listed Run Command detail of an audit entry (docs/11 section 6.5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecAudit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameter_names: Vec<String>,
    /// SHA-256 (hex) of the canonical parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters_sha256: Option<String>,
    /// Command `Status` as reported by AWS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_status: Option<String>,
    /// Command `StatusDetails` as reported by AWS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command_status_details: Option<String>,
    /// Execute mode after a change: `on`, `off`, `expired` or `context_changed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Constant id of the fixed-script preset that made the plan (for example
    /// `connectivity-linux-v1`). Never a host or any user text. Absent for custom commands, so
    /// records written before this field existed keep their hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}
/// Format a timestamp as RFC 3339 UTC. Returns an empty string only if formatting fails.
pub fn rfc3339(t: OffsetDateTime) -> String {
    t.format(&Rfc3339).unwrap_or_default()
}

/// A chained record: `hash = sha256(prev_hash \n seq \n canonical_json(entry))`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRecord {
    pub seq: u64,
    pub prev_hash: String,
    pub hash: String,
    #[serde(flatten)]
    pub entry: AuditEntry,
}

/// Hash of the empty chain.
pub const GENESIS_HASH: &str = "";

pub fn compute_hash(prev_hash: &str, seq: u64, entry: &AuditEntry) -> Result<String, AppError> {
    let json = serde_json::to_string(entry)
        .map_err(|_| AppError::audit_unavailable("audit entry serialisation failed"))?;
    let mut h = Sha256::new();
    h.update(prev_hash.as_bytes());
    h.update(b"\n");
    h.update(seq.to_string().as_bytes());
    h.update(b"\n");
    h.update(json.as_bytes());
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

impl AuditRecord {
    /// Seal `entry` as the record after `prev` (or the first record).
    pub fn seal(prev: Option<&AuditRecord>, entry: AuditEntry) -> Result<Self, AppError> {
        let (seq, prev_hash) = match prev {
            Some(p) => (p.seq + 1, p.hash.clone()),
            None => (0, GENESIS_HASH.to_owned()),
        };
        let hash = compute_hash(&prev_hash, seq, &entry)?;
        Ok(Self {
            seq,
            prev_hash,
            hash,
            entry,
        })
    }
}

/// Verify a chain from the first record. `Err(i)` is the index of the first bad record.
pub fn verify_chain(records: &[AuditRecord]) -> Result<(), usize> {
    let mut prev_hash = GENESIS_HASH;
    for (i, r) in records.iter().enumerate() {
        let ok = r.seq == i as u64
            && r.prev_hash == prev_hash
            && compute_hash(&r.prev_hash, r.seq, &r.entry).is_ok_and(|h| r.hash == h);
        if !ok {
            return Err(i);
        }
        prev_hash = &r.hash;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: usize) -> AuditEntry {
        AuditEntry {
            ts: "2026-01-01T00:00:00Z".to_owned(),
            app_version: "0.0.0".to_owned(),
            context: None,
            action: AuditAction::ContextSelected,
            class: OpClass::Inspect,
            targets: vec![format!("t-{n}")],
            session_id: None,
            outcome: Outcome::Success,
            error_kind: None,
            local_port: None,
            remote_host: None,
            exec: None,
            config: None,
        }
    }

    fn chain(n: usize) -> Vec<AuditRecord> {
        let mut v: Vec<AuditRecord> = Vec::new();
        for i in 0..n {
            if let Ok(r) = AuditRecord::seal(v.last(), entry(i)) {
                v.push(r);
            }
        }
        v
    }

    #[test]
    fn chain_verifies() {
        assert_eq!(verify_chain(&chain(1000)), Ok(()));
        assert_eq!(verify_chain(&[]), Ok(()));
    }

    #[test]
    fn chain_detects_tamper_position() {
        let mut c = chain(1000);
        c[500].entry.targets = vec!["tampered".to_owned()];
        assert_eq!(verify_chain(&c), Err(500));
    }

    #[test]
    fn chain_detects_removed_record() {
        let mut c = chain(10);
        c.remove(4);
        assert_eq!(verify_chain(&c), Err(4));
    }

    #[test]
    fn record_round_trips_json() {
        let r = chain(2).remove(1);
        let s = serde_json::to_string(&r).unwrap_or_default();
        let back: Result<AuditRecord, _> = serde_json::from_str(&s);
        assert_eq!(back.ok(), Some(r));
    }

    #[test]
    fn record_schema_is_allow_listed() {
        let v = serde_json::to_value(chain(1).remove(0)).unwrap_or_default();
        let mut keys: Vec<&str> = v
            .as_object()
            .map(|o| o.keys().map(String::as_str).collect())
            .unwrap_or_default();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "action",
                "app_version",
                "class",
                "context",
                "error_kind",
                "hash",
                "local_port",
                "outcome",
                "prev_hash",
                "remote_host",
                "seq",
                "session_id",
                "targets",
                "ts"
            ]
        );
    }

    #[test]
    fn seal_and_hash_are_deterministic() {
        let a = AuditRecord::seal(None, entry(1)).map(|r| r.hash);
        let b = AuditRecord::seal(None, entry(1)).map(|r| r.hash);
        assert!(a.is_ok());
        assert_eq!(a, b);
    }
    #[test]
    fn rfc3339_formats_utc() {
        assert_eq!(rfc3339(OffsetDateTime::UNIX_EPOCH), "1970-01-01T00:00:00Z");
    }
}
