//! `DnsService`: Route 53 hosted zones and records (global) and Route 53 Profiles, Resolver rules
//! and Resolver endpoints (regional) of the selected context (M12, B82). Read-only (Inspect), no
//! audit record. A refused call becomes a message for that list while the rest keeps working.
use super::context::{ContextService, Session};
use crate::domain::dns::{DnsRecord, HostedZone, ResolverEndpoint, ResolverRule, Route53Profile};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZoneListing {
    pub items: Vec<HostedZone>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ZoneDetail {
    pub vpcs: Vec<String>,
    pub records: Vec<DnsRecord>,
    pub denied: Vec<String>,
}

/// The three regional lists, each with its own message when it could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RegionalListing {
    pub profiles: Vec<Route53Profile>,
    pub profiles_note: Option<String>,
    pub rules: Vec<ResolverRule>,
    pub rules_note: Option<String>,
    pub endpoints: Vec<ResolverEndpoint>,
    pub endpoints_note: Option<String>,
}

pub struct DnsService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
}

fn has_credential_error<T>(rs: &[&Result<T, AppError>]) -> bool {
    rs.iter()
        .filter_map(|r| r.as_ref().err())
        .any(|e| e.kind == ErrorKind::CredentialError)
}

/// AccessDenied becomes a message. With `lenient`, any other error does too (a regional service
/// that is missing in the region fails with a network or service error); otherwise it fails.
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
            Some(format!(
                "{action} failed: {}. The service may not be available in this region.",
                e.user_message
            )),
        )),
        Err(e) => Err(e),
    }
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> DnsService<A, C, S, K> {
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

    /// All hosted zones (public and private). The screen filters.
    pub async fn zones(&self) -> Result<ZoneListing, AppError> {
        let mut session = self.ctx.session().await?;
        let mut r = self.aws.list_hosted_zones(&session.scope()).await;
        Self::check(&session)?;
        if has_credential_error(&[&r]) {
            session = self.ctx.refresh().await?;
            r = self.aws.list_hosted_zones(&session.scope()).await;
            Self::check(&session)?;
        }
        let (items, denied) = split(r, "route53:ListHostedZones", false)?;
        Ok(ZoneListing { items, denied })
    }

    async fn fetch_zone(
        &self,
        s: &Session,
        zone_id: &str,
        private: bool,
    ) -> Result<
        (
            Result<Vec<String>, AppError>,
            Result<Vec<DnsRecord>, AppError>,
        ),
        AppError,
    > {
        let scope = s.scope();
        let vpcs = if private {
            self.aws.get_hosted_zone_vpcs(&scope, zone_id).await
        } else {
            Ok(Vec::new())
        };
        let records = self.aws.list_record_sets(&scope, zone_id).await;
        Self::check(s)?;
        Ok((vpcs, records))
    }

    /// Associated VPCs (private zones) and records of one zone.
    pub async fn zone_detail(&self, zone_id: &str, private: bool) -> Result<ZoneDetail, AppError> {
        let session = self.ctx.session().await?;
        let (mut vpcs, mut records) = self.fetch_zone(&session, zone_id, private).await?;
        if has_credential_error(&[&vpcs]) || has_credential_error(&[&records]) {
            let session = self.ctx.refresh().await?;
            (vpcs, records) = self.fetch_zone(&session, zone_id, private).await?;
        }
        let (vpcs, d1) = split(vpcs, "route53:GetHostedZone", false)?;
        let (records, d2) = split(records, "route53:ListResourceRecordSets", false)?;
        Ok(ZoneDetail {
            vpcs,
            records,
            denied: d1.into_iter().chain(d2).collect(),
        })
    }

    #[allow(clippy::type_complexity)]
    async fn fetch_regional(
        &self,
        s: &Session,
    ) -> Result<
        (
            Result<Vec<Route53Profile>, AppError>,
            Result<Vec<ResolverRule>, AppError>,
            Result<Vec<ResolverEndpoint>, AppError>,
        ),
        AppError,
    > {
        let scope = s.scope();
        let p = self.aws.list_route53_profiles(&scope).await;
        let r = self.aws.list_resolver_rules(&scope).await;
        let e = self.aws.list_resolver_endpoints(&scope).await;
        Self::check(s)?;
        Ok((p, r, e))
    }

    /// Profiles, Resolver rules and Resolver endpoints of the context region.
    pub async fn regional(&self) -> Result<RegionalListing, AppError> {
        let session = self.ctx.session().await?;
        let mut f = self.fetch_regional(&session).await?;
        if has_credential_error(&[&f.0])
            || has_credential_error(&[&f.1])
            || has_credential_error(&[&f.2])
        {
            let session = self.ctx.refresh().await?;
            f = self.fetch_regional(&session).await?;
        }
        let (profiles, profiles_note) = split(f.0, "route53profiles:ListProfiles", true)?;
        let (rules, rules_note) = split(f.1, "route53resolver:ListResolverRules", true)?;
        let (endpoints, endpoints_note) =
            split(f.2, "route53resolver:ListResolverEndpoints", true)?;
        Ok(RegionalListing {
            profiles,
            profiles_note,
            rules,
            rules_note,
            endpoints,
            endpoints_note,
        })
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

    type Svc = DnsService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;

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
        (DnsService::new(ctx, aws.clone()), aws)
    }

    fn zone(id: &str, private: bool) -> HostedZone {
        HostedZone {
            id: id.into(),
            name: "corp.example.test.".into(),
            private,
            ..HostedZone::default()
        }
    }

    #[tokio::test]
    async fn lists_zones_and_reports_a_denial_as_a_message() {
        let (svc, aws) = setup().await;
        aws.set_dns(vec![zone("Z1", true), zone("Z2", false)], Vec::new());
        let l = svc.zones().await.unwrap();
        assert_eq!(l.items.len(), 2);
        aws.set_dns_error(
            "route53:ListHostedZones",
            Some(AppError::access_denied("route53:ListHostedZones", "no")),
        );
        let l = svc.zones().await.unwrap();
        assert!(l.items.is_empty());
        assert!(l.denied.unwrap().contains("ListHostedZones"));
    }

    #[tokio::test]
    async fn private_zone_detail_has_vpcs_and_a_denied_record_list_is_local() {
        let (svc, aws) = setup().await;
        aws.set_dns(
            vec![zone("Z1", true)],
            vec![DnsRecord {
                name: "a.corp.example.test.".into(),
                rtype: "A".into(),
                ..DnsRecord::default()
            }],
        );
        let d = svc.zone_detail("Z1", true).await.unwrap();
        assert_eq!(d.vpcs.len(), 1);
        assert_eq!(d.records.len(), 1);
        // A public zone does not ask for VPCs.
        assert!(svc.zone_detail("Z1", false).await.unwrap().vpcs.is_empty());
        aws.set_dns_error(
            "route53:ListResourceRecordSets",
            Some(AppError::access_denied("x", "no")),
        );
        let d = svc.zone_detail("Z1", true).await.unwrap();
        assert!(d.records.is_empty());
        assert_eq!(d.vpcs.len(), 1);
        assert_eq!(d.denied.len(), 1);
    }

    #[tokio::test]
    async fn regional_parts_fail_independently() {
        let (svc, aws) = setup().await;
        aws.set_dns_regional(
            vec![Route53Profile {
                id: "rslvr-prp-1".into(),
                ..Route53Profile::default()
            }],
            vec![ResolverRule {
                id: "rslvr-rr-1".into(),
                ..ResolverRule::default()
            }],
            Vec::new(),
        );
        aws.set_dns_error(
            "route53profiles:ListProfiles",
            Some(AppError::network("no endpoint in this region")),
        );
        aws.set_dns_error(
            "route53resolver:ListResolverEndpoints",
            Some(AppError::access_denied("x", "no")),
        );
        let l = svc.regional().await.unwrap();
        assert!(l.profiles.is_empty());
        assert!(l.profiles_note.unwrap().contains("not be available"));
        assert_eq!(l.rules.len(), 1);
        assert!(l.endpoints_note.unwrap().contains("Access denied"));
    }
}
