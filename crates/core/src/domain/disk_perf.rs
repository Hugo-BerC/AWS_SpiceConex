//! Disk performance analysis of a CSV downloaded from a CloudWatch graph (M9, B79, ADR-0016).
//! Pure code. The formula is the one of the legacy disk dashboard, re-specified in
//! `docs/evaluations/disk-performance.md`: throughput in MiB/s is bytes per second / 1,048,576,
//! the baseline is min, max and mean, the recommended values are P95, P99 (linear interpolation)
//! and a ceiling of the maximum x 1.1, and a microburst is a run of samples strictly above P99.
//! The parser is tolerant of header text, delimiters, timestamp formats and units, and it is
//! size-capped. Nothing from the file reaches the result except numbers and fixed or filtered text.
use crate::domain::disk::is_volume_id;
use crate::error::AppError;

pub const MAX_CSV_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_ROWS: usize = 200_000;
pub const MAX_COLUMNS: usize = 64;
pub const MAX_BURSTS_LISTED: usize = 20;
const BYTES_PER_MIB: f64 = 1_048_576.0;
const CEILING_FACTOR: f64 = 1.1;
const ASSUMED_STEP_SECONDS: i64 = 60;
const MAX_LABEL: usize = 40;

// Limits per volume type, from https://docs.aws.amazon.com/ebs/latest/userguide/ebs-volume-types.html
// (read at build time of this feature, re-check when AWS changes them).
const GP3_BASE_IOPS: f64 = 3000.0;
const GP3_BASE_MIBPS: f64 = 125.0;
const GP3_MAX_IOPS: f64 = 16_000.0;
const GP3_MAX_MIBPS: f64 = 1000.0;
const IO2_MAX_IOPS: f64 = 64_000.0;
const IO2_MAX_MIBPS: f64 = 1000.0;
const IO2_BX_MAX_IOPS: f64 = 256_000.0;
const IO2_BX_MAX_MIBPS: f64 = 4000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub p95: f64,
    pub p99: f64,
    /// Maximum x 1.1.
    pub ceiling: f64,
}

/// A run of samples strictly above P99. Times are Unix seconds, or seconds from the first sample
/// when the file has no usable timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Burst {
    pub start: i64,
    pub end: i64,
    pub duration_seconds: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SeriesReport {
    pub samples: usize,
    pub stats: Stats,
    /// First `MAX_BURSTS_LISTED` bursts, in time order.
    pub bursts: Vec<Burst>,
    pub burst_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Recommendation {
    pub volume_type: String,
    pub iops: u32,
    pub throughput_mibps: u32,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VolumeReport {
    /// A volume ID found in a column header, or a fixed label.
    pub label: String,
    pub iops: Option<SeriesReport>,
    pub throughput: Option<SeriesReport>,
    pub recommendation: Option<Recommendation>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DiskAnalysis {
    pub rows: usize,
    pub timestamps_assumed: bool,
    pub volumes: Vec<VolumeReport>,
    /// Fixed sentences about what the importer assumed.
    pub notes: Vec<String>,
}

fn bad(text: &str) -> AppError {
    AppError::validation(text)
}

// ---------------------------------------------------------------- CSV reading

fn detect_delimiter(header: &str) -> char {
    [',', ';', '\t']
        .into_iter()
        .max_by_key(|d| header.matches(*d).count())
        .filter(|d| header.contains(*d))
        .unwrap_or(',')
}

/// Split one line on `delim`, honouring double quotes (`""` is a quote inside a quoted field).
fn split_line(line: &str, delim: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == delim && !quoted => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out.into_iter().map(|s| s.trim().to_owned()).collect()
}

/// A number, or a number followed by unit text ("12.5 MB/s"). NaN and infinity are not numbers.
fn parse_number(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let first = s.split_whitespace().next()?;
    first.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn num(s: &str) -> Option<i64> {
    (!s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// Unix seconds from an ISO-like text (`2026-12-10T10:00:00.000Z`, `2026-12-10 10:00`, with an
/// optional `Z`, `UTC` or numeric offset) or from epoch seconds or milliseconds.
pub fn parse_timestamp(text: &str) -> Option<i64> {
    let t = text.trim();
    if let Ok(v) = t.parse::<f64>() {
        if !v.is_finite() || v < 100_000_000.0 {
            return None;
        }
        let secs = if v > 100_000_000_000.0 { v / 1000.0 } else { v };
        return i64::try_from(secs.floor() as i128).ok();
    }
    let (date, rest) = t.split_once(['T', ' '])?;
    let mut dp = date.split('-');
    let (y, mo, d) = (num(dp.next()?)?, num(dp.next()?)?, num(dp.next()?)?);
    if dp.next().is_some() || !(1..=12).contains(&mo) || !(1..=31).contains(&d) || y < 1970 {
        return None;
    }
    let rest = rest.trim();
    // Split the clock from the zone: Z, UTC, +hh:mm, -hh:mm.
    let zone_at = rest.find(['Z', 'z', '+', ' ']).or_else(|| {
        rest.char_indices()
            .skip(1)
            .find(|(_, c)| *c == '-')
            .map(|(i, _)| i)
    });
    let (clock, zone) = match zone_at {
        Some(i) => (&rest[..i], rest[i..].trim()),
        None => (rest, ""),
    };
    let mut cp = clock.split(':');
    let h = num(cp.next()?)?;
    let mi = num(cp.next()?)?;
    let sec_text = cp.next().unwrap_or("0");
    let s = num(sec_text.split('.').next()?)?;
    if cp.next().is_some() || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let offset = match zone.trim_start_matches(['Z', 'z']).trim() {
        "" | "UTC" | "utc" => 0,
        z => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            let digits: String = z.chars().filter(char::is_ascii_digit).collect();
            if digits.len() != 4 && digits.len() != 2 {
                return None;
            }
            let hh = num(&digits[..2])?;
            let mm = if digits.len() == 4 {
                num(&digits[2..])?
            } else {
                0
            };
            sign * (hh * 3600 + mm * 60)
        }
    };
    Some(days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + s - offset)
}

// ---------------------------------------------------------------- classification

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Iops,
    /// Multiplier that turns the value into MiB/s.
    Throughput(f64),
}

fn classify(header: &str) -> Option<Kind> {
    let h = header.to_ascii_lowercase();
    if h.contains("iops") || h.contains("ops") {
        return Some(Kind::Iops);
    }
    let factor = if h.contains("gib") || h.contains("gb") {
        1024.0
    } else if h.contains("mib") || h.contains("mb") {
        1.0
    } else if h.contains("kib") || h.contains("kb") {
        1.0 / 1024.0
    } else if h.contains("byte") || h.contains("b/s") || h.contains("throughput") {
        1.0 / BYTES_PER_MIB
    } else {
        return None;
    };
    Some(Kind::Throughput(factor))
}

/// A volume ID in a header, if there is one.
fn volume_in(header: &str) -> Option<String> {
    let i = header.find("vol-")?;
    let tail = &header[i..];
    let end = tail
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .unwrap_or(tail.len());
    let id = &tail[..end];
    // Longest valid prefix: 17 hex digits, else 8.
    [21, 12]
        .into_iter()
        .find_map(|n| id.get(..n).filter(|p| is_volume_id(p)))
        .map(str::to_owned)
}

struct Column {
    volume: Option<String>,
    kind: Kind,
    values: Vec<Option<f64>>,
}

// ---------------------------------------------------------------- statistics

/// Percentile with linear interpolation between ranks (the `numpy.percentile` default).
fn percentile(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    if n == 1 {
        return sorted[0];
    }
    let rank = p / 100.0 * (n - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = (lo + 1).min(n - 1);
    sorted[lo] + (rank - lo as f64) * (sorted[hi] - sorted[lo])
}

fn series_report(times: &[i64], values: &[f64]) -> SeriesReport {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let max = sorted[sorted.len() - 1];
    let stats = Stats {
        min: sorted[0],
        max,
        mean: values.iter().sum::<f64>() / values.len() as f64,
        p95: percentile(&sorted, 95.0),
        p99: percentile(&sorted, 99.0),
        ceiling: max * CEILING_FACTOR,
    };
    let mut bursts = Vec::new();
    let mut open: Option<i64> = None;
    for (t, v) in times.iter().zip(values) {
        match (open, *v > stats.p99) {
            (None, true) => open = Some(*t),
            (Some(start), false) => {
                bursts.push(Burst {
                    start,
                    end: *t,
                    duration_seconds: t - start,
                });
                open = None;
            }
            _ => {}
        }
    }
    if let (Some(start), Some(last)) = (open, times.last()) {
        bursts.push(Burst {
            start,
            end: *last,
            duration_seconds: last - start,
        });
    }
    let burst_count = bursts.len();
    bursts.truncate(MAX_BURSTS_LISTED);
    SeriesReport {
        samples: values.len(),
        stats,
        bursts,
        burst_count,
    }
}

fn round_up(v: f64, step: f64) -> f64 {
    (v / step).ceil() * step
}

/// Suggested volume settings for the measured ceilings. gp3 when both fit its limits (never below
/// its baseline), otherwise io2, otherwise io2 Block Express, otherwise no suggestion.
pub fn recommend(iops: Option<&Stats>, throughput: Option<&Stats>) -> Option<Recommendation> {
    if iops.is_none() && throughput.is_none() {
        return None;
    }
    let need_iops = iops.map_or(0.0, |s| s.ceiling);
    let need_tp = throughput.map_or(0.0, |s| s.ceiling);
    let make = |t: &str, i: f64, tp: f64, note: Option<&str>| Recommendation {
        volume_type: t.to_owned(),
        iops: i as u32,
        throughput_mibps: tp as u32,
        note: note.map(str::to_owned),
    };
    if need_iops <= GP3_MAX_IOPS && need_tp <= GP3_MAX_MIBPS {
        return Some(make(
            "gp3",
            round_up(need_iops, 100.0).max(GP3_BASE_IOPS),
            need_tp.ceil().max(GP3_BASE_MIBPS),
            None,
        ));
    }
    let io2 = "io2: throughput follows the provisioned IOPS, the value shown is what the measurement needs";
    if need_iops <= IO2_MAX_IOPS && need_tp <= IO2_MAX_MIBPS {
        return Some(make(
            "io2",
            round_up(need_iops, 100.0),
            need_tp.ceil(),
            Some(io2),
        ));
    }
    if need_iops <= IO2_BX_MAX_IOPS && need_tp <= IO2_BX_MAX_MIBPS {
        return Some(make(
            "io2 Block Express",
            round_up(need_iops, 100.0),
            need_tp.ceil(),
            Some(io2),
        ));
    }
    None
}

// ---------------------------------------------------------------- entry point

/// Read a CSV and report per volume. Errors are fixed texts: no file content is echoed.
pub fn analyze_csv(text: &str) -> Result<DiskAnalysis, AppError> {
    if text.len() > MAX_CSV_BYTES {
        return Err(bad("The CSV is larger than 5 MiB"));
    }
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let first = lines.next().ok_or_else(|| bad("The CSV is empty"))?;
    let delim = detect_delimiter(first);
    let head = split_line(first, delim);
    if head.len() < 2 {
        return Err(bad("The CSV needs a timestamp column and a value column"));
    }
    if head.len() > MAX_COLUMNS {
        return Err(bad("The CSV has too many columns"));
    }
    // A first row whose second field is a number has no header row.
    let has_header = parse_number(&head[1]).is_none();
    let mut rows: Vec<Vec<String>> = Vec::new();
    if !has_header {
        rows.push(head.clone());
    }
    for line in lines {
        if rows.len() >= MAX_ROWS {
            return Err(bad("The CSV has more than 200,000 rows"));
        }
        rows.push(split_line(line, delim));
    }
    if rows.is_empty() {
        return Err(bad("The CSV has a header and no data rows"));
    }
    let mut notes = Vec::new();

    // Timestamps: column 0.
    let parsed: Vec<Option<i64>> = rows
        .iter()
        .map(|r| r.first().and_then(|t| parse_timestamp(t)))
        .collect();
    let timestamps_assumed = parsed.iter().any(Option::is_none);
    if timestamps_assumed {
        notes
            .push("Timestamps were not readable, so samples are taken as 60 seconds apart.".into());
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if !timestamps_assumed {
        order.sort_by_key(|i| parsed[*i]);
    }
    let times: Vec<i64> = if timestamps_assumed {
        (0..rows.len() as i64)
            .map(|i| i * ASSUMED_STEP_SECONDS)
            .collect()
    } else {
        order.iter().map(|i| parsed[*i].unwrap_or(0)).collect()
    };

    // Value columns: by header text, else by position (legacy: column 2 IOPS, column 3 bytes/s).
    let mut columns: Vec<Column> = Vec::new();
    let mut unclassified = Vec::new();
    for (c, h) in head.iter().enumerate().skip(1) {
        let kind = if has_header { classify(h) } else { None };
        match kind {
            Some(kind) => columns.push(Column {
                volume: volume_in(h),
                kind,
                values: Vec::new(),
            }),
            None => unclassified.push(c),
        }
    }
    let mut source: Vec<usize> = (1..head.len())
        .filter(|c| !unclassified.contains(c))
        .collect();
    if columns.is_empty() {
        let pos = [Kind::Iops, Kind::Throughput(1.0 / BYTES_PER_MIB)];
        for (c, kind) in unclassified.iter().zip(pos) {
            columns.push(Column {
                volume: None,
                kind,
                values: Vec::new(),
            });
            source.push(*c);
        }
        if columns.is_empty() {
            return Err(bad("No IOPS or throughput column was found"));
        }
        notes.push(
            "The headers were not recognised: column 2 is read as IOPS and column 3 as bytes per second."
                .into(),
        );
    }
    for (col, src) in columns.iter_mut().zip(&source) {
        col.values = order
            .iter()
            .map(|i| rows[*i].get(*src).and_then(|v| parse_number(v)))
            .collect();
    }

    // Group by volume label, keep first-seen order.
    let mut labels: Vec<Option<String>> = Vec::new();
    for c in &columns {
        if !labels.contains(&c.volume) {
            labels.push(c.volume.clone());
        }
    }
    let mut volumes = Vec::new();
    for label in labels {
        let group: Vec<&Column> = columns.iter().filter(|c| c.volume == label).collect();
        let build = |is_iops: bool| -> Option<SeriesReport> {
            let cols: Vec<&&Column> = group
                .iter()
                .filter(|c| matches!(c.kind, Kind::Iops) == is_iops)
                .collect();
            if cols.is_empty() {
                return None;
            }
            let (mut t, mut v) = (Vec::new(), Vec::new());
            for (row, time) in times.iter().enumerate() {
                let mut sum = None;
                for c in &cols {
                    if let Some(x) = c.values[row] {
                        let factor = match c.kind {
                            Kind::Throughput(f) => f,
                            Kind::Iops => 1.0,
                        };
                        sum = Some(sum.unwrap_or(0.0) + x * factor);
                    }
                }
                if let Some(x) = sum {
                    t.push(*time);
                    v.push(x);
                }
            }
            (!v.is_empty()).then(|| series_report(&t, &v))
        };
        let iops = build(true);
        let throughput = build(false);
        if iops.is_none() && throughput.is_none() {
            continue;
        }
        let recommendation = recommend(
            iops.as_ref().map(|s| &s.stats),
            throughput.as_ref().map(|s| &s.stats),
        );
        let label = label
            .map(|l| l.chars().take(MAX_LABEL).collect())
            .unwrap_or_else(|| "Imported series".to_owned());
        volumes.push(VolumeReport {
            label,
            iops,
            throughput,
            recommendation,
        });
    }
    if volumes.is_empty() {
        return Err(bad("The CSV has no numeric IOPS or throughput values"));
    }
    Ok(DiskAnalysis {
        rows: rows.len(),
        timestamps_assumed,
        volumes,
        notes,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// 101 one-minute samples. IOPS 100 except a 500 at index 10 and a 900 at index 50.
    /// Bytes/s is IOPS x 1,048,576 / 100 so throughput is IOPS / 100 MiB/s.
    fn sample() -> String {
        let mut s = String::from("Timestamp,IOPS,Throughput (bytes/s)\n");
        for i in 0..101_i64 {
            let iops = match i {
                10 => 500.0,
                50 => 900.0,
                _ => 100.0,
            };
            // 2025-12-10T10:00:00Z + i minutes, written as an ISO text.
            let (h, m) = (10 + i / 60, i % 60);
            s.push_str(&format!(
                "2025-12-10T{h:02}:{m:02}:00.000Z,{iops},{}\n",
                iops * BYTES_PER_MIB / 100.0
            ));
        }
        s
    }

    #[test]
    fn numbers_match_the_legacy_formula() {
        let a = analyze_csv(&sample()).unwrap();
        assert_eq!(a.rows, 101);
        assert!(!a.timestamps_assumed);
        let v = &a.volumes[0];
        let i = v.iops.as_ref().unwrap();
        assert_eq!(i.samples, 101);
        assert_eq!(i.stats.min, 100.0);
        assert_eq!(i.stats.max, 900.0);
        assert!((i.stats.mean - 11_300.0 / 101.0).abs() < 1e-9);
        // Sorted: 99 x 100, 500, 900. Rank of P99 is 99, which is the 500.
        assert_eq!(i.stats.p99, 500.0);
        // P95 rank 95 falls inside the run of 100s.
        assert_eq!(i.stats.p95, 100.0);
        assert!((i.stats.ceiling - 990.0).abs() < 1e-9);
        // Only the 900 is strictly above P99. It lasts until the next sample.
        assert_eq!(i.burst_count, 1);
        assert_eq!(i.bursts[0].duration_seconds, 60);
        let t = v.throughput.as_ref().unwrap();
        assert!((t.stats.max - 9.0).abs() < 1e-9);
        assert!((t.stats.p99 - 5.0).abs() < 1e-9);
    }

    #[test]
    fn open_burst_ends_at_the_last_sample() {
        let r = series_report(&[0, 60, 120, 180], &[1.0, 1.0, 1.0, 50.0]);
        assert_eq!(r.burst_count, 1);
        assert_eq!(r.bursts[0].start, 180);
        assert_eq!(r.bursts[0].duration_seconds, 0);
    }

    #[test]
    fn percentile_interpolates() {
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0, 5.0], 95.0), 4.8);
        assert_eq!(percentile(&[7.0], 99.0), 7.0);
    }

    #[test]
    fn recommendation_follows_the_ceiling() {
        let s = |c: f64| Stats {
            min: 0.0,
            max: c / 1.1,
            mean: 0.0,
            p95: 0.0,
            p99: 0.0,
            ceiling: c,
        };
        let r = recommend(Some(&s(990.0)), Some(&s(9.0))).unwrap();
        assert_eq!(
            (r.volume_type.as_str(), r.iops, r.throughput_mibps),
            ("gp3", 3000, 125)
        );
        let r = recommend(Some(&s(5050.0)), Some(&s(300.2))).unwrap();
        assert_eq!((r.iops, r.throughput_mibps), (5100, 301));
        assert_eq!(
            recommend(Some(&s(20_000.0)), None).unwrap().volume_type,
            "io2"
        );
        assert_eq!(
            recommend(Some(&s(100_000.0)), None).unwrap().volume_type,
            "io2 Block Express"
        );
        assert!(recommend(Some(&s(300_000.0)), None).is_none());
    }

    #[test]
    fn timestamps_in_several_formats() {
        let base = parse_timestamp("2025-12-10T10:00:00Z").unwrap();
        assert_eq!(parse_timestamp("2025-12-10 10:00:00"), Some(base));
        assert_eq!(parse_timestamp("2025-12-10T10:00:00.000Z"), Some(base));
        assert_eq!(parse_timestamp("2025-12-10T12:00:00+02:00"), Some(base));
        assert_eq!(parse_timestamp("2025-12-10T10:00"), Some(base));
        assert_eq!(parse_timestamp(&base.to_string()), Some(base));
        assert_eq!(parse_timestamp(&(base * 1000).to_string()), Some(base));
        assert_eq!(parse_timestamp("nonsense"), None);
        assert_eq!(base, 1_765_360_800);
    }

    #[test]
    fn headerless_file_uses_legacy_positions() {
        let a = analyze_csv("2025-12-10T10:00:00Z,100,1048576\n2025-12-10T10:01:00Z,200,2097152\n")
            .unwrap();
        assert_eq!(a.volumes[0].iops.as_ref().unwrap().stats.max, 200.0);
        assert_eq!(a.volumes[0].throughput.as_ref().unwrap().stats.max, 2.0);
        assert!(!a.notes.is_empty());
    }

    #[test]
    fn read_and_write_columns_are_summed_per_volume_and_units_converted() {
        let csv = "\"Time\";\"vol-0123456789abcdef0 Read IOPS\";\"vol-0123456789abcdef0 Write IOPS\";\"vol-0123456789abcdef0 Read MB/s\"\n\
                   2025-12-10 10:00:00;10;5;2\n2025-12-10 10:01:00;20;5;4\n";
        let a = analyze_csv(csv).unwrap();
        assert_eq!(a.volumes.len(), 1);
        assert_eq!(a.volumes[0].label, "vol-0123456789abcdef0");
        assert_eq!(a.volumes[0].iops.as_ref().unwrap().stats.max, 25.0);
        assert_eq!(a.volumes[0].throughput.as_ref().unwrap().stats.max, 4.0);
    }

    #[test]
    fn bad_input_is_refused_with_fixed_text() {
        assert!(analyze_csv("").is_err());
        assert!(analyze_csv("only one column\n1\n").is_err());
        assert!(analyze_csv("Time,Name\n2025-12-10T10:00:00Z,abc\n").is_err());
        let big = "a".repeat(MAX_CSV_BYTES + 1);
        assert!(analyze_csv(&big).is_err());
        let e = analyze_csv("Time,Secret\nx,y\n").unwrap_err();
        assert!(!e.user_message.contains("Secret"));
    }

    #[test]
    fn missing_samples_are_skipped() {
        let a = analyze_csv(
            "Time,IOPS\n2025-12-10T10:00:00Z,10\n2025-12-10T10:01:00Z,\n2025-12-10T10:02:00Z,30\n",
        )
        .unwrap();
        assert_eq!(a.volumes[0].iops.as_ref().unwrap().samples, 2);
    }
}
