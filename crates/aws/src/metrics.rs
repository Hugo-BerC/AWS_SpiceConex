//! `GetMetricData` (read client): every metric of a panel in one call, all pages of the answer.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_cloudwatch::types::{Dimension, Metric, MetricDataQuery, MetricStat, ScanBy};
use aws_smithy_types::DateTime;
use aws_types::region::Region;
use core::domain::metrics::{MetricQuery, MetricSeries};
use core::error::AppError;
use core::ports::Scope;

/// IAM actions of the metrics tab, for documentation. Not compared with `policies/` (owner
/// direction: no policy work in this change).
pub const METRICS_ACTIONS: &[&str] = &["cloudwatch:GetMetricData"];

const MAX_QUERIES: usize = 50;
const MAX_PAGES: usize = 5;

fn query(q: &MetricQuery, period: u32) -> Result<MetricDataQuery, AppError> {
    let period = i32::try_from(period).map_err(|_| AppError::validation("Invalid period"))?;
    let b = MetricDataQuery::builder().id(&q.id).label(&q.label);
    if let Some(expr) = &q.search {
        return Ok(b.expression(expr).return_data(true).build());
    }
    let mut metric = Metric::builder()
        .namespace(&q.namespace)
        .metric_name(&q.metric_name);
    for (k, v) in &q.dimensions {
        metric = metric.dimensions(Dimension::builder().name(k).value(v).build());
    }
    let stat = MetricStat::builder()
        .metric(metric.build())
        .period(period)
        .stat(q.stat)
        .build();
    Ok(b.metric_stat(stat).return_data(true).build())
}

impl SdkAws {
    pub(crate) async fn do_get_metric_data(
        &self,
        scope: &Scope<'_>,
        region: &str,
        queries: &[MetricQuery],
        start: i64,
        end: i64,
        period: u32,
    ) -> Result<Vec<MetricSeries>, AppError> {
        if queries.is_empty()
            || queries.len() > MAX_QUERIES
            || period == 0
            || !period.is_multiple_of(60)
        {
            return Err(AppError::validation("Invalid metric request"));
        }
        let built = queries
            .iter()
            .map(|q| query(q, period))
            .collect::<Result<Vec<_>, _>>()?;
        let config = self
            .sdk_config(scope)
            .into_builder()
            .region(Region::new(region.to_owned()))
            .build();
        let client = aws_sdk_cloudwatch::Client::new(&config);
        let mut out: Vec<MetricSeries> = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let page = client
                .get_metric_data()
                .set_metric_data_queries(Some(built.clone()))
                .start_time(DateTime::from_secs(start))
                .end_time(DateTime::from_secs(end))
                .scan_by(ScanBy::TimestampAscending)
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("cloudwatch:GetMetricData", &e))?;
            for r in page.metric_data_results() {
                let id = r.id().unwrap_or_default().to_owned();
                let label = r.label().unwrap_or_default().to_owned();
                let ts: Vec<i64> = r.timestamps().iter().map(DateTime::secs).collect();
                let vals: Vec<f64> = r.values().to_vec();
                // A result continues the series of an earlier page when id and label match.
                if let Some(s) = out
                    .iter_mut()
                    .find(|s| s.query_id == id && s.label == label)
                {
                    s.timestamps.extend(ts);
                    s.values.extend(vals);
                } else {
                    out.push(MetricSeries {
                        query_id: id,
                        label,
                        timestamps: ts,
                        values: vals,
                    });
                }
            }
            token = page.next_token().map(str::to_owned);
            if token.is_none() {
                break;
            }
        }
        Ok(out)
    }
}
