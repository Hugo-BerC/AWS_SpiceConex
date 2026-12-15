//! CloudFront distributions (global service, signed in the partition's global region) and ACM
//! certificates (regional). All paged, all with the read client. Read-only.
use crate::dns::global_region;
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_acm as acm;
use aws_sdk_cloudfront as cf;
use aws_types::region::Region;
use core::domain::edge::{Certificate, Distribution, DomainValidation, Origin};
use core::error::AppError;
use core::ports::Scope;
use time::OffsetDateTime;

/// IAM actions of the CloudFront and ACM reads, for documentation only.
pub const EDGE_ACTIONS: &[&str] = &[
    "cloudfront:ListDistributions",
    "acm:ListCertificates",
    "acm:DescribeCertificate",
];
const MAX_ITEMS: usize = 2000;
const DEFAULT_CERT: &str = "CloudFront default certificate";

fn iso(d: &aws_smithy_types::DateTime) -> Option<String> {
    d.fmt(aws_smithy_types::date_time::Format::DateTime).ok()
}
fn time_of(d: &aws_smithy_types::DateTime) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp(d.secs()).ok()
}
fn distribution_from(d: &cf::types::DistributionSummary) -> Distribution {
    let cert = d.viewer_certificate();
    let certificate = cert
        .and_then(|c| c.acm_certificate_arn().or(c.iam_certificate_id()))
        .map(str::to_owned)
        .unwrap_or_else(|| DEFAULT_CERT.to_owned());
    Distribution {
        id: d.id().to_owned(),
        arn: d.arn().to_owned(),
        domain_name: d.domain_name().to_owned(),
        aliases: d.aliases().map(|a| a.items().to_vec()).unwrap_or_default(),
        status: d.status().to_owned(),
        enabled: d.enabled(),
        origins: d
            .origins()
            .map(|o| {
                o.items()
                    .iter()
                    .map(|x| Origin {
                        domain: x.domain_name().to_owned(),
                        kind: if x.s3_origin_config().is_some() {
                            "S3"
                        } else if x.vpc_origin_config().is_some() {
                            "VPC"
                        } else if x.custom_origin_config().is_some() {
                            "Custom"
                        } else {
                            "Other"
                        }
                        .to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        viewer_protocol_policy: d
            .default_cache_behavior()
            .map(|b| b.viewer_protocol_policy().as_str().to_owned()),
        price_class: Some(d.price_class().as_str().to_owned()),
        web_acl_id: Some(d.web_acl_id().to_owned()).filter(|s| !s.is_empty()),
        certificate,
        http_version: Some(d.http_version().as_str().to_owned()),
        last_modified: iso(d.last_modified_time()),
        comment: Some(d.comment().to_owned()).filter(|s| !s.is_empty()),
    }
}
fn cert_type(t: Option<&acm::types::CertificateType>) -> String {
    match t.map(|t| t.as_str()) {
        Some("AMAZON_ISSUED") => "Amazon issued".to_owned(),
        Some("IMPORTED") => "Imported".to_owned(),
        Some("PRIVATE") => "Private".to_owned(),
        Some(o) => o.to_owned(),
        None => "Unknown".to_owned(),
    }
}
fn summary_from(c: &acm::types::CertificateSummary, region: &str) -> Option<Certificate> {
    Some(Certificate {
        arn: c.certificate_arn()?.to_owned(),
        region: region.to_owned(),
        domain: c.domain_name().unwrap_or_default().to_owned(),
        sans: c.subject_alternative_name_summaries().to_vec(),
        status: c
            .status()
            .map_or_else(String::new, |s| s.as_str().to_owned()),
        cert_type: cert_type(c.r#type()),
        key_algorithm: c.key_algorithm().map(|k| k.as_str().to_owned()),
        in_use: c.in_use().unwrap_or(false),
        issued_at: c.issued_at().and_then(time_of),
        not_after: c.not_after().and_then(time_of),
        renewal_eligibility: c.renewal_eligibility().map(|r| r.as_str().to_owned()),
        ..Certificate::default()
    })
}
fn detail_from(c: &acm::types::CertificateDetail, region: &str) -> Option<Certificate> {
    Some(Certificate {
        arn: c.certificate_arn()?.to_owned(),
        region: region.to_owned(),
        domain: c.domain_name().unwrap_or_default().to_owned(),
        sans: c.subject_alternative_names().to_vec(),
        status: c
            .status()
            .map_or_else(String::new, |s| s.as_str().to_owned()),
        cert_type: cert_type(c.r#type()),
        key_algorithm: c.key_algorithm().map(|k| k.as_str().to_owned()),
        in_use_by: c.in_use_by().to_vec(),
        in_use: !c.in_use_by().is_empty(),
        issued_at: c.issued_at().and_then(time_of),
        not_after: c.not_after().and_then(time_of),
        renewal_eligibility: c.renewal_eligibility().map(|r| r.as_str().to_owned()),
        renewal_status: c
            .renewal_summary()
            .map(|r| r.renewal_status().as_str().to_owned()),
        failure_reason: c.failure_reason().map(|r| r.as_str().to_owned()),
        validations: c
            .domain_validation_options()
            .iter()
            .map(|v| DomainValidation {
                domain: v.domain_name().to_owned(),
                method: v.validation_method().map(|m| m.as_str().to_owned()),
                status: v.validation_status().map(|s| s.as_str().to_owned()),
            })
            .collect(),
    })
}

impl SdkAws {
    fn region_config(&self, scope: &Scope<'_>, region: &str) -> aws_types::SdkConfig {
        self.sdk_config(scope)
            .into_builder()
            .region(Region::new(region.to_owned()))
            .build()
    }

    pub(crate) async fn do_list_cloudfront_distributions(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<Distribution>, AppError> {
        let region = global_region(scope.region.as_str());
        let client = cf::Client::new(&self.region_config(scope, region));
        let mut out = Vec::new();
        let mut marker: Option<String> = None;
        loop {
            let page = client
                .list_distributions()
                .set_marker(marker.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("cloudfront:ListDistributions", &e))?;
            let Some(list) = page.distribution_list() else {
                return Ok(out);
            };
            out.extend(list.items().iter().map(distribution_from));
            marker = list.next_marker().map(str::to_owned);
            if !list.is_truncated() || marker.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_list_acm_certificates(
        &self,
        scope: &Scope<'_>,
        region: &str,
    ) -> Result<Vec<Certificate>, AppError> {
        let client = acm::Client::new(&self.region_config(scope, region));
        // The list returns only issued certificates with RSA keys unless asked for the rest.
        let statuses: Vec<acm::types::CertificateStatus> = acm::types::CertificateStatus::values()
            .iter()
            .map(|s| acm::types::CertificateStatus::from(*s))
            .collect();
        let key_types: Vec<acm::types::KeyAlgorithm> = acm::types::KeyAlgorithm::values()
            .iter()
            .map(|k| acm::types::KeyAlgorithm::from(*k))
            .collect();
        let filters = acm::types::Filters::builder()
            .set_key_types(Some(key_types))
            .build();
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_certificates()
                .set_certificate_statuses(Some(statuses.clone()))
                .includes(filters.clone())
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("acm:ListCertificates", &e))?;
            out.extend(
                page.certificate_summary_list()
                    .iter()
                    .filter_map(|c| summary_from(c, region)),
            );
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_acm_certificate(
        &self,
        scope: &Scope<'_>,
        region: &str,
        arn: &str,
    ) -> Result<Certificate, AppError> {
        core::domain::edge::validate_certificate_arn(arn)?;
        let client = acm::Client::new(&self.region_config(scope, region));
        let out = client
            .describe_certificate()
            .certificate_arn(arn)
            .send()
            .await
            .map_err(|e| map_sdk_error("acm:DescribeCertificate", &e))?;
        out.certificate()
            .and_then(|c| detail_from(c, region))
            .ok_or_else(|| AppError::internal("ACM returned no certificate"))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    #[test]
    fn maps_a_certificate_type() {
        assert_eq!(
            cert_type(Some(&acm::types::CertificateType::AmazonIssued)),
            "Amazon issued"
        );
        assert_eq!(
            cert_type(Some(&acm::types::CertificateType::Imported)),
            "Imported"
        );
        assert_eq!(cert_type(None), "Unknown");
    }
    #[test]
    fn maps_a_summary_with_expiry() {
        let c = acm::types::CertificateSummary::builder()
            .certificate_arn("arn:aws:acm:eu-west-1:123456789012:certificate/abc")
            .domain_name("a.example.test")
            .status(acm::types::CertificateStatus::Issued)
            .r#type(acm::types::CertificateType::AmazonIssued)
            .not_after(aws_smithy_types::DateTime::from_secs(2_000_000_000))
            .build();
        let m = summary_from(&c, "eu-west-1").unwrap();
        assert_eq!(m.status, "ISSUED");
        assert_eq!(m.not_after.unwrap().unix_timestamp(), 2_000_000_000);
        assert!(summary_from(&acm::types::CertificateSummary::builder().build(), "x").is_none());
    }
    #[test]
    fn maps_a_distribution_with_the_default_certificate() {
        let d = cf::types::DistributionSummary::builder()
            .id("E1")
            .arn("arn:aws:cloudfront::123456789012:distribution/E1")
            .status("Deployed")
            .last_modified_time(aws_smithy_types::DateTime::from_secs(1_700_000_000))
            .domain_name("d1.cloudfront.net")
            .aliases(cf::types::Aliases::builder().quantity(0).build().unwrap())
            .origins(
                cf::types::Origins::builder()
                    .quantity(1)
                    .items(
                        cf::types::Origin::builder()
                            .id("o")
                            .domain_name("b.s3.amazonaws.com")
                            .s3_origin_config(
                                cf::types::S3OriginConfig::builder()
                                    .origin_access_identity("")
                                    .build(),
                            )
                            .build()
                            .unwrap(),
                    )
                    .build()
                    .unwrap(),
            )
            .default_cache_behavior(
                cf::types::DefaultCacheBehavior::builder()
                    .target_origin_id("o")
                    .viewer_protocol_policy(cf::types::ViewerProtocolPolicy::RedirectToHttps)
                    .build()
                    .unwrap(),
            )
            .cache_behaviors(
                cf::types::CacheBehaviors::builder()
                    .quantity(0)
                    .build()
                    .unwrap(),
            )
            .custom_error_responses(
                cf::types::CustomErrorResponses::builder()
                    .quantity(0)
                    .build()
                    .unwrap(),
            )
            .comment("")
            .price_class(cf::types::PriceClass::PriceClass100)
            .enabled(true)
            .viewer_certificate(
                cf::types::ViewerCertificate::builder()
                    .cloud_front_default_certificate(true)
                    .build(),
            )
            .restrictions(
                cf::types::Restrictions::builder()
                    .geo_restriction(
                        cf::types::GeoRestriction::builder()
                            .restriction_type(cf::types::GeoRestrictionType::None)
                            .quantity(0)
                            .build()
                            .unwrap(),
                    )
                    .build(),
            )
            .web_acl_id("")
            .http_version(cf::types::HttpVersion::Http2)
            .is_ipv6_enabled(true)
            .staging(false)
            .build()
            .unwrap();
        let m = distribution_from(&d);
        assert_eq!(m.certificate, DEFAULT_CERT);
        assert_eq!(m.origins[0].kind, "S3");
        assert_eq!(
            m.viewer_protocol_policy.as_deref(),
            Some("redirect-to-https")
        );
        assert!(m.web_acl_id.is_none());
        assert!(m.enabled);
    }
}
