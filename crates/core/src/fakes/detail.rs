//! Instance detail, Compute Optimizer, CloudFront and ACM state of `FakeAws`: call counts, error
//! injection keyed by operation name, and the demo data. The demo story of an instance depends on
//! the last hex digit of its ID, so every demo node shows one of the cases: a deprecated, a
//! current or a deregistered AMI, and a recommendation that is overprovisioned, not opted in,
//! optimized or missing.
use crate::domain::edge::{Certificate, Distribution, DomainValidation, Origin};
use crate::domain::instance_detail::{
    AmiInfo, BlockMapping, Eni, InstanceFacts, InstanceRecommendation, RecOption, SecurityGroup,
    SgRule, StatusChecks, SubnetInfo, VolumeDetail, VolumeRecommendation,
};
use crate::error::{AppError, ErrorKind};
use std::collections::{BTreeMap, BTreeSet};
use time::{Duration, OffsetDateTime};

#[derive(Default)]
pub(super) struct DetailState {
    /// Every `i-` ID is known (demo mode). Otherwise only `known`.
    pub demo_any: bool,
    pub known: BTreeSet<String>,
    pub errors: BTreeMap<&'static str, AppError>,
    pub calls: BTreeMap<&'static str, usize>,
    /// `Some(None)` makes every AMI lookup return nothing (deregistered).
    pub image_override: Option<Option<AmiInfo>>,
    /// `Some(None)` makes the recommendation call return nothing.
    pub rec_override: Option<Option<InstanceRecommendation>>,
}
impl DetailState {
    pub fn is_known(&self, id: &str) -> bool {
        id.starts_with("i-") && (self.demo_any || self.known.contains(id))
    }
}
#[derive(Default)]
pub(super) struct EdgeState {
    pub enabled: bool,
    pub errors: BTreeMap<&'static str, AppError>,
    pub calls: BTreeMap<&'static str, usize>,
}

/// The last hex digit of an ID as a number, 0 when it is not one.
fn digit(id: &str) -> u32 {
    id.chars().last().and_then(|c| c.to_digit(16)).unwrap_or(0)
}
fn s(v: &str) -> String {
    v.to_owned()
}
fn tail(id: &str) -> &str {
    id.strip_prefix("i-")
        .unwrap_or(id)
        .get(1..)
        .unwrap_or_default()
}

pub(super) fn demo_facts(id: &str) -> InstanceFacts {
    let d = digit(id);
    let t = tail(id);
    let now = OffsetDateTime::now_utc().unix_timestamp();
    InstanceFacts {
        id: s(id),
        state: s("running"),
        instance_type: s("m5.large"),
        platform_details: Some(s("Linux/UNIX")),
        architecture: Some(s("x86_64")),
        launch_time: Some(now - 40 * 86_400),
        availability_zone: Some(s("eu-west-1a")),
        tenancy: Some(s("default")),
        image_id: Some(format!("ami-0demo{}00000000", d % 3)),
        key_name: Some(s("demo-key")),
        ebs_optimized: true,
        tags: vec![
            (s("Name"), format!("demo-{id}")),
            (
                s("Env"),
                s(if d.is_multiple_of(2) { "dev" } else { "stage" }),
            ),
        ],
        root_device_name: Some(s("/dev/xvda")),
        block_devices: vec![
            BlockMapping {
                device: s("/dev/xvda"),
                volume_id: format!("vol-0{t}"),
                delete_on_termination: Some(true),
            },
            BlockMapping {
                device: s("/dev/sdf"),
                volume_id: format!("vol-1{t}"),
                delete_on_termination: Some(false),
            },
            BlockMapping {
                device: s("/dev/sdg"),
                volume_id: format!("vol-2{t}"),
                delete_on_termination: Some(false),
            },
        ],
        instance_profile_arn: Some(s("arn:aws:iam::123456789012:instance-profile/demo-profile")),
        security_groups: vec![(s("sg-0demo0000000000a"), s("demo-web"))],
        imds_tokens: Some(s(if d.is_multiple_of(2) {
            "required"
        } else {
            "optional"
        })),
        imds_hop_limit: Some(if d.is_multiple_of(2) { 1 } else { 2 }),
        imds_endpoint: Some(s("enabled")),
        vpc_id: Some(s("vpc-0demo0000000000a")),
        subnet_id: Some(s("subnet-0demo000000000a1")),
        private_ip: Some(format!("10.0.1.{}", d + 10)),
        private_dns: Some(format!("ip-10-0-1-{}.eu-west-1.compute.internal", d + 10)),
        public_ip: Some(format!("203.0.113.{}", d + 10)),
        public_dns: Some(format!(
            "ec2-203-0-113-{}.eu-west-1.compute.example.test",
            d + 10
        )),
        source_dest_check: Some(true),
        enis: vec![Eni {
            id: format!("eni-0demo{t}"),
            description: Some(s("Primary network interface")),
            subnet_id: Some(s("subnet-0demo000000000a1")),
            private_ips: vec![format!("10.0.1.{}", d + 10)],
            public_ip: Some(format!("203.0.113.{}", d + 10)),
            security_groups: vec![s("sg-0demo0000000000a")],
            device_index: 0,
            status: Some(s("in-use")),
        }],
        monitoring: Some(s(if d.is_multiple_of(2) {
            "disabled"
        } else {
            "enabled"
        })),
    }
}
pub(super) fn demo_volume_details(id: &str) -> Vec<VolumeDetail> {
    let t = tail(id);
    let vol = |p: u8, dev: &str, size, ty: &str, iops, tp, enc, kms: Option<&str>| VolumeDetail {
        id: format!("vol-{p}{t}"),
        device: Some(s(dev)),
        size_gib: size,
        volume_type: s(ty),
        iops,
        throughput_mibps: tp,
        encrypted: enc,
        kms_key_id: kms.map(s),
        delete_on_termination: None,
        state: s("in-use"),
    };
    vec![
        vol(
            0,
            "/dev/xvda",
            30,
            "gp3",
            Some(3000),
            Some(125),
            true,
            Some("arn:aws:kms:eu-west-1:123456789012:key/1234abcd-12ab-34cd-56ef-1234567890ab"),
        ),
        vol(
            1,
            "/dev/sdf",
            200,
            "io2",
            Some(6000),
            None,
            true,
            Some("alias/aws/ebs"),
        ),
        vol(2, "/dev/sdg", 500, "gp2", Some(1500), None, false, None),
    ]
}
pub(super) fn demo_image(image_id: &str) -> Option<AmiInfo> {
    let d = image_id
        .strip_prefix("ami-0demo")
        .and_then(|r| r.get(..1))
        .and_then(|c| c.parse::<u32>().ok())?;
    if d == 2 {
        // Deregistered: DescribeImages no longer returns it.
        return None;
    }
    let deprecated = d == 0;
    Some(AmiInfo {
        image_id: s(image_id),
        name: Some(s("amzn2-ami-hvm-2.0.20230101.0-x86_64-gp2")),
        description: Some(s("Amazon Linux 2 AMI 2.0.20230101.0 x86_64 HVM gp2")),
        owner_id: Some(s("137112412989")),
        owner_alias: Some(s("amazon")),
        created: Some(s("2023-01-10T10:00:00.000Z")),
        platform_details: Some(s("Linux/UNIX")),
        architecture: Some(s("x86_64")),
        state: Some(s("available")),
        deprecation_time: deprecated.then(|| OffsetDateTime::now_utc() - Duration::days(30)),
        public: true,
        instance_store: vec![s("/dev/sdb (ephemeral0)")],
    })
}
pub(super) fn demo_groups(ids: &[String]) -> Vec<SecurityGroup> {
    ids.iter()
        .map(|id| SecurityGroup {
            id: id.clone(),
            name: s("demo-web"),
            description: Some(s("Web tier")),
            inbound: vec![
                SgRule {
                    protocol: s("TCP"),
                    ports: s("22"),
                    sources: vec![s("10.0.0.0/8")],
                    description: Some(s("SSH from the corporate range")),
                },
                SgRule {
                    protocol: s("TCP"),
                    ports: s("443"),
                    sources: vec![s("0.0.0.0/0"), s("::/0")],
                    description: Some(s("HTTPS")),
                },
            ],
            outbound: vec![SgRule {
                protocol: s("All"),
                ports: s("All"),
                sources: vec![s("0.0.0.0/0")],
                description: None,
            }],
        })
        .collect()
}
pub(super) fn demo_subnets(ids: &[String]) -> Vec<SubnetInfo> {
    ids.iter()
        .map(|id| SubnetInfo {
            id: id.clone(),
            cidr: Some(s("10.0.1.0/24")),
            availability_zone: Some(s("eu-west-1a")),
        })
        .collect()
}
pub(super) fn demo_addresses(id: &str) -> Vec<String> {
    if digit(id).is_multiple_of(2) {
        vec![format!("203.0.113.{}", digit(id) + 10)]
    } else {
        Vec::new()
    }
}
pub(super) fn demo_status() -> StatusChecks {
    StatusChecks {
        instance_status: s("ok"),
        system_status: s("ok"),
        events: Vec::new(),
    }
}
fn opt(rank: u32, ty: &str, risk: f64, cpu: &str, pct: f64, usd: f64) -> RecOption {
    RecOption {
        rank,
        instance_type: s(ty),
        performance_risk: Some(risk),
        projected: vec![format!("CPU MAXIMUM {cpu}%")],
        savings_percent: Some(pct),
        savings_monthly: Some(usd),
        savings_currency: Some(s("USD")),
    }
}
/// `Ok(Some)` for an overprovisioned or an optimized instance, `Err` for the account that is not
/// opted in, `Ok(None)` for no recommendation yet.
pub(super) fn demo_recommendation(id: &str) -> Result<Option<InstanceRecommendation>, AppError> {
    match digit(id) % 4 {
        0 => Ok(Some(InstanceRecommendation {
            finding: s("Overprovisioned"),
            reasons: vec![s("CPUOverprovisioned"), s("EBSIOPSOverprovisioned")],
            current_type: s("m5.large"),
            utilization: vec![s("CPU MAXIMUM 12.0%"), s("MEMORY MAXIMUM 18.5%")],
            lookback_days: Some(14.0),
            last_refresh: Some(s("2026-12-10T03:00:00Z")),
            options: vec![
                opt(1, "m5.medium", 1.0, "24.0", 50.0, 34.56),
                opt(2, "t3.large", 2.0, "22.5", 13.4, 9.27),
                opt(3, "m5a.large", 1.0, "13.2", 9.8, 6.77),
            ],
        })),
        1 => Err(AppError::new(
            ErrorKind::Unsupported,
            "Compute Optimizer is not enabled for this account",
            "code=OptInRequiredException",
            true,
        )),
        2 => Ok(Some(InstanceRecommendation {
            finding: s("Optimized"),
            reasons: Vec::new(),
            current_type: s("m5.large"),
            utilization: vec![s("CPU MAXIMUM 61.0%")],
            lookback_days: Some(14.0),
            last_refresh: Some(s("2026-12-10T03:00:00Z")),
            options: vec![opt(1, "m5.large", 1.0, "61.0", 0.0, 0.0)],
        })),
        _ => Ok(None),
    }
}
pub(super) fn demo_volume_recommendations(arns: &[String]) -> Vec<VolumeRecommendation> {
    arns.iter()
        .filter_map(|a| {
            let id = a.rsplit('/').next()?;
            id.starts_with("vol-2").then(|| VolumeRecommendation {
                volume_id: s(id),
                finding: s("NotOptimized"),
                current: s("gp2, 500 GiB, 1500 IOPS"),
                options: vec![s(
                    "gp3, 500 GiB, 3000 IOPS, 125 MiB/s (performance risk: very low)",
                )],
                last_refresh: Some(s("2026-12-10T03:00:00Z")),
            })
        })
        .collect()
}

const CERT_US: &str = "11111111-1111-4111-8111-111111111111";
const CERT_EXPIRING: &str = "22222222-2222-4222-8222-222222222222";
const CERT_OK: &str = "33333333-3333-4333-8333-333333333333";
const CERT_PENDING: &str = "44444444-4444-4444-8444-444444444444";

fn cert_arn(region: &str, id: &str) -> String {
    format!("arn:aws:acm:{region}:123456789012:certificate/{id}")
}
pub(super) fn demo_certificates(region: &str) -> Vec<Certificate> {
    let now = OffsetDateTime::now_utc();
    let dv = |d: &str, status: &str| DomainValidation {
        domain: s(d),
        method: Some(s("DNS")),
        status: Some(s(status)),
    };
    let mut out = vec![
        Certificate {
            arn: cert_arn(region, CERT_EXPIRING),
            region: s(region),
            domain: s("api.example.test"),
            sans: vec![s("api.example.test"), s("api2.example.test")],
            status: s("ISSUED"),
            cert_type: s("Amazon issued"),
            key_algorithm: Some(s("RSA-2048")),
            in_use_by: vec![s(
                "arn:aws:elasticloadbalancing:eu-west-1:123456789012:loadbalancer/app/demo/abc123",
            )],
            in_use: true,
            issued_at: Some(now - Duration::days(355)),
            not_after: Some(now + Duration::days(10) + Duration::hours(2)),
            renewal_eligibility: Some(s("ELIGIBLE")),
            renewal_status: Some(s("PENDING_AUTO_RENEWAL")),
            failure_reason: None,
            validations: vec![
                dv("api.example.test", "SUCCESS"),
                dv("api2.example.test", "SUCCESS"),
            ],
        },
        Certificate {
            arn: cert_arn(region, CERT_OK),
            region: s(region),
            domain: s("*.corp.example.test"),
            sans: vec![s("*.corp.example.test")],
            status: s("ISSUED"),
            cert_type: s("Imported"),
            key_algorithm: Some(s("EC-prime256v1")),
            in_use_by: Vec::new(),
            in_use: false,
            issued_at: Some(now - Duration::days(165)),
            not_after: Some(now + Duration::days(200) + Duration::hours(2)),
            renewal_eligibility: Some(s("INELIGIBLE")),
            renewal_status: None,
            failure_reason: None,
            validations: Vec::new(),
        },
        Certificate {
            arn: cert_arn(region, CERT_PENDING),
            region: s(region),
            domain: s("new.example.test"),
            sans: vec![s("new.example.test")],
            status: s("PENDING_VALIDATION"),
            cert_type: s("Amazon issued"),
            key_algorithm: Some(s("RSA-2048")),
            in_use_by: Vec::new(),
            in_use: false,
            issued_at: None,
            not_after: None,
            renewal_eligibility: Some(s("INELIGIBLE")),
            renewal_status: None,
            failure_reason: None,
            validations: vec![dv("new.example.test", "PENDING_VALIDATION")],
        },
    ];
    if region == "us-east-1" {
        out.push(Certificate {
            arn: cert_arn(region, CERT_US),
            region: s(region),
            domain: s("www.example.test"),
            sans: vec![s("www.example.test"), s("cdn.example.test")],
            status: s("ISSUED"),
            cert_type: s("Amazon issued"),
            key_algorithm: Some(s("RSA-2048")),
            in_use_by: vec![s(
                "arn:aws:cloudfront::123456789012:distribution/E1DEMOAAAAAAAA",
            )],
            in_use: true,
            issued_at: Some(now - Duration::days(65)),
            not_after: Some(now + Duration::days(300) + Duration::hours(2)),
            renewal_eligibility: Some(s("ELIGIBLE")),
            renewal_status: None,
            failure_reason: None,
            validations: vec![
                dv("www.example.test", "SUCCESS"),
                dv("cdn.example.test", "SUCCESS"),
            ],
        });
    }
    out
}
pub(super) fn demo_distributions() -> Vec<Distribution> {
    vec![
        Distribution {
            id: s("E1DEMOAAAAAAAA"),
            arn: s("arn:aws:cloudfront::123456789012:distribution/E1DEMOAAAAAAAA"),
            domain_name: s("d111111abcdef8.cloudfront.example.test"),
            aliases: vec![s("www.example.test"), s("cdn.example.test")],
            status: s("Deployed"),
            enabled: true,
            origins: vec![
                Origin {
                    domain: s("demo-assets.s3.eu-west-1.amazonaws.com"),
                    kind: s("S3"),
                },
                Origin {
                    domain: s("alb-demo.eu-west-1.elb.amazonaws.com"),
                    kind: s("Custom"),
                },
            ],
            viewer_protocol_policy: Some(s("redirect-to-https")),
            price_class: Some(s("PriceClass_100")),
            web_acl_id: Some(s(
                "arn:aws:wafv2:us-east-1:123456789012:global/webacl/demo/aaaa-bbbb",
            )),
            certificate: cert_arn("us-east-1", CERT_US),
            http_version: Some(s("http2and3")),
            last_modified: Some(s("2026-11-20T10:15:00Z")),
            comment: Some(s("Public site")),
        },
        Distribution {
            id: s("E2DEMOBBBBBBBB"),
            arn: s("arn:aws:cloudfront::123456789012:distribution/E2DEMOBBBBBBBB"),
            domain_name: s("d222222abcdef8.cloudfront.example.test"),
            aliases: Vec::new(),
            status: s("InProgress"),
            enabled: false,
            origins: vec![Origin {
                domain: s("legacy.example.test"),
                kind: s("Custom"),
            }],
            viewer_protocol_policy: Some(s("allow-all")),
            price_class: Some(s("PriceClass_All")),
            web_acl_id: None,
            certificate: s("CloudFront default certificate"),
            http_version: Some(s("http2")),
            last_modified: Some(s("2026-09-02T08:00:00Z")),
            comment: None,
        },
    ]
}
