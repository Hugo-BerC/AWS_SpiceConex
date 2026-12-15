//! `DiskService`: the volumes of an instance and the CloudWatch dashboard made from them
//! (M9, B79, ADR-0016). `PutDashboard` and `DeleteDashboards` are the only writes. Each one is
//! audited (intent first, fail closed), refused in a read-only context, and never retried.
use super::audit::{AuditRequest, AuditService};
use super::context::{ContextService, Session};
use crate::domain::audit::{AuditAction, OpClass, Outcome};
use crate::domain::disk::{
    console_url, dashboard_body, dashboard_name, validate_instance_id, widget_titles, Volume,
};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

/// A dashboard that exists (or was just made) in the context's account and region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardInfo {
    pub name: String,
    pub console_url: String,
}

/// What `create_dashboard` would build, shown before anything is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardPreview {
    pub name: String,
    pub console_url: String,
    pub widgets: Vec<String>,
}
pub struct DiskService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
    audit: Arc<AuditService<S, K>>,
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> DiskService<A, C, S, K> {
    pub fn new(
        ctx: Arc<ContextService<A, C, S, K>>,
        aws: Arc<A>,
        audit: Arc<AuditService<S, K>>,
    ) -> Self {
        Self { ctx, aws, audit }
    }

    /// Volumes attached to `instance_id` (Inspect). A credential error is retried once after a
    /// refresh, as the fleet load does.
    pub async fn list_volumes(&self, instance_id: &str) -> Result<Vec<Volume>, AppError> {
        validate_instance_id(instance_id)?;
        let session = self.ctx.session().await?;
        match self.volumes_in(&session, instance_id).await {
            Err(e) if e.kind == ErrorKind::CredentialError => {
                let session = self.ctx.refresh().await?;
                self.volumes_in(&session, instance_id).await
            }
            other => other,
        }
    }

    async fn volumes_in(&self, s: &Session, instance_id: &str) -> Result<Vec<Volume>, AppError> {
        let volumes = self.aws.describe_volumes(&s.scope(), instance_id).await?;
        if s.is_current() {
            Ok(volumes)
        } else {
            Err(AppError::cancelled())
        }
    }

    /// The dashboard name, the console link and the widget titles for the current volumes
    /// (Inspect, one read call). Writes nothing.
    pub async fn preview_dashboard(&self, instance_id: &str) -> Result<DashboardPreview, AppError> {
        let volumes = self.list_volumes(instance_id).await?;
        let session = self.ctx.session().await?;
        let name = dashboard_name(instance_id);
        let widgets = if volumes.is_empty() {
            Vec::new()
        } else {
            widget_titles(&session.context.region, instance_id, &volumes)?
        };
        Ok(DashboardPreview {
            console_url: console_url(&session.context.region, &name),
            name,
            widgets,
        })
    }
    /// Create or replace the dashboard `SpiceConex-<instance-id>` from the current volumes.
    pub async fn create_dashboard(&self, instance_id: &str) -> Result<DashboardInfo, AppError> {
        validate_instance_id(instance_id)?;
        let session = self.ctx.session().await?;
        if session.context.read_only {
            return Err(AppError::read_only_context());
        }
        let volumes = self.volumes_in(&session, instance_id).await?;
        let body = dashboard_body(&session.context.region, instance_id, &volumes)?;
        let name = dashboard_name(instance_id);
        let mut req = AuditRequest::new(AuditAction::DashboardCreate, OpClass::Change)
            .with_context(&session.context);
        req.targets = vec![name.clone()];
        self.audit.record_intent(req.clone()).await?;
        let result = self.aws.put_dashboard(&session.scope(), &name, &body).await;
        self.finish(req, &result).await;
        result?;
        Ok(DashboardInfo {
            console_url: console_url(&session.context.region, &name),
            name,
        })
    }

    /// Delete the dashboard of `instance_id` and nothing else.
    pub async fn delete_dashboard(&self, instance_id: &str) -> Result<(), AppError> {
        validate_instance_id(instance_id)?;
        let session = self.ctx.session().await?;
        if session.context.read_only {
            return Err(AppError::read_only_context());
        }
        let name = dashboard_name(instance_id);
        let mut req = AuditRequest::new(AuditAction::DashboardDelete, OpClass::Change)
            .with_context(&session.context);
        req.targets = vec![name.clone()];
        self.audit.record_intent(req.clone()).await?;
        let result = self.aws.delete_dashboard(&session.scope(), &name).await;
        self.finish(req, &result).await;
        result
    }

    /// Outcome record. The AWS call already happened, so a failure to write it is not reported
    /// as a failure of the call.
    async fn finish<T>(&self, req: AuditRequest, result: &Result<T, AppError>) {
        let (outcome, kind) = match result {
            Ok(_) => (Outcome::Success, None),
            Err(e) => (Outcome::Failure, Some(e.kind)),
        };
        self.audit.record_outcome(req, outcome, kind).await.ok();
    }
}

#[cfg(all(test, feature = "fakes"))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::domain::patterns::ContextPatterns;
    use crate::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit};
    use crate::ports::{Identity, ProfileInfo, ProfileKind};

    type Svc = DiskService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

    const INSTANCE: &str = "i-0123456789abcdef0";

    async fn setup(patterns: ContextPatterns) -> (Svc, Arc<FakeAws>, Arc<MemoryAudit>) {
        let aws = Arc::new(FakeAws::new(Identity {
            account_id: "123456789012".into(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".into(),
        }));
        aws.set_volumes(
            INSTANCE,
            vec![Volume {
                id: "vol-0123456789abcdef0".into(),
                device: Some("/dev/xvda".into()),
                size_gib: 30,
                volume_type: "gp3".into(),
                iops: Some(3000),
                throughput_mibps: Some(125),
                state: "in-use".into(),
            }],
        );
        let sink = Arc::new(MemoryAudit::new());
        let clock = Arc::new(FakeClock::new(
            time::OffsetDateTime::UNIX_EPOCH + time::Duration::days(1),
        ));
        let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
        let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
            name: "dev".into(),
            kind: ProfileKind::Sso,
        }]));
        let ctx = Arc::new(ContextService::new(
            aws.clone(),
            creds,
            audit.clone(),
            clock,
            patterns,
        ));
        ctx.select_context("dev", "eu-west-1").await.unwrap();
        (DiskService::new(ctx, aws.clone(), audit), aws, sink)
    }

    #[tokio::test]
    async fn create_and_delete_write_audit_records_and_touch_one_dashboard() {
        let (svc, aws, sink) = setup(ContextPatterns::default()).await;
        assert_eq!(svc.list_volumes(INSTANCE).await.unwrap().len(), 1);
        let d = svc.create_dashboard(INSTANCE).await.unwrap();
        assert_eq!(d.name, "SpiceConex-i-0123456789abcdef0");
        assert!(d.console_url.contains("eu-west-1.console.aws.amazon.com"));
        assert_eq!(aws.dashboards().len(), 1);
        svc.delete_dashboard(INSTANCE).await.unwrap();
        assert!(aws.dashboards().is_empty());
        let records = sink.snapshot();
        let actions: Vec<_> = records
            .iter()
            .map(|r| (r.entry.action, r.entry.outcome))
            .collect();
        assert!(actions.contains(&(AuditAction::DashboardCreate, Outcome::Intent)));
        assert!(actions.contains(&(AuditAction::DashboardCreate, Outcome::Success)));
        assert!(actions.contains(&(AuditAction::DashboardDelete, Outcome::Success)));
    }

    #[tokio::test]
    async fn a_failed_write_is_audited_as_failure() {
        let (svc, aws, sink) = setup(ContextPatterns::default()).await;
        aws.set_disk_error(
            "put_dashboard",
            Some(AppError::access_denied("cloudwatch:PutDashboard", "no")),
        );
        assert!(svc.create_dashboard(INSTANCE).await.is_err());
        let records = sink.snapshot();
        assert!(records
            .iter()
            .any(|r| r.entry.action == AuditAction::DashboardCreate
                && r.entry.outcome == Outcome::Failure));
    }

    #[tokio::test]
    async fn read_only_context_refuses_the_writes_and_makes_no_call() {
        let patterns = ContextPatterns {
            production: Vec::new(),
            read_only: vec!["dev".into()],
        };
        let (svc, aws, _) = setup(patterns).await;
        assert!(svc.create_dashboard(INSTANCE).await.is_err());
        assert!(svc.delete_dashboard(INSTANCE).await.is_err());
        assert_eq!(aws.disk_calls("put_dashboard"), 0);
        assert_eq!(aws.disk_calls("delete_dashboard"), 0);
    }

    #[tokio::test]
    async fn an_instance_without_volumes_or_a_hybrid_node_is_refused() {
        let (svc, aws, _) = setup(ContextPatterns::default()).await;
        assert!(svc.create_dashboard("i-00000000000000000").await.is_err());
        assert!(svc.list_volumes("mi-0123456789abcdef0").await.is_err());
        assert_eq!(aws.disk_calls("put_dashboard"), 0);
    }
}
