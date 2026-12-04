//! Raw inputs returned by the AWS ports, before the fleet join.
use super::readiness::PingStatus;
use std::collections::BTreeMap;

/// One managed node as returned by `DescribeInstanceInformation`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsmInstance {
    pub id: String,
    pub ping: PingStatus,
    pub agent_version: Option<String>,
    pub platform: Option<String>,
    pub computer_name: Option<String>,
    pub ip_address: Option<String>,
}

/// One EC2 instance as returned by `DescribeInstances`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ec2Instance {
    pub id: String,
    pub state: String,
    pub private_ip: Option<String>,
    pub tags: BTreeMap<String, String>,
}

impl Ec2Instance {
    pub fn name(&self) -> Option<&str> {
        self.tags.get("Name").map(String::as_str)
    }

    pub fn is_running(&self) -> bool {
        self.state == "running"
    }
}
