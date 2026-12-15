//! Display structs of the instance detail panel and the Compute Optimizer recommendations. Every
//! text came from AWS and goes through `redact_name` here (service messages through `redact`).
use serde::Serialize;
use spice_core::domain::instance_detail::{
    AmiInfo, Eni, InstanceFacts, InstanceRecommendation, RecOption, SecurityGroup, SgRule,
    StatusChecks, SubnetInfo, VolumeDetail, VolumeRecommendation,
};
use spice_core::redact::{redact, redact_name};
use spice_core::services::disks::DashboardPreview;
use spice_core::services::instance_detail::{
    AmiView, DetailView, MonitoringView, NetworkView, Recommendations, SecurityView, StorageView,
};
use ts_rs::TS;

fn r(s: &str) -> String {
    redact_name(s)
}
fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact_name)
}
fn rv(v: &[String]) -> Vec<String> {
    v.iter().map(|s| redact_name(s)).collect()
}
fn iso(secs: i64) -> Option<String> {
    time::OffsetDateTime::from_unix_timestamp(secs)
        .ok()
        .and_then(|t| {
            t.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
}
fn iso_time(t: time::OffsetDateTime) -> Option<String> {
    t.format(&time::format_description::well_known::Rfc3339)
        .ok()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct TagDto {
    pub key: String,
    pub value: String,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SummaryDto {
    pub id: String,
    pub name: Option<String>,
    pub state: String,
    pub instance_type: String,
    pub platform: Option<String>,
    pub architecture: Option<String>,
    pub launch_time: Option<String>,
    pub availability_zone: Option<String>,
    pub tenancy: Option<String>,
    pub image_id: Option<String>,
    pub ebs_optimized: bool,
    pub tags: Vec<TagDto>,
}
impl From<&InstanceFacts> for SummaryDto {
    fn from(f: &InstanceFacts) -> Self {
        Self {
            id: r(&f.id),
            name: f.name().map(redact_name),
            state: r(&f.state),
            instance_type: r(&f.instance_type),
            platform: ro(&f.platform_details),
            architecture: ro(&f.architecture),
            launch_time: f.launch_time.and_then(iso),
            availability_zone: ro(&f.availability_zone),
            tenancy: ro(&f.tenancy),
            image_id: ro(&f.image_id),
            ebs_optimized: f.ebs_optimized,
            tags: f
                .tags
                .iter()
                .map(|(k, v)| TagDto {
                    key: r(k),
                    value: r(v),
                })
                .collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AmiDto {
    pub image_id: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub owner_id: Option<String>,
    pub owner_alias: Option<String>,
    pub created: Option<String>,
    pub platform: Option<String>,
    pub architecture: Option<String>,
    pub state: Option<String>,
    pub deprecation_time: Option<String>,
    pub deprecated: bool,
    pub deregistered: bool,
    pub public: bool,
}
impl From<&AmiView> for AmiDto {
    fn from(v: &AmiView) -> Self {
        let a: Option<&AmiInfo> = v.ami.as_ref();
        Self {
            image_id: ro(&v.image_id),
            name: a.and_then(|a| ro(&a.name)),
            description: a.and_then(|a| ro(&a.description)),
            owner_id: a.and_then(|a| ro(&a.owner_id)),
            owner_alias: a.and_then(|a| ro(&a.owner_alias)),
            created: a.and_then(|a| ro(&a.created)),
            platform: a.and_then(|a| ro(&a.platform_details)),
            architecture: a.and_then(|a| ro(&a.architecture)),
            state: a.and_then(|a| ro(&a.state)),
            deprecation_time: a.and_then(|a| a.deprecation_time).and_then(iso_time),
            deprecated: v.deprecated,
            deregistered: v.deregistered,
            public: a.is_some_and(|a| a.public),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VolumeDetailDto {
    pub id: String,
    pub device: Option<String>,
    pub size_gib: u32,
    pub volume_type: String,
    pub iops: Option<u32>,
    pub throughput_mibps: Option<u32>,
    pub encrypted: bool,
    pub kms_key_id: Option<String>,
    pub delete_on_termination: Option<bool>,
    pub state: String,
}
impl From<&VolumeDetail> for VolumeDetailDto {
    fn from(v: &VolumeDetail) -> Self {
        Self {
            id: r(&v.id),
            device: ro(&v.device),
            size_gib: v.size_gib,
            volume_type: r(&v.volume_type),
            iops: v.iops,
            throughput_mibps: v.throughput_mibps,
            encrypted: v.encrypted,
            kms_key_id: ro(&v.kms_key_id),
            delete_on_termination: v.delete_on_termination,
            state: r(&v.state),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct StorageDto {
    pub root_device: Option<String>,
    pub volumes: Vec<VolumeDetailDto>,
    pub instance_store: Vec<String>,
}
impl From<&StorageView> for StorageDto {
    fn from(s: &StorageView) -> Self {
        Self {
            root_device: ro(&s.root_device),
            volumes: s.volumes.iter().map(VolumeDetailDto::from).collect(),
            instance_store: rv(&s.instance_store),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SgRuleDto {
    pub protocol: String,
    pub ports: String,
    pub sources: Vec<String>,
    pub description: Option<String>,
    /// True when a source is `0.0.0.0/0` or `::/0`.
    pub open_to_world: bool,
}
impl From<&SgRule> for SgRuleDto {
    fn from(x: &SgRule) -> Self {
        Self {
            protocol: r(&x.protocol),
            ports: r(&x.ports),
            sources: rv(&x.sources),
            description: ro(&x.description),
            open_to_world: spice_core::domain::instance_detail::is_open_to_world(&x.sources),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SecurityGroupDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub inbound: Vec<SgRuleDto>,
    pub outbound: Vec<SgRuleDto>,
}
impl From<&SecurityGroup> for SecurityGroupDto {
    fn from(g: &SecurityGroup) -> Self {
        Self {
            id: r(&g.id),
            name: r(&g.name),
            description: ro(&g.description),
            inbound: g.inbound.iter().map(SgRuleDto::from).collect(),
            outbound: g.outbound.iter().map(SgRuleDto::from).collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SecurityDto {
    pub groups: Vec<SecurityGroupDto>,
    /// `id (name)` of every group, shown when the rules could not be read.
    pub group_ids: Vec<String>,
    pub instance_profile_arn: Option<String>,
    pub instance_profile_name: Option<String>,
    pub key_name: Option<String>,
    pub imds_tokens: Option<String>,
    pub imds_hop_limit: Option<u32>,
    pub imds_endpoint: Option<String>,
    pub encryption: Option<String>,
}
impl From<&SecurityView> for SecurityDto {
    fn from(s: &SecurityView) -> Self {
        Self {
            groups: s.groups.iter().map(SecurityGroupDto::from).collect(),
            group_ids: s
                .group_ids
                .iter()
                .map(|(id, name)| format!("{} ({})", r(id), r(name)))
                .collect(),
            instance_profile_arn: ro(&s.instance_profile_arn),
            instance_profile_name: ro(&s.instance_profile_name),
            key_name: ro(&s.key_name),
            imds_tokens: ro(&s.imds_tokens),
            imds_hop_limit: s.imds_hop_limit,
            imds_endpoint: ro(&s.imds_endpoint),
            encryption: s.encryption.as_deref().map(redact),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct EniDto {
    pub id: String,
    pub description: Option<String>,
    pub subnet_id: Option<String>,
    pub private_ips: Vec<String>,
    pub public_ip: Option<String>,
    pub security_groups: Vec<String>,
    pub device_index: u32,
    pub status: Option<String>,
}
impl From<&Eni> for EniDto {
    fn from(e: &Eni) -> Self {
        Self {
            id: r(&e.id),
            description: ro(&e.description),
            subnet_id: ro(&e.subnet_id),
            private_ips: rv(&e.private_ips),
            public_ip: ro(&e.public_ip),
            security_groups: rv(&e.security_groups),
            device_index: e.device_index,
            status: ro(&e.status),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct NetworkDto {
    pub vpc_id: Option<String>,
    pub subnet_id: Option<String>,
    pub subnet_cidr: Option<String>,
    pub private_ip: Option<String>,
    pub private_dns: Option<String>,
    pub public_ip: Option<String>,
    pub public_dns: Option<String>,
    pub source_dest_check: Option<bool>,
    pub elastic_ips: Vec<String>,
    pub enis: Vec<EniDto>,
}
impl From<&NetworkView> for NetworkDto {
    fn from(n: &NetworkView) -> Self {
        let subnet: Option<&SubnetInfo> = n.subnet.as_ref();
        Self {
            vpc_id: ro(&n.vpc_id),
            subnet_id: ro(&n.subnet_id),
            subnet_cidr: subnet.and_then(|s| ro(&s.cidr)),
            private_ip: ro(&n.private_ip),
            private_dns: ro(&n.private_dns),
            public_ip: ro(&n.public_ip),
            public_dns: ro(&n.public_dns),
            source_dest_check: n.source_dest_check,
            elastic_ips: rv(&n.elastic_ips),
            enis: n.enis.iter().map(EniDto::from).collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct StatusChecksDto {
    pub instance_status: String,
    pub system_status: String,
    pub events: Vec<String>,
}
impl From<&StatusChecks> for StatusChecksDto {
    fn from(s: &StatusChecks) -> Self {
        Self {
            instance_status: r(&s.instance_status),
            system_status: r(&s.system_status),
            events: rv(&s.events),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct MonitoringDto {
    pub detailed: Option<String>,
    pub checks: Option<StatusChecksDto>,
}
impl From<&MonitoringView> for MonitoringDto {
    fn from(m: &MonitoringView) -> Self {
        Self {
            detailed: ro(&m.detailed),
            checks: m.checks.as_ref().map(StatusChecksDto::from),
        }
    }
}
/// One section. Only the field of the requested section is set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InstanceDetailDto {
    pub not_found: bool,
    pub denied: Option<String>,
    pub notes: Vec<String>,
    pub summary: Option<SummaryDto>,
    pub ami: Option<AmiDto>,
    pub storage: Option<StorageDto>,
    pub security: Option<SecurityDto>,
    pub network: Option<NetworkDto>,
    pub monitoring: Option<MonitoringDto>,
}
impl From<&DetailView> for InstanceDetailDto {
    fn from(v: &DetailView) -> Self {
        Self {
            not_found: v.not_found,
            denied: v.denied.as_deref().map(redact),
            notes: v.notes.iter().map(|n| redact(n)).collect(),
            summary: v.summary.as_ref().map(SummaryDto::from),
            ami: v.ami.as_ref().map(AmiDto::from),
            storage: v.storage.as_ref().map(StorageDto::from),
            security: v.security.as_ref().map(SecurityDto::from),
            network: v.network.as_ref().map(NetworkDto::from),
            monitoring: v.monitoring.as_ref().map(MonitoringDto::from),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct RecOptionDto {
    pub rank: u32,
    pub instance_type: String,
    pub performance_risk: Option<f64>,
    pub projected: Vec<String>,
    pub savings_percent: Option<f64>,
    pub savings_monthly: Option<f64>,
    pub savings_currency: Option<String>,
}
impl From<&RecOption> for RecOptionDto {
    fn from(o: &RecOption) -> Self {
        Self {
            rank: o.rank,
            instance_type: r(&o.instance_type),
            performance_risk: o.performance_risk,
            projected: rv(&o.projected),
            savings_percent: o.savings_percent,
            savings_monthly: o.savings_monthly,
            savings_currency: ro(&o.savings_currency),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct InstanceRecommendationDto {
    pub finding: String,
    pub reasons: Vec<String>,
    pub current_type: String,
    pub utilization: Vec<String>,
    pub lookback_days: Option<f64>,
    pub last_refresh: Option<String>,
    pub options: Vec<RecOptionDto>,
}
impl From<&InstanceRecommendation> for InstanceRecommendationDto {
    fn from(i: &InstanceRecommendation) -> Self {
        Self {
            finding: r(&i.finding),
            reasons: rv(&i.reasons),
            current_type: r(&i.current_type),
            utilization: rv(&i.utilization),
            lookback_days: i.lookback_days,
            last_refresh: ro(&i.last_refresh),
            options: i.options.iter().map(RecOptionDto::from).collect(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VolumeRecommendationDto {
    pub volume_id: String,
    pub finding: String,
    pub current: String,
    pub options: Vec<String>,
    pub last_refresh: Option<String>,
}
impl From<&VolumeRecommendation> for VolumeRecommendationDto {
    fn from(v: &VolumeRecommendation) -> Self {
        Self {
            volume_id: r(&v.volume_id),
            finding: r(&v.finding),
            current: r(&v.current),
            options: rv(&v.options),
            last_refresh: ro(&v.last_refresh),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct RecommendationsDto {
    pub instance: Option<InstanceRecommendationDto>,
    pub instance_note: Option<String>,
    pub volumes: Vec<VolumeRecommendationDto>,
    pub volumes_note: Option<String>,
    pub opt_in_required: bool,
}
impl From<&Recommendations> for RecommendationsDto {
    fn from(x: &Recommendations) -> Self {
        Self {
            instance: x.instance.as_ref().map(InstanceRecommendationDto::from),
            instance_note: x.instance_note.as_deref().map(redact),
            volumes: x
                .volumes
                .iter()
                .map(VolumeRecommendationDto::from)
                .collect(),
            volumes_note: x.volumes_note.as_deref().map(redact),
            opt_in_required: x.opt_in_required,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DashboardPreviewDto {
    pub name: String,
    pub console_url: String,
    pub widgets: Vec<String>,
}
impl From<&DashboardPreview> for DashboardPreviewDto {
    fn from(d: &DashboardPreview) -> Self {
        Self {
            name: r(&d.name),
            console_url: d.console_url.clone(),
            widgets: rv(&d.widgets),
        }
    }
}
