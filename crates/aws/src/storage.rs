//! Storage calls (M11, B80): EFS and FSx file systems, mount targets, access points, volumes and
//! storage virtual machines. All paged, all with the read client (up to 3 attempts). Read-only.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_efs::types as efs;
use aws_sdk_fsx::types as fsx;
use aws_smithy_types::date_time::Format;
use aws_smithy_types::DateTime;
use core::domain::storage::{StorageChild, StorageFs, StorageService};
use core::error::AppError;
use core::ports::Scope;

/// IAM actions of the storage module, for documentation only.
pub const STORAGE_ACTIONS: &[&str] = &[
    "elasticfilesystem:DescribeFileSystems",
    "elasticfilesystem:DescribeMountTargets",
    "elasticfilesystem:DescribeAccessPoints",
    "fsx:DescribeFileSystems",
    "fsx:DescribeVolumes",
    "fsx:DescribeStorageVirtualMachines",
];

const MAX_ITEMS: usize = 2000;

fn time(t: Option<&DateTime>) -> Option<String> {
    t.and_then(|t| t.fmt(Format::DateTime).ok())
}

fn line(label: &str, v: Option<String>) -> Option<String> {
    v.map(|v| format!("{label}: {v}"))
}

fn lines(items: Vec<Option<String>>) -> Vec<String> {
    items.into_iter().flatten().collect()
}

fn dbg_text<T: AsRef<str>>(v: Option<&T>) -> Option<String> {
    v.map(|v| v.as_ref().to_owned())
}

fn num(n: Option<i32>) -> Option<u32> {
    n.and_then(|v| u32::try_from(v).ok())
}

fn efs_tags(list: &[efs::Tag]) -> Vec<String> {
    list.iter()
        .map(|t| format!("{}={}", t.key(), t.value()))
        .collect()
}

fn map_efs(f: &efs::FileSystemDescription) -> StorageFs {
    StorageFs {
        service: StorageService::Efs,
        id: f.file_system_id().to_owned(),
        name: f.name().map(str::to_owned),
        fs_type: "EFS".to_owned(),
        lifecycle: f.life_cycle_state().as_str().to_owned(),
        performance_mode: Some(f.performance_mode().as_str().to_owned()),
        throughput_mode: dbg_text(f.throughput_mode()),
        provisioned_mibps: f.provisioned_throughput_in_mibps(),
        size_bytes: f
            .size_in_bytes()
            .and_then(|s| u64::try_from(s.value()).ok()),
        dns_name: Some(format!("{}.efs.<region>.amazonaws.com", f.file_system_id())),
        encrypted: f.encrypted().unwrap_or(false),
        created: time(Some(f.creation_time())),
        tags: efs_tags(f.tags()),
        props: lines(vec![
            line(
                "Mount targets",
                Some(f.number_of_mount_targets().to_string()),
            ),
            line("KMS key", f.kms_key_id().map(str::to_owned)),
            line(
                "Availability zone",
                f.availability_zone_name().map(str::to_owned),
            ),
        ]),
        ..StorageFs::default()
    }
}

fn map_efs_mount_target(m: &efs::MountTargetDescription) -> StorageChild {
    StorageChild {
        kind: "Mount target".to_owned(),
        id: m.mount_target_id().to_owned(),
        name: None,
        status: Some(m.life_cycle_state().as_str().to_owned()),
        details: lines(vec![
            line("Subnet", Some(m.subnet_id().to_owned())),
            line(
                "Availability zone",
                m.availability_zone_name().map(str::to_owned),
            ),
            line("IP address", m.ip_address().map(str::to_owned)),
        ]),
    }
}

fn map_efs_access_point(a: &efs::AccessPointDescription) -> Option<StorageChild> {
    let id = a.access_point_id()?.to_owned();
    let posix = a.posix_user().map(|p| format!("{}:{}", p.uid(), p.gid()));
    Some(StorageChild {
        kind: "Access point".to_owned(),
        id,
        name: a.name().map(str::to_owned),
        status: a.life_cycle_state().map(|s| s.as_str().to_owned()),
        details: lines(vec![
            line(
                "Path",
                a.root_directory().and_then(|r| r.path()).map(str::to_owned),
            ),
            line("POSIX user", posix),
        ]),
    })
}

fn fsx_tags(list: &[fsx::Tag]) -> Vec<String> {
    list.iter()
        .map(|t| {
            format!(
                "{}={}",
                t.key().unwrap_or_default(),
                t.value().unwrap_or_default()
            )
        })
        .collect()
}

fn map_fsx(f: &fsx::FileSystem) -> Option<StorageFs> {
    let id = f.file_system_id()?.to_owned();
    let fs_type = f
        .file_system_type()
        .map_or_else(String::new, |t| t.as_str().to_owned());
    let mut out = StorageFs {
        service: StorageService::Fsx,
        id,
        name: f
            .tags()
            .iter()
            .find(|t| t.key() == Some("Name"))
            .and_then(|t| t.value().map(str::to_owned)),
        fs_type,
        lifecycle: f
            .lifecycle()
            .map_or_else(String::new, |l| l.as_str().to_owned()),
        storage_capacity_gib: num(f.storage_capacity()),
        storage_type: dbg_text(f.storage_type()),
        dns_name: f.dns_name().map(str::to_owned),
        vpc_id: f.vpc_id().map(str::to_owned),
        subnet_ids: f.subnet_ids().to_vec(),
        encrypted: f.kms_key_id().is_some(),
        created: time(f.creation_time()),
        tags: fsx_tags(f.tags()),
        ..StorageFs::default()
    };
    let mut props = vec![line("KMS key", f.kms_key_id().map(str::to_owned))];
    if let Some(w) = f.windows_configuration() {
        out.throughput_capacity_mibps = num(w.throughput_capacity());
        out.deployment_type = dbg_text(w.deployment_type());
        props.push(line(
            "Active Directory",
            w.active_directory_id().map(str::to_owned),
        ));
        props.push(line(
            "Preferred subnet",
            w.preferred_subnet_id().map(str::to_owned),
        ));
        props.push(line(
            "Preferred file server IP",
            w.preferred_file_server_ip().map(str::to_owned),
        ));
        props.push(line(
            "Remote administration endpoint",
            w.remote_administration_endpoint().map(str::to_owned),
        ));
        props.push(line(
            "Automatic backup retention (days)",
            w.automatic_backup_retention_days().map(|d| d.to_string()),
        ));
    }
    if let Some(l) = f.lustre_configuration() {
        out.deployment_type = dbg_text(l.deployment_type());
        props.push(line("Mount name", l.mount_name().map(str::to_owned)));
        props.push(line(
            "Per-unit storage throughput (MB/s/TiB)",
            l.per_unit_storage_throughput().map(|v| v.to_string()),
        ));
        props.push(line(
            "Data compression",
            dbg_text(l.data_compression_type()),
        ));
    }
    if let Some(o) = f.ontap_configuration() {
        out.throughput_capacity_mibps = num(o.throughput_capacity());
        out.deployment_type = dbg_text(o.deployment_type());
        props.push(line("HA pairs", o.ha_pairs().map(|v| v.to_string())));
        props.push(line(
            "Preferred subnet",
            o.preferred_subnet_id().map(str::to_owned),
        ));
        if let Some(e) = o.endpoints() {
            props.push(line(
                "Management endpoint",
                e.management().and_then(|m| m.dns_name()).map(str::to_owned),
            ));
            props.push(line(
                "Intercluster endpoint",
                e.intercluster()
                    .and_then(|m| m.dns_name())
                    .map(str::to_owned),
            ));
        }
    }
    if let Some(z) = f.open_zfs_configuration() {
        out.throughput_capacity_mibps = num(z.throughput_capacity());
        out.deployment_type = dbg_text(z.deployment_type());
        props.push(line("Root volume", z.root_volume_id().map(str::to_owned)));
        props.push(line(
            "Automatic backup retention (days)",
            z.automatic_backup_retention_days().map(|d| d.to_string()),
        ));
    }
    out.props = lines(props);
    Some(out)
}

fn map_fsx_volume(v: &fsx::Volume) -> Option<StorageChild> {
    let id = v.volume_id()?.to_owned();
    let mut details = vec![line("Type", dbg_text(v.volume_type()))];
    if let Some(o) = v.ontap_configuration() {
        details.push(line("Junction path", o.junction_path().map(str::to_owned)));
        details.push(line(
            "Size (MiB)",
            o.size_in_megabytes().map(|s| s.to_string()),
        ));
        details.push(line(
            "SVM",
            o.storage_virtual_machine_id().map(str::to_owned),
        ));
    }
    if let Some(z) = v.open_zfs_configuration() {
        details.push(line(
            "Parent volume",
            z.parent_volume_id().map(str::to_owned),
        ));
        details.push(line(
            "Quota (GiB)",
            z.storage_capacity_quota_gib().map(|s| s.to_string()),
        ));
    }
    Some(StorageChild {
        kind: "Volume".to_owned(),
        id,
        name: v.name().map(str::to_owned),
        status: dbg_text(v.lifecycle()),
        details: lines(details),
    })
}

fn map_fsx_svm(s: &fsx::StorageVirtualMachine) -> Option<StorageChild> {
    let id = s.storage_virtual_machine_id()?.to_owned();
    Some(StorageChild {
        kind: "SVM".to_owned(),
        id,
        name: s.name().map(str::to_owned),
        status: dbg_text(s.lifecycle()),
        details: lines(vec![
            line("Subtype", dbg_text(s.subtype())),
            line(
                "Management endpoint",
                s.endpoints()
                    .and_then(|e| e.management())
                    .and_then(|m| m.dns_name())
                    .map(str::to_owned),
            ),
        ]),
    })
}

impl SdkAws {
    pub(crate) async fn do_describe_efs_file_systems(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<StorageFs>, AppError> {
        let client = aws_sdk_efs::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut marker: Option<String> = None;
        loop {
            let page = client
                .describe_file_systems()
                .set_marker(marker.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("elasticfilesystem:DescribeFileSystems", &e))?;
            out.extend(page.file_systems().iter().map(map_efs));
            marker = page.next_marker().map(str::to_owned);
            if marker.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_efs_mount_targets(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        let client = aws_sdk_efs::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut marker: Option<String> = None;
        loop {
            let page = client
                .describe_mount_targets()
                .file_system_id(fs_id)
                .set_marker(marker.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("elasticfilesystem:DescribeMountTargets", &e))?;
            out.extend(page.mount_targets().iter().map(map_efs_mount_target));
            marker = page.next_marker().map(str::to_owned);
            if marker.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_efs_access_points(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        let client = aws_sdk_efs::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_access_points()
                .file_system_id(fs_id)
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("elasticfilesystem:DescribeAccessPoints", &e))?;
            out.extend(page.access_points().iter().filter_map(map_efs_access_point));
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_fsx_file_systems(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<StorageFs>, AppError> {
        let client = aws_sdk_fsx::Client::new(&self.sdk_config(scope));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_file_systems()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("fsx:DescribeFileSystems", &e))?;
            out.extend(page.file_systems().iter().filter_map(map_fsx));
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_fsx_volumes(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        let client = aws_sdk_fsx::Client::new(&self.sdk_config(scope));
        let filter = fsx::VolumeFilter::builder()
            .name(fsx::VolumeFilterName::FileSystemId)
            .values(fs_id)
            .build();
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_volumes()
                .filters(filter.clone())
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("fsx:DescribeVolumes", &e))?;
            out.extend(page.volumes().iter().filter_map(map_fsx_volume));
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_describe_fsx_svms(
        &self,
        scope: &Scope<'_>,
        fs_id: &str,
    ) -> Result<Vec<StorageChild>, AppError> {
        let client = aws_sdk_fsx::Client::new(&self.sdk_config(scope));
        let filter = fsx::StorageVirtualMachineFilter::builder()
            .name(fsx::StorageVirtualMachineFilterName::FileSystemId)
            .values(fs_id)
            .build();
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .describe_storage_virtual_machines()
                .filters(filter.clone())
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("fsx:DescribeStorageVirtualMachines", &e))?;
            out.extend(
                page.storage_virtual_machines()
                    .iter()
                    .filter_map(map_fsx_svm),
            );
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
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
    fn maps_an_fsx_ontap_file_system_and_skips_one_without_id() {
        let f = fsx::FileSystem::builder()
            .file_system_id("fs-0abc")
            .file_system_type(fsx::FileSystemType::Ontap)
            .storage_capacity(1024)
            .kms_key_id("key")
            .tags(fsx::Tag::builder().key("Name").value("netapp").build())
            .ontap_configuration(
                fsx::OntapFileSystemConfiguration::builder()
                    .throughput_capacity(128)
                    .build(),
            )
            .build();
        let m = map_fsx(&f).unwrap();
        assert_eq!(m.fs_type, "ONTAP");
        assert_eq!(m.name.as_deref(), Some("netapp"));
        assert_eq!(m.storage_capacity_gib, Some(1024));
        assert_eq!(m.throughput_capacity_mibps, Some(128));
        assert!(m.encrypted);
        assert!(map_fsx(&fsx::FileSystem::builder().build()).is_none());
    }

    #[test]
    fn maps_an_efs_mount_target() {
        let m = efs::MountTargetDescription::builder()
            .mount_target_id("fsmt-1")
            .file_system_id("fs-1")
            .subnet_id("subnet-1")
            .life_cycle_state(efs::LifeCycleState::Available)
            .ip_address("10.0.0.5")
            .build()
            .unwrap();
        let c = map_efs_mount_target(&m);
        assert_eq!(c.id, "fsmt-1");
        assert_eq!(c.status.as_deref(), Some("available"));
        assert!(c.details.contains(&"IP address: 10.0.0.5".to_owned()));
    }
}
