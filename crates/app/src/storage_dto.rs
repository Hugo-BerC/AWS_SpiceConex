//! Display structs of the Storage screen (M11, B80). Every text came from AWS and goes through
//! `redact` here.
use serde::Serialize;
use spice_core::domain::storage::{StorageChild, StorageFs};
use spice_core::redact::{redact, redact_name};
use spice_core::services::storage::{StorageDetail, StorageListing};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct StorageFsDto {
    /// `EFS` or `FSx`.
    pub service: String,
    pub id: String,
    pub name: Option<String>,
    /// `EFS`, `WINDOWS`, `LUSTRE`, `ONTAP` or `OPENZFS`.
    pub fs_type: String,
    pub lifecycle: String,
    pub performance_mode: Option<String>,
    pub throughput_mode: Option<String>,
    pub provisioned_mibps: Option<f64>,
    pub size_bytes: Option<f64>,
    pub storage_capacity_gib: Option<u32>,
    pub storage_type: Option<String>,
    pub throughput_capacity_mibps: Option<u32>,
    pub deployment_type: Option<String>,
    pub dns_name: Option<String>,
    pub vpc_id: Option<String>,
    pub subnet_ids: Vec<String>,
    pub encrypted: bool,
    pub created: Option<String>,
    pub tags: Vec<String>,
    pub props: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct StorageChildDto {
    /// `Mount target`, `Access point`, `Volume` or `SVM`.
    pub kind: String,
    pub id: String,
    pub name: Option<String>,
    pub status: Option<String>,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct StorageListDto {
    pub items: Vec<StorageFsDto>,
    pub efs_denied: Option<String>,
    pub fsx_denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct StorageDetailDto {
    pub children: Vec<StorageChildDto>,
    pub denied: Vec<String>,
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

impl From<&StorageFs> for StorageFsDto {
    fn from(f: &StorageFs) -> Self {
        Self {
            service: f.service.label().to_owned(),
            id: r(&f.id),
            name: ro(&f.name),
            fs_type: r(&f.fs_type),
            lifecycle: r(&f.lifecycle),
            performance_mode: ro(&f.performance_mode),
            throughput_mode: ro(&f.throughput_mode),
            provisioned_mibps: f.provisioned_mibps,
            // Byte sizes stay far below 2^53, so a JSON number is exact.
            #[allow(clippy::cast_precision_loss)]
            size_bytes: f.size_bytes.map(|b| b as f64),
            storage_capacity_gib: f.storage_capacity_gib,
            storage_type: ro(&f.storage_type),
            throughput_capacity_mibps: f.throughput_capacity_mibps,
            deployment_type: ro(&f.deployment_type),
            dns_name: ro(&f.dns_name),
            vpc_id: ro(&f.vpc_id),
            subnet_ids: rv(&f.subnet_ids),
            encrypted: f.encrypted,
            created: ro(&f.created),
            tags: rv(&f.tags),
            props: rv(&f.props),
        }
    }
}

impl From<&StorageChild> for StorageChildDto {
    fn from(c: &StorageChild) -> Self {
        Self {
            kind: r(&c.kind),
            id: r(&c.id),
            name: ro(&c.name),
            status: ro(&c.status),
            details: rv(&c.details),
        }
    }
}

impl From<&StorageListing> for StorageListDto {
    fn from(l: &StorageListing) -> Self {
        Self {
            items: l.items.iter().map(StorageFsDto::from).collect(),
            efs_denied: l.efs_denied.as_deref().map(redact),
            fsx_denied: l.fsx_denied.as_deref().map(redact),
        }
    }
}

impl From<&StorageDetail> for StorageDetailDto {
    fn from(d: &StorageDetail) -> Self {
        Self {
            children: d.children.iter().map(StorageChildDto::from).collect(),
            denied: rv(&d.denied),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use spice_core::domain::storage::StorageService;

    #[test]
    fn maps_a_file_system_and_redacts_text() {
        let fs = StorageFs {
            service: StorageService::Fsx,
            id: "fs-0abc".into(),
            fs_type: "ONTAP".into(),
            size_bytes: Some(1024),
            tags: vec!["k=AKIAABCDEFGHIJKLMNOP".into()],
            ..StorageFs::default()
        };
        let dto = StorageFsDto::from(&fs);
        assert_eq!(dto.service, "FSx");
        assert_eq!(dto.size_bytes, Some(1024.0));
        assert!(!dto.tags[0].contains("AKIAABCDEFGHIJKLMNOP"));
    }
}
