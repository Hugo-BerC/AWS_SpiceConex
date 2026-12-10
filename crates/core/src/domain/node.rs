//! Fleet row model.
use super::readiness::{PingStatus, Readiness};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum NodeKind {
    Ec2,
    Hybrid,
}

/// EC2-only fields. Absent for `mi-` nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ec2Details {
    pub state: String,
    pub tags: BTreeMap<String, String>,
}

/// A fleet row for the UI. Contains display data only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub name: Option<String>,
    pub managed: bool,
    pub readiness: Readiness,
    pub agent_version: Option<String>,
    pub platform: Option<String>,
    pub ip_address: Option<String>,
    pub ec2: Option<Ec2Details>,
    /// Possible causes for a node that is not managed. Empty otherwise.
    pub cause_checklist: Vec<String>,
    /// Raw facts for the diagnosis. Never sent to the UI (B3 design D5).
    #[serde(skip)]
    pub evidence: NodeEvidence,
}

/// IAM action names shown when a read was denied.
pub const SSM_READ_ACTION: &str = "ssm:DescribeInstanceInformation";
pub const EC2_READ_ACTION: &str = "ec2:DescribeInstances";

/// What the fleet load learned about one source for one node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadState {
    /// The source was read and has data for this node.
    #[default]
    Read,
    /// The source was read and does not list this node.
    NotListed,
    /// The read was refused. Carries the IAM action name.
    Denied(&'static str),
}

/// The facts of one row that the diagnosis rules use. Held in memory with the snapshot, never
/// serialised, never written to disk. Holds no credential or token type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeEvidence {
    pub id: String,
    pub kind: NodeKind,
    pub readiness: Readiness,
    pub managed: bool,
    pub ssm_read: ReadState,
    pub ec2_read: ReadState,
    pub ping: Option<PingStatus>,
    pub last_ping: Option<i64>,
    pub agent_version: Option<String>,
    pub platform_type: Option<String>,
    pub ec2_state: Option<String>,
    pub state_reason: Option<String>,
    pub instance_profile: Option<String>,
    pub launch_time: Option<i64>,
}

impl Default for NodeEvidence {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: NodeKind::Ec2,
            readiness: Readiness::Unknown,
            managed: false,
            ssm_read: ReadState::Read,
            ec2_read: ReadState::NotListed,
            ping: None,
            last_ping: None,
            agent_version: None,
            platform_type: None,
            ec2_state: None,
            state_reason: None,
            instance_profile: None,
            launch_time: None,
        }
    }
}

impl Node {
    pub fn kind_of(id: &str) -> NodeKind {
        if id.starts_with("mi-") {
            NodeKind::Hybrid
        } else {
            NodeKind::Ec2
        }
    }
}
