//! CloudWatch metrics of a resource (read-only `GetMetricData`). Pure code: which metrics each
//! resource kind shows, the query for each, the time ranges, the summary numbers and the console
//! URL. Names and values from AWS are untrusted text. The ids that go into a query are checked
//! against a closed character set, so no quote or brace can enter a search expression.
use crate::domain::region::Region;
use crate::error::AppError;

/// Largest id (an ACM certificate ARN is the longest).
pub const MAX_ID_CHARS: usize = 256;
/// Series kept per chart (a search expression can match many).
pub const MAX_SERIES_PER_CHART: usize = 4;
/// Points kept per series.
pub const MAX_POINTS: usize = 1500;
/// Region of the CloudFront and Route 53 metrics.
pub const GLOBAL_METRICS_REGION: &str = "us-east-1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricRange {
    Hour1,
    Hours6,
    Hours24,
    Days7,
}

impl MetricRange {
    pub fn parse(s: &str) -> Result<Self, AppError> {
        match s {
            "1h" => Ok(Self::Hour1),
            "6h" => Ok(Self::Hours6),
            "24h" => Ok(Self::Hours24),
            "7d" => Ok(Self::Days7),
            _ => Err(AppError::validation("Range must be 1h, 6h, 24h or 7d")),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hour1 => "1h",
            Self::Hours6 => "6h",
            Self::Hours24 => "24h",
            Self::Days7 => "7d",
        }
    }
    /// Length of the window in seconds.
    pub fn seconds(self) -> i64 {
        match self {
            Self::Hour1 => 3_600,
            Self::Hours6 => 6 * 3_600,
            Self::Hours24 => 24 * 3_600,
            Self::Days7 => 7 * 24 * 3_600,
        }
    }
    /// Period of one data point in seconds (a multiple of 60).
    pub fn period(self) -> u32 {
        match self {
            Self::Hour1 => 60,
            Self::Hours6 | Self::Hours24 => 300,
            Self::Days7 => 1_800,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricKind {
    Ec2,
    Rds,
    RdsCluster,
    Efs,
    Fsx,
    EcsService,
    CloudFront,
    Acm,
    Ebs,
    DynamoDb,
    S3,
}

impl MetricKind {
    pub fn parse(s: &str) -> Result<Self, AppError> {
        match s {
            "ec2" => Ok(Self::Ec2),
            "rds" => Ok(Self::Rds),
            "rds_cluster" => Ok(Self::RdsCluster),
            "efs" => Ok(Self::Efs),
            "fsx" => Ok(Self::Fsx),
            "ecs_service" => Ok(Self::EcsService),
            "cloudfront" => Ok(Self::CloudFront),
            "acm" => Ok(Self::Acm),
            "ebs" => Ok(Self::Ebs),
            "dynamodb" => Ok(Self::DynamoDb),
            "s3" => Ok(Self::S3),
            _ => Err(AppError::validation("Unknown resource kind for metrics")),
        }
    }
}

/// What to chart: a kind and its ids. `id2` is the ECS service name (`id` is the cluster name).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricTarget {
    pub kind: MetricKind,
    pub id: String,
    pub id2: Option<String>,
    /// Region of the resource. Ignored for CloudFront, which is always `us-east-1`.
    pub region: String,
}

/// One metric of a panel, ready for `GetMetricData`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricQuery {
    /// `m0`, `m1`, ...: the `Id` of the query.
    pub id: String,
    pub label: String,
    /// `percent`, `bytes`, `count`, `seconds`, `iops` or `none`: how the UI formats values.
    pub unit: &'static str,
    /// Hidden when AWS returns no data (a replica lag on a primary, an agent metric).
    pub optional: bool,
    /// A `SEARCH(...)` expression, or `None` for a plain metric.
    pub search: Option<String>,
    pub namespace: String,
    pub metric_name: String,
    pub stat: &'static str,
    pub dimensions: Vec<(String, String)>,
}

/// One time series AWS returned for a query.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MetricSeries {
    pub query_id: String,
    pub label: String,
    /// Unix seconds, ascending.
    pub timestamps: Vec<i64>,
    pub values: Vec<f64>,
}

/// Latest, minimum, maximum and average of a series. `None` when it has no points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    pub latest: f64,
    pub min: f64,
    pub max: f64,
    pub avg: f64,
}

pub fn summarize(values: &[f64]) -> Option<Summary> {
    let latest = *values.last()?;
    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return None;
    }
    let min = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let max = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    #[allow(clippy::cast_precision_loss)]
    let avg = finite.iter().sum::<f64>() / finite.len() as f64;
    Some(Summary {
        latest,
        min,
        max,
        avg,
    })
}

fn id_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID_CHARS
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/'))
}

/// Check a request and fix the region of the global kinds.
pub fn target(
    kind: &str,
    id: &str,
    id2: Option<&str>,
    region: &str,
) -> Result<MetricTarget, AppError> {
    let kind = MetricKind::parse(kind)?;
    if !id_ok(id) {
        return Err(AppError::validation("Invalid resource id for metrics"));
    }
    let id2 = match (kind, id2) {
        (MetricKind::EcsService, Some(s)) if id_ok(s) => Some(s.to_owned()),
        (MetricKind::EcsService, _) => {
            return Err(AppError::validation("An ECS service needs a service name"))
        }
        (_, _) => None,
    };
    let region = if kind == MetricKind::CloudFront {
        GLOBAL_METRICS_REGION.to_owned()
    } else {
        Region::parse(region)?.as_str().to_owned()
    };
    Ok(MetricTarget {
        kind,
        id: id.to_owned(),
        id2,
        region,
    })
}

struct Def {
    label: &'static str,
    unit: &'static str,
    namespace: &'static str,
    name: &'static str,
    stat: &'static str,
    optional: bool,
}

const fn d(
    label: &'static str,
    unit: &'static str,
    namespace: &'static str,
    name: &'static str,
    stat: &'static str,
    optional: bool,
) -> Def {
    Def {
        label,
        unit,
        namespace,
        name,
        stat,
        optional,
    }
}

const EC2: &[Def] = &[
    d(
        "CPU utilization",
        "percent",
        "AWS/EC2",
        "CPUUtilization",
        "Average",
        false,
    ),
    d("Network in", "bytes", "AWS/EC2", "NetworkIn", "Sum", false),
    d(
        "Network out",
        "bytes",
        "AWS/EC2",
        "NetworkOut",
        "Sum",
        false,
    ),
    d(
        "Status check failed",
        "count",
        "AWS/EC2",
        "StatusCheckFailed",
        "Maximum",
        false,
    ),
    d(
        "EBS read ops",
        "count",
        "AWS/EC2",
        "EBSReadOps",
        "Sum",
        true,
    ),
    d(
        "EBS write ops",
        "count",
        "AWS/EC2",
        "EBSWriteOps",
        "Sum",
        true,
    ),
];
const RDS: &[Def] = &[
    d(
        "CPU utilization",
        "percent",
        "AWS/RDS",
        "CPUUtilization",
        "Average",
        false,
    ),
    d(
        "Database connections",
        "count",
        "AWS/RDS",
        "DatabaseConnections",
        "Average",
        false,
    ),
    d(
        "Freeable memory",
        "bytes",
        "AWS/RDS",
        "FreeableMemory",
        "Average",
        false,
    ),
    d(
        "Free storage space",
        "bytes",
        "AWS/RDS",
        "FreeStorageSpace",
        "Average",
        true,
    ),
    d("Read IOPS", "iops", "AWS/RDS", "ReadIOPS", "Average", false),
    d(
        "Write IOPS",
        "iops",
        "AWS/RDS",
        "WriteIOPS",
        "Average",
        false,
    ),
    d(
        "Read latency",
        "seconds",
        "AWS/RDS",
        "ReadLatency",
        "Average",
        false,
    ),
    d(
        "Write latency",
        "seconds",
        "AWS/RDS",
        "WriteLatency",
        "Average",
        false,
    ),
    d(
        "Replica lag",
        "seconds",
        "AWS/RDS",
        "ReplicaLag",
        "Maximum",
        true,
    ),
];
const RDS_CLUSTER: &[Def] = &[
    d(
        "CPU utilization",
        "percent",
        "AWS/RDS",
        "CPUUtilization",
        "Average",
        false,
    ),
    d(
        "Database connections",
        "count",
        "AWS/RDS",
        "DatabaseConnections",
        "Average",
        false,
    ),
    d(
        "Freeable memory",
        "bytes",
        "AWS/RDS",
        "FreeableMemory",
        "Average",
        true,
    ),
    d("Read IOPS", "iops", "AWS/RDS", "ReadIOPS", "Average", true),
    d(
        "Write IOPS",
        "iops",
        "AWS/RDS",
        "WriteIOPS",
        "Average",
        true,
    ),
    d(
        "Read latency",
        "seconds",
        "AWS/RDS",
        "ReadLatency",
        "Average",
        true,
    ),
    d(
        "Write latency",
        "seconds",
        "AWS/RDS",
        "WriteLatency",
        "Average",
        true,
    ),
    d(
        "Replica lag",
        "seconds",
        "AWS/RDS",
        "AuroraReplicaLagMaximum",
        "Maximum",
        true,
    ),
];
const EFS: &[Def] = &[
    d(
        "Percent IO limit",
        "percent",
        "AWS/EFS",
        "PercentIOLimit",
        "Average",
        true,
    ),
    d(
        "Burst credit balance",
        "bytes",
        "AWS/EFS",
        "BurstCreditBalance",
        "Average",
        true,
    ),
    d(
        "Client connections",
        "count",
        "AWS/EFS",
        "ClientConnections",
        "Sum",
        false,
    ),
    d(
        "Metered IO bytes",
        "bytes",
        "AWS/EFS",
        "MeteredIOBytes",
        "Sum",
        false,
    ),
];
const FSX: &[Def] = &[
    d(
        "Data read bytes",
        "bytes",
        "AWS/FSx",
        "DataReadBytes",
        "Sum",
        false,
    ),
    d(
        "Data write bytes",
        "bytes",
        "AWS/FSx",
        "DataWriteBytes",
        "Sum",
        false,
    ),
    d(
        "Free storage capacity",
        "bytes",
        "AWS/FSx",
        "FreeStorageCapacity",
        "Average",
        true,
    ),
];
const ECS: &[Def] = &[
    d(
        "CPU utilization",
        "percent",
        "AWS/ECS",
        "CPUUtilization",
        "Average",
        false,
    ),
    d(
        "Memory utilization",
        "percent",
        "AWS/ECS",
        "MemoryUtilization",
        "Average",
        false,
    ),
];
const CLOUDFRONT: &[Def] = &[
    d(
        "Requests",
        "count",
        "AWS/CloudFront",
        "Requests",
        "Sum",
        false,
    ),
    d(
        "4xx error rate",
        "percent",
        "AWS/CloudFront",
        "4xxErrorRate",
        "Average",
        false,
    ),
    d(
        "5xx error rate",
        "percent",
        "AWS/CloudFront",
        "5xxErrorRate",
        "Average",
        false,
    ),
    d(
        "Bytes downloaded",
        "bytes",
        "AWS/CloudFront",
        "BytesDownloaded",
        "Sum",
        false,
    ),
];
const EBS: &[Def] = &[
    d(
        "Read ops",
        "count",
        "AWS/EBS",
        "VolumeReadOps",
        "Sum",
        false,
    ),
    d(
        "Write ops",
        "count",
        "AWS/EBS",
        "VolumeWriteOps",
        "Sum",
        false,
    ),
    d(
        "Read bytes",
        "bytes",
        "AWS/EBS",
        "VolumeReadBytes",
        "Sum",
        false,
    ),
    d(
        "Write bytes",
        "bytes",
        "AWS/EBS",
        "VolumeWriteBytes",
        "Sum",
        false,
    ),
    d(
        "Queue length",
        "count",
        "AWS/EBS",
        "VolumeQueueLength",
        "Average",
        false,
    ),
    d(
        "Idle time",
        "seconds",
        "AWS/EBS",
        "VolumeIdleTime",
        "Sum",
        false,
    ),
    d(
        "Burst balance",
        "percent",
        "AWS/EBS",
        "BurstBalance",
        "Average",
        true,
    ),
];
const DYNAMODB: &[Def] = &[
    d(
        "Consumed read capacity",
        "count",
        "AWS/DynamoDB",
        "ConsumedReadCapacityUnits",
        "Sum",
        false,
    ),
    d(
        "Consumed write capacity",
        "count",
        "AWS/DynamoDB",
        "ConsumedWriteCapacityUnits",
        "Sum",
        false,
    ),
    d(
        "Read throttle events",
        "count",
        "AWS/DynamoDB",
        "ReadThrottleEvents",
        "Sum",
        true,
    ),
    d(
        "Write throttle events",
        "count",
        "AWS/DynamoDB",
        "WriteThrottleEvents",
        "Sum",
        true,
    ),
];
/// Metrics found by a search expression: their dimension set has more keys than the resource
/// id (the DynamoDB operation, the S3 storage class) or none (the Region-wide UserErrors).
/// `{id}` and `{p}` are replaced by the checked id and the period.
struct SearchDef {
    label: &'static str,
    unit: &'static str,
    template: &'static str,
    optional: bool,
}
const DYNAMODB_SEARCH: &[SearchDef] = &[
    SearchDef {
        label: "Throttled requests by operation",
        unit: "count",
        template: "SEARCH('{AWS/DynamoDB,Operation,TableName} MetricName=\"ThrottledRequests\" TableName=\"{id}\"', 'Sum', {p})",
        optional: true,
    },
    SearchDef {
        label: "Successful request latency by operation",
        unit: "milliseconds",
        template: "SEARCH('{AWS/DynamoDB,Operation,TableName} MetricName=\"SuccessfulRequestLatency\" TableName=\"{id}\"', 'Average', {p})",
        optional: false,
    },
    SearchDef {
        label: "System errors by operation",
        unit: "count",
        template: "SEARCH('{AWS/DynamoDB,Operation,TableName} MetricName=\"SystemErrors\" TableName=\"{id}\"', 'Sum', {p})",
        optional: true,
    },
    SearchDef {
        label: "User errors (whole Region, not per table)",
        unit: "count",
        template: "SEARCH('{AWS/DynamoDB} MetricName=\"UserErrors\"', 'Sum', {p})",
        optional: true,
    },
];
const S3_SEARCH: &[SearchDef] = &[
    SearchDef {
        label: "Bucket size by storage class (daily)",
        unit: "bytes",
        template: "SEARCH('{AWS/S3,BucketName,StorageType} MetricName=\"BucketSizeBytes\" BucketName=\"{id}\"', 'Average', {p})",
        optional: false,
    },
    SearchDef {
        label: "Number of objects (daily)",
        unit: "count",
        template: "SEARCH('{AWS/S3,BucketName,StorageType} MetricName=\"NumberOfObjects\" BucketName=\"{id}\"', 'Average', {p})",
        optional: false,
    },
];
/// S3 storage metrics are daily: one point per day over at least 14 days.
pub const S3_PERIOD: u32 = 86_400;
pub const S3_MIN_WINDOW: i64 = 14 * 86_400;
const ACM: &[Def] = &[d(
    "Days to expiry",
    "count",
    "AWS/CertificateManager",
    "DaysToExpiry",
    "Minimum",
    false,
)];

fn dims(t: &MetricTarget) -> Vec<(String, String)> {
    let one = |k: &str| vec![(k.to_owned(), t.id.clone())];
    match t.kind {
        MetricKind::Ec2 => one("InstanceId"),
        MetricKind::Rds => one("DBInstanceIdentifier"),
        MetricKind::RdsCluster => one("DBClusterIdentifier"),
        MetricKind::Efs | MetricKind::Fsx => one("FileSystemId"),
        MetricKind::EcsService => vec![
            ("ClusterName".to_owned(), t.id.clone()),
            ("ServiceName".to_owned(), t.id2.clone().unwrap_or_default()),
        ],
        MetricKind::CloudFront => vec![
            ("DistributionId".to_owned(), t.id.clone()),
            ("Region".to_owned(), "Global".to_owned()),
        ],
        MetricKind::Acm => one("CertificateArn"),
        MetricKind::Ebs => one("VolumeId"),
        MetricKind::DynamoDb => one("TableName"),
        MetricKind::S3 => one("BucketName"),
    }
}

/// The queries of a panel, all in one `GetMetricData` call. For an instance, the CloudWatch agent
/// metrics are found with a search expression because their dimension set depends on the agent
/// configuration.
pub fn build_queries(t: &MetricTarget, period: u32) -> Vec<MetricQuery> {
    let defs = match t.kind {
        MetricKind::Ec2 => EC2,
        MetricKind::Rds => RDS,
        MetricKind::RdsCluster => RDS_CLUSTER,
        MetricKind::Efs => EFS,
        MetricKind::Fsx => FSX,
        MetricKind::EcsService => ECS,
        MetricKind::CloudFront => CLOUDFRONT,
        MetricKind::Acm => ACM,
        MetricKind::Ebs => EBS,
        MetricKind::DynamoDb => DYNAMODB,
        MetricKind::S3 => &[],
    };
    let dimensions = dims(t);
    let mut out: Vec<MetricQuery> = defs
        .iter()
        .enumerate()
        .map(|(i, def)| MetricQuery {
            id: format!("m{i}"),
            label: def.label.to_owned(),
            unit: def.unit,
            optional: def.optional,
            search: None,
            namespace: def.namespace.to_owned(),
            metric_name: def.name.to_owned(),
            stat: def.stat,
            dimensions: dimensions.clone(),
        })
        .collect();
    let searches: &[SearchDef] = match t.kind {
        MetricKind::DynamoDb => DYNAMODB_SEARCH,
        MetricKind::S3 => S3_SEARCH,
        _ => &[],
    };
    for s in searches {
        let i = out.len();
        out.push(MetricQuery {
            id: format!("m{i}"),
            label: s.label.to_owned(),
            unit: s.unit,
            optional: s.optional,
            search: Some(
                s.template
                    .replace("{id}", &t.id)
                    .replace("{p}", &period.to_string()),
            ),
            namespace: String::new(),
            metric_name: String::new(),
            stat: "Average",
            dimensions: Vec::new(),
        });
    }
    if t.kind == MetricKind::Ec2 {
        for (label, name) in [
            ("Memory used (CloudWatch agent)", "mem_used_percent"),
            ("Disk used (CloudWatch agent)", "disk_used_percent"),
        ] {
            let i = out.len();
            out.push(MetricQuery {
                id: format!("m{i}"),
                label: label.to_owned(),
                unit: "percent",
                optional: true,
                search: Some(format!(
                    "SEARCH('Namespace=\"CWAgent\" MetricName=\"{name}\" InstanceId=\"{}\"', 'Average', {period})",
                    t.id
                )),
                namespace: "CWAgent".to_owned(),
                metric_name: name.to_owned(),
                stat: "Average",
                dimensions: Vec::new(),
            });
        }
    }
    out
}

/// Region the metrics are read from.
pub fn metrics_region(t: &MetricTarget) -> &str {
    &t.region
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A CloudWatch console URL that searches the metrics of the resource. Copyable text only.
pub fn console_url(t: &MetricTarget) -> String {
    let region = &t.region;
    let host = if region.starts_with("cn-") {
        format!("{region}.console.amazonaws.cn")
    } else if region.starts_with("us-gov-") {
        format!("{region}.console.amazonaws-us-gov.com")
    } else {
        format!("{region}.console.aws.amazon.com")
    };
    let term = match &t.id2 {
        Some(s) => format!("{}%20{}", encode(&t.id), encode(s)),
        None => encode(&t.id),
    };
    format!("https://{host}/cloudwatch/home?region={region}#metricsV2:graph=~();query=~'{term}")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn t(kind: &str, id: &str) -> MetricTarget {
        target(kind, id, Some("web"), "eu-west-1").unwrap()
    }

    #[test]
    fn ranges_have_a_period_that_keeps_the_point_count_small() {
        for (s, secs, period) in [
            ("1h", 3_600, 60),
            ("6h", 21_600, 300),
            ("24h", 86_400, 300),
            ("7d", 604_800, 1_800),
        ] {
            let r = MetricRange::parse(s).unwrap();
            assert_eq!((r.seconds(), r.period()), (secs, period));
            assert_eq!(r.period() % 60, 0);
            assert!(r.seconds() / i64::from(r.period()) <= 1_500);
            assert_eq!(r.as_str(), s);
        }
        assert!(MetricRange::parse("30d").is_err());
    }

    #[test]
    fn ec2_queries_use_the_instance_dimension_and_search_the_agent_metrics() {
        let q = build_queries(&t("ec2", "i-0123456789abcdef0"), 300);
        assert_eq!(q[0].metric_name, "CPUUtilization");
        assert_eq!(
            q[0].dimensions,
            [("InstanceId".to_owned(), "i-0123456789abcdef0".to_owned())]
        );
        let ids: Vec<_> = q.iter().map(|x| x.id.as_str()).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
        let agent: Vec<_> = q.iter().filter(|x| x.search.is_some()).collect();
        assert_eq!(agent.len(), 2);
        assert!(agent.iter().all(|x| x.optional));
        assert!(agent[0]
            .search
            .as_deref()
            .unwrap()
            .contains("InstanceId=\"i-0123456789abcdef0\""));
    }

    #[test]
    fn every_kind_builds_its_dimensions() {
        let ecs = build_queries(&t("ecs_service", "prod"), 300);
        assert_eq!(
            ecs[0].dimensions,
            [
                ("ClusterName".to_owned(), "prod".to_owned()),
                ("ServiceName".to_owned(), "web".to_owned())
            ]
        );
        let cf = target("cloudfront", "E123ABC", None, "eu-west-1").unwrap();
        assert_eq!(cf.region, "us-east-1");
        let q = build_queries(&cf, 300);
        assert!(q[0]
            .dimensions
            .contains(&("Region".to_owned(), "Global".to_owned())));
        assert_eq!(
            build_queries(&t("rds", "db1"), 300)
                .iter()
                .find(|x| x.metric_name == "ReplicaLag")
                .map(|x| x.optional),
            Some(true)
        );
        assert_eq!(
            build_queries(&t("acm", "arn:aws:acm:eu-west-1:1:certificate/x"), 300)[0].stat,
            "Minimum"
        );
        let s3 = build_queries(&t("s3", "logs.example"), S3_PERIOD);
        assert_eq!(s3.len(), 2);
        assert!(s3[0]
            .search
            .as_deref()
            .unwrap()
            .contains("BucketName=\"logs.example\"', 'Average', 86400)"));
        let ddb = build_queries(&t("dynamodb", "orders"), 300);
        assert!(ddb.iter().any(|q| q
            .search
            .as_deref()
            .is_some_and(|s| s.contains("SuccessfulRequestLatency"))));
        assert_eq!(
            ddb[0].dimensions,
            [("TableName".to_owned(), "orders".to_owned())]
        );
        for k in ["efs", "fsx", "rds_cluster", "ebs"] {
            assert!(!build_queries(&t(k, "x-1"), 300).is_empty());
        }
    }

    #[test]
    fn a_request_is_checked_before_a_query_is_built() {
        assert!(target("ec2", "i-1'; DROP", None, "eu-west-1").is_err());
        assert!(target("ec2", "", None, "eu-west-1").is_err());
        assert!(target("ec2", "i-1", None, "nowhere").is_err());
        assert!(target("lambda", "x", None, "eu-west-1").is_err());
        assert!(target("ecs_service", "c", None, "eu-west-1").is_err());
        assert!(target("ec2", &"a".repeat(MAX_ID_CHARS + 1), None, "eu-west-1").is_err());
    }

    #[test]
    fn the_summary_ignores_non_finite_values() {
        let s = summarize(&[1.0, f64::NAN, 3.0, 2.0]).unwrap();
        assert_eq!((s.min, s.max, s.avg), (1.0, 3.0, 2.0));
        assert!(summarize(&[]).is_none());
        assert!(summarize(&[f64::NAN]).is_none());
    }

    #[test]
    fn the_console_url_names_the_region_and_encodes_the_id() {
        let u = console_url(&t("acm", "arn:aws:acm:eu-west-1:1:certificate/x"));
        assert!(u.starts_with(
            "https://eu-west-1.console.aws.amazon.com/cloudwatch/home?region=eu-west-1#"
        ));
        assert!(u.contains("arn%3Aaws%3Aacm"));
        let cf = target("cloudfront", "E1", None, "eu-west-1").unwrap();
        assert!(console_url(&cf).contains("region=us-east-1"));
    }
}
