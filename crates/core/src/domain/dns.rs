//! Route 53 data as read from AWS (M12, B82, ADR-0016): hosted zones and their records (global
//! service), Route 53 Profiles, Resolver rules and Resolver endpoints (regional). Plain data.
//! Every text is untrusted.
use serde::Serialize;

/// A hosted zone from `ListHostedZones`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct HostedZone {
    /// ID without the `/hostedzone/` prefix.
    pub id: String,
    pub name: String,
    pub private: bool,
    pub record_count: Option<u64>,
    pub comment: Option<String>,
    /// Set when another AWS service manages the zone.
    pub linked_service: Option<String>,
}

/// One record set. `routing` is empty for a simple record.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct DnsRecord {
    pub name: String,
    pub rtype: String,
    pub ttl: Option<u32>,
    pub values: Vec<String>,
    /// `dns-name (hosted zone id)` for an alias record.
    pub alias_target: Option<String>,
    /// `Weighted: 10`, `Latency: eu-west-1`, `Failover: PRIMARY`, `Geolocation: ES`,
    /// `Multivalue answer`.
    pub routing: Option<String>,
    pub set_identifier: Option<String>,
}

/// A Route 53 Profile with its associated VPCs and resources.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Route53Profile {
    pub id: String,
    pub name: String,
    pub status: String,
    pub share_status: Option<String>,
    pub owner_id: Option<String>,
    /// VPC IDs the profile is associated with.
    pub vpcs: Vec<String>,
    /// `Kind: name (resource ARN or ID)` lines: PHZs, resolver rules, DNS Firewall rule groups.
    pub resources: Vec<String>,
}

/// A Resolver rule with its associated VPCs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct ResolverRule {
    pub id: String,
    pub name: Option<String>,
    pub domain: String,
    /// `FORWARD`, `SYSTEM` or `RECURSIVE`.
    pub rule_type: String,
    /// `ip:port` entries.
    pub targets: Vec<String>,
    pub endpoint_id: Option<String>,
    pub owner_id: Option<String>,
    pub share_status: Option<String>,
    pub vpcs: Vec<String>,
}

/// A Resolver endpoint with its IP addresses.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct ResolverEndpoint {
    pub id: String,
    pub name: Option<String>,
    /// `INBOUND`, `OUTBOUND` or `INBOUND_DELEGATION`.
    pub direction: String,
    pub status: String,
    pub vpc_id: Option<String>,
    /// `ip (subnet)` entries.
    pub ips: Vec<String>,
}

/// Strip the `/hostedzone/` prefix AWS puts on zone IDs.
pub fn zone_id(raw: &str) -> &str {
    raw.strip_prefix("/hostedzone/").unwrap_or(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_the_zone_prefix() {
        assert_eq!(zone_id("/hostedzone/Z123"), "Z123");
        assert_eq!(zone_id("Z123"), "Z123");
    }
}
