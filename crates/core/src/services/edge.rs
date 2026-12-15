//! `EdgeService`: CloudFront distributions (global) and ACM certificates of the selected context
//! (read-only, Inspect class, no audit record). A refused call becomes a message for that list
//! while the rest keeps working. ACM is regional: the context region, optionally also
//! `us-east-1`, where the certificates of CloudFront live.
use super::context::{ContextService, Session};
use crate::domain::edge::{
    days_left, has_failed_validation, is_problem, validate_certificate_arn, Certificate,
    Distribution, CLOUDFRONT_CERT_REGION,
};
use crate::domain::region::Region;
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DistributionListing {
    pub items: Vec<Distribution>,
    pub denied: Option<String>,
}
/// A certificate with the values computed against the clock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertRow {
    pub cert: Certificate,
    pub days_left: Option<i64>,
    pub problem: bool,
    pub validation_problem: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CertListing {
    pub items: Vec<CertRow>,
    /// One message per region whose list could not be read.
    pub notes: Vec<String>,
}

pub struct EdgeService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
    clock: Arc<K>,
}

fn denied_text(action: &str) -> String {
    format!("Access denied: this identity cannot call {action}")
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> EdgeService<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>, clock: Arc<K>) -> Self {
        Self { ctx, aws, clock }
    }
    fn check(s: &Session) -> Result<(), AppError> {
        if s.is_current() {
            Ok(())
        } else {
            Err(AppError::cancelled())
        }
    }
    fn row(&self, cert: Certificate) -> CertRow {
        let now = self.clock.now();
        CertRow {
            days_left: days_left(cert.not_after, now),
            problem: is_problem(&cert, now),
            validation_problem: has_failed_validation(&cert),
            cert,
        }
    }

    /// All CloudFront distributions of the account.
    pub async fn distributions(&self) -> Result<DistributionListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self
            .aws
            .list_cloudfront_distributions(&session.scope())
            .await;
        Self::check(&session)?;
        if r.as_ref()
            .is_err_and(|e| e.kind == ErrorKind::CredentialError)
        {
            session = self.ctx.refresh().await?;
            r = self
                .aws
                .list_cloudfront_distributions(&session.scope())
                .await;
            Self::check(&session)?;
        }
        match r {
            Ok(items) => Ok(DistributionListing {
                items,
                denied: None,
            }),
            Err(e) if e.kind == ErrorKind::AccessDenied => Ok(DistributionListing {
                items: Vec::new(),
                denied: Some(denied_text("cloudfront:ListDistributions")),
            }),
            Err(e) => Err(e),
        }
    }

    async fn fetch_certs(
        &self,
        s: &Session,
        regions: &[String],
    ) -> Result<Vec<(String, Result<Vec<Certificate>, AppError>)>, AppError> {
        let mut out = Vec::new();
        for r in regions {
            out.push((
                r.clone(),
                self.aws.list_acm_certificates(&s.scope(), r).await,
            ));
        }
        Self::check(s)?;
        Ok(out)
    }

    /// Certificates of the context region, and of `us-east-1` when `include_us_east_1` is set.
    pub async fn certificates(&self, include_us_east_1: bool) -> Result<CertListing, AppError> {
        let session = self.ctx.session().await?;
        let mut regions = vec![session.context.region.as_str().to_owned()];
        if include_us_east_1 && regions[0] != CLOUDFRONT_CERT_REGION {
            regions.push(CLOUDFRONT_CERT_REGION.to_owned());
        }
        let mut fetched = self.fetch_certs(&session, &regions).await?;
        if fetched.iter().any(|(_, r)| {
            r.as_ref()
                .is_err_and(|e| e.kind == ErrorKind::CredentialError)
        }) {
            let session = self.ctx.refresh().await?;
            fetched = self.fetch_certs(&session, &regions).await?;
        }
        let mut listing = CertListing::default();
        for (region, r) in fetched {
            match r {
                Ok(items) => listing.items.extend(items.into_iter().map(|c| self.row(c))),
                Err(e) if e.kind == ErrorKind::AccessDenied => {
                    listing
                        .notes
                        .push(format!("{region}: {}", denied_text("acm:ListCertificates")));
                }
                Err(e) => return Err(e),
            }
        }
        Ok(listing)
    }

    /// One certificate with its SANs, users and validation state. `region` must be the context
    /// region or `us-east-1`.
    pub async fn certificate(&self, region: &str, arn: &str) -> Result<CertRow, AppError> {
        validate_certificate_arn(arn)?;
        let region = Region::parse(region)?;
        let session = self.ctx.session().await?;
        if region.as_str() != session.context.region.as_str()
            && region.as_str() != CLOUDFRONT_CERT_REGION
        {
            return Err(AppError::validation(
                "Certificates are read in the context region or us-east-1 only",
            ));
        }
        let mut r = self
            .aws
            .describe_acm_certificate(&session.scope(), region.as_str(), arn)
            .await;
        Self::check(&session)?;
        if r.as_ref()
            .is_err_and(|e| e.kind == ErrorKind::CredentialError)
        {
            let session = self.ctx.refresh().await?;
            r = self
                .aws
                .describe_acm_certificate(&session.scope(), region.as_str(), arn)
                .await;
            Self::check(&session)?;
        }
        r.map(|c| self.row(c))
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
    type Svc = EdgeService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
    async fn setup() -> (Svc, Arc<FakeAws>) {
        let aws = Arc::new(FakeAws::new(Identity {
            account_id: "123456789012".into(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".into(),
        }));
        aws.use_demo_edge();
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
            clock.clone(),
            ContextPatterns::default(),
        ));
        ctx.select_context("dev", "eu-west-1").await.unwrap();
        (EdgeService::new(ctx, aws.clone(), clock), aws)
    }
    #[tokio::test]
    async fn lists_two_distributions_and_reports_a_denial() {
        let (svc, aws) = setup().await;
        let l = svc.distributions().await.unwrap();
        assert_eq!(l.items.len(), 2);
        assert!(l.items.iter().any(|d| !d.enabled));
        aws.set_edge_error(
            "list_cloudfront_distributions",
            Some(AppError::access_denied(
                "cloudfront:ListDistributions",
                "no",
            )),
        );
        let l = svc.distributions().await.unwrap();
        assert!(l.items.is_empty());
        assert!(l.denied.unwrap().contains("ListDistributions"));
    }
    #[tokio::test]
    async fn certificates_flag_expiry_and_pending_validation() {
        let (svc, _) = setup().await;
        let l = svc.certificates(false).await.unwrap();
        assert_eq!(l.items.len(), 3);
        let soon = l.items.iter().find(|r| r.days_left == Some(10)).unwrap();
        assert!(soon.problem);
        let pending = l
            .items
            .iter()
            .find(|r| r.cert.status == "PENDING_VALIDATION")
            .unwrap();
        assert!(pending.problem && pending.validation_problem);
        let ok = l
            .items
            .iter()
            .find(|r| r.cert.status == "ISSUED" && !r.problem);
        assert!(ok.is_some());
    }
    #[tokio::test]
    async fn the_toggle_adds_us_east_1_and_a_denied_region_is_a_note() {
        let (svc, aws) = setup().await;
        assert_eq!(aws.edge_calls("list_acm_certificates"), 0);
        let l = svc.certificates(true).await.unwrap();
        assert_eq!(aws.edge_calls("list_acm_certificates"), 2);
        assert!(l.items.iter().any(|r| r.cert.region == "us-east-1"));
        aws.set_edge_error(
            "list_acm_certificates",
            Some(AppError::access_denied("acm:ListCertificates", "no")),
        );
        let l = svc.certificates(true).await.unwrap();
        assert!(l.items.is_empty());
        assert_eq!(l.notes.len(), 2);
    }
    #[tokio::test]
    async fn detail_checks_arn_and_region() {
        let (svc, _) = setup().await;
        let l = svc.certificates(false).await.unwrap();
        let arn = l.items[0].cert.arn.clone();
        let c = svc.certificate("eu-west-1", &arn).await.unwrap();
        assert!(!c.cert.sans.is_empty());
        assert!(svc.certificate("ap-south-1", &arn).await.is_err());
        assert!(svc
            .certificate("eu-west-1", "arn:aws:s3:::x")
            .await
            .is_err());
    }
}
