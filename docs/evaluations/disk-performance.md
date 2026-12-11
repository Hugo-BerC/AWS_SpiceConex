# Evaluation: Disk performance analysis (B79)

Status: proposed, 2026-12-11. Decision: ADR-0016. Area: Performance. Size: M (phase 1: S to M, phase 2: S).

## What the user sees

A "Disk performance" screen. Phase 1: the user picks a CSV file and sees a baseline table (min, max and average of IOPS and throughput in MB/s), the recommended values (P95, P99 and the +10% ceiling) and a list of microbursts with start, end and duration. A "Suggested volume settings" block turns those numbers into values to set (volume type, IOPS, throughput). Phase 2: for a node picked in Fleet, the screen lists its attached volumes and fetches the same series itself, so no CSV is needed.

## The legacy formula (re-specified from `services/performance.py`, read-only reference, nothing copied)

Input columns are read by position: column 1 timestamp, column 2 IOPS, column 3 bytes per second. Rows where IOPS or bytes/s is not a number are dropped. If no row is left, the file is rejected.

- Throughput (MB/s) = bytes per second / 1,048,576.
- Baseline: minimum, maximum and mean of IOPS and of throughput.
- Recommended P95 and P99: percentile 95 and 99 of IOPS and of throughput, linear interpolation (the `numpy.percentile` default).
- Recommended ceiling: maximum x 1.1, for IOPS and throughput.
- Microburst: a run of consecutive samples strictly above the P99 value. It starts at the timestamp of the first sample above, ends at the timestamp of the first later sample at or below, and lasts the difference in seconds. A run still open at the end ends at the last timestamp. Computed separately for IOPS and for throughput.

Legacy dashboard series that produce the CSV (`services/ebs.py`, per volume, period 60 s, statistic Sum): IOPS when active = (VolumeReadOps + VolumeWriteOps) / (period - VolumeIdleTime); throughput when active = (VolumeReadBytes + VolumeWriteBytes) / (period - VolumeIdleTime). Only these two series are visible, so a widget CSV download carries a timestamp and two value columns. The unconstrained averages (divided by the full period) are hidden.

## Suggested volume settings (new, small)

Legacy stopped at the recommended numbers. This module adds a mapping, kept as a data table in the code: choose gp3 when the P99 and ceiling fit its limits, otherwise io2 or flag "above gp3 limits"; round IOPS and throughput up from the ceiling. The limits per volume type are read from the EBS documentation when the feature is built and stored with the source URL. They are not restated here.

## AWS service and read-only calls

- Phase 1: none. The CSV is read locally.
- Phase 2: EC2 `DescribeVolumes` (filter by attachment instance), CloudWatch `GetMetricData` with the metric math above.
- Not rebuilt: `PutDashboard` (a write). The user who wants a dashboard keeps using the legacy one or the console.

## New SDK crates

Phase 1: none. Phase 2: `aws-sdk-cloudwatch` (EC2 is already present).

## UI placement

New rail entry "Disk performance" under the Performance area. Same context bar. Phase 1 works without a loaded fleet but the screen still shows the context, and a context change clears the result. Results use the existing table styles and themes. The file is chosen through a Tauri file dialog limited to `.csv` and read in the backend, so the UI never gets a path to read arbitrary files. File content is parsed in `core` as pure code.

## Demo mode

A bundled synthetic CSV (about 1,440 rows, one day at one-minute samples, with two bursts) and, in phase 2, two fake volumes with generated series. Values are fixtures, no real account data.

## Open questions

1. **Exact CSV as downloaded from the legacy dashboard.** The legacy repo has no sample file and no header text in code, because the app reads columns by position and the file comes from CloudWatch's widget download. Please provide one real CSV (values may be edited) or confirm that the CloudWatch widget download is the source, so the importer can check the header text, the timestamp format and the number of columns, and also accept a file with extra columns.
2. Should the suggested settings stop at gp3 and io2, or include st1 and sc1?
