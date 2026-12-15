//! Display structs of the CloudFront and ACM lists. Every text came from AWS and goes through
//! `redact_name` here (service messages through `redact`).
use serde::Serialize;
use spice_core::domain::edge::{Distribution, DomainValidation, Origin};
use spice_core::redact::{redact, redact_name};
use spice_core::services::edge::{CertListing, CertRow, DistributionListing};
use ts_rs::TS;

fn r(s: &str) -> String {
    redact_name(s)
}
fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact_name)
}
fn rv(v: &[String]) -> Vec<String> {
    v.iter().map(|s| redact_name(s)).collect()
}
fn iso(t: time::OffsetDateTime) -> Option<String> {
    t.format(&time::format_description::well_known::Rfc3339)
        .ok()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct OriginDto {
    pub domain: String,
    pub kind: String,
}
impl From<&Origin> for OriginDto {
    fn from(o: &Origin) -> Self {
        Self {
            domain: r(&o.domain),
            kind: r(&o.kind),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DistributionDto {
    pub id: String,
    pub arn: String,
    pub domain_name: String,
    pub aliases: Vec<String>,
    pub status: String,
    pub enabled: bool,
    pub origins: Vec<OriginDto>,
    pub viewer_protocol_policy: Option<String>,
    pub price_class: Option<String>,
    pub web_acl_id: Option<String>,
    pub certificate: String,
    pub http_version: Option<String>,
    pub last_modified: Option<String>,
    pub comment: Option<String>,
}
impl From<&Distribution> for DistributionDto {
    fn from(d: &Distribution) -> Self {
        Self {
            id: r(&d.id),
            arn: r(&d.arn),
            domain_name: r(&d.domain_name),
            aliases: rv(&d.aliases),
            status: r(&d.status),
            enabled: d.enabled,
            origins: d.origins.iter().map(OriginDto::from).collect(),
            viewer_protocol_policy: ro(&d.viewer_protocol_policy),
            price_class: ro(&d.price_class),
            web_acl_id: ro(&d.web_acl_id),
            certificate: r(&d.certificate),
            http_version: ro(&d.http_version),
            last_modified: ro(&d.last_modified),
            comment: ro(&d.comment),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DistributionListDto {
    pub items: Vec<DistributionDto>,
    pub denied: Option<String>,
}
impl From<&DistributionListing> for DistributionListDto {
    fn from(l: &DistributionListing) -> Self {
        Self {
            items: l.items.iter().map(DistributionDto::from).collect(),
            denied: l.denied.as_deref().map(redact),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ValidationDto {
    pub domain: String,
    pub method: Option<String>,
    pub status: Option<String>,
}
impl From<&DomainValidation> for ValidationDto {
    fn from(v: &DomainValidation) -> Self {
        Self {
            domain: r(&v.domain),
            method: ro(&v.method),
            status: ro(&v.status),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CertificateDto {
    pub arn: String,
    pub region: String,
    pub domain: String,
    pub sans: Vec<String>,
    pub status: String,
    pub cert_type: String,
    pub key_algorithm: Option<String>,
    pub in_use_by: Vec<String>,
    pub in_use: bool,
    pub issued_at: Option<String>,
    pub not_after: Option<String>,
    /// Whole days to the expiry, negative once expired. Computed by the backend.
    pub days_left: Option<i32>,
    pub renewal_eligibility: Option<String>,
    pub renewal_status: Option<String>,
    pub failure_reason: Option<String>,
    pub validations: Vec<ValidationDto>,
    /// Pending or failed status, expiry within 30 days, or a failed renewal.
    pub problem: bool,
    pub validation_problem: bool,
}
impl From<&CertRow> for CertificateDto {
    fn from(row: &CertRow) -> Self {
        let c = &row.cert;
        Self {
            arn: r(&c.arn),
            region: r(&c.region),
            domain: r(&c.domain),
            sans: rv(&c.sans),
            status: r(&c.status),
            cert_type: r(&c.cert_type),
            key_algorithm: ro(&c.key_algorithm),
            in_use_by: rv(&c.in_use_by),
            in_use: c.in_use,
            issued_at: c.issued_at.and_then(iso),
            not_after: c.not_after.and_then(iso),
            days_left: row.days_left.and_then(|d| i32::try_from(d).ok()),
            renewal_eligibility: ro(&c.renewal_eligibility),
            renewal_status: ro(&c.renewal_status),
            failure_reason: ro(&c.failure_reason),
            validations: c.validations.iter().map(ValidationDto::from).collect(),
            problem: row.problem,
            validation_problem: row.validation_problem,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct CertificateListDto {
    pub items: Vec<CertificateDto>,
    pub notes: Vec<String>,
}
impl From<&CertListing> for CertificateListDto {
    fn from(l: &CertListing) -> Self {
        Self {
            items: l.items.iter().map(CertificateDto::from).collect(),
            notes: l.notes.iter().map(|n| redact(n)).collect(),
        }
    }
}
