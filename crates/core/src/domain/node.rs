//! Fleet row model.
use super::readiness::Readiness;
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
