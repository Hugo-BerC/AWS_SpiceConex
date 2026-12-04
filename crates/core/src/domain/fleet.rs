//! Fleet join, search and filter. Pure functions over in-memory rows.
use super::fleet_inputs::{Ec2Instance, SsmInstance};
use super::node::{Ec2Details, Node, NodeKind};
use super::readiness::{NotReadyCause, Readiness};
use std::collections::HashMap;

/// Causes shown for a running EC2 instance that SSM does not list.
pub const UNMANAGED_CHECKLIST: [&str; 3] = [
    "SSM Agent is not installed or not running",
    "The instance profile does not grant Systems Manager access",
    "No outbound HTTPS path to the ssm, ssmmessages and ec2messages endpoints",
];

/// Join SSM managed nodes with EC2 details. Running EC2 instances absent from SSM become
/// "Not managed" rows. `mi-` nodes have no EC2 record and keep managed-node fields only.
pub fn join(ssm: &[SsmInstance], ec2: &[Ec2Instance]) -> Vec<Node> {
    let by_id: HashMap<&str, &Ec2Instance> = ec2.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut rows: Vec<Node> = ssm
        .iter()
        .map(|s| {
            let kind = Node::kind_of(&s.id);
            let detail = if kind == NodeKind::Ec2 {
                by_id.get(s.id.as_str()).copied()
            } else {
                None
            };
            Node {
                id: s.id.clone(),
                kind,
                name: detail
                    .and_then(|e| e.name().map(str::to_owned))
                    .or_else(|| s.computer_name.clone()),
                managed: true,
                readiness: Readiness::from_ping(s.ping),
                agent_version: s.agent_version.clone(),
                platform: s.platform.clone(),
                ip_address: detail
                    .and_then(|e| e.private_ip.clone())
                    .or_else(|| s.ip_address.clone()),
                ec2: detail.map(details),
                cause_checklist: Vec::new(),
            }
        })
        .collect();
    let managed: std::collections::HashSet<&str> = ssm.iter().map(|s| s.id.as_str()).collect();
    rows.extend(
        ec2.iter()
            .filter(|e| e.is_running() && !managed.contains(e.id.as_str()))
            .map(|e| Node {
                id: e.id.clone(),
                kind: NodeKind::Ec2,
                name: e.name().map(str::to_owned),
                managed: false,
                readiness: Readiness::NotReady(NotReadyCause::NotManaged),
                agent_version: None,
                platform: None,
                ip_address: e.private_ip.clone(),
                ec2: Some(details(e)),
                cause_checklist: UNMANAGED_CHECKLIST
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
            }),
    );
    rows
}

/// Rows for running EC2 instances when SSM data is unavailable (AccessDenied). Readiness is
/// `Unknown`: the app does not know whether the node is managed, so actions stay enabled.
pub fn unknown_rows(ec2: &[Ec2Instance]) -> Vec<Node> {
    ec2.iter()
        .filter(|e| e.is_running())
        .map(|e| Node {
            id: e.id.clone(),
            kind: NodeKind::Ec2,
            name: e.name().map(str::to_owned),
            managed: false,
            readiness: Readiness::Unknown,
            agent_version: None,
            platform: None,
            ip_address: e.private_ip.clone(),
            ec2: Some(details(e)),
            cause_checklist: Vec::new(),
        })
        .collect()
}

fn details(e: &Ec2Instance) -> Ec2Details {
    Ec2Details {
        state: e.state.clone(),
        tags: e.tags.clone(),
    }
}

/// Rows whose name, ID, IP or any tag value contains `query` (case-insensitive).
/// An empty query returns every row.
pub fn search<'a>(nodes: &'a [Node], query: &str) -> Vec<&'a Node> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return nodes.iter().collect();
    }
    nodes.iter().filter(|n| matches_query(n, &q)).collect()
}

fn matches_query(n: &Node, q: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(q);
    has(&n.id)
        || n.name.as_deref().is_some_and(has)
        || n.ip_address.as_deref().is_some_and(has)
        || n.ec2
            .as_ref()
            .is_some_and(|d| d.tags.values().any(|v| has(v)))
}

/// Rows with tag `key`, and with value `value` when given.
pub fn filter_by_tag<'a>(nodes: &'a [Node], key: &str, value: Option<&str>) -> Vec<&'a Node> {
    nodes
        .iter()
        .filter(|n| {
            n.ec2
                .as_ref()
                .and_then(|d| d.tags.get(key))
                .is_some_and(|v| value.is_none_or(|want| v == want))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::readiness::PingStatus;
    use std::collections::BTreeMap;
    use std::time::Instant;

    fn ssm(id: &str, ping: PingStatus) -> SsmInstance {
        SsmInstance {
            id: id.to_owned(),
            ping,
            agent_version: Some("3.3.0".to_owned()),
            platform: Some("Linux".to_owned()),
            computer_name: Some(format!("host-{id}")),
            ip_address: Some("192.0.2.10".to_owned()),
        }
    }

    fn ec2(id: &str, state: &str, name: &str) -> Ec2Instance {
        let mut tags = BTreeMap::new();
        tags.insert("Name".to_owned(), name.to_owned());
        tags.insert("Env".to_owned(), "dev".to_owned());
        Ec2Instance {
            id: id.to_owned(),
            state: state.to_owned(),
            private_ip: Some("10.0.0.5".to_owned()),
            tags,
        }
    }

    #[test]
    fn hybrid_node_row() {
        let rows = join(&[ssm("mi-0123456789abcdef0", PingStatus::Online)], &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, NodeKind::Hybrid);
        assert!(rows[0].ec2.is_none());
        assert!(rows[0].managed);
        assert_eq!(rows[0].readiness, Readiness::Ready);
    }

    #[test]
    fn unmanaged_instance_listed() {
        let rows = join(
            &[],
            &[
                ec2("i-0aaaaaaaaaaaaaaaa", "running", "web"),
                ec2("i-0bbbbbbbbbbbbbbbb", "stopped", "off"),
            ],
        );
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].managed);
        assert_eq!(
            rows[0].readiness,
            Readiness::NotReady(NotReadyCause::NotManaged)
        );
        assert_eq!(rows[0].cause_checklist.len(), 3);
    }

    #[test]
    fn managed_ec2_joined_with_details() {
        let rows = join(
            &[ssm("i-0aaaaaaaaaaaaaaaa", PingStatus::ConnectionLost)],
            &[ec2("i-0aaaaaaaaaaaaaaaa", "running", "web")],
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name.as_deref(), Some("web"));
        assert_eq!(
            rows[0].readiness,
            Readiness::NotReady(NotReadyCause::ConnectionLost)
        );
        assert!(rows[0].ec2.is_some());
    }

    #[test]
    fn search_and_filter() {
        let rows = join(
            &[ssm("i-0aaaaaaaaaaaaaaaa", PingStatus::Online)],
            &[ec2("i-0aaaaaaaaaaaaaaaa", "running", "Web-One")],
        );
        assert_eq!(search(&rows, "web-one").len(), 1);
        assert_eq!(search(&rows, "0AAAA").len(), 1);
        assert_eq!(search(&rows, "10.0.0.5").len(), 1);
        assert_eq!(search(&rows, "dev").len(), 1);
        assert_eq!(search(&rows, "zzz").len(), 0);
        assert_eq!(search(&rows, "").len(), 1);
        assert_eq!(filter_by_tag(&rows, "Env", Some("dev")).len(), 1);
        assert_eq!(filter_by_tag(&rows, "Env", Some("prod")).len(), 0);
        assert_eq!(filter_by_tag(&rows, "Env", None).len(), 1);
    }

    #[test]
    fn search_1000_rows_under_100ms() {
        let (s, e): (Vec<_>, Vec<_>) = (0..1000)
            .map(|i| {
                let id = format!("i-{i:017x}");
                (
                    ssm(&id, PingStatus::Online),
                    ec2(&id, "running", &format!("node-{i}")),
                )
            })
            .unzip();
        let rows = join(&s, &e);
        assert_eq!(rows.len(), 1000);
        let start = Instant::now();
        let hits = search(&rows, "node-99");
        assert!(start.elapsed().as_millis() < 100);
        assert_eq!(hits.len(), 11);
    }
}
