//! `DiskService`: the volumes of an instance and the CloudWatch dashboard made from them
//! (M9, B79, ADR-0016). `PutDashboard` and `DeleteDashboards` are the only writes. Each one is
//! audited (intent first, fail closed), refused in a read-only context, and never retried.
use super::audit::{AuditRequest, AuditService};
use super::context::{ContextService, Session};
use crate::domain::audit::{AuditAction, OpClass, Outcome};
use crate::domain::disk::widget_titles;
use crate::domain::disk::{
    bulk_dashboard_name, console_url, dashboard_body, dashboard_name, validate_instance_id,
    volume_dashboard_body, volume_dashboard_name, volume_widget_titles, RegionVolume, Volume,
};
use crate::domain::ebs_sizing::{
    observe, queries, recommend, Sizing, LOOKBACK_DAYS, PERIOD_SECONDS,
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
/// The EBS page: every volume of the region, or the denied action.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RegionVolumes {
    pub items: Vec<RegionVolume>,
    pub denied: Option<String>,
}
/// Sizing advice of the volumes of one instance (read-only estimate from CloudWatch).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VolumeSizingReport {
    pub items: Vec<Sizing>,
    /// Set when CloudWatch refused the read. The tab shows it instead of advice.
    pub denied: Option<String>,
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

    /// Every volume of the region (Inspect). A refusal is a message for the page.
    pub async fn region_volumes(&self) -> Result<RegionVolumes, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self.aws.describe_region_volumes(&session.scope()).await;
        if r.as_ref()
            .is_err_and(|e| e.kind == ErrorKind::CredentialError)
        {
            session = self.ctx.refresh().await?;
            r = self.aws.describe_region_volumes(&session.scope()).await;
        }
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        match r {
            Ok(items) => Ok(RegionVolumes {
                items,
                denied: None,
            }),
            Err(e) if e.kind == ErrorKind::AccessDenied => Ok(RegionVolumes {
                items: Vec::new(),
                denied: Some(
                    "Access denied: this identity cannot call ec2:DescribeVolumes".to_owned(),
                ),
            }),
            Err(e) => Err(e),
        }
    }
    /// Sizing advice for each volume of an instance (Inspect): 14 days of CloudWatch data per
    /// volume, one GetMetricData call each. A refusal is a message for the panel. Changes nothing.
    pub async fn volume_sizing(&self, instance_id: &str) -> Result<VolumeSizingReport, AppError> {
        let volumes = self.list_volumes(instance_id).await?;
        let mut session = self.ctx.session().await?;
        let end = self.ctx.now_unix();
        let start = end - LOOKBACK_DAYS * 86_400;
        let region = session.context.region.as_str().to_owned();
        let mut report = VolumeSizingReport::default();
        for v in volumes.iter().take(crate::domain::disk::MAX_VOLUMES) {
            let q = queries(v);
            let mut r = self
                .aws
                .get_metric_data(&session.scope(), &region, &q, start, end, PERIOD_SECONDS)
                .await;
            if r.as_ref()
                .is_err_and(|e| e.kind == ErrorKind::CredentialError)
            {
                session = self.ctx.refresh().await?;
                r = self
                    .aws
                    .get_metric_data(&session.scope(), &region, &q, start, end, PERIOD_SECONDS)
                    .await;
            }
            if !session.is_current() {
                return Err(AppError::cancelled());
            }
            match r {
                Ok(series) => {
                    report
                        .items
                        .push(recommend(v, &observe(&series, PERIOD_SECONDS)));
                }
                Err(e) if e.kind == ErrorKind::AccessDenied => {
                    report.items.clear();
                    report.denied = Some(
                        "Access denied: this identity cannot call cloudwatch:GetMetricData"
                            .to_owned(),
                    );
                    break;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(report)
    }
    /// Create or replace the performance dashboard of a volume selection of the EBS page. The
    /// volumes are read again so only volumes of this region are charted. Same write rules as the
    /// instance dashboard: refused when read-only, audited first, one attempt.
    pub async fn create_volume_dashboard(
        &self,
        volume_ids: &[String],
    ) -> Result<DashboardInfo, AppError> {
        self.create_volume_dashboard_named(volume_ids, None).await
    }
    /// The name, console link and widget titles of the dashboard of a volume selection, before
    /// anything is written (one read call). `label` is the instance ID or filter word and the
    /// part number of a bulk selection, or `None` for the name of the first volume.
    pub async fn preview_volume_dashboard(
        &self,
        volume_ids: &[String],
        label: Option<(&str, u32)>,
    ) -> Result<DashboardPreview, AppError> {
        let name = Self::volume_name(volume_ids, label)?;
        let session = self.ctx.session().await?;
        let volumes = self.chosen_volumes(&session, volume_ids).await?;
        Ok(DashboardPreview {
            console_url: console_url(&session.context.region, &name),
            widgets: volume_widget_titles(&session.context.region, &volumes)?,
            name,
        })
    }
    fn volume_name(volume_ids: &[String], label: Option<(&str, u32)>) -> Result<String, AppError> {
        // The ids are checked for both forms, so a bulk name never hides an invalid selection.
        let plain = volume_dashboard_name(volume_ids)?;
        match label {
            Some((l, n)) => bulk_dashboard_name(l, n),
            None => Ok(plain),
        }
    }
    async fn chosen_volumes(
        &self,
        session: &Session,
        volume_ids: &[String],
    ) -> Result<Vec<Volume>, AppError> {
        let all = self.aws.describe_region_volumes(&session.scope()).await?;
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        let mut volumes: Vec<Volume> = all
            .into_iter()
            .filter(|v| volume_ids.contains(&v.volume.id))
            .map(|v| v.volume)
            .collect();
        volumes.sort_by(|a, b| a.id.cmp(&b.id));
        volumes.dedup_by(|a, b| a.id == b.id);
        if volumes.is_empty() {
            return Err(AppError::validation(
                "None of the selected volumes exists in this Region",
            ));
        }
        Ok(volumes)
    }
    /// `create_volume_dashboard` with the name of a bulk selection (`SpiceConex-EBS-<instance or
    /// filter>-<n>`) when `label` is given.
    pub async fn create_volume_dashboard_named(
        &self,
        volume_ids: &[String],
        label: Option<(&str, u32)>,
    ) -> Result<DashboardInfo, AppError> {
        let name = Self::volume_name(volume_ids, label)?;
        let session = self.ctx.session().await?;
        if session.context.read_only {
            return Err(AppError::read_only_context());
        }
        let volumes = self.chosen_volumes(&session, volume_ids).await?;
        let body = volume_dashboard_body(&session.context.region, &volumes)?;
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
    async fn volume_sizing_reads_fourteen_days_per_volume_and_changes_nothing() {
        let (svc, aws, sink) = setup(ContextPatterns::default()).await;
        let r = svc.volume_sizing(INSTANCE).await.unwrap();
        assert_eq!(r.items.len(), 1);
        assert!(r.denied.is_none());
        let calls = aws.metric_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0], ("eu-west-1".to_owned(), 5, PERIOD_SECONDS));
        // Read-only: no audit record, no write call.
        let before = sink.snapshot().len();
        svc.volume_sizing(INSTANCE).await.unwrap();
        assert_eq!(sink.snapshot().len(), before);
    }
    #[tokio::test]
    async fn volume_sizing_shows_a_refusal_as_a_message() {
        let (svc, aws, _) = setup(ContextPatterns::default()).await;
        aws.set_metrics_error(Some(AppError::access_denied(
            "cloudwatch:GetMetricData",
            "x",
        )));
        let r = svc.volume_sizing(INSTANCE).await.unwrap();
        assert!(r.items.is_empty());
        assert!(r.denied.unwrap().contains("cloudwatch:GetMetricData"));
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
    async fn the_ebs_page_lists_region_volumes_and_charts_a_selection() {
        let (svc, aws, sink) = setup(ContextPatterns::default()).await;
        let l = svc.region_volumes().await.unwrap();
        assert_eq!(l.items.len(), 1);
        assert_eq!(l.items[0].instance_ids, [INSTANCE]);
        let ids = vec![
            "vol-0123456789abcdef0".to_owned(),
            "vol-0aaaaaaaaaaaaaaaa".to_owned(),
        ];
        let d = svc.create_volume_dashboard(&ids).await.unwrap();
        // The name counts the selection; only the volume that exists is charted.
        assert_eq!(d.name, "SpiceConex-EBS-vol-0123456789abcdef0-and-1-more");
        let body = aws.dashboards().get(&d.name).cloned().unwrap();
        assert!(body.contains("vol-0123456789abcdef0") && !body.contains("vol-0aaaa"));
        assert!(sink
            .snapshot()
            .iter()
            .any(|r| r.entry.action == AuditAction::DashboardCreate
                && r.entry.outcome == Outcome::Intent));
        assert!(svc
            .create_volume_dashboard(&["vol-0bbbbbbbbbbbbbbbb".to_owned()])
            .await
            .is_err());
        aws.set_disk_error(
            "describe_region_volumes",
            Some(AppError::access_denied("ec2:DescribeVolumes", "no")),
        );
        assert!(svc.region_volumes().await.unwrap().denied.is_some());
    }
    #[tokio::test]
    async fn a_bulk_dashboard_has_a_label_a_part_a_preview_and_the_same_write_rules() {
        let (svc, aws, sink) = setup(ContextPatterns::default()).await;
        let ids = vec!["vol-0123456789abcdef0".to_owned()];
        let p = svc
            .preview_volume_dashboard(&ids, Some((INSTANCE, 2)))
            .await
            .unwrap();
        assert_eq!(p.name, "SpiceConex-EBS-i-0123456789abcdef0-2");
        assert!(p.widgets.iter().any(|w| w.contains("IOPS")));
        assert_eq!(
            aws.disk_calls("put_dashboard"),
            0,
            "a preview writes nothing"
        );
        let d = svc
            .create_volume_dashboard_named(&ids, Some((INSTANCE, 2)))
            .await
            .unwrap();
        assert_eq!(d.name, p.name);
        assert!(aws.dashboards().contains_key(&d.name));
        assert!(sink
            .snapshot()
            .iter()
            .any(|r| r.entry.action == AuditAction::DashboardCreate
                && r.entry.targets == [d.name.clone()]));
        // A bad label or part is refused before any call, and so is an empty selection.
        for bad in [("everything", 1), (INSTANCE, 0)] {
            assert!(svc
                .create_volume_dashboard_named(&ids, Some(bad))
                .await
                .is_err());
        }
        assert!(svc
            .create_volume_dashboard_named(&[], Some(("gp2", 1)))
            .await
            .is_err());
        assert_eq!(aws.disk_calls("put_dashboard"), 1);
    }
    #[tokio::test]
    async fn read_only_refuses_the_volume_dashboard() {
        let patterns = ContextPatterns {
            production: Vec::new(),
            read_only: vec!["dev".into()],
        };
        let (svc, aws, _) = setup(patterns).await;
        assert!(svc
            .create_volume_dashboard(&["vol-0123456789abcdef0".to_owned()])
            .await
            .is_err());
        assert_eq!(aws.disk_calls("put_dashboard"), 0);
    }
    #[tokio::test]
    async fn an_instance_without_volumes_or_a_hybrid_node_is_refused() {
        let (svc, aws, _) = setup(ContextPatterns::default()).await;
        assert!(svc.create_dashboard("i-00000000000000000").await.is_err());
        assert!(svc.list_volumes("mi-0123456789abcdef0").await.is_err());
        assert_eq!(aws.disk_calls("put_dashboard"), 0);
    }
}
