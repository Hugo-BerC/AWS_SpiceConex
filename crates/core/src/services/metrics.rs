//! `MetricsService`: the Metrics tab of a resource (read-only, Inspect class, no audit record).
//! One `GetMetricData` call per panel. A refused call or an empty answer becomes a message for
//! that tab only.
use super::context::ContextService;
use crate::domain::metrics::{
    build_queries, console_url, metrics_region, summarize, target, MetricKind, MetricRange,
    MetricSeries, Summary, MAX_POINTS, MAX_SERIES_PER_CHART, S3_MIN_WINDOW, S3_PERIOD,
};
use crate::error::{AppError, ErrorKind};
use crate::ports::{AuditSink, AwsApi, Clock, CredentialSource};
use std::sync::Arc;

/// One line of a chart.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesView {
    pub label: String,
    /// `(unix seconds, value)`, ascending.
    pub points: Vec<(i64, f64)>,
    pub summary: Option<Summary>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartView {
    pub label: String,
    pub unit: String,
    pub series: Vec<SeriesView>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MetricsView {
    pub range: String,
    pub region: String,
    pub period_seconds: u32,
    pub start: i64,
    pub end: i64,
    pub console_url: String,
    pub charts: Vec<ChartView>,
    /// Set when AWS refused the call. The tab shows it instead of charts.
    pub denied: Option<String>,
    /// Set when the call worked and no metric has data in the range.
    pub no_data: bool,
}

pub struct MetricsService<A, C, S, K> {
    ctx: Arc<ContextService<A, C, S, K>>,
    aws: Arc<A>,
    clock: Arc<K>,
}

fn series_view(s: &MetricSeries) -> SeriesView {
    let points: Vec<(i64, f64)> = s
        .timestamps
        .iter()
        .copied()
        .zip(s.values.iter().copied())
        .filter(|(_, v)| v.is_finite())
        .take(MAX_POINTS)
        .collect();
    let values: Vec<f64> = points.iter().map(|p| p.1).collect();
    SeriesView {
        label: s.label.clone(),
        summary: summarize(&values),
        points,
    }
}

impl<A: AwsApi, C: CredentialSource, S: AuditSink, K: Clock> MetricsService<A, C, S, K> {
    pub fn new(ctx: Arc<ContextService<A, C, S, K>>, aws: Arc<A>, clock: Arc<K>) -> Self {
        Self { ctx, aws, clock }
    }

    /// Metrics of one resource over `range`. `region` is the resource's Region (the context
    /// Region when the caller has none).
    pub async fn panel(
        &self,
        kind: &str,
        id: &str,
        id2: Option<&str>,
        region: Option<&str>,
        range: &str,
    ) -> Result<MetricsView, AppError> {
        let range = MetricRange::parse(range)?;
        let mut session = self.ctx.session().await?;
        let region = match region {
            Some(r) => r.to_owned(),
            // A bucket's metrics are in the bucket's Region, which the list may not know.
            None if kind == "s3" => {
                crate::domain::s3::validate_bucket_name(id)?;
                self.aws.s3_bucket_region(&session.scope(), id).await?
            }
            None => session.context.region.as_str().to_owned(),
        };
        let tgt = target(kind, id, id2, &region)?;
        // S3 storage metrics are written once a day.
        let (period, window) = if tgt.kind == MetricKind::S3 {
            (S3_PERIOD, range.seconds().max(S3_MIN_WINDOW))
        } else {
            (range.period(), range.seconds())
        };
        let queries = build_queries(&tgt, period);
        let end = self.clock.now().unix_timestamp();
        let start = end - window;
        let mut r = self
            .aws
            .get_metric_data(
                &session.scope(),
                metrics_region(&tgt),
                &queries,
                start,
                end,
                period,
            )
            .await;
        if !session.is_current() {
            return Err(AppError::cancelled());
        }
        if r.as_ref()
            .is_err_and(|e| e.kind == ErrorKind::CredentialError)
        {
            session = self.ctx.refresh().await?;
            r = self
                .aws
                .get_metric_data(
                    &session.scope(),
                    metrics_region(&tgt),
                    &queries,
                    start,
                    end,
                    period,
                )
                .await;
            if !session.is_current() {
                return Err(AppError::cancelled());
            }
        }
        let mut view = MetricsView {
            range: range.as_str().to_owned(),
            region: tgt.region.clone(),
            period_seconds: period,
            start,
            end,
            console_url: console_url(&tgt),
            ..MetricsView::default()
        };
        let series = match r {
            Ok(s) => s,
            Err(e) if e.kind == ErrorKind::AccessDenied => {
                view.denied = Some(
                    "Access denied: this identity cannot call cloudwatch:GetMetricData".to_owned(),
                );
                return Ok(view);
            }
            Err(e) => return Err(e),
        };
        for q in &queries {
            let lines: Vec<SeriesView> = series
                .iter()
                .filter(|s| s.query_id == q.id)
                .map(series_view)
                .filter(|s| !s.points.is_empty())
                .take(MAX_SERIES_PER_CHART)
                .collect();
            if lines.is_empty() && q.optional {
                continue;
            }
            view.charts.push(ChartView {
                label: q.label.clone(),
                unit: q.unit.to_owned(),
                series: lines,
            });
        }
        view.no_data = view.charts.iter().all(|c| c.series.is_empty());
        crate::applog::info(
            "metrics",
            &format!(
                "{kind} range={} charts={} no_data={}",
                view.range,
                view.charts.len(),
                view.no_data
            ),
        );
        Ok(view)
    }
}

#[cfg(all(test, feature = "fakes"))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::domain::patterns::ContextPatterns;
    use crate::fakes::{FakeAws, FakeClock, FakeCredentials, MemoryAudit};
    use crate::ports::{Identity, ProfileInfo, ProfileKind};
    use crate::services::audit::AuditService;
    type Svc = MetricsService<FakeAws, FakeCredentials, MemoryAudit, FakeClock>;
    async fn setup() -> (Svc, Arc<FakeAws>) {
        let aws = Arc::new(FakeAws::new(Identity {
            account_id: "123456789012".into(),
            principal_arn: "arn:aws:sts::123456789012:assumed-role/Dev/alice".into(),
        }));
        let sink = Arc::new(MemoryAudit::new());
        let clock = Arc::new(FakeClock::new(time::OffsetDateTime::now_utc()));
        let audit = Arc::new(AuditService::new(sink.clone(), clock.clone()));
        let creds = Arc::new(FakeCredentials::new(vec![ProfileInfo {
            name: "dev".into(),
            kind: ProfileKind::Sso,
        }]));
        let ctx = Arc::new(ContextService::new(
            aws.clone(),
            creds,
            audit,
            clock.clone(),
            ContextPatterns::default(),
        ));
        ctx.select_context("dev", "eu-west-1").await.unwrap();
        (MetricsService::new(ctx, aws.clone(), clock), aws)
    }

    #[tokio::test]
    async fn one_call_per_panel_with_summaries_and_hidden_empty_optionals() {
        let (svc, aws) = setup().await;
        let v = svc.panel("rds", "db-1", None, None, "24h").await.unwrap();
        let calls = aws.metric_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "eu-west-1");
        assert_eq!(calls[0].2, 300);
        assert_eq!(v.end - v.start, 86_400);
        // ReplicaLag has no data in the fake (a primary), so the optional chart is hidden.
        assert!(v.charts.iter().all(|c| c.label != "Replica lag"));
        let cpu = &v.charts[0];
        assert_eq!(cpu.label, "CPU utilization");
        let s = cpu.series[0].summary.unwrap();
        assert!(s.min <= s.avg && s.avg <= s.max);
        assert!(!v.no_data && v.denied.is_none());
        assert!(v.console_url.contains("region=eu-west-1"));
    }

    #[tokio::test]
    async fn s3_reads_daily_points_in_the_bucket_region() {
        let (svc, aws) = setup().await;
        aws.use_demo_data_stores();
        let v = svc
            .panel("s3", "demo-site-us", None, None, "1h")
            .await
            .unwrap();
        let calls = aws.metric_calls();
        assert_eq!(calls[0].0, "us-east-1");
        assert_eq!(calls[0].2, 86_400);
        assert_eq!(v.end - v.start, 14 * 86_400);
    }

    #[tokio::test]
    async fn cloudfront_reads_us_east_1() {
        let (svc, aws) = setup().await;
        svc.panel("cloudfront", "E1AAA", None, None, "1h")
            .await
            .unwrap();
        assert_eq!(aws.metric_calls()[0].0, "us-east-1");
    }

    #[tokio::test]
    async fn access_denied_and_no_data_are_messages_for_the_tab() {
        let (svc, aws) = setup().await;
        aws.set_metrics_empty(true);
        let v = svc
            .panel("ec2", "i-0123456789abcdef0", None, None, "1h")
            .await
            .unwrap();
        assert!(v.no_data);
        aws.set_metrics_error(Some(AppError::access_denied(
            "cloudwatch:GetMetricData",
            "no",
        )));
        let v = svc
            .panel("ec2", "i-0123456789abcdef0", None, None, "1h")
            .await
            .unwrap();
        assert!(v.denied.unwrap().contains("cloudwatch:GetMetricData"));
        assert!(v.charts.is_empty());
    }

    #[tokio::test]
    async fn bad_input_is_refused_before_any_call() {
        let (svc, aws) = setup().await;
        assert!(svc.panel("ec2", "i-1", None, None, "30d").await.is_err());
        assert!(svc.panel("ec2", "i-1')", None, None, "1h").await.is_err());
        assert!(svc
            .panel("ecs_service", "prod", None, None, "1h")
            .await
            .is_err());
        assert!(aws.metric_calls().is_empty());
    }
}
