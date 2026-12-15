//! CloudFront distributions and ACM certificates (read-only). Plain data, every text is untrusted.
//! The expiry and problem rules are pure and tested.
use crate::error::AppError;
use time::OffsetDateTime;

/// A certificate expiring within this many days is highlighted.
pub const EXPIRY_WARNING_DAYS: i64 = 30;
/// CloudFront certificates must be requested in this region.
pub const CLOUDFRONT_CERT_REGION: &str = "us-east-1";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Origin {
    pub domain: String,
    /// `S3`, `Custom`, `VPC` or `Other`.
    pub kind: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Distribution {
    pub id: String,
    pub arn: String,
    pub domain_name: String,
    pub aliases: Vec<String>,
    pub status: String,
    pub enabled: bool,
    pub origins: Vec<Origin>,
    pub viewer_protocol_policy: Option<String>,
    pub price_class: Option<String>,
    pub web_acl_id: Option<String>,
    /// An ACM certificate ARN, `CloudFront default certificate`, or an IAM certificate ID.
    pub certificate: String,
    pub http_version: Option<String>,
    pub last_modified: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DomainValidation {
    pub domain: String,
    /// `DNS` or `EMAIL`.
    pub method: Option<String>,
    pub status: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Certificate {
    pub arn: String,
    /// The region the certificate lives in.
    pub region: String,
    pub domain: String,
    pub sans: Vec<String>,
    /// `PENDING_VALIDATION`, `ISSUED`, `INACTIVE`, `EXPIRED`, `VALIDATION_TIMED_OUT`, `REVOKED`,
    /// `FAILED`.
    pub status: String,
    /// `Amazon issued`, `Imported` or `Private`.
    pub cert_type: String,
    pub key_algorithm: Option<String>,
    pub in_use_by: Vec<String>,
    pub in_use: bool,
    pub issued_at: Option<OffsetDateTime>,
    pub not_after: Option<OffsetDateTime>,
    pub renewal_eligibility: Option<String>,
    pub renewal_status: Option<String>,
    pub failure_reason: Option<String>,
    pub validations: Vec<DomainValidation>,
}

/// Whole days from `now` to the expiry. Negative once expired. `None` without an expiry date
/// (a certificate still pending validation).
pub fn days_left(not_after: Option<OffsetDateTime>, now: OffsetDateTime) -> Option<i64> {
    not_after.map(|t| (t - now).whole_days())
}
/// Statuses that need attention whatever the dates say.
pub fn status_is_problem(status: &str) -> bool {
    matches!(
        status,
        "FAILED" | "VALIDATION_TIMED_OUT" | "REVOKED" | "EXPIRED" | "PENDING_VALIDATION"
    )
}
/// A problem the list highlights: a bad or pending status, an issued certificate that expires
/// within 30 days, or a managed renewal that did not complete.
pub fn is_problem(c: &Certificate, now: OffsetDateTime) -> bool {
    if status_is_problem(&c.status) {
        return true;
    }
    if c.status == "ISSUED" && days_left(c.not_after, now).is_some_and(|d| d <= EXPIRY_WARNING_DAYS)
    {
        return true;
    }
    c.status == "ISSUED" && c.renewal_status.as_deref() == Some("FAILED")
}
/// Validation entries that are not `SUCCESS`.
pub fn has_failed_validation(c: &Certificate) -> bool {
    c.validations
        .iter()
        .any(|v| matches!(v.status.as_deref(), Some("FAILED" | "PENDING_VALIDATION")))
}
/// A certificate ARN as the detail command accepts it.
pub fn validate_certificate_arn(arn: &str) -> Result<(), AppError> {
    let ok = arn.len() <= 2048
        && arn.starts_with("arn:aws")
        && arn.contains(":acm:")
        && arn.contains(":certificate/")
        && !arn.chars().any(|c| c.is_control() || c.is_whitespace());
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid certificate ARN"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + time::Duration::days(1000)
    }
    fn cert(status: &str, left: Option<i64>) -> Certificate {
        Certificate {
            status: status.into(),
            not_after: left.map(|d| now() + time::Duration::days(d) + time::Duration::hours(2)),
            ..Certificate::default()
        }
    }
    #[test]
    fn days_left_counts_whole_days() {
        assert_eq!(days_left(None, now()), None);
        assert_eq!(
            days_left(
                Some(now() + time::Duration::days(10) + time::Duration::hours(3)),
                now()
            ),
            Some(10)
        );
        assert_eq!(
            days_left(Some(now() - time::Duration::days(3)), now()),
            Some(-3)
        );
    }
    #[test]
    fn expiring_within_thirty_days_is_a_problem() {
        assert!(is_problem(&cert("ISSUED", Some(10)), now()));
        assert!(is_problem(&cert("ISSUED", Some(30)), now()));
        assert!(!is_problem(&cert("ISSUED", Some(31)), now()));
        assert!(!is_problem(&cert("ISSUED", Some(300)), now()));
    }
    #[test]
    fn bad_statuses_are_problems() {
        for s in [
            "FAILED",
            "PENDING_VALIDATION",
            "VALIDATION_TIMED_OUT",
            "REVOKED",
            "EXPIRED",
        ] {
            assert!(is_problem(&cert(s, None), now()), "{s}");
        }
        assert!(!is_problem(&cert("INACTIVE", None), now()));
    }
    #[test]
    fn failed_renewal_is_a_problem() {
        let mut c = cert("ISSUED", Some(200));
        c.renewal_status = Some("FAILED".into());
        assert!(is_problem(&c, now()));
        c.renewal_status = Some("SUCCESS".into());
        assert!(!is_problem(&c, now()));
    }
    #[test]
    fn validation_state() {
        let mut c = cert("PENDING_VALIDATION", None);
        c.validations = vec![DomainValidation {
            domain: "a.example.test".into(),
            method: Some("DNS".into()),
            status: Some("PENDING_VALIDATION".into()),
        }];
        assert!(has_failed_validation(&c));
        c.validations[0].status = Some("SUCCESS".into());
        assert!(!has_failed_validation(&c));
    }
    #[test]
    fn arn_validation() {
        assert!(validate_certificate_arn(
            "arn:aws:acm:us-east-1:123456789012:certificate/abcd-1234"
        )
        .is_ok());
        assert!(validate_certificate_arn("arn:aws:s3:::bucket").is_err());
        assert!(validate_certificate_arn("arn:aws:acm:us-east-1:1:certificate/a b").is_err());
    }
}
