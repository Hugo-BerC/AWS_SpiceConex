//! EBS sizing advice (read-only): from 14 days of CloudWatch data of one volume, the observed
//! IOPS and throughput (p99 and max) compared with what the volume type gives, and a suggested
//! IOPS and MiB/s with about 20% headroom. Pure code. It is an estimate: the data points are
//! 5-minute averages, so short peaks are smoothed, and AWS limits and prices change. Nothing here
//! changes a volume.
use crate::domain::disk::Volume;
use crate::domain::metrics::{MetricQuery, MetricSeries};
use std::collections::BTreeMap;

/// Days of data read from CloudWatch.
pub const LOOKBACK_DAYS: i64 = 14;
/// Period of one data point in seconds (5 minutes; keeps 14 days under the points limit of one call).
pub const PERIOD_SECONDS: u32 = 300;
/// Headroom added to the observed p99.
pub const HEADROOM: f64 = 1.2;

const GP3_BASE_IOPS: f64 = 3_000.0;
const GP3_BASE_MIBPS: f64 = 125.0;
const GP3_MAX_IOPS: f64 = 16_000.0;
const GP3_MAX_MIBPS: f64 = 1_000.0;
/// A gp3 volume allows at most 0.25 MiB/s per provisioned IOPS.
const GP3_IOPS_PER_MIBPS: f64 = 4.0;
const PIOPS_MAX: f64 = 64_000.0;
const MIB: f64 = 1_048_576.0;

/// Series ids of the queries of one volume.
const Q_READ_OPS: &str = "rops";
const Q_WRITE_OPS: &str = "wops";
const Q_READ_BYTES: &str = "rbytes";
const Q_WRITE_BYTES: &str = "wbytes";
const Q_QUEUE: &str = "queue";
const Q_BURST: &str = "burst";

fn query(
    id: &str,
    label: &str,
    unit: &'static str,
    metric: &str,
    stat: &'static str,
    volume_id: &str,
    optional: bool,
) -> MetricQuery {
    MetricQuery {
        id: id.to_owned(),
        label: label.to_owned(),
        unit,
        optional,
        search: None,
        namespace: "AWS/EBS".to_owned(),
        metric_name: metric.to_owned(),
        stat,
        dimensions: vec![("VolumeId".to_owned(), volume_id.to_owned())],
    }
}

/// The CloudWatch queries of one volume: operations and bytes (Sum), queue length (Average) and,
/// for gp2, the burst balance (Minimum).
pub fn queries(v: &Volume) -> Vec<MetricQuery> {
    let id = v.id.as_str();
    let mut q = vec![
        query(
            Q_READ_OPS,
            "Read ops",
            "count",
            "VolumeReadOps",
            "Sum",
            id,
            false,
        ),
        query(
            Q_WRITE_OPS,
            "Write ops",
            "count",
            "VolumeWriteOps",
            "Sum",
            id,
            false,
        ),
        query(
            Q_READ_BYTES,
            "Read bytes",
            "bytes",
            "VolumeReadBytes",
            "Sum",
            id,
            false,
        ),
        query(
            Q_WRITE_BYTES,
            "Write bytes",
            "bytes",
            "VolumeWriteBytes",
            "Sum",
            id,
            false,
        ),
        query(
            Q_QUEUE,
            "Queue length",
            "count",
            "VolumeQueueLength",
            "Average",
            id,
            true,
        ),
    ];
    if v.volume_type == "gp2" {
        q.push(query(
            Q_BURST,
            "Burst balance",
            "percent",
            "BurstBalance",
            "Minimum",
            id,
            true,
        ));
    }
    q
}

/// What the volume type gives: IOPS and MiB/s, `None` where the type has no such figure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Provision {
    pub iops: Option<f64>,
    pub mibps: Option<f64>,
}

/// Provisioned or baseline values of a volume (AWS volume type documentation).
pub fn baseline(v: &Volume) -> Provision {
    let size = f64::from(v.size_gib);
    let given_iops = v.iops.map(f64::from);
    let given_mibps = v.throughput_mibps.map(f64::from);
    match v.volume_type.as_str() {
        // 3 IOPS per GiB, minimum 100, maximum 16,000. Throughput 128 MiB/s up to 250 MiB/s.
        "gp2" => Provision {
            iops: Some((size * 3.0).clamp(100.0, GP3_MAX_IOPS)),
            mibps: Some((size * 0.75).clamp(128.0, 250.0)),
        },
        "gp3" => Provision {
            iops: Some(given_iops.unwrap_or(GP3_BASE_IOPS)),
            mibps: Some(given_mibps.unwrap_or(GP3_BASE_MIBPS)),
        },
        // Provisioned IOPS; 256 KiB per IOPS up to 1,000 MiB/s.
        "io1" | "io2" => Provision {
            iops: given_iops,
            mibps: given_iops.map(|i| (i * 0.25).min(1_000.0)),
        },
        // 40 (st1) or 12 (sc1) MiB/s per TiB, up to 500 and 192.
        "st1" => Provision {
            iops: None,
            mibps: Some((size / 1024.0 * 40.0).min(500.0)),
        },
        "sc1" => Provision {
            iops: None,
            mibps: Some((size / 1024.0 * 12.0).min(192.0)),
        },
        _ => Provision {
            iops: given_iops,
            mibps: given_mibps,
        },
    }
}

/// What CloudWatch showed over the lookback.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Observed {
    pub samples: usize,
    pub iops_p99: f64,
    pub iops_max: f64,
    pub mibps_p99: f64,
    pub mibps_max: f64,
    pub queue_p99: Option<f64>,
    /// Lowest gp2 burst balance in percent.
    pub burst_balance_min: Option<f64>,
}

/// Nearest-rank-with-interpolation percentile of unsorted values. 0 for no values.
pub fn percentile(values: &[f64], p: f64) -> f64 {
    let mut s: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if s.is_empty() {
        return 0.0;
    }
    s.sort_by(f64::total_cmp);
    if s.len() == 1 {
        return s[0];
    }
    #[allow(clippy::cast_precision_loss)]
    let rank = p / 100.0 * (s.len() - 1) as f64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lo = rank.floor() as usize;
    let hi = (lo + 1).min(s.len() - 1);
    #[allow(clippy::cast_precision_loss)]
    let frac = rank - lo as f64;
    s[lo] + frac * (s[hi] - s[lo])
}

fn by_time(series: &[MetricSeries], id: &str) -> BTreeMap<i64, f64> {
    series
        .iter()
        .filter(|s| s.query_id == id)
        .flat_map(|s| s.timestamps.iter().copied().zip(s.values.iter().copied()))
        .filter(|(_, v)| v.is_finite())
        .collect()
}

/// Per-second rates per period: read plus write, a missing point counts as zero.
fn rates(a: &BTreeMap<i64, f64>, b: &BTreeMap<i64, f64>, period: u32, divisor: f64) -> Vec<f64> {
    let mut times: Vec<i64> = a.keys().chain(b.keys()).copied().collect();
    times.sort_unstable();
    times.dedup();
    let per = f64::from(period.max(1)) * divisor;
    times
        .iter()
        .map(|t| (a.get(t).unwrap_or(&0.0) + b.get(t).unwrap_or(&0.0)) / per)
        .collect()
}

/// Reduce the series of `queries` to the numbers the advice uses.
pub fn observe(series: &[MetricSeries], period: u32) -> Observed {
    let iops = rates(
        &by_time(series, Q_READ_OPS),
        &by_time(series, Q_WRITE_OPS),
        period,
        1.0,
    );
    let mibps = rates(
        &by_time(series, Q_READ_BYTES),
        &by_time(series, Q_WRITE_BYTES),
        period,
        MIB,
    );
    let queue: Vec<f64> = by_time(series, Q_QUEUE).into_values().collect();
    let burst: Vec<f64> = by_time(series, Q_BURST).into_values().collect();
    let max = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
    Observed {
        samples: iops.len().max(mibps.len()),
        iops_p99: percentile(&iops, 99.0),
        iops_max: max(&iops),
        mibps_p99: percentile(&mibps, 99.0),
        mibps_max: max(&mibps),
        queue_p99: (!queue.is_empty()).then(|| percentile(&queue, 99.0)),
        burst_balance_min: burst.iter().copied().reduce(f64::min),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Keep,
    Reduce,
    Increase,
    /// gp2 (or magnetic) to gp3.
    Migrate,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Reduce => "reduce",
            Self::Increase => "increase",
            Self::Migrate => "migrate",
        }
    }
}

/// The advice for one volume.
#[derive(Debug, Clone, PartialEq)]
pub struct Sizing {
    pub volume_id: String,
    pub volume_type: String,
    pub size_gib: u32,
    pub current_iops: Option<u32>,
    pub current_mibps: Option<u32>,
    pub observed: Observed,
    pub action: Action,
    /// Type of the suggested volume (`gp3` for a migration, else the current type).
    pub target_type: String,
    pub target_iops: Option<u32>,
    pub target_mibps: Option<u32>,
    pub note: String,
}

fn round_up(v: f64, step: f64) -> f64 {
    (v / step).ceil() * step
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_u32(v: f64) -> u32 {
    v.max(0.0).round() as u32
}

/// The gp3 settings that cover `o` with headroom: IOPS from 3,000 to 16,000 and MiB/s from 125 to
/// 1,000, with at most 0.25 MiB/s per IOPS.
fn gp3_target(o: &Observed) -> (f64, f64) {
    let need_iops = o.iops_p99 * HEADROOM;
    let need_mibps = o.mibps_p99 * HEADROOM;
    let mibps = round_up(need_mibps, 25.0).clamp(GP3_BASE_MIBPS, GP3_MAX_MIBPS);
    let iops = round_up(need_iops.max(mibps * GP3_IOPS_PER_MIBPS), 100.0)
        .clamp(GP3_BASE_IOPS, GP3_MAX_IOPS);
    (iops, mibps)
}

fn facts(o: &Observed) -> String {
    format!(
        "Observed over {LOOKBACK_DAYS} days: p99 {:.0} IOPS and {:.1} MiB/s, max {:.0} IOPS and {:.1} MiB/s.",
        o.iops_p99, o.mibps_p99, o.iops_max, o.mibps_max
    )
}

/// Advice for one volume. Estimate only.
#[allow(clippy::too_many_lines)]
pub fn recommend(v: &Volume, o: &Observed) -> Sizing {
    let base = baseline(v);
    let mut out = Sizing {
        volume_id: v.id.clone(),
        volume_type: v.volume_type.clone(),
        size_gib: v.size_gib,
        current_iops: base.iops.map(to_u32),
        current_mibps: base.mibps.map(to_u32),
        observed: o.clone(),
        action: Action::Keep,
        target_type: v.volume_type.clone(),
        target_iops: base.iops.map(to_u32),
        target_mibps: base.mibps.map(to_u32),
        note: String::new(),
    };
    if o.samples == 0 {
        out.note = format!("No CloudWatch data in the last {LOOKBACK_DAYS} days (idle or detached). No change advised.");
        return out;
    }
    let need_iops = o.iops_p99 * HEADROOM;
    let need_mibps = o.mibps_p99 * HEADROOM;
    match v.volume_type.as_str() {
        "gp3" => {
            let (ti, tm) = gp3_target(o);
            out.target_iops = Some(to_u32(ti));
            out.target_mibps = Some(to_u32(tm));
            let (ci, cm) = (
                base.iops.unwrap_or(GP3_BASE_IOPS),
                base.mibps.unwrap_or(GP3_BASE_MIBPS),
            );
            out.action = if (ti - ci).abs() < 1.0 && (tm - cm).abs() < 1.0 {
                Action::Keep
            } else if ti > ci || tm > cm {
                Action::Increase
            } else {
                Action::Reduce
            };
            out.note = match out.action {
                Action::Keep => "The current gp3 settings cover the load with headroom.".to_owned(),
                Action::Increase => "The load with 20% headroom is above the provisioned values.".to_owned(),
                _ => "Provisioned values are above the load; gp3 gives 3,000 IOPS and 125 MiB/s without extra charge.".to_owned(),
            };
        }
        "gp2" => {
            let (ti, tm) = gp3_target(o);
            out.action = Action::Migrate;
            out.target_type = "gp3".to_owned();
            out.target_iops = Some(to_u32(ti));
            out.target_mibps = Some(to_u32(tm));
            let mut note = format!(
                "Migrate gp2 to gp3 with {} IOPS and {} MiB/s: gp3 sets IOPS and throughput apart from size.",
                to_u32(ti),
                to_u32(tm)
            );
            if let (Some(bi), true) = (base.iops, o.iops_p99 > base.iops.unwrap_or(0.0)) {
                note.push_str(&format!(" p99 is above the gp2 baseline of {bi:.0} IOPS, so the volume depends on burst credits."));
            }
            if let Some(b) = o.burst_balance_min {
                note.push_str(&format!(" Lowest burst balance: {b:.0}%."));
            }
            out.note = note;
        }
        "io1" | "io2" => {
            let cur = base.iops.unwrap_or(0.0);
            let target = round_up(need_iops, 100.0).clamp(100.0, PIOPS_MAX);
            out.target_iops = Some(to_u32(target));
            out.target_mibps = Some(to_u32(round_up(need_mibps, 25.0).min(GP3_MAX_MIBPS)));
            out.action = if need_iops > cur {
                Action::Increase
            } else if target < cur * 0.8 {
                Action::Reduce
            } else {
                Action::Keep
            };
            out.note = if target <= GP3_MAX_IOPS && need_mibps <= GP3_MAX_MIBPS {
                "The load is within what gp3 can give (up to 16,000 IOPS and 1,000 MiB/s); compare cost and durability needs before changing type.".to_owned()
            } else {
                "Provisioned IOPS suit this load.".to_owned()
            };
        }
        "st1" | "sc1" => {
            let cur = base.mibps.unwrap_or(0.0);
            out.target_iops = None;
            out.current_iops = None;
            out.target_mibps = Some(to_u32(round_up(need_mibps, 5.0)));
            if need_mibps > cur {
                out.action = Action::Increase;
                let per_tib = if v.volume_type == "st1" { 40.0 } else { 12.0 };
                let gib = need_mibps / per_tib * 1024.0;
                out.note = format!(
                    "Baseline throughput scales with size: about {} GiB give {:.0} MiB/s, or move to gp3.",
                    to_u32(round_up(gib, 1.0)),
                    need_mibps
                );
            } else {
                out.note = "The baseline throughput covers the load with headroom.".to_owned();
            }
        }
        _ => {
            let (ti, tm) = gp3_target(o);
            out.action = Action::Migrate;
            out.target_type = "gp3".to_owned();
            out.target_iops = Some(to_u32(ti));
            out.target_mibps = Some(to_u32(tm));
            out.note = format!(
                "Migrate to gp3 with {} IOPS and {} MiB/s.",
                to_u32(ti),
                to_u32(tm)
            );
        }
    }
    if let Some(q) = o.queue_p99 {
        if q > 1.0 {
            out.note.push_str(&format!(
                " Queue length p99 is {q:.1}: requests wait for the volume."
            ));
        }
    }
    out.note.push(' ');
    out.note.push_str(&facts(o));
    out.note.push_str(" Estimate from 5-minute averages.");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(t: &str, size: u32, iops: Option<u32>, mibps: Option<u32>) -> Volume {
        Volume {
            id: "vol-0123456789abcdef0".to_owned(),
            device: None,
            size_gib: size,
            volume_type: t.to_owned(),
            iops,
            throughput_mibps: mibps,
            state: "in-use".to_owned(),
        }
    }

    fn obs(iops_p99: f64, mibps_p99: f64) -> Observed {
        Observed {
            samples: 4000,
            iops_p99,
            iops_max: iops_p99 * 1.5,
            mibps_p99,
            mibps_max: mibps_p99 * 1.5,
            ..Observed::default()
        }
    }

    #[test]
    fn baselines_follow_the_volume_type() {
        let g = baseline(&vol("gp2", 100, None, None));
        assert_eq!((g.iops, g.mibps), (Some(300.0), Some(128.0)));
        assert_eq!(baseline(&vol("gp2", 10, None, None)).iops, Some(100.0));
        assert_eq!(
            baseline(&vol("gp2", 10_000, None, None)).iops,
            Some(16_000.0)
        );
        assert_eq!(baseline(&vol("gp2", 10_000, None, None)).mibps, Some(250.0));
        let g3 = baseline(&vol("gp3", 100, None, None));
        assert_eq!((g3.iops, g3.mibps), (Some(3000.0), Some(125.0)));
        let io = baseline(&vol("io2", 100, Some(8000), None));
        assert_eq!((io.iops, io.mibps), (Some(8000.0), Some(1000.0)));
        let st = baseline(&vol("st1", 2048, None, None));
        assert_eq!((st.iops, st.mibps), (None, Some(80.0)));
        assert_eq!(
            baseline(&vol("sc1", 100_000, None, None)).mibps,
            Some(192.0)
        );
    }

    #[test]
    fn percentile_interpolates_and_ignores_non_finite() {
        assert_eq!(percentile(&[5.0, 1.0, 3.0, 2.0, 4.0], 50.0), 3.0);
        assert!((percentile(&[1.0, 2.0, 3.0, 4.0, 5.0], 99.0) - 4.96).abs() < 1e-9);
        assert_eq!(percentile(&[f64::NAN], 99.0), 0.0);
        assert_eq!(percentile(&[], 99.0), 0.0);
    }

    fn series(id: &str, values: &[f64]) -> MetricSeries {
        MetricSeries {
            query_id: id.to_owned(),
            label: id.to_owned(),
            timestamps: (0..values.len() as i64).map(|i| i * 300).collect(),
            values: values.to_vec(),
        }
    }

    #[test]
    fn observe_turns_sums_into_rates() {
        // 300 s period: 30,000 read ops + 30,000 write ops = 200 IOPS; 600 MiB + 0 = 2 MiB/s.
        let s = vec![
            series(Q_READ_OPS, &[30_000.0, 0.0]),
            series(Q_WRITE_OPS, &[30_000.0]),
            series(Q_READ_BYTES, &[600.0 * MIB, 0.0]),
            series(Q_WRITE_BYTES, &[]),
            series(Q_BURST, &[80.0, 40.0]),
        ];
        let o = observe(&s, 300);
        assert_eq!(o.samples, 2);
        assert_eq!(o.iops_max, 200.0);
        assert!((o.mibps_max - 2.0).abs() < 1e-9);
        assert_eq!(o.burst_balance_min, Some(40.0));
        assert_eq!(observe(&[], 300).samples, 0);
    }

    #[test]
    fn gp3_keep_increase_and_reduce() {
        let keep = recommend(&vol("gp3", 100, None, None), &obs(1000.0, 40.0));
        assert_eq!(keep.action, Action::Keep);
        assert_eq!(
            (keep.target_iops, keep.target_mibps),
            (Some(3000), Some(125))
        );
        // p99 5,000 IOPS and 200 MiB/s with 20% headroom: 6,000 and 240 -> 250 MiB/s, 6,000 IOPS.
        let up = recommend(&vol("gp3", 100, None, None), &obs(5000.0, 200.0));
        assert_eq!(up.action, Action::Increase);
        assert_eq!((up.target_iops, up.target_mibps), (Some(6000), Some(250)));
        let down = recommend(
            &vol("gp3", 100, Some(10_000), Some(500)),
            &obs(1000.0, 40.0),
        );
        assert_eq!(down.action, Action::Reduce);
        assert_eq!(
            (down.target_iops, down.target_mibps),
            (Some(3000), Some(125))
        );
    }

    #[test]
    fn gp3_throughput_needs_enough_iops_and_caps_apply() {
        // 900 MiB/s * 1.2 = 1,080 -> capped at 1,000 MiB/s, which needs 4,000 IOPS.
        let r = recommend(&vol("gp3", 500, None, None), &obs(100.0, 900.0));
        assert_eq!((r.target_iops, r.target_mibps), (Some(4000), Some(1000)));
        let big = recommend(&vol("gp3", 500, None, None), &obs(40_000.0, 10.0));
        assert_eq!(big.target_iops, Some(16_000));
    }

    #[test]
    fn gp2_is_a_migration_to_gp3_with_numbers() {
        let r = recommend(&vol("gp2", 100, None, None), &obs(900.0, 30.0));
        assert_eq!(r.action, Action::Migrate);
        assert_eq!(r.target_type, "gp3");
        assert_eq!((r.target_iops, r.target_mibps), (Some(3000), Some(125)));
        assert!(r
            .note
            .contains("Migrate gp2 to gp3 with 3000 IOPS and 125 MiB/s"));
        assert!(r.note.contains("above the gp2 baseline of 300 IOPS"));
        assert!(r.note.contains("Estimate"));
    }

    #[test]
    fn provisioned_iops_volumes() {
        let io = vol("io2", 200, Some(10_000), None);
        assert_eq!(recommend(&io, &obs(2000.0, 30.0)).action, Action::Reduce);
        assert_eq!(recommend(&io, &obs(2000.0, 30.0)).target_iops, Some(2400));
        assert_eq!(recommend(&io, &obs(9000.0, 30.0)).action, Action::Increase);
        assert_eq!(recommend(&io, &obs(7500.0, 30.0)).action, Action::Keep);
    }

    #[test]
    fn st1_compares_throughput_with_the_baseline() {
        let st = vol("st1", 2048, None, None);
        assert_eq!(recommend(&st, &obs(50.0, 30.0)).action, Action::Keep);
        let up = recommend(&st, &obs(50.0, 100.0));
        assert_eq!(up.action, Action::Increase);
        assert_eq!(up.target_iops, None);
        assert!(up.note.contains("GiB"));
    }

    #[test]
    fn no_data_gives_no_change() {
        let r = recommend(&vol("gp3", 8, None, None), &Observed::default());
        assert_eq!(r.action, Action::Keep);
        assert!(r.note.contains("No CloudWatch data"));
    }

    #[test]
    fn queries_cover_the_metrics_and_burst_only_for_gp2() {
        let q3 = queries(&vol("gp3", 8, None, None));
        assert_eq!(q3.len(), 5);
        assert!(q3.iter().all(|q| q.namespace == "AWS/EBS"));
        let q2 = queries(&vol("gp2", 8, None, None));
        assert!(q2.iter().any(|q| q.metric_name == "BurstBalance"));
        assert!(q2.iter().any(|q| q.metric_name == "VolumeQueueLength"));
    }
}
