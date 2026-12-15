//! Display structs of the Network screens (M12, B82). Every text came from AWS and goes through
//! `redact` here.
use serde::Serialize;
use spice_core::domain::dns::{
    DnsRecord, HostedZone, ResolverEndpoint, ResolverRule, Route53Profile,
};
use spice_core::redact::{redact, redact_name};
use spice_core::services::dns::{RegionalListing, ZoneDetail, ZoneListing};
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DnsZoneDto {
    pub id: String,
    pub name: String,
    pub private: bool,
    pub record_count: Option<f64>,
    pub comment: Option<String>,
    pub linked_service: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DnsZoneListDto {
    pub items: Vec<DnsZoneDto>,
    pub denied: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DnsRecordDto {
    pub name: String,
    pub rtype: String,
    pub ttl: Option<u32>,
    pub values: Vec<String>,
    pub alias_target: Option<String>,
    pub routing: Option<String>,
    pub set_identifier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DnsZoneDetailDto {
    pub vpcs: Vec<String>,
    pub records: Vec<DnsRecordDto>,
    pub denied: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Route53ProfileDto {
    pub id: String,
    pub name: String,
    pub status: String,
    pub share_status: Option<String>,
    pub owner_id: Option<String>,
    pub vpcs: Vec<String>,
    pub resources: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ResolverRuleDto {
    pub id: String,
    pub name: Option<String>,
    pub domain: String,
    pub rule_type: String,
    pub targets: Vec<String>,
    pub endpoint_id: Option<String>,
    pub owner_id: Option<String>,
    pub share_status: Option<String>,
    pub vpcs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ResolverEndpointDto {
    pub id: String,
    pub name: Option<String>,
    pub direction: String,
    pub status: String,
    pub vpc_id: Option<String>,
    pub ips: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct DnsRegionalDto {
    pub profiles: Vec<Route53ProfileDto>,
    pub profiles_note: Option<String>,
    pub rules: Vec<ResolverRuleDto>,
    pub rules_note: Option<String>,
    pub endpoints: Vec<ResolverEndpointDto>,
    pub endpoints_note: Option<String>,
}

fn r(s: &str) -> String {
    redact_name(s)
}
fn ro(s: &Option<String>) -> Option<String> {
    s.as_deref().map(redact_name)
}
fn rv(v: &[String]) -> Vec<String> {
    v.iter().map(|s| redact_name(s)).collect()
}

impl From<&HostedZone> for DnsZoneDto {
    fn from(z: &HostedZone) -> Self {
        Self {
            id: r(&z.id),
            name: r(&z.name),
            private: z.private,
            // Record counts stay far below 2^53, so a JSON number is exact.
            #[allow(clippy::cast_precision_loss)]
            record_count: z.record_count.map(|n| n as f64),
            comment: ro(&z.comment),
            linked_service: ro(&z.linked_service),
        }
    }
}

impl From<&ZoneListing> for DnsZoneListDto {
    fn from(l: &ZoneListing) -> Self {
        Self {
            items: l.items.iter().map(DnsZoneDto::from).collect(),
            denied: l.denied.as_deref().map(redact),
        }
    }
}

impl From<&DnsRecord> for DnsRecordDto {
    fn from(d: &DnsRecord) -> Self {
        Self {
            name: r(&d.name),
            rtype: r(&d.rtype),
            ttl: d.ttl,
            values: rv(&d.values),
            alias_target: ro(&d.alias_target),
            routing: ro(&d.routing),
            set_identifier: ro(&d.set_identifier),
        }
    }
}

impl From<&ZoneDetail> for DnsZoneDetailDto {
    fn from(d: &ZoneDetail) -> Self {
        Self {
            vpcs: rv(&d.vpcs),
            records: d.records.iter().map(DnsRecordDto::from).collect(),
            denied: rv(&d.denied),
        }
    }
}

impl From<&Route53Profile> for Route53ProfileDto {
    fn from(p: &Route53Profile) -> Self {
        Self {
            id: r(&p.id),
            name: r(&p.name),
            status: r(&p.status),
            share_status: ro(&p.share_status),
            owner_id: ro(&p.owner_id),
            vpcs: rv(&p.vpcs),
            resources: rv(&p.resources),
        }
    }
}

impl From<&ResolverRule> for ResolverRuleDto {
    fn from(x: &ResolverRule) -> Self {
        Self {
            id: r(&x.id),
            name: ro(&x.name),
            domain: r(&x.domain),
            rule_type: r(&x.rule_type),
            targets: rv(&x.targets),
            endpoint_id: ro(&x.endpoint_id),
            owner_id: ro(&x.owner_id),
            share_status: ro(&x.share_status),
            vpcs: rv(&x.vpcs),
        }
    }
}

impl From<&ResolverEndpoint> for ResolverEndpointDto {
    fn from(e: &ResolverEndpoint) -> Self {
        Self {
            id: r(&e.id),
            name: ro(&e.name),
            direction: r(&e.direction),
            status: r(&e.status),
            vpc_id: ro(&e.vpc_id),
            ips: rv(&e.ips),
        }
    }
}

impl From<&RegionalListing> for DnsRegionalDto {
    fn from(l: &RegionalListing) -> Self {
        Self {
            profiles: l.profiles.iter().map(Route53ProfileDto::from).collect(),
            profiles_note: l.profiles_note.as_deref().map(redact),
            rules: l.rules.iter().map(ResolverRuleDto::from).collect(),
            rules_note: l.rules_note.as_deref().map(redact),
            endpoints: l.endpoints.iter().map(ResolverEndpointDto::from).collect(),
            endpoints_note: l.endpoints_note.as_deref().map(redact),
        }
    }
}
