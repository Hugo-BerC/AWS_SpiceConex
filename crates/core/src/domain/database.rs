//! RDS instances and Aurora clusters as read from AWS (M10, B81, ADR-0016). Plain data plus the
//! grouping rule: an instance that belongs to a listed cluster is shown under it, not twice.
use serde::Serialize;

/// One DB instance. Every text came from AWS and is untrusted.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct DbInstance {
    pub identifier: String,
    pub engine: String,
    pub engine_version: String,
    pub status: String,
    pub class: String,
    pub multi_az: bool,
    pub storage_type: Option<String>,
    pub allocated_gib: Option<u32>,
    pub iops: Option<u32>,
    pub throughput_mibps: Option<u32>,
    pub endpoint: Option<String>,
    pub port: Option<u16>,
    pub availability_zone: Option<String>,
    pub vpc_id: Option<String>,
    pub subnet_group: Option<String>,
    pub security_groups: Vec<String>,
    pub parameter_group: Option<String>,
    pub backup_retention_days: Option<u32>,
    pub maintenance_window: Option<String>,
    pub deletion_protection: bool,
    pub encrypted: bool,
    pub publicly_accessible: bool,
    /// Set for Aurora and Multi-AZ DB cluster members.
    pub cluster_id: Option<String>,
    /// `key=value` pairs.
    pub tags: Vec<String>,
}

/// A cluster member as AWS lists it on the cluster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClusterMember {
    pub identifier: String,
    pub is_writer: bool,
}

/// One Aurora (or Multi-AZ DB) cluster.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct DbCluster {
    pub identifier: String,
    pub engine: String,
    pub engine_version: String,
    pub engine_mode: Option<String>,
    pub status: String,
    pub endpoint: Option<String>,
    pub reader_endpoint: Option<String>,
    pub port: Option<u16>,
    pub multi_az: bool,
    pub storage_type: Option<String>,
    pub allocated_gib: Option<u32>,
    pub iops: Option<u32>,
    pub vpc_id: Option<String>,
    pub subnet_group: Option<String>,
    pub security_groups: Vec<String>,
    pub parameter_group: Option<String>,
    pub backup_retention_days: Option<u32>,
    pub maintenance_window: Option<String>,
    pub deletion_protection: bool,
    pub encrypted: bool,
    pub members: Vec<ClusterMember>,
    pub tags: Vec<String>,
}

/// A cluster with the instances AWS returned for its members.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClusterGroup {
    pub cluster: DbCluster,
    /// Member instances with their role. A member the instance list did not return is absent.
    pub members: Vec<(DbInstance, bool)>,
}

/// The grouped result: clusters with their members, then instances that are in no listed cluster.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct DatabaseGroups {
    pub clusters: Vec<ClusterGroup>,
    pub standalone: Vec<DbInstance>,
}

/// Put every instance whose `cluster_id` names a listed cluster under that cluster. The writer
/// flag comes from the cluster's own member list. Output is sorted by identifier.
pub fn group(mut instances: Vec<DbInstance>, clusters: Vec<DbCluster>) -> DatabaseGroups {
    instances.sort_by(|a, b| a.identifier.cmp(&b.identifier));
    let mut groups: Vec<ClusterGroup> = clusters
        .into_iter()
        .map(|cluster| ClusterGroup {
            cluster,
            members: Vec::new(),
        })
        .collect();
    groups.sort_by(|a, b| a.cluster.identifier.cmp(&b.cluster.identifier));
    let mut standalone = Vec::new();
    for inst in instances {
        let slot = inst
            .cluster_id
            .as_deref()
            .and_then(|cid| groups.iter_mut().find(|g| g.cluster.identifier == cid));
        match slot {
            Some(g) => {
                let writer = g
                    .cluster
                    .members
                    .iter()
                    .any(|m| m.is_writer && m.identifier == inst.identifier);
                g.members.push((inst, writer));
            }
            None => standalone.push(inst),
        }
    }
    DatabaseGroups {
        clusters: groups,
        standalone,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn inst(id: &str, cluster: Option<&str>) -> DbInstance {
        DbInstance {
            identifier: id.into(),
            cluster_id: cluster.map(str::to_owned),
            ..DbInstance::default()
        }
    }

    #[test]
    fn cluster_members_are_nested_and_not_listed_twice() {
        let cluster = DbCluster {
            identifier: "aurora-1".into(),
            members: vec![
                ClusterMember {
                    identifier: "aurora-1-a".into(),
                    is_writer: true,
                },
                ClusterMember {
                    identifier: "aurora-1-b".into(),
                    is_writer: false,
                },
            ],
            ..DbCluster::default()
        };
        let g = group(
            vec![
                inst("pg-1", None),
                inst("aurora-1-b", Some("aurora-1")),
                inst("aurora-1-a", Some("aurora-1")),
            ],
            vec![cluster],
        );
        assert_eq!(g.standalone.len(), 1);
        assert_eq!(g.standalone[0].identifier, "pg-1");
        let members = &g.clusters[0].members;
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].0.identifier, "aurora-1-a");
        assert!(members[0].1);
        assert!(!members[1].1);
    }

    #[test]
    fn instance_of_an_unlisted_cluster_stays_standalone() {
        let g = group(vec![inst("x-1", Some("gone"))], Vec::new());
        assert_eq!(g.standalone.len(), 1);
        assert!(g.clusters.is_empty());
    }
}

/// True for Aurora engines (`aurora`, `aurora-mysql`, `aurora-postgresql`). The Databases area
/// lists these under Aurora and every other engine (including Multi-AZ DB clusters) under RDS.
#[must_use]
pub fn is_aurora_engine(engine: &str) -> bool {
    let e = engine.trim().to_ascii_lowercase();
    e == "aurora" || e.starts_with("aurora-")
}

#[cfg(test)]
mod family_tests {
    use super::is_aurora_engine;

    #[test]
    fn engines_split_into_aurora_and_rds() {
        for a in ["aurora", "aurora-mysql", "Aurora-PostgreSQL"] {
            assert!(is_aurora_engine(a), "{a}");
        }
        for r in [
            "mysql",
            "postgres",
            "mariadb",
            "oracle-ee",
            "sqlserver-se",
            "",
            "auroraish",
        ] {
            assert!(!is_aurora_engine(r), "{r}");
        }
    }
}
