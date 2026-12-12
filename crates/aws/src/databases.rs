//! Database calls (M10, B81): `DescribeDBInstances` and `DescribeDBClusters`, both paged with the
//! read client (up to 3 attempts). Read-only: nothing here writes to AWS.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_rds::types as rds;
use core::domain::database::{ClusterMember, DbCluster, DbInstance};
use core::error::AppError;
use core::ports::Scope;

/// IAM actions of the database module, for documentation only.
pub const DATABASE_ACTIONS: &[&str] = &["rds:DescribeDBInstances", "rds:DescribeDBClusters"];

const MAX_ITEMS: usize = 2000;

fn num(n: Option<i32>) -> Option<u32> {
    n.and_then(|v| u32::try_from(v).ok())
}

fn tags(list: &[rds::Tag]) -> Vec<String> {
    list.iter()
        .filter_map(|t| {
            t.key()
                .map(|k| format!("{k}={}", t.value().unwrap_or_default()))
        })
        .collect()
}

fn sgs(list: &[rds::VpcSecurityGroupMembership]) -> Vec<String> {
    list.iter()
        .filter_map(|g| g.vpc_security_group_id().map(str::to_owned))
        .collect()
}

fn text(s: Option<&str>) -> String {
    s.unwrap_or_default().to_owned()
}

fn map_instance(i: &rds::DbInstance) -> Option<DbInstance> {
    let identifier = i.db_instance_identifier()?.to_owned();
    let subnet = i.db_subnet_group();
    Some(DbInstance {
        identifier,
        engine: text(i.engine()),
        engine_version: text(i.engine_version()),
        status: text(i.db_instance_status()),
        class: text(i.db_instance_class()),
        multi_az: i.multi_az().unwrap_or(false),
        storage_type: i.storage_type().map(str::to_owned),
        allocated_gib: num(i.allocated_storage()),
        iops: num(i.iops()),
        throughput_mibps: num(i.storage_throughput()),
        endpoint: i.endpoint().and_then(|e| e.address()).map(str::to_owned),
        port: i
            .endpoint()
            .and_then(|e| e.port())
            .and_then(|p| u16::try_from(p).ok()),
        availability_zone: i.availability_zone().map(str::to_owned),
        vpc_id: subnet.and_then(|s| s.vpc_id()).map(str::to_owned),
        subnet_group: subnet
            .and_then(|s| s.db_subnet_group_name())
            .map(str::to_owned),
        security_groups: sgs(i.vpc_security_groups()),
        parameter_group: i
            .db_parameter_groups()
            .first()
            .and_then(|g| g.db_parameter_group_name())
            .map(str::to_owned),
        backup_retention_days: num(i.backup_retention_period()),
        maintenance_window: i.preferred_maintenance_window().map(str::to_owned),
        deletion_protection: i.deletion_protection().unwrap_or(false),
        encrypted: i.storage_encrypted().unwrap_or(false),
        publicly_accessible: i.publicly_accessible().unwrap_or(false),
        cluster_id: i.db_cluster_identifier().map(str::to_owned),
        tags: tags(i.tag_list()),
    })
}

fn map_cluster(c: &rds::DbCluster) -> Option<DbCluster> {
    let identifier = c.db_cluster_identifier()?.to_owned();
    Some(DbCluster {
        identifier,
        engine: text(c.engine()),
        engine_version: text(c.engine_version()),
        engine_mode: c.engine_mode().map(str::to_owned),
        status: text(c.status()),
        endpoint: c.endpoint().map(str::to_owned),
        reader_endpoint: c.reader_endpoint().map(str::to_owned),
        port: c.port().and_then(|p| u16::try_from(p).ok()),
        multi_az: c.multi_az().unwrap_or(false),
        storage_type: c.storage_type().map(str::to_owned),
        allocated_gib: num(c.allocated_storage()),
        iops: num(c.iops()),
        vpc_id: None,
        subnet_group: c.db_subnet_group().map(str::to_owned),
        security_groups: sgs(c.vpc_security_groups()),
        parameter_group: c.db_cluster_parameter_group().map(str::to_owned),
        backup_retention_days: num(c.backup_retention_period()),
        maintenance_window: c.preferred_maintenance_window().map(str::to_owned),
        deletion_protection: c.deletion_protection().unwrap_or(false),
        encrypted: c.storage_encrypted().unwrap_or(false),
        members: c
            .db_cluster_members()
            .iter()
            .filter_map(|m| {
                Some(ClusterMember {
                    identifier: m.db_instance_identifier()?.to_owned(),
                    is_writer: m.is_cluster_writer().unwrap_or(false),
                })
            })
            .collect(),
        tags: tags(c.tag_list()),
    })
}

impl SdkAws {
    pub(crate) async fn do_describe_db_instances(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<DbInstance>, AppError> {
        let client = aws_sdk_rds::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut marker: Option<String> = None;
        loop {
            let page = client
                .describe_db_instances()
                .set_marker(marker.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("rds:DescribeDBInstances", &e))?;
            out.extend(page.db_instances().iter().filter_map(map_instance));
            marker = page.marker().map(str::to_owned);
            if marker.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_db_clusters(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<DbCluster>, AppError> {
        let client = aws_sdk_rds::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut marker: Option<String> = None;
        loop {
            let page = client
                .describe_db_clusters()
                .set_marker(marker.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("rds:DescribeDBClusters", &e))?;
            out.extend(page.db_clusters().iter().filter_map(map_cluster));
            marker = page.marker().map(str::to_owned);
            if marker.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn maps_an_instance_and_skips_one_without_identifier() {
        let full = rds::DbInstance::builder()
            .db_instance_identifier("pg-1")
            .engine("postgres")
            .multi_az(true)
            .allocated_storage(100)
            .endpoint(
                rds::Endpoint::builder()
                    .address("pg-1.example.test")
                    .port(5432)
                    .build(),
            )
            .tag_list(rds::Tag::builder().key("env").value("dev").build())
            .build();
        let m = map_instance(&full).unwrap();
        assert_eq!(m.identifier, "pg-1");
        assert!(m.multi_az);
        assert_eq!(m.allocated_gib, Some(100));
        assert_eq!(m.endpoint.as_deref(), Some("pg-1.example.test"));
        assert_eq!(m.port, Some(5432));
        assert_eq!(m.tags, vec!["env=dev".to_owned()]);
        assert!(map_instance(&rds::DbInstance::builder().build()).is_none());
    }

    #[test]
    fn maps_cluster_members_with_roles() {
        let c = rds::DbCluster::builder()
            .db_cluster_identifier("c1")
            .port(5432)
            .db_cluster_members(
                rds::DbClusterMember::builder()
                    .db_instance_identifier("c1-a")
                    .is_cluster_writer(true)
                    .build(),
            )
            .db_cluster_members(
                rds::DbClusterMember::builder()
                    .db_instance_identifier("c1-b")
                    .is_cluster_writer(false)
                    .build(),
            )
            .build();
        let m = map_cluster(&c).unwrap();
        assert_eq!(m.port, Some(5432));
        assert_eq!(m.members.len(), 2);
        assert!(m.members[0].is_writer);
        assert!(!m.members[1].is_writer);
    }
}
