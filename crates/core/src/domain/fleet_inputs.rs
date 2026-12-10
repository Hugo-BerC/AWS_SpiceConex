//! Raw inputs returned by the AWS ports, before the fleet join.
use super::readiness::PingStatus;
use std::collections::BTreeMap;

/// One managed node as returned by `DescribeInstanceInformation`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SsmInstance {
    pub id: String,
    pub ping: PingStatus,
    pub agent_version: Option<String>,
    pub platform: Option<String>,
    pub computer_name: Option<String>,
    pub ip_address: Option<String>,
    /// `LastPingDateTime` as Unix seconds (UTC). `None` when absent or out of range.
    pub last_ping: Option<i64>,
    /// `PlatformType` (Linux, Windows, MacOS).
    pub platform_type: Option<String>,
}

/// One EC2 instance as returned by `DescribeInstances`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Ec2Instance {
    pub id: String,
    pub state: String,
    pub private_ip: Option<String>,
    pub tags: BTreeMap<String, String>,
    /// Instance profile name only (the ARN is reduced to the text after the last `/`).
    pub instance_profile: Option<String>,
    /// `StateTransitionReason`.
    pub state_reason: Option<String>,
    /// `LaunchTime` as Unix seconds (UTC).
    pub launch_time: Option<i64>,
}

impl Ec2Instance {
    pub fn name(&self) -> Option<&str> {
        self.tags.get("Name").map(String::as_str)
    }

    pub fn is_running(&self) -> bool {
        self.state == "running"
    }
}
