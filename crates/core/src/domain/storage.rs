//! EFS and FSx file systems as read from AWS (M11, B80, ADR-0016). Plain data. Type-specific
//! properties and the detail children (mount targets, access points, volumes, SVMs) are kept as
//! labelled text lines, so the four FSx types share one shape. Every text is untrusted.
use serde::Serialize;

/// Which AWS service a file system belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub enum StorageService {
    #[default]
    Efs,
    Fsx,
}

impl StorageService {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "EFS" => Some(Self::Efs),
            "FSx" => Some(Self::Fsx),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Efs => "EFS",
            Self::Fsx => "FSx",
        }
    }
}

/// FSx file system types the detail call knows. EFS has no type.
pub const FSX_TYPES: [&str; 4] = ["WINDOWS", "LUSTRE", "ONTAP", "OPENZFS"];

/// One file system. `fs_type` is `EFS` or the FSx type (`WINDOWS`, `LUSTRE`, `ONTAP`, `OPENZFS`).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct StorageFs {
    pub service: StorageService,
    pub id: String,
    pub name: Option<String>,
    pub fs_type: String,
    pub lifecycle: String,
    pub performance_mode: Option<String>,
    pub throughput_mode: Option<String>,
    pub provisioned_mibps: Option<f64>,
    pub size_bytes: Option<u64>,
    pub storage_capacity_gib: Option<u32>,
    pub storage_type: Option<String>,
    pub throughput_capacity_mibps: Option<u32>,
    pub deployment_type: Option<String>,
    pub dns_name: Option<String>,
    pub vpc_id: Option<String>,
    pub subnet_ids: Vec<String>,
    pub encrypted: bool,
    pub created: Option<String>,
    /// `key=value` pairs.
    pub tags: Vec<String>,
    /// Type-specific properties as `Label: value` lines.
    pub props: Vec<String>,
}

/// A detail item of a file system: a mount target, access point, volume or SVM.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct StorageChild {
    /// `Mount target`, `Access point`, `Volume` or `SVM`.
    pub kind: String,
    pub id: String,
    pub name: Option<String>,
    pub status: Option<String>,
    /// `Label: value` lines (subnet, AZ, IP, path, size ...).
    pub details: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn service_parses_only_known_labels() {
        assert_eq!(StorageService::parse("EFS"), Some(StorageService::Efs));
        assert_eq!(StorageService::parse("FSx"), Some(StorageService::Fsx));
        assert_eq!(StorageService::parse("efs"), None);
        assert_eq!(StorageService::Fsx.label(), "FSx");
    }
}
