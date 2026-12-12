//! `StorageService`: EFS and FSx file systems of the selected context (M11, B80). Read-only
//! (Inspect): list calls and on-demand detail calls, no audit record. A denied call is reported
//! as a message for that list or detail part while the rest keeps working.
use super::context::{ContextService, Session};
use crate::domain::storage::{StorageChild, StorageFs, StorageService as Kind};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

/// Both lists plus the message of each list that was refused.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StorageListing {
    pub items: Vec<StorageFs>,
    pub efs_denied: Option<String>,
    pub fsx_denied: Option<String>,
}

/// Detail items of one file system plus one message per refused call.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StorageDetail {
    pub children: Vec<StorageChild>,
    pub denied: Vec<String>,
}

pub struct StorageService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
}

type Fetched<T> = (Result<T, AppError>, Result<T, AppError>);

fn has_credential_error<T>(f: &Fetched<T>) -> bool {
    [f.0.as_ref().err(), f.1.as_ref().err()]
        .into_iter()
        .flatten()
        .any(|e| e.kind == ErrorKind::CredentialError)
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> StorageService<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>) -> Self {
        Self { ctx, aws }
    }

    async fn fetch_lists(&self, s: &Session) -> Result<Fetched<Vec<StorageFs>>, AppError> {
        let scope = s.scope();
        let efs = self.aws.describe_efs_file_systems(&scope).await;
        let fsx = self.aws.describe_fsx_file_systems(&scope).await;
        if s.is_current() {
            Ok((efs, fsx))
        } else {
            Err(AppError::cancelled())
        }
    }

    /// List EFS and FSx. A credential error is retried once after a refresh. AccessDenied on one
    /// list becomes a message; any other error fails the call.
    pub async fn list(&self) -> Result<StorageListing, AppError> {
        let session = self.ctx.session().await?;
        let mut fetched = self.fetch_lists(&session).await?;
        if has_credential_error(&fetched) {
            let session = self.ctx.refresh().await?;
            fetched = self.fetch_lists(&session).await?;
        }
        let (efs, fsx) = fetched;
        let (mut items, efs_denied) = split(efs, "elasticfilesystem:DescribeFileSystems")?;
        let (fsx_items, fsx_denied) = split(fsx, "fsx:DescribeFileSystems")?;
        items.extend(fsx_items);
        Ok(StorageListing {
            items,
            efs_denied,
            fsx_denied,
        })
    }

    async fn fetch_detail(
        &self,
        s: &Session,
        service: Kind,
        fs_id: &str,
        fs_type: &str,
    ) -> Result<(Fetched<Vec<StorageChild>>, [&'static str; 2]), AppError> {
        let scope = s.scope();
        let out = match (service, fs_type) {
            (Kind::Efs, _) => (
                (
                    self.aws.describe_efs_mount_targets(&scope, fs_id).await,
                    self.aws.describe_efs_access_points(&scope, fs_id).await,
                ),
                [
                    "elasticfilesystem:DescribeMountTargets",
                    "elasticfilesystem:DescribeAccessPoints",
                ],
            ),
            (Kind::Fsx, "ONTAP") => (
                (
                    self.aws.describe_fsx_volumes(&scope, fs_id).await,
                    self.aws.describe_fsx_svms(&scope, fs_id).await,
                ),
                ["fsx:DescribeVolumes", "fsx:DescribeStorageVirtualMachines"],
            ),
            (Kind::Fsx, "OPENZFS") => (
                (
                    self.aws.describe_fsx_volumes(&scope, fs_id).await,
                    Ok(Vec::new()),
                ),
                ["fsx:DescribeVolumes", "fsx:DescribeVolumes"],
            ),
            // Windows and Lustre have no volumes or SVMs.
            (Kind::Fsx, _) => (
                (Ok(Vec::new()), Ok(Vec::new())),
                ["fsx:DescribeVolumes", "fsx:DescribeVolumes"],
            ),
        };
        if s.is_current() {
            Ok(out)
        } else {
            Err(AppError::cancelled())
        }
    }

    /// Mount targets and access points (EFS), volumes and SVMs (FSx ONTAP), volumes (OpenZFS).
    pub async fn detail(
        &self,
        service: Kind,
        fs_id: &str,
        fs_type: &str,
    ) -> Result<StorageDetail, AppError> {
        let session = self.ctx.session().await?;
        let (mut fetched, mut actions) =
            self.fetch_detail(&session, service, fs_id, fs_type).await?;
        if has_credential_error(&fetched) {
            let session = self.ctx.refresh().await?;
            (fetched, actions) = self.fetch_detail(&session, service, fs_id, fs_type).await?;
        }
        let (a, b) = fetched;
        let (mut children, d1) = split(a, actions[0])?;
        let (second, d2) = split(b, actions[1])?;
        children.extend(second);
        Ok(StorageDetail {
            children,
            denied: d1.into_iter().chain(d2).collect(),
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

    type Svc = StorageService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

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
        (StorageService::new(ctx, aws.clone()), aws)
    }

    fn fs(service: Kind, id: &str, t: &str) -> StorageFs {
        StorageFs {
            service,
            id: id.into(),
            fs_type: t.into(),
            ..StorageFs::default()
        }
    }

    fn child(kind: &str, id: &str) -> StorageChild {
        StorageChild {
            kind: kind.into(),
            id: id.into(),
            ..StorageChild::default()
        }
    }

    #[tokio::test]
    async fn lists_both_services() {
        let (svc, aws) = setup().await;
        aws.set_storage(
            vec![fs(Kind::Efs, "fs-0a1", "EFS")],
            vec![fs(Kind::Fsx, "fs-0b1", "LUSTRE")],
            Vec::new(),
        );
        let l = svc.list().await.unwrap();
        assert_eq!(l.items.len(), 2);
        assert!(l.efs_denied.is_none() && l.fsx_denied.is_none());
    }

    #[tokio::test]
    async fn denied_fsx_list_keeps_efs() {
        let (svc, aws) = setup().await;
        aws.set_storage(vec![fs(Kind::Efs, "fs-0a1", "EFS")], Vec::new(), Vec::new());
        aws.set_storage_error(
            "fsx:DescribeFileSystems",
            Some(AppError::access_denied("fsx:DescribeFileSystems", "no")),
        );
        let l = svc.list().await.unwrap();
        assert!(l.fsx_denied.unwrap().contains("fsx:DescribeFileSystems"));
        assert_eq!(l.items.len(), 1);
    }

    #[tokio::test]
    async fn other_errors_fail_the_list() {
        let (svc, aws) = setup().await;
        aws.set_storage_error(
            "elasticfilesystem:DescribeFileSystems",
            Some(AppError::network("down")),
        );
        assert_eq!(svc.list().await.unwrap_err().kind, ErrorKind::Network);
    }

    #[tokio::test]
    async fn efs_detail_has_mount_targets_and_access_points_and_a_denial_is_local() {
        let (svc, aws) = setup().await;
        aws.set_storage(
            Vec::new(),
            Vec::new(),
            vec![
                ("fs-0a1".into(), child("Mount target", "fsmt-1")),
                ("fs-0a1".into(), child("Access point", "fsap-1")),
            ],
        );
        let d = svc.detail(Kind::Efs, "fs-0a1", "EFS").await.unwrap();
        assert_eq!(d.children.len(), 2);
        aws.set_storage_error(
            "elasticfilesystem:DescribeAccessPoints",
            Some(AppError::access_denied("x", "no")),
        );
        let d = svc.detail(Kind::Efs, "fs-0a1", "EFS").await.unwrap();
        assert_eq!(d.children.len(), 1);
        assert_eq!(d.denied.len(), 1);
    }

    #[tokio::test]
    async fn fsx_detail_depends_on_the_type() {
        let (svc, aws) = setup().await;
        aws.set_storage(
            Vec::new(),
            Vec::new(),
            vec![
                ("fs-0b1".into(), child("Volume", "fsvol-1")),
                ("fs-0b1".into(), child("SVM", "svm-1")),
            ],
        );
        assert_eq!(
            svc.detail(Kind::Fsx, "fs-0b1", "ONTAP")
                .await
                .unwrap()
                .children
                .len(),
            2
        );
        assert_eq!(
            svc.detail(Kind::Fsx, "fs-0b1", "OPENZFS")
                .await
                .unwrap()
                .children
                .len(),
            1
        );
        assert!(svc
            .detail(Kind::Fsx, "fs-0b1", "LUSTRE")
            .await
            .unwrap()
            .children
            .is_empty());
    }
}
