use super::lock;
use crate::domain::audit::{AuditEntry, AuditRecord};
use crate::error::AppError;
use crate::ports::AuditSink;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// In-memory audit sink with an injectable write failure.
#[derive(Default)]
pub struct MemoryAudit {
    records: Mutex<Vec<AuditRecord>>,
    fail: AtomicBool,
}

impl MemoryAudit {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_failing(&self, failing: bool) {
        self.fail.store(failing, Ordering::SeqCst);
    }

    pub fn snapshot(&self) -> Vec<AuditRecord> {
        lock(&self.records).clone()
    }

    /// Mutable access for tamper tests.
    pub fn with_records<R>(&self, f: impl FnOnce(&mut Vec<AuditRecord>) -> R) -> R {
        f(&mut lock(&self.records))
    }
}

impl AuditSink for MemoryAudit {
    async fn append(&self, entry: AuditEntry) -> Result<AuditRecord, AppError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(AppError::audit_unavailable(
                "memory audit configured to fail",
            ));
        }
        let mut g = lock(&self.records);
        let rec = AuditRecord::seal(g.last(), entry)?;
        g.push(rec.clone());
        Ok(rec)
    }

    async fn read_all(&self) -> Result<Vec<AuditRecord>, AppError> {
        Ok(self.snapshot())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::audit::{verify_chain, AuditAction, OpClass, Outcome};

    fn entry() -> AuditEntry {
        AuditEntry {
            ts: String::new(),
            app_version: "0".to_owned(),
            context: None,
            action: AuditAction::SignIn,
            class: OpClass::Local,
            targets: vec![],
            session_id: None,
            outcome: Outcome::Intent,
            error_kind: None,
            local_port: None,
            remote_host: None,
            exec: None,
            config: None,
        }
    }

    #[tokio::test]
    async fn appends_chain_and_fails_on_demand() {
        let a = MemoryAudit::new();
        assert!(a.append(entry()).await.is_ok());
        assert!(a.append(entry()).await.is_ok());
        assert_eq!(verify_chain(&a.snapshot()), Ok(()));
        a.set_failing(true);
        let e = a.append(entry()).await;
        assert_eq!(
            e.err().map(|e| e.kind),
            Some(crate::error::ErrorKind::AuditUnavailable)
        );
        assert_eq!(a.snapshot().len(), 2);
    }
}
