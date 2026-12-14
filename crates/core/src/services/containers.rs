//! `ContainerService`: ECS clusters, services and tasks, EKS clusters with node groups, Fargate
//! profiles and add-ons of the selected context (M13, B83). Read-only (Inspect), no audit record.
//! A refused call becomes a message for that list while the rest keeps working.
use super::context::{ContextService, Session};
use crate::domain::container::{
    EcsCluster, EcsService, EcsTask, EksAddon, EksCluster, EksFargateProfile, EksNodegroup,
};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EcsClusterListing {
    pub items: Vec<EcsCluster>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EcsServiceListing {
    pub items: Vec<EcsService>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EcsTaskListing {
    pub items: Vec<EcsTask>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EksClusterListing {
    pub items: Vec<EksCluster>,
    pub denied: Option<String>,
}

/// The three lists of one EKS cluster, each with its own message when it could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EksDetail {
    pub nodegroups: Vec<EksNodegroup>,
    pub nodegroups_note: Option<String>,
    pub fargate: Vec<EksFargateProfile>,
    pub fargate_note: Option<String>,
    pub addons: Vec<EksAddon>,
    pub addons_note: Option<String>,
}

pub struct ContainerService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
}

fn is_cred<T>(r: &Result<T, AppError>) -> bool {
    r.as_ref()
        .err()
        .is_some_and(|e| e.kind == ErrorKind::CredentialError)
}

/// AccessDenied becomes a message. Any other error except a credential error does too when
/// `lenient` (a regional service may be missing in the region); otherwise it fails.
fn split<T>(
    r: Result<Vec<T>, AppError>,
    action: &str,
    lenient: bool,
) -> Result<(Vec<T>, Option<String>), AppError> {
    match r {
        Ok(v) => Ok((v, None)),
        Err(e) if e.kind == ErrorKind::AccessDenied => Ok((
            Vec::new(),
            Some(format!("Access denied: this identity cannot call {action}")),
        )),
        Err(e) if lenient && e.kind != ErrorKind::CredentialError => Ok((
            Vec::new(),
            Some(format!("{action} failed: {}", e.user_message)),
        )),
        Err(e) => Err(e),
    }
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> ContainerService<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>) -> Self {
        Self { ctx, aws }
    }

    fn check(s: &Session) -> Result<(), AppError> {
        if s.is_current() {
            Ok(())
        } else {
            Err(AppError::cancelled())
        }
    }

    pub async fn ecs_clusters(&self) -> Result<EcsClusterListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self.aws.list_ecs_clusters(&session.scope()).await;
        Self::check(&session)?;
        if is_cred(&r) {
            session = self.ctx.refresh().await?;
            r = self.aws.list_ecs_clusters(&session.scope()).await;
            Self::check(&session)?;
        }
        let (items, denied) = split(r, "ecs:ListClusters", false)?;
        Ok(EcsClusterListing { items, denied })
    }

    pub async fn ecs_services(&self, cluster: &str) -> Result<EcsServiceListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self.aws.list_ecs_services(&session.scope(), cluster).await;
        Self::check(&session)?;
        if is_cred(&r) {
            session = self.ctx.refresh().await?;
            r = self.aws.list_ecs_services(&session.scope(), cluster).await;
            Self::check(&session)?;
        }
        let (items, denied) = split(r, "ecs:ListServices", false)?;
        Ok(EcsServiceListing { items, denied })
    }

    pub async fn ecs_tasks(
        &self,
        cluster: &str,
        service: &str,
    ) -> Result<EcsTaskListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self
            .aws
            .list_ecs_tasks(&session.scope(), cluster, service)
            .await;
        Self::check(&session)?;
        if is_cred(&r) {
            session = self.ctx.refresh().await?;
            r = self
                .aws
                .list_ecs_tasks(&session.scope(), cluster, service)
                .await;
            Self::check(&session)?;
        }
        let (items, denied) = split(r, "ecs:ListTasks", false)?;
        Ok(EcsTaskListing { items, denied })
    }

    pub async fn eks_clusters(&self) -> Result<EksClusterListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self.aws.list_eks_clusters(&session.scope()).await;
        Self::check(&session)?;
        if is_cred(&r) {
            session = self.ctx.refresh().await?;
            r = self.aws.list_eks_clusters(&session.scope()).await;
            Self::check(&session)?;
        }
        let (items, denied) = split(r, "eks:ListClusters", false)?;
        Ok(EksClusterListing { items, denied })
    }

    #[allow(clippy::type_complexity)]
    async fn fetch_eks(
        &self,
        s: &Session,
        cluster: &str,
    ) -> Result<
        (
            Result<Vec<EksNodegroup>, AppError>,
            Result<Vec<EksFargateProfile>, AppError>,
            Result<Vec<EksAddon>, AppError>,
        ),
        AppError,
    > {
        let scope = s.scope();
        let n = self.aws.list_eks_nodegroups(&scope, cluster).await;
        let f = self.aws.list_eks_fargate_profiles(&scope, cluster).await;
        let a = self.aws.list_eks_addons(&scope, cluster).await;
        Self::check(s)?;
        Ok((n, f, a))
    }

    /// Node groups, Fargate profiles and add-ons of one cluster.
    pub async fn eks_detail(&self, cluster: &str) -> Result<EksDetail, AppError> {
        let session = self.ctx.session().await?;
        let mut f = self.fetch_eks(&session, cluster).await?;
        if is_cred(&f.0) || is_cred(&f.1) || is_cred(&f.2) {
            let session = self.ctx.refresh().await?;
            f = self.fetch_eks(&session, cluster).await?;
        }
        let (nodegroups, nodegroups_note) = split(f.0, "eks:DescribeNodegroup", true)?;
        let (fargate, fargate_note) = split(f.1, "eks:DescribeFargateProfile", true)?;
        let (addons, addons_note) = split(f.2, "eks:DescribeAddon", true)?;
        Ok(EksDetail {
            nodegroups,
            nodegroups_note,
            fargate,
            fargate_note,
            addons,
            addons_note,
        })
    }
}

#[cfg(all(test, feature = "fakes"))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::domain::container::{service_problems, summarize_tasks};
    use crate::domain::patterns::ContextPatterns;
    use crate::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit};
    use crate::ports::{Identity, ProfileInfo, ProfileKind};
    use crate::services::audit::AuditService;

    type Svc = ContainerService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

    async fn setup() -> (Svc, Arc<FakeAws>) {
        setup_with(FakeAws::new).await
    }

    async fn setup_with(make: impl FnOnce(Identity) -> FakeAws) -> (Svc, Arc<FakeAws>) {
        let aws = Arc::new(make(Identity {
            account_id: "123456789012".into(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".into(),
        }));
        let sink = Arc::new(MemoryAudit::new());
        let clock = Arc::new(FakeClock::new(
            time::OffsetDateTime::UNIX_EPOCH + time::Duration::days(1),
        ));
        let audit = Arc::new(AuditService::new(sink, clock.clone()));
        let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
            name: "dev".into(),
            kind: ProfileKind::Sso,
        }]));
        let ctx = Arc::new(ContextService::new(
            aws.clone(),
            creds,
            audit,
            clock,
            ContextPatterns::default(),
        ));
        ctx.select_context("dev", "eu-west-1").await.unwrap();
        (ContainerService::new(ctx, aws.clone()), aws)
    }

    #[tokio::test]
    async fn demo_data_has_a_degraded_service_and_a_failed_deployment() {
        let (svc, _aws) = setup_with(|_| FakeAws::demo_fleet(3)).await;
        let clusters = svc.ecs_clusters().await.unwrap().items;
        assert_eq!(clusters.len(), 2);
        let services = svc.ecs_services("prod-apps").await.unwrap().items;
        let web = services.iter().find(|s| s.name == "web").unwrap();
        let pay = services.iter().find(|s| s.name == "payments").unwrap();
        assert!(service_problems(web).is_empty());
        assert!(service_problems(pay).len() >= 2);
        let tasks = svc.ecs_tasks("prod-apps", "payments").await.unwrap().items;
        let sum = summarize_tasks(&tasks);
        assert_eq!(
            (sum.unhealthy, sum.pending, sum.stopped_recently),
            (1, 1, 1)
        );
        let eks = svc.eks_detail("platform").await.unwrap();
        assert_eq!(eks.nodegroups.len(), 2);
        assert_eq!(eks.fargate.len(), 1);
        assert_eq!(eks.addons.len(), 2);
    }

    #[tokio::test]
    async fn lists_clusters_services_and_tasks_and_reports_a_denial_as_a_message() {
        let (svc, aws) = setup().await;
        aws.set_ecs(
            vec![EcsCluster {
                name: "prod".into(),
                status: "ACTIVE".into(),
                ..EcsCluster::default()
            }],
            vec![(
                "prod".into(),
                EcsService {
                    name: "web".into(),
                    ..EcsService::default()
                },
            )],
            vec![(
                "web".into(),
                EcsTask {
                    id: "t1".into(),
                    ..EcsTask::default()
                },
            )],
        );
        assert_eq!(svc.ecs_clusters().await.unwrap().items.len(), 1);
        assert_eq!(svc.ecs_services("prod").await.unwrap().items.len(), 1);
        assert_eq!(svc.ecs_tasks("prod", "web").await.unwrap().items.len(), 1);
        aws.set_container_error(
            "ecs:ListServices",
            Some(AppError::access_denied("ecs:ListServices", "no")),
        );
        let l = svc.ecs_services("prod").await.unwrap();
        assert!(l.items.is_empty());
        assert!(l.denied.unwrap().contains("ListServices"));
        // Clusters still load.
        assert!(svc.ecs_clusters().await.unwrap().denied.is_none());
    }

    #[tokio::test]
    async fn eks_parts_fail_independently() {
        let (svc, aws) = setup().await;
        aws.set_eks(
            vec![EksCluster {
                name: "k1".into(),
                ..EksCluster::default()
            }],
            vec![EksNodegroup {
                name: "ng".into(),
                ..EksNodegroup::default()
            }],
            vec![EksFargateProfile::default()],
            vec![EksAddon::default()],
        );
        aws.set_container_error(
            "eks:DescribeFargateProfile",
            Some(AppError::access_denied("x", "no")),
        );
        aws.set_container_error(
            "eks:DescribeAddon",
            Some(AppError::network("service unavailable")),
        );
        let d = svc.eks_detail("k1").await.unwrap();
        assert_eq!(d.nodegroups.len(), 1);
        assert!(d.fargate.is_empty());
        assert!(d.fargate_note.unwrap().contains("Access denied"));
        assert!(d.addons_note.unwrap().contains("failed"));
    }
}
