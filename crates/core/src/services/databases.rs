//! `DatabaseService`: RDS instances and Aurora clusters of the selected context (M10, B81).
//! Read-only (Inspect): two list calls, no audit record. A denied list is reported next to the
//! other list instead of failing the whole screen.
use super::context::{ContextService, Session};
use crate::domain::database::{group, DatabaseGroups, DbCluster, DbInstance};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

/// Grouped databases plus the message of each list that was refused.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DatabaseListing {
    pub groups: DatabaseGroups,
    pub instances_denied: Option<String>,
    pub clusters_denied: Option<String>,
}

pub struct DatabaseService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
}

type Fetched = (
    Result<Vec<DbInstance>, AppError>,
    Result<Vec<DbCluster>, AppError>,
);

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> DatabaseService<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>) -> Self {
        Self { ctx, aws }
    }

    async fn fetch(&self, s: &Session) -> Result<Fetched, AppError> {
        let scope = s.scope();
        let instances = self.aws.describe_db_instances(&scope).await;
        let clusters = self.aws.describe_db_clusters(&scope).await;
        if s.is_current() {
            Ok((instances, clusters))
        } else {
            Err(AppError::cancelled())
        }
    }

    /// List both kinds. A credential error is retried once after a refresh. AccessDenied on one
    /// list becomes a message; any other error fails the call.
    pub async fn list(&self) -> Result<DatabaseListing, AppError> {
        let session = self.ctx.session().await?;
        let mut fetched = self.fetch(&session).await?;
        let credential = |f: &Fetched| {
            [f.0.as_ref().err(), f.1.as_ref().err()]
                .into_iter()
                .flatten()
                .any(|e| e.kind == ErrorKind::CredentialError)
        };
        if credential(&fetched) {
            let session = self.ctx.refresh().await?;
            fetched = self.fetch(&session).await?;
        }
        let (instances, clusters) = fetched;
        let (instances, instances_denied) = split(instances, "rds:DescribeDBInstances")?;
        let (clusters, clusters_denied) = split(clusters, "rds:DescribeDBClusters")?;
        Ok(DatabaseListing {
            groups: group(instances, clusters),
            instances_denied,
            clusters_denied,
        })
    }
}

fn split<T>(
    r: Result<Vec<T>, AppError>,
    action: &str,
) -> Result<(Vec<T>, Option<String>), AppError> {
    match r {
        Ok(v) => Ok((v, None)),
        Err(e) if e.kind == ErrorKind::AccessDenied => Ok((
            Vec::new(),
            Some(format!("Access denied: this identity cannot call {action}")),
        )),
        Err(e) => Err(e),
    }
}

#[cfg(all(test, feature = "fakes"))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::domain::patterns::ContextPatterns;
    use crate::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit};
    use crate::ports::{Identity, ProfileInfo, ProfileKind};
    use crate::services::audit::AuditService;

    type Svc = DatabaseService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

    async fn setup() -> (Svc, Arc<FakeAws>) {
        let aws = Arc::new(FakeAws::new(Identity {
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
        (DatabaseService::new(ctx, aws.clone()), aws)
    }

    fn inst(id: &str, cluster: Option<&str>) -> DbInstance {
        DbInstance {
            identifier: id.into(),
            cluster_id: cluster.map(str::to_owned),
            ..DbInstance::default()
        }
    }

    #[tokio::test]
    async fn lists_and_groups_cluster_members() {
        let (svc, aws) = setup().await;
        aws.set_databases(
            vec![inst("pg", None), inst("c-a", Some("c"))],
            vec![DbCluster {
                identifier: "c".into(),
                ..DbCluster::default()
            }],
        );
        let l = svc.list().await.unwrap();
        assert_eq!(l.groups.standalone.len(), 1);
        assert_eq!(l.groups.clusters[0].members.len(), 1);
        assert!(l.instances_denied.is_none() && l.clusters_denied.is_none());
    }

    #[tokio::test]
    async fn denied_instance_list_keeps_the_clusters() {
        let (svc, aws) = setup().await;
        aws.set_databases(
            Vec::new(),
            vec![DbCluster {
                identifier: "c".into(),
                ..DbCluster::default()
            }],
        );
        aws.set_database_errors(
            Some(AppError::access_denied("rds:DescribeDBInstances", "no")),
            None,
        );
        let l = svc.list().await.unwrap();
        assert!(l
            .instances_denied
            .unwrap()
            .contains("rds:DescribeDBInstances"));
        assert_eq!(l.groups.clusters.len(), 1);
    }

    #[tokio::test]
    async fn other_errors_fail_the_call() {
        let (svc, aws) = setup().await;
        aws.set_database_errors(None, Some(AppError::network("down")));
        assert_eq!(svc.list().await.unwrap_err().kind, ErrorKind::Network);
    }
}
