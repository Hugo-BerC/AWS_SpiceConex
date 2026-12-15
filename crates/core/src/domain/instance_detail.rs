//! One EC2 instance in detail (read-only): the data of the six detail sections and the Compute
//! Optimizer recommendations. Plain data, every text is untrusted. The adapter fills
//! `InstanceFacts` from one `DescribeInstances` call and the service combines it with the other
//! read calls. The mapping rules (rule text, deprecation, encryption summary) are pure and tested.
use crate::error::AppError;
use time::OffsetDateTime;

/// The detail sections, loaded one at a time when the user opens them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Summary,
    Ami,
    Storage,
    Security,
    Network,
    Monitoring,
}
impl Section {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "summary" => Self::Summary,
            "ami" => Self::Ami,
            "storage" => Self::Storage,
            "security" => Self::Security,
            "network" => Self::Network,
            "monitoring" => Self::Monitoring,
            _ => return None,
        })
    }
}

/// An EBS mapping of the instance (`BlockDeviceMappings`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BlockMapping {
    pub device: String,
    pub volume_id: String,
    pub delete_on_termination: Option<bool>,
}
/// One network interface of the instance.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Eni {
    pub id: String,
    pub description: Option<String>,
    pub subnet_id: Option<String>,
    pub private_ips: Vec<String>,
    pub public_ip: Option<String>,
    pub security_groups: Vec<String>,
    pub device_index: u32,
    pub status: Option<String>,
}
/// Everything `DescribeInstances` says about one instance.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InstanceFacts {
    pub id: String,
    pub state: String,
    pub instance_type: String,
    pub platform_details: Option<String>,
    pub architecture: Option<String>,
    pub launch_time: Option<i64>,
    pub availability_zone: Option<String>,
    pub tenancy: Option<String>,
    pub image_id: Option<String>,
    pub key_name: Option<String>,
    pub ebs_optimized: bool,
    pub tags: Vec<(String, String)>,
    pub root_device_name: Option<String>,
    pub block_devices: Vec<BlockMapping>,
    pub instance_profile_arn: Option<String>,
    /// `(group id, group name)`.
    pub security_groups: Vec<(String, String)>,
    /// `required` or `optional`.
    pub imds_tokens: Option<String>,
    pub imds_hop_limit: Option<u32>,
    pub imds_endpoint: Option<String>,
    pub vpc_id: Option<String>,
    pub subnet_id: Option<String>,
    pub private_ip: Option<String>,
    pub private_dns: Option<String>,
    pub public_ip: Option<String>,
    pub public_dns: Option<String>,
    pub source_dest_check: Option<bool>,
    pub enis: Vec<Eni>,
    /// `disabled`, `enabled`, `pending` or `disabling`.
    pub monitoring: Option<String>,
}
impl InstanceFacts {
    pub fn name(&self) -> Option<&str> {
        self.tags
            .iter()
            .find(|(k, _)| k == "Name")
            .map(|(_, v)| v.as_str())
    }
}

/// An AMI from `DescribeImages`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AmiInfo {
    pub image_id: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub owner_id: Option<String>,
    pub owner_alias: Option<String>,
    pub created: Option<String>,
    pub platform_details: Option<String>,
    pub architecture: Option<String>,
    pub state: Option<String>,
    /// `DeprecationTime` as sent (RFC 3339).
    pub deprecation_time: Option<OffsetDateTime>,
    pub public: bool,
    /// `device (ephemeralN)` of the instance store volumes the image maps.
    pub instance_store: Vec<String>,
}
/// An EBS volume attached to the instance, with the fields the Storage section shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VolumeDetail {
    pub id: String,
    pub device: Option<String>,
    pub size_gib: u32,
    pub volume_type: String,
    pub iops: Option<u32>,
    pub throughput_mibps: Option<u32>,
    pub encrypted: bool,
    pub kms_key_id: Option<String>,
    pub delete_on_termination: Option<bool>,
    pub state: String,
}
/// One inbound or outbound rule, already as text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SgRule {
    pub protocol: String,
    pub ports: String,
    pub sources: Vec<String>,
    pub description: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SecurityGroup {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub inbound: Vec<SgRule>,
    pub outbound: Vec<SgRule>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubnetInfo {
    pub id: String,
    pub cidr: Option<String>,
    pub availability_zone: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusChecks {
    pub instance_status: String,
    pub system_status: String,
    /// `code: description` of scheduled events.
    pub events: Vec<String>,
}

/// Protocol text of a rule: `-1` is all traffic.
pub fn protocol_text(p: &str) -> String {
    match p {
        "-1" => "All".to_owned(),
        "tcp" | "udp" => p.to_uppercase(),
        "icmp" => "ICMP".to_owned(),
        "icmpv6" | "58" => "ICMPv6".to_owned(),
        other => other.to_uppercase(),
    }
}
/// Port range text of a rule. For ICMP the numbers are type and code.
pub fn ports_text(protocol: &str, from: Option<i32>, to: Option<i32>) -> String {
    if protocol == "-1" {
        return "All".to_owned();
    }
    let icmp = matches!(protocol, "icmp" | "icmpv6" | "1" | "58");
    match (from, to) {
        (Some(-1), _) | (None, None) if icmp => "All types".to_owned(),
        (Some(f), Some(t)) if icmp => format!("Type {f}, code {t}"),
        (Some(0), Some(65535)) => "All".to_owned(),
        (Some(f), Some(t)) if f == t => f.to_string(),
        (Some(f), Some(t)) => format!("{f}-{t}"),
        (Some(f), None) => f.to_string(),
        _ => "All".to_owned(),
    }
}
/// Whether the rule is open to the whole internet, for the highlight in the UI.
pub fn is_open_to_world(sources: &[String]) -> bool {
    sources.iter().any(|s| s == "0.0.0.0/0" || s == "::/0")
}

/// `encrypted of total` for the EBS encryption summary.
pub fn encryption_summary(volumes: &[VolumeDetail]) -> String {
    let total = volumes.len();
    let n = volumes.iter().filter(|v| v.encrypted).count();
    if total == 0 {
        "No EBS volumes".to_owned()
    } else if n == total {
        format!("All {total} EBS volumes are encrypted")
    } else if n == 0 {
        format!("None of the {total} EBS volumes is encrypted")
    } else {
        format!("{n} of {total} EBS volumes are encrypted")
    }
}
/// The role name of an instance profile ARN would need an IAM call, so only the profile name is
/// derived (the text after the last `/`).
pub fn profile_name(arn: &str) -> Option<&str> {
    arn.rsplit('/').next().filter(|n| !n.is_empty())
}
/// An AMI is deprecated when its deprecation time is in the past.
pub fn is_deprecated(ami: &AmiInfo, now: OffsetDateTime) -> bool {
    ami.deprecation_time.is_some_and(|t| t <= now)
}
/// Merge volume attachments with the delete-on-termination flag of the instance mapping.
pub fn merge_volumes(
    mut volumes: Vec<VolumeDetail>,
    mappings: &[BlockMapping],
) -> Vec<VolumeDetail> {
    for v in &mut volumes {
        v.delete_on_termination = mappings
            .iter()
            .find(|m| m.volume_id == v.id)
            .and_then(|m| m.delete_on_termination);
    }
    volumes
}
/// An instance ID of the form `i-` plus hex, as the detail commands accept it.
pub fn validate_detail_id(id: &str) -> Result<(), AppError> {
    crate::domain::disk::validate_instance_id(id)
}

/// Compute Optimizer: one recommended option.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RecOption {
    pub rank: u32,
    pub instance_type: String,
    /// 0 (very low) to 5 (very high) as Compute Optimizer scores it.
    pub performance_risk: Option<f64>,
    /// `CPU MAXIMUM 35.1%` lines.
    pub projected: Vec<String>,
    pub savings_percent: Option<f64>,
    pub savings_monthly: Option<f64>,
    pub savings_currency: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InstanceRecommendation {
    /// `Overprovisioned`, `Underprovisioned`, `Optimized`, `Unavailable`...
    pub finding: String,
    pub reasons: Vec<String>,
    pub current_type: String,
    /// Utilisation of the current instance, `CPU MAXIMUM 12.0%` lines.
    pub utilization: Vec<String>,
    pub lookback_days: Option<f64>,
    pub last_refresh: Option<String>,
    pub options: Vec<RecOption>,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VolumeRecommendation {
    pub volume_id: String,
    /// `Optimized` or `NotOptimized`.
    pub finding: String,
    pub current: String,
    pub options: Vec<String>,
    pub last_refresh: Option<String>,
}
/// At most this many options are shown.
pub const MAX_OPTIONS: usize = 3;
/// `arn:<partition>:ec2:<region>:<account>:instance/<id>`.
pub fn instance_arn(region: &str, account_id: &str, instance_id: &str) -> String {
    format!(
        "arn:{}:ec2:{region}:{account_id}:instance/{instance_id}",
        partition(region)
    )
}
pub fn volume_arn(region: &str, account_id: &str, volume_id: &str) -> String {
    format!(
        "arn:{}:ec2:{region}:{account_id}:volume/{volume_id}",
        partition(region)
    )
}
fn partition(region: &str) -> &'static str {
    if region.starts_with("cn-") {
        "aws-cn"
    } else if region.starts_with("us-gov-") {
        "aws-us-gov"
    } else {
        "aws"
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn vol(id: &str, enc: bool) -> VolumeDetail {
        VolumeDetail {
            id: id.into(),
            encrypted: enc,
            ..VolumeDetail::default()
        }
    }
    #[test]
    fn rule_text() {
        assert_eq!(protocol_text("-1"), "All");
        assert_eq!(protocol_text("tcp"), "TCP");
        assert_eq!(ports_text("-1", None, None), "All");
        assert_eq!(ports_text("tcp", Some(22), Some(22)), "22");
        assert_eq!(ports_text("tcp", Some(8000), Some(8100)), "8000-8100");
        assert_eq!(ports_text("tcp", Some(0), Some(65535)), "All");
        assert_eq!(ports_text("icmp", Some(-1), Some(-1)), "All types");
        assert_eq!(ports_text("icmp", Some(8), Some(0)), "Type 8, code 0");
    }
    #[test]
    fn open_to_world() {
        assert!(is_open_to_world(&["10.0.0.0/8".into(), "0.0.0.0/0".into()]));
        assert!(is_open_to_world(&["::/0".into()]));
        assert!(!is_open_to_world(&["10.0.0.0/8".into()]));
    }
    #[test]
    fn encryption_texts() {
        assert_eq!(encryption_summary(&[]), "No EBS volumes");
        assert_eq!(
            encryption_summary(&[vol("a", true), vol("b", true)]),
            "All 2 EBS volumes are encrypted"
        );
        assert_eq!(
            encryption_summary(&[vol("a", true), vol("b", false), vol("c", false)]),
            "1 of 3 EBS volumes are encrypted"
        );
        assert_eq!(
            encryption_summary(&[vol("a", false)]),
            "None of the 1 EBS volumes is encrypted"
        );
    }
    #[test]
    fn profile_name_is_the_last_segment() {
        assert_eq!(
            profile_name("arn:aws:iam::123456789012:instance-profile/path/web"),
            Some("web")
        );
        assert_eq!(profile_name("arn:aws:iam::1:instance-profile/"), None);
    }
    #[test]
    fn deprecation_is_relative_to_now() {
        let now = OffsetDateTime::UNIX_EPOCH + time::Duration::days(100);
        let mut a = AmiInfo::default();
        assert!(!is_deprecated(&a, now));
        a.deprecation_time = Some(now - time::Duration::days(1));
        assert!(is_deprecated(&a, now));
        a.deprecation_time = Some(now + time::Duration::days(1));
        assert!(!is_deprecated(&a, now));
    }
    #[test]
    fn merges_delete_on_termination() {
        let m = vec![BlockMapping {
            device: "/dev/xvda".into(),
            volume_id: "vol-1".into(),
            delete_on_termination: Some(true),
        }];
        let out = merge_volumes(vec![vol("vol-1", true), vol("vol-2", true)], &m);
        assert_eq!(out[0].delete_on_termination, Some(true));
        assert_eq!(out[1].delete_on_termination, None);
    }
    #[test]
    fn arns_follow_the_partition() {
        assert_eq!(
            instance_arn("eu-west-1", "123456789012", "i-1"),
            "arn:aws:ec2:eu-west-1:123456789012:instance/i-1"
        );
        assert!(volume_arn("cn-north-1", "1", "vol-1").starts_with("arn:aws-cn:"));
        assert!(instance_arn("us-gov-west-1", "1", "i-1").starts_with("arn:aws-us-gov:"));
    }
    #[test]
    fn sections_parse() {
        assert_eq!(Section::parse("ami"), Some(Section::Ami));
        assert_eq!(Section::parse("bogus"), None);
    }
}
