//! `S3Service`: buckets of the account and the configuration of one bucket (read-only, Inspect
//! class, no audit record, no object listed). The detail reads with a client of the bucket's
//! region.
use super::context::ContextService;
use crate::domain::s3::{validate_bucket_name, Bucket, BucketDetail};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BucketListing {
    pub items: Vec<Bucket>,
    pub denied: Option<String>,
}

pub struct S3Service<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> S3Service<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>) -> Self {
        Self { ctx, aws }
    }

    pub async fn buckets(&self) -> Result<BucketListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self.aws.list_s3_buckets(&session.scope()).await;
        if r.as_ref()
            .is_err_and(|e| e.kind == ErrorKind::CredentialError)
        {
            session = self.ctx.refresh().await?;
            r = self.aws.list_s3_buckets(&session.scope()).await;
        }
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        match r {
            Ok(items) => Ok(BucketListing {
                items,
                denied: None,
            }),
            Err(e) if e.kind == ErrorKind::AccessDenied => Ok(BucketListing {
                items: Vec::new(),
                denied: Some(
                    "Access denied: this identity cannot call s3:ListAllMyBuckets".to_owned(),
                ),
            }),
            Err(e) => Err(e),
        }
    }

    /// The configuration of one bucket. `region` is the one the list returned, if any; otherwise
    /// `GetBucketLocation` finds it.
    pub async fn bucket(&self, name: &str, region: Option<&str>) -> Result<BucketDetail, AppError> {
        validate_bucket_name(name)?;
        let session = self.ctx.session().await?;
        let region = match region {
            Some(r) => crate::domain::region::Region::parse(r)?.as_str().to_owned(),
            None => self.aws.s3_bucket_region(&session.scope(), name).await?,
        };
        let d = self
            .aws
            .s3_bucket_detail(&session.scope(), &region, name)
            .await?;
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        Ok(d)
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
    type Svc = S3Service<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
    async fn setup() -> (Svc, Arc<FakeAws>) {
        let aws = Arc::new(FakeAws::new(Identity {
            account_id: "123456789012".into(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".into(),
        }));
        aws.use_demo_data_stores();
        let sink = Arc::new(MemoryAudit::new());
        let clock = Arc::new(FakeClock::new(time::OffsetDateTime::now_utc()));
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
        (S3Service::new(ctx, aws.clone()), aws)
    }

    #[tokio::test]
    async fn lists_buckets_and_reads_a_detail_in_the_bucket_region() {
        let (svc, aws) = setup().await;
        let l = svc.buckets().await.unwrap();
        assert_eq!(l.items.len(), 2);
        let d = svc.bucket("demo-logs-eu", None).await.unwrap();
        assert_eq!(d.region, "eu-west-1");
        let d = svc.bucket("demo-site-us", Some("us-east-1")).await.unwrap();
        assert_eq!(d.region, "us-east-1");
        assert!(d
            .problems()
            .contains(&"The bucket policy makes the bucket public"));
        assert!(svc.bucket("Bad_Name", None).await.is_err());
        assert!(svc.bucket("demo-logs-eu", Some("nowhere")).await.is_err());
        aws.set_data_store_error(
            "list_s3_buckets",
            Some(AppError::access_denied("s3:ListAllMyBuckets", "no")),
        );
        assert!(svc.buckets().await.unwrap().denied.is_some());
    }
}
