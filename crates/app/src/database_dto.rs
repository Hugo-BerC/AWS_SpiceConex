//! Display structs of the Databases screen (M10, B81). Every text came from AWS and goes through
//! `redact` here. Cluster members are nested in their cluster, so an instance appears once.
use serde::Serialize;
use spice_core::domain::database::{DbCluster, DbInstance};
use spice_core::redact::{redact, redact_name};
use spice_core::services::databases::DatabaseListing;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DbMemberDto {
    pub identifier: String,
    /// `Writer` or `Reader`.
    pub role: String,
    pub class: String,
    pub status: String,
    pub endpoint: Option<String>,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DatabaseDto {
    /// `Instance` or `Cluster`.
    pub kind: String,
    /// `Aurora` or `Rds`, from the engine (core mapping).
    pub family: String,
    pub identifier: String,
    pub engine: String,
    pub engine_version: String,
    pub engine_mode: Option<String>,
    pub status: String,
    pub class: Option<String>,
    pub multi_az: bool,
    pub storage_type: Option<String>,
    pub allocated_gib: Option<u32>,
    pub iops: Option<u32>,
    pub throughput_mibps: Option<u32>,
    pub endpoint: Option<String>,
    pub reader_endpoint: Option<String>,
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
    pub publicly_accessible: Option<bool>,
    pub tags: Vec<String>,
    pub members: Vec<DbMemberDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DatabasesDto {
    pub items: Vec<DatabaseDto>,
    pub instances_denied: Option<String>,
    pub clusters_denied: Option<String>,
}

fn family(engine: &str) -> String {
    if spice_core::domain::database::is_aurora_engine(engine) {
        "Aurora"
    } else {
        "Rds"
    }
    .to_owned()
}
fn r(s: &str) -> String {
    redact_name(s)
}
fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact_name)
}
fn rv(v: &[String]) -> Vec<String> {
    v.iter().map(|s| redact_name(s)).collect()
}

impl DatabaseDto {
    fn instance(i: &DbInstance) -> Self {
        Self {
            kind: "Instance".to_owned(),
            family: family(&i.engine),
            identifier: r(&i.identifier),
            engine: r(&i.engine),
            engine_version: r(&i.engine_version),
            engine_mode: None,
            status: r(&i.status),
            class: Some(r(&i.class)),
            multi_az: i.multi_az,
            storage_type: ro(&i.storage_type),
            allocated_gib: i.allocated_gib,
            iops: i.iops,
            throughput_mibps: i.throughput_mibps,
            endpoint: ro(&i.endpoint),
            reader_endpoint: None,
            port: i.port,
            availability_zone: ro(&i.availability_zone),
            vpc_id: ro(&i.vpc_id),
            subnet_group: ro(&i.subnet_group),
            security_groups: rv(&i.security_groups),
            parameter_group: ro(&i.parameter_group),
            backup_retention_days: i.backup_retention_days,
            maintenance_window: ro(&i.maintenance_window),
            deletion_protection: i.deletion_protection,
            encrypted: i.encrypted,
            publicly_accessible: Some(i.publicly_accessible),
            tags: rv(&i.tags),
            members: Vec::new(),
        }
    }

    fn cluster(c: &DbCluster, members: &[(DbInstance, bool)]) -> Self {
        // A member the instance list did not return still shows, with its role.
        let mut out: Vec<DbMemberDto> = members
            .iter()
            .map(|(i, writer)| DbMemberDto {
                identifier: r(&i.identifier),
                role: role(*writer),
                class: r(&i.class),
                status: r(&i.status),
                endpoint: ro(&i.endpoint),
                port: i.port,
            })
            .collect();
        for m in &c.members {
            if !members.iter().any(|(i, _)| i.identifier == m.identifier) {
                out.push(DbMemberDto {
                    identifier: r(&m.identifier),
                    role: role(m.is_writer),
                    class: String::new(),
                    status: String::new(),
                    endpoint: None,
                    port: None,
                });
            }
        }
        Self {
            kind: "Cluster".to_owned(),
            family: family(&c.engine),
            identifier: r(&c.identifier),
            engine: r(&c.engine),
            engine_version: r(&c.engine_version),
            engine_mode: ro(&c.engine_mode),
            status: r(&c.status),
            class: None,
            multi_az: c.multi_az,
            storage_type: ro(&c.storage_type),
            allocated_gib: c.allocated_gib,
            iops: c.iops,
            throughput_mibps: None,
            endpoint: ro(&c.endpoint),
            reader_endpoint: ro(&c.reader_endpoint),
            port: c.port,
            availability_zone: None,
            vpc_id: ro(&c.vpc_id),
            subnet_group: ro(&c.subnet_group),
            security_groups: rv(&c.security_groups),
            parameter_group: ro(&c.parameter_group),
            backup_retention_days: c.backup_retention_days,
            maintenance_window: ro(&c.maintenance_window),
            deletion_protection: c.deletion_protection,
            encrypted: c.encrypted,
            publicly_accessible: None,
            tags: rv(&c.tags),
            members: out,
        }
    }
}

fn role(writer: bool) -> String {
    if writer { "Writer" } else { "Reader" }.to_owned()
}

impl From<&DatabaseListing> for DatabasesDto {
    fn from(l: &DatabaseListing) -> Self {
        let mut items: Vec<DatabaseDto> = l
            .groups
            .clusters
            .iter()
            .map(|g| DatabaseDto::cluster(&g.cluster, &g.members))
            .collect();
        items.extend(l.groups.standalone.iter().map(DatabaseDto::instance));
        Self {
            items,
            instances_denied: l.instances_denied.as_deref().map(redact),
            clusters_denied: l.clusters_denied.as_deref().map(redact),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use spice_core::domain::database::{group, ClusterMember};

    #[test]
    fn cluster_shows_members_once_with_roles() {
        let cluster = DbCluster {
            identifier: "c".into(),
            members: vec![
                ClusterMember {
                    identifier: "c-a".into(),
                    is_writer: true,
                },
                ClusterMember {
                    identifier: "c-gone".into(),
                    is_writer: false,
                },
            ],
            ..DbCluster::default()
        };
        let member = DbInstance {
            identifier: "c-a".into(),
            cluster_id: Some("c".into()),
            ..DbInstance::default()
        };
        let l = DatabaseListing {
            groups: group(vec![member], vec![cluster]),
            ..DatabaseListing::default()
        };
        let dto = DatabasesDto::from(&l);
        assert_eq!(dto.items.len(), 1);
        let roles: Vec<_> = dto.items[0]
            .members
            .iter()
            .map(|m| m.role.as_str())
            .collect();
        assert_eq!(roles, ["Writer", "Reader"]);
    }
}
