//! Display structs of the Metrics tab. Labels came from AWS and go through `redact_name`.
//! Numbers are `f64` so the generated types are plain `number`.
use serde::{Deserialize, Serialize};
use spice_core::domain::metrics::Summary;
use spice_core::redact::redact_name;
use spice_core::services::metrics::{ChartView, MetricsView, SeriesView};
use ts_rs::TS;

/// What to chart. `kind` is one of the closed list in `core::domain::metrics`. `id2` is the ECS
/// service name (`id` is the cluster). `region` is the resource Region, default the context's.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct MetricsRequest {
    pub kind: String,
    pub id: String,
    pub id2: Option<String>,
    pub region: Option<String>,
    /// `1h`, `6h`, `24h` or `7d`.
    pub range: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct MetricSeriesDto {
    pub label: String,
    /// Unix seconds.
    pub times: Vec<f64>,
    pub values: Vec<f64>,
    pub latest: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub avg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct MetricChartDto {
    pub label: String,
    /// `percent`, `bytes`, `count`, `seconds`, `iops` or `none`.
    pub unit: String,
    pub series: Vec<MetricSeriesDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct MetricsDto {
    pub range: String,
    pub region: String,
    pub period_seconds: u32,
    pub start: f64,
    pub end: f64,
    pub console_url: String,
    pub charts: Vec<MetricChartDto>,
    pub denied: Option<String>,
    pub no_data: bool,
}

#[allow(clippy::cast_precision_loss)]
fn f(n: i64) -> f64 {
    n as f64
}

impl From<&SeriesView> for MetricSeriesDto {
    fn from(s: &SeriesView) -> Self {
        let sum: Option<Summary> = s.summary;
        Self {
            label: redact_name(&s.label),
            times: s.points.iter().map(|p| f(p.0)).collect(),
            values: s.points.iter().map(|p| p.1).collect(),
            latest: sum.map(|x| x.latest),
            min: sum.map(|x| x.min),
            max: sum.map(|x| x.max),
            avg: sum.map(|x| x.avg),
        }
    }
}

impl From<&ChartView> for MetricChartDto {
    fn from(c: &ChartView) -> Self {
        Self {
            label: redact_name(&c.label),
            unit: c.unit.clone(),
            series: c.series.iter().map(MetricSeriesDto::from).collect(),
        }
    }
}

impl From<&MetricsView> for MetricsDto {
    fn from(v: &MetricsView) -> Self {
        Self {
            range: v.range.clone(),
            region: v.region.clone(),
            period_seconds: v.period_seconds,
            start: f(v.start),
            end: f(v.end),
            console_url: v.console_url.clone(),
            charts: v.charts.iter().map(MetricChartDto::from).collect(),
            denied: v.denied.clone(),
            no_data: v.no_data,
        }
    }
}
