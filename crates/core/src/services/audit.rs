//! `AuditService`: intent before the action (fail closed), outcome after.
use crate::domain::audit::{
    rfc3339, verify_chain, AuditAction, AuditContext, AuditEntry, AuditRecord, ConfigAudit,
    ExecAudit, OpClass, Outcome,
};
use crate::domain::context::Context;
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, Clock};
use crate::redact::redact;
use std::sync::Arc;

/// What happened, before it is stamped and chained. Targets and IDs only, never free text.
#[derive(Debug, Clone)]
pub struct AuditRequest {
    pub context: Option<AuditContext>,
    pub action: AuditAction,
    pub class: OpClass,
    pub targets: Vec<String>,
    pub session_id: Option<String>,
    pub local_port: Option<u16>,
    pub remote_host: Option<String>,
    pub exec: Option<ExecAudit>,
    pub config: Option<ConfigAudit>,
}

impl AuditRequest {
    pub fn new(action: AuditAction, class: OpClass) -> Self {
        Self {
            context: None,
            action,
            class,
            targets: Vec::new(),
            session_id: None,
            local_port: None,
            remote_host: None,
            exec: None,
            config: None,
        }
    }

    pub fn with_context(mut self, ctx: &Context) -> Self {
        self.context = Some(audit_context(ctx));
        self
    }
}

pub fn audit_context(ctx: &Context) -> AuditContext {
    AuditContext {
        profile: ctx.profile.as_str().to_owned(),
        account_id: ctx.account_id.clone(),
        region: ctx.region.as_str().to_owned(),
        principal_arn: ctx.principal_arn.clone(),
    }
}

pub struct AuditService<S, K> {
    sink: Arc<S>,
    clock: Arc<K>,
}

impl<S: AuditSink, K: Clock> AuditService<S, K> {
    pub fn new(sink: Arc<S>, clock: Arc<K>) -> Self {
        Self { sink, clock }
    }

    /// Write the intent record. Fails closed: on error the caller must not start the action.
    pub async fn record_intent(&self, req: AuditRequest) -> Result<AuditRecord, AppError> {
        self.write(req, Outcome::Intent, None).await
    }

    pub async fn record_outcome(
        &self,
        req: AuditRequest,
        outcome: Outcome,
        error_kind: Option<ErrorKind>,
    ) -> Result<AuditRecord, AppError> {
        self.write(req, outcome, error_kind).await
    }

    /// `Ok(Err(i))` is the index of the first bad record.
    pub async fn verify(&self) -> Result<Result<(), usize>, AppError> {
        let all = self.sink.read_all().await.map_err(unavailable)?;
        Ok(verify_chain(&all))
    }

    async fn write(
        &self,
        req: AuditRequest,
        outcome: Outcome,
        error_kind: Option<ErrorKind>,
    ) -> Result<AuditRecord, AppError> {
        // Defence in depth: the request holds IDs and validated values, but a hostile hostname,
        // principal name or session ID must still never put a secret shape into the file.
        let entry = AuditEntry {
            ts: rfc3339(self.clock.now()),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            context: req.context.map(|c| AuditContext {
                profile: crate::redact::redact_name(&c.profile),
                account_id: c.account_id,
                region: c.region,
                principal_arn: crate::redact::redact_name(&c.principal_arn),
            }),
            action: req.action,
            class: req.class,
            targets: req
                .targets
                .iter()
                .map(|t| crate::redact::redact_name(t))
                .collect(),
            session_id: req.session_id.as_deref().map(redact),
            outcome,
            error_kind,
            local_port: req.local_port,
            remote_host: req.remote_host.as_deref().map(redact),
            exec: req.exec.map(redact_exec),
            config: req.config.map(|c| ConfigAudit {
                profile_count: c.profile_count,
                backup_path: c.backup_path.as_deref().map(redact),
                sso_host: crate::redact::redact_name(&c.sso_host),
            }),
        };
        self.sink.append(entry).await.map_err(unavailable)
    }
}

/// Hashes and versions are produced by the app (hex or digits). Names and AWS status strings are free text.
fn redact_exec(e: ExecAudit) -> ExecAudit {
    ExecAudit {
        plan_hash: e.plan_hash,
        document_name: e.document_name.as_deref().map(redact),
        document_version: e.document_version.as_deref().map(redact),
        parameter_names: e.parameter_names.iter().map(|n| redact(n)).collect(),
        parameters_sha256: e.parameters_sha256,
        command_status: e.command_status.as_deref().map(redact),
        command_status_details: e.command_status_details.as_deref().map(redact),
        mode: e.mode,
        // Only a registered constant id can be written, so no user text can enter this field.
        preset: e.preset.filter(|p| {
            crate::domain::connectivity::PRESETS
                .iter()
                .any(|x| x.id == p)
        }),
    }
}
fn unavailable(e: AppError) -> AppError {
    if e.kind == ErrorKind::AuditUnavailable {
        e
    } else {
        AppError::audit_unavailable(&e.detail_redacted)
    }
}
