//! Display structs of the Disks panel and the CSV import (M9, B79, ADR-0016). Everything is built
//! from numbers and short redacted text. No part of the imported file is echoed except numbers.
use serde::Serialize;
use spice_core::domain::disk::Volume;
use spice_core::domain::disk_perf::{DiskAnalysis, Recommendation, SeriesReport};
use spice_core::domain::ebs_sizing::{Sizing, LOOKBACK_DAYS};
use spice_core::redact::redact;
use spice_core::services::disks::{DashboardInfo, RegionVolumes, VolumeSizingReport};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VolumeDto {
    pub id: String,
    pub device: Option<String>,
    pub size_gib: u32,
    pub volume_type: String,
    pub iops: Option<u32>,
    pub throughput_mibps: Option<u32>,
    pub state: String,
    /// The dashboard name of the instance, the same for every volume.
    pub dashboard_name: String,
}

impl VolumeDto {
    pub fn new(v: &Volume, dashboard_name: &str) -> Self {
        Self {
            id: spice_core::redact::redact_name(&v.id),
            device: v.device.as_deref().map(redact),
            size_gib: v.size_gib,
            volume_type: spice_core::redact::redact_name(&v.volume_type),
            iops: v.iops,
            throughput_mibps: v.throughput_mibps,
            state: spice_core::redact::redact_name(&v.state),
            dashboard_name: dashboard_name.to_owned(),
        }
    }
}

/// One row of the EBS page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EbsVolumeDto {
    pub id: String,
    pub name: Option<String>,
    pub volume_type: String,
    pub size_gib: u32,
    pub iops: Option<u32>,
    pub throughput_mibps: Option<u32>,
    pub state: String,
    pub availability_zone: String,
    pub encrypted: bool,
    pub device: Option<String>,
    /// Instance IDs; the UI adds the Name tags from the loaded fleet.
    pub instance_ids: Vec<String>,
    pub created: Option<String>,
    /// Fixed texts: state, unattached, gp2, not encrypted.
    pub problems: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EbsVolumeListDto {
    pub items: Vec<EbsVolumeDto>,
    pub denied: Option<String>,
}
impl From<&RegionVolumes> for EbsVolumeListDto {
    fn from(l: &RegionVolumes) -> Self {
        let n = |s: &str| spice_core::redact::redact_name(s);
        Self {
            items: l
                .items
                .iter()
                .map(|v| EbsVolumeDto {
                    id: n(&v.volume.id),
                    name: v.name.as_deref().map(n),
                    volume_type: n(&v.volume.volume_type),
                    size_gib: v.volume.size_gib,
                    iops: v.volume.iops,
                    throughput_mibps: v.volume.throughput_mibps,
                    state: n(&v.volume.state),
                    availability_zone: n(&v.availability_zone),
                    encrypted: v.encrypted,
                    device: v.volume.device.as_deref().map(n),
                    instance_ids: v.instance_ids.iter().map(|i| n(i)).collect(),
                    created: v.created.as_deref().map(n),
                    problems: v.problems().iter().map(|p| (*p).to_owned()).collect(),
                })
                .collect(),
            denied: l.denied.clone(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DashboardDto {
    pub name: String,
    pub console_url: String,
}

impl From<&DashboardInfo> for DashboardDto {
    fn from(d: &DashboardInfo) -> Self {
        Self {
            name: spice_core::redact::redact_name(&d.name),
            console_url: d.console_url.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct BurstDto {
    pub start: f64,
    pub end: f64,
    pub duration_seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SeriesDto {
    pub samples: u32,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub p95: f64,
    pub p99: f64,
    pub ceiling: f64,
    pub burst_count: u32,
    pub bursts: Vec<BurstDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RecommendationDto {
    pub volume_type: String,
    pub iops: u32,
    pub throughput_mibps: u32,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct VolumeAnalysisDto {
    pub label: String,
    pub iops: Option<SeriesDto>,
    pub throughput: Option<SeriesDto>,
    pub recommendation: Option<RecommendationDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DiskAnalysisDto {
    pub rows: u32,
    /// True when timestamps were not readable: burst times are seconds from the first sample.
    pub timestamps_assumed: bool,
    pub volumes: Vec<VolumeAnalysisDto>,
    pub notes: Vec<String>,
}

fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[allow(clippy::cast_precision_loss)]
fn secs(n: i64) -> f64 {
    n as f64
}

fn series(s: &SeriesReport) -> SeriesDto {
    SeriesDto {
        samples: small(s.samples),
        min: s.stats.min,
        max: s.stats.max,
        mean: s.stats.mean,
        p95: s.stats.p95,
        p99: s.stats.p99,
        ceiling: s.stats.ceiling,
        burst_count: small(s.burst_count),
        bursts: s
            .bursts
            .iter()
            .map(|b| BurstDto {
                start: secs(b.start),
                end: secs(b.end),
                duration_seconds: secs(b.duration_seconds),
            })
            .collect(),
    }
}

fn recommendation(r: &Recommendation) -> RecommendationDto {
    RecommendationDto {
        volume_type: r.volume_type.clone(),
        iops: r.iops,
        throughput_mibps: r.throughput_mibps,
        note: r.note.clone(),
    }
}

impl From<&DiskAnalysis> for DiskAnalysisDto {
    fn from(a: &DiskAnalysis) -> Self {
        Self {
            rows: small(a.rows),
            timestamps_assumed: a.timestamps_assumed,
            volumes: a
                .volumes
                .iter()
                .map(|v| VolumeAnalysisDto {
                    label: spice_core::redact::redact_name(&v.label),
                    iops: v.iops.as_ref().map(series),
                    throughput: v.throughput.as_ref().map(series),
                    recommendation: v.recommendation.as_ref().map(recommendation),
                })
                .collect(),
            notes: a.notes.clone(),
        }
    }
}

/// Sizing advice of one volume. An estimate from CloudWatch, never applied by the app.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct VolumeSizingDto {
    pub volume_id: String,
    pub volume_type: String,
    pub size_gib: u32,
    pub current_iops: Option<u32>,
    pub current_mibps: Option<u32>,
    pub samples: u32,
    pub iops_p99: f64,
    pub iops_max: f64,
    pub mibps_p99: f64,
    pub mibps_max: f64,
    pub queue_p99: Option<f64>,
    pub burst_balance_min: Option<f64>,
    /// `keep`, `reduce`, `increase` or `migrate`.
    pub action: String,
    pub target_type: String,
    pub target_iops: Option<u32>,
    pub target_mibps: Option<u32>,
    pub note: String,
}

impl From<&Sizing> for VolumeSizingDto {
    fn from(s: &Sizing) -> Self {
        Self {
            volume_id: spice_core::redact::redact_name(&s.volume_id),
            volume_type: spice_core::redact::redact_name(&s.volume_type),
            size_gib: s.size_gib,
            current_iops: s.current_iops,
            current_mibps: s.current_mibps,
            samples: u32::try_from(s.observed.samples).unwrap_or(u32::MAX),
            iops_p99: s.observed.iops_p99,
            iops_max: s.observed.iops_max,
            mibps_p99: s.observed.mibps_p99,
            mibps_max: s.observed.mibps_max,
            queue_p99: s.observed.queue_p99,
            burst_balance_min: s.observed.burst_balance_min,
            action: s.action.as_str().to_owned(),
            target_type: spice_core::redact::redact_name(&s.target_type),
            target_iops: s.target_iops,
            target_mibps: s.target_mibps,
            note: redact(&s.note),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct VolumeSizingListDto {
    pub items: Vec<VolumeSizingDto>,
    pub lookback_days: u32,
    /// The denied action text when CloudWatch refused the read.
    pub denied: Option<String>,
}

impl From<&VolumeSizingReport> for VolumeSizingListDto {
    fn from(r: &VolumeSizingReport) -> Self {
        Self {
            items: r.items.iter().map(VolumeSizingDto::from).collect(),
            lookback_days: u32::try_from(LOOKBACK_DAYS).unwrap_or(14),
            denied: r.denied.as_deref().map(redact),
        }
    }
}
