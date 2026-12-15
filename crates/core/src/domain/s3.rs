//! S3 buckets of the account (read-only, no object is listed). Plain data, every text is untrusted.
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bucket {
    pub name: String,
    /// From `ListBuckets` (`BucketRegion`) when AWS returns it.
    pub region: Option<String>,
    pub created: Option<String>,
}

/// Configuration of one bucket. `None` means AWS said it is not configured; a refused or failed
/// read is a note instead.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BucketDetail {
    pub name: String,
    pub region: String,
    /// `Enabled`, `Suspended` or `Never enabled`.
    pub versioning: Option<String>,
    pub mfa_delete: Option<String>,
    /// Default encryption, for example `aws:kms (key arn), bucket key on`.
    pub encryption: Option<String>,
    /// The four Block Public Access flags, `name: on|off`.
    pub public_access_block: Vec<String>,
    /// `true` when the bucket policy makes the bucket public (GetBucketPolicyStatus).
    pub policy_public: Option<bool>,
    pub object_lock: Option<String>,
    pub lifecycle_rules: Option<usize>,
    pub replication: Option<String>,
    pub logging: Option<String>,
    pub tags: Vec<String>,
    pub notes: Vec<String>,
}

impl BucketDetail {
    /// Fixed texts for buckets that need a look.
    pub fn problems(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.policy_public == Some(true) {
            out.push("The bucket policy makes the bucket public");
        }
        if self.public_access_block.is_empty()
            || self
                .public_access_block
                .iter()
                .any(|f| f.ends_with(": off"))
        {
            out.push("Block Public Access is not fully on");
        }
        if self.versioning.as_deref() != Some("Enabled") {
            out.push("Versioning is not enabled");
        }
        out
    }
}

/// A bucket name: 3 to 63 of lowercase letters, digits, `.` and `-`, starting and ending with a
/// letter or digit.
pub fn validate_bucket_name(name: &str) -> Result<(), AppError> {
    let b = name.as_bytes();
    let edge = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    let ok = (3..=63).contains(&b.len())
        && b.iter().all(|&c| edge(c) || c == b'.' || c == b'-')
        && b.first().copied().is_some_and(edge)
        && b.last().copied().is_some_and(edge);
    if ok {
        Ok(())
    } else {
        Err(AppError::validation("Invalid S3 bucket name"))
    }
}

/// `GetBucketLocation` answers an empty constraint for us-east-1 and `EU` for the old eu-west-1.
pub fn location_region(constraint: Option<&str>) -> String {
    match constraint {
        None | Some("") => "us-east-1".to_owned(),
        Some("EU") => "eu-west-1".to_owned(),
        Some(r) => r.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn bucket_names_and_locations() {
        assert!(validate_bucket_name("logs.example-1").is_ok());
        assert!(validate_bucket_name("Logs").is_err());
        assert!(validate_bucket_name("-x-").is_err());
        assert!(validate_bucket_name("ab").is_err());
        assert_eq!(location_region(None), "us-east-1");
        assert_eq!(location_region(Some("")), "us-east-1");
        assert_eq!(location_region(Some("EU")), "eu-west-1");
        assert_eq!(location_region(Some("ap-south-1")), "ap-south-1");
    }

    #[test]
    fn problems_cover_public_access_and_versioning() {
        let ok = BucketDetail {
            versioning: Some("Enabled".into()),
            policy_public: Some(false),
            public_access_block: vec!["BlockPublicAcls: on".into()],
            ..BucketDetail::default()
        };
        assert!(ok.problems().is_empty());
        let bad = BucketDetail {
            policy_public: Some(true),
            ..BucketDetail::default()
        };
        assert_eq!(bad.problems().len(), 3);
    }
}
