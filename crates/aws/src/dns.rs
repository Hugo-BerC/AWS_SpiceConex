//! Route 53 calls (M12, B82): hosted zones and records (global service), Route 53 Profiles,
//! Resolver rules and Resolver endpoints (regional). All paged, all with the read client.
//! Read-only.
use crate::errors::map_sdk_error;
use crate::sdk::SdkAws;
use aws_sdk_route53 as r53;
use aws_sdk_route53resolver as resolver;
use aws_types::region::Region;
use aws_types::SdkConfig;
use core::domain::dns::{
    zone_id, DnsRecord, HostedZone, ResolverEndpoint, ResolverRule, Route53Profile,
};
use core::error::AppError;
use core::ports::Scope;
use std::collections::BTreeMap;

/// IAM actions of the Route 53 module, for documentation only.
pub const DNS_ACTIONS: &[&str] = &[
    "route53:ListHostedZones",
    "route53:GetHostedZone",
    "route53:ListResourceRecordSets",
    "route53profiles:ListProfiles",
    "route53profiles:GetProfile",
    "route53profiles:ListProfileAssociations",
    "route53profiles:ListProfileResourceAssociations",
    "route53resolver:ListResolverRules",
    "route53resolver:ListResolverRuleAssociations",
    "route53resolver:ListResolverEndpoints",
    "route53resolver:ListResolverEndpointIpAddresses",
];

const MAX_ITEMS: usize = 5000;
const MAX_PROFILES: usize = 50;

/// Route 53 is global: it is signed in one region per partition, whatever the context region.
pub(crate) fn global_region(region: &str) -> &'static str {
    if region.starts_with("cn-") {
        "cn-northwest-1"
    } else if region.starts_with("us-gov-") {
        "us-gov-west-1"
    } else {
        "us-east-1"
    }
}

fn zone_from(z: &r53::types::HostedZone) -> HostedZone {
    HostedZone {
        id: zone_id(z.id()).to_owned(),
        name: z.name().to_owned(),
        private: z.config().is_some_and(|c| c.private_zone()),
        record_count: z
            .resource_record_set_count()
            .and_then(|n| u64::try_from(n).ok()),
        comment: z
            .config()
            .and_then(|c| c.comment())
            .filter(|c| !c.is_empty())
            .map(str::to_owned),
        linked_service: z
            .linked_service()
            .and_then(|l| l.description().or(l.service_principal()))
            .map(str::to_owned),
    }
}

fn routing(r: &r53::types::ResourceRecordSet) -> Option<String> {
    if let Some(w) = r.weight() {
        return Some(format!("Weighted: {w}"));
    }
    if let Some(region) = r.region() {
        return Some(format!("Latency: {}", region.as_str()));
    }
    if let Some(f) = r.failover() {
        return Some(format!("Failover: {}", f.as_str()));
    }
    if let Some(g) = r.geo_location() {
        let place = g
            .country_code()
            .or(g.continent_code())
            .or(g.subdivision_code())
            .unwrap_or("default");
        return Some(format!("Geolocation: {place}"));
    }
    if r.multi_value_answer().unwrap_or(false) {
        return Some("Multivalue answer".to_owned());
    }
    if r.geo_proximity_location().is_some() {
        return Some("Geoproximity".to_owned());
    }
    if r.cidr_routing_config().is_some() {
        return Some("IP-based".to_owned());
    }
    None
}

fn record_from(r: &r53::types::ResourceRecordSet) -> DnsRecord {
    DnsRecord {
        name: r.name().to_owned(),
        rtype: r.r#type().as_str().to_owned(),
        ttl: r.ttl().and_then(|t| u32::try_from(t).ok()),
        values: r
            .resource_records()
            .iter()
            .map(|v| v.value().to_owned())
            .collect(),
        alias_target: r
            .alias_target()
            .map(|a| format!("{} ({})", a.dns_name(), a.hosted_zone_id())),
        routing: routing(r),
        set_identifier: r.set_identifier().map(str::to_owned),
    }
}

fn map_rule(r: &resolver::types::ResolverRule) -> Option<ResolverRule> {
    let id = r.id()?.to_owned();
    Some(ResolverRule {
        id,
        name: r.name().filter(|n| !n.is_empty()).map(str::to_owned),
        domain: r.domain_name().unwrap_or_default().to_owned(),
        rule_type: r
            .rule_type()
            .map_or_else(String::new, |t| t.as_str().to_owned()),
        targets: r
            .target_ips()
            .iter()
            .filter_map(|t| {
                let ip = t.ip().or(t.ipv6())?;
                Some(match t.port() {
                    Some(p) => format!("{ip}:{p}"),
                    None => ip.to_owned(),
                })
            })
            .collect(),
        endpoint_id: r.resolver_endpoint_id().map(str::to_owned),
        owner_id: r.owner_id().map(str::to_owned),
        share_status: r.share_status().map(|s| s.as_str().to_owned()),
        vpcs: Vec::new(),
    })
}

impl SdkAws {
    /// Route 53 config: same credentials, but the partition's global signing region.
    fn global_config(&self, scope: &Scope<'_>) -> SdkConfig {
        let region = global_region(scope.region.as_str());
        self.sdk_config(scope)
            .into_builder()
            .region(Region::new(region))
            .build()
    }

    pub(crate) async fn do_list_hosted_zones(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<HostedZone>, AppError> {
        let client = r53::Client::new(&self.global_config(scope));
        let mut out = Vec::new();
        let mut marker: Option<String> = None;
        loop {
            let page = client
                .list_hosted_zones()
                .set_marker(marker.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("route53:ListHostedZones", &e))?;
            out.extend(page.hosted_zones().iter().map(zone_from));
            marker = page.next_marker().map(str::to_owned);
            if !page.is_truncated() || marker.is_none() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_get_hosted_zone_vpcs(
        &self,
        scope: &Scope<'_>,
        id: &str,
    ) -> Result<Vec<String>, AppError> {
        let client = r53::Client::new(&self.global_config(scope));
        let out = client
            .get_hosted_zone()
            .id(id)
            .send()
            .await
            .map_err(|e| map_sdk_error("route53:GetHostedZone", &e))?;
        Ok(out
            .vpcs()
            .iter()
            .filter_map(|v| {
                let vpc = v.vpc_id()?;
                Some(match v.vpc_region() {
                    Some(r) => format!("{vpc} ({})", r.as_str()),
                    None => vpc.to_owned(),
                })
            })
            .collect())
    }

    pub(crate) async fn do_list_record_sets(
        &self,
        scope: &Scope<'_>,
        id: &str,
    ) -> Result<Vec<DnsRecord>, AppError> {
        let client = r53::Client::new(&self.global_config(scope));
        let mut out = Vec::new();
        let mut name: Option<String> = None;
        let mut rtype: Option<r53::types::RrType> = None;
        let mut ident: Option<String> = None;
        loop {
            let page = client
                .list_resource_record_sets()
                .hosted_zone_id(id)
                .set_start_record_name(name.take())
                .set_start_record_type(rtype.take())
                .set_start_record_identifier(ident.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("route53:ListResourceRecordSets", &e))?;
            out.extend(page.resource_record_sets().iter().map(record_from));
            if !page.is_truncated() || out.len() >= MAX_ITEMS {
                return Ok(out);
            }
            name = page.next_record_name().map(str::to_owned);
            rtype = page.next_record_type().cloned();
            ident = page.next_record_identifier().map(str::to_owned);
            if name.is_none() {
                return Ok(out);
            }
        }
    }

    pub(crate) async fn do_list_route53_profiles(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<Route53Profile>, AppError> {
        use aws_sdk_route53profiles as prof;
        let client = prof::Client::new(&self.sdk_config(scope));
        let mut profiles: Vec<Route53Profile> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_profiles()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("route53profiles:ListProfiles", &e))?;
            for s in page.profile_summaries() {
                profiles.push(Route53Profile {
                    id: s.id().unwrap_or_default().to_owned(),
                    name: s.name().unwrap_or_default().to_owned(),
                    share_status: s.share_status().map(|x| x.as_str().to_owned()),
                    ..Route53Profile::default()
                });
            }
            token = page.next_token().map(str::to_owned);
            if token.is_none() || profiles.len() >= MAX_PROFILES {
                break;
            }
        }
        profiles.truncate(MAX_PROFILES);
        // VPC associations of all profiles in one paged call.
        let mut vpcs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_profile_associations()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("route53profiles:ListProfileAssociations", &e))?;
            for a in page.profile_associations() {
                if let (Some(p), Some(v)) = (a.profile_id(), a.resource_id()) {
                    vpcs.entry(p.to_owned()).or_default().push(v.to_owned());
                }
            }
            token = page.next_token().map(str::to_owned);
            if token.is_none() {
                break;
            }
        }
        for p in &mut profiles {
            p.vpcs = vpcs.remove(&p.id).unwrap_or_default();
            // Status and owner come from `GetProfile`. A failure leaves them unknown.
            match client.get_profile().profile_id(&p.id).send().await {
                Ok(g) => {
                    if let Some(pr) = g.profile() {
                        p.status = pr
                            .status()
                            .map_or_else(String::new, |s| s.as_str().to_owned());
                        p.owner_id = pr.owner_id().map(str::to_owned);
                    }
                }
                Err(_) => p.status = "UNKNOWN".to_owned(),
            }
            let mut token: Option<String> = None;
            loop {
                let page = client
                    .list_profile_resource_associations()
                    .profile_id(&p.id)
                    .set_next_token(token.take())
                    .send()
                    .await
                    .map_err(|e| {
                        map_sdk_error("route53profiles:ListProfileResourceAssociations", &e)
                    })?;
                for r in page.profile_resource_associations() {
                    let kind = r.resource_type().unwrap_or("Resource");
                    let name = r.name().unwrap_or_default();
                    let arn = r.resource_arn().unwrap_or_default();
                    p.resources.push(format!("{kind}: {name} ({arn})"));
                }
                token = page.next_token().map(str::to_owned);
                if token.is_none() || p.resources.len() >= MAX_ITEMS {
                    break;
                }
            }
        }
        Ok(profiles)
    }

    pub(crate) async fn do_list_resolver_rules(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<ResolverRule>, AppError> {
        let client = resolver::Client::new(&self.sdk_config(scope));
        let mut rules = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_resolver_rules()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("route53resolver:ListResolverRules", &e))?;
            rules.extend(page.resolver_rules().iter().filter_map(map_rule));
            token = page.next_token().map(str::to_owned);
            if token.is_none() || rules.len() >= MAX_ITEMS {
                break;
            }
        }
        let mut vpcs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_resolver_rule_associations()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("route53resolver:ListResolverRuleAssociations", &e))?;
            for a in page.resolver_rule_associations() {
                if let (Some(r), Some(v)) = (a.resolver_rule_id(), a.vpc_id()) {
                    vpcs.entry(r.to_owned()).or_default().push(v.to_owned());
                }
            }
            token = page.next_token().map(str::to_owned);
            if token.is_none() {
                break;
            }
        }
        for r in &mut rules {
            r.vpcs = vpcs.remove(&r.id).unwrap_or_default();
        }
        Ok(rules)
    }

    pub(crate) async fn do_list_resolver_endpoints(
        &self,
        scope: &Scope<'_>,
    ) -> Result<Vec<ResolverEndpoint>, AppError> {
        let client = resolver::Client::new(&self.sdk_config(scope));
        let mut out: Vec<ResolverEndpoint> = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let page = client
                .list_resolver_endpoints()
                .set_next_token(token.take())
                .send()
                .await
                .map_err(|e| map_sdk_error("route53resolver:ListResolverEndpoints", &e))?;
            for e in page.resolver_endpoints() {
                let Some(id) = e.id() else { continue };
                out.push(ResolverEndpoint {
                    id: id.to_owned(),
                    name: e.name().filter(|n| !n.is_empty()).map(str::to_owned),
                    direction: e
                        .direction()
                        .map_or_else(String::new, |d| d.as_str().to_owned()),
                    status: e
                        .status()
                        .map_or_else(String::new, |s| s.as_str().to_owned()),
                    vpc_id: e.host_vpc_id().map(str::to_owned),
                    ips: Vec::new(),
                });
            }
            token = page.next_token().map(str::to_owned);
            if token.is_none() || out.len() >= MAX_ITEMS {
                break;
            }
        }
        for e in &mut out {
            let page = client
                .list_resolver_endpoint_ip_addresses()
                .resolver_endpoint_id(&e.id)
                .send()
                .await
                .map_err(|x| {
                    map_sdk_error("route53resolver:ListResolverEndpointIpAddresses", &x)
                })?;
            e.ips = page
                .ip_addresses()
                .iter()
                .filter_map(|a| {
                    let ip = a.ip().or(a.ipv6())?;
                    Some(match a.subnet_id() {
                        Some(s) => format!("{ip} ({s})"),
                        None => ip.to_owned(),
                    })
                })
                .collect();
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn route53_is_signed_in_the_partition_global_region() {
        assert_eq!(global_region("eu-west-1"), "us-east-1");
        assert_eq!(global_region("cn-north-1"), "cn-northwest-1");
        assert_eq!(global_region("us-gov-east-1"), "us-gov-west-1");
    }

    #[test]
    fn maps_a_private_zone_and_strips_the_prefix() {
        let z = r53::types::HostedZone::builder()
            .id("/hostedzone/Z123")
            .name("corp.example.test.")
            .caller_reference("x")
            .config(
                r53::types::HostedZoneConfig::builder()
                    .private_zone(true)
                    .comment("internal")
                    .build(),
            )
            .resource_record_set_count(7)
            .build()
            .unwrap();
        let m = zone_from(&z);
        assert_eq!(m.id, "Z123");
        assert!(m.private);
        assert_eq!(m.record_count, Some(7));
        assert_eq!(m.comment.as_deref(), Some("internal"));
    }

    #[test]
    fn maps_weighted_alias_and_plain_records() {
        let weighted = r53::types::ResourceRecordSet::builder()
            .name("web.example.test.")
            .r#type(r53::types::RrType::A)
            .set_identifier("blue")
            .weight(70)
            .ttl(60)
            .resource_records(
                r53::types::ResourceRecord::builder()
                    .value("10.0.0.1")
                    .build()
                    .unwrap(),
            )
            .build()
            .unwrap();
        let m = record_from(&weighted);
        assert_eq!(m.routing.as_deref(), Some("Weighted: 70"));
        assert_eq!(m.set_identifier.as_deref(), Some("blue"));
        assert_eq!(m.values, vec!["10.0.0.1"]);
        let alias = r53::types::ResourceRecordSet::builder()
            .name("app.example.test.")
            .r#type(r53::types::RrType::A)
            .alias_target(
                r53::types::AliasTarget::builder()
                    .hosted_zone_id("ZALB")
                    .dns_name("alb.example.test.")
                    .evaluate_target_health(false)
                    .build()
                    .unwrap(),
            )
            .build()
            .unwrap();
        let m = record_from(&alias);
        assert_eq!(m.alias_target.as_deref(), Some("alb.example.test. (ZALB)"));
        assert!(m.routing.is_none());
    }

    #[test]
    fn maps_a_forward_rule_with_ports() {
        let r = resolver::types::ResolverRule::builder()
            .id("rslvr-rr-1")
            .domain_name("onprem.example.test.")
            .rule_type(resolver::types::RuleTypeOption::Forward)
            .target_ips(
                resolver::types::TargetAddress::builder()
                    .ip("192.0.2.10")
                    .port(53)
                    .build(),
            )
            .build();
        let m = map_rule(&r).unwrap();
        assert_eq!(m.rule_type, "FORWARD");
        assert_eq!(m.targets, vec!["192.0.2.10:53"]);
        assert!(map_rule(&resolver::types::ResolverRule::builder().build()).is_none());
    }
}
