# Evaluation: Route 53 (B82)

Status: proposed, 2026-12-11. Decision: ADR-0016. Area: Network and DNS. Size: M (two parts, M each if built separately).

## What the user sees

A "Route 53" screen with two parts.

**Part A, private hosted zones and records.** List of private hosted zones (the legacy app showed only private zones, and this keeps that scope): name, zone ID, record count, comment, associated VPCs. Selecting a zone lists its records with name, type, TTL, values or alias target, routing policy and set identifier, with a filter by name and type. The records list is paginated and loads on demand.

**Part B, Route 53 profiles and Resolver rules.**
- Profiles: name, ID, status, share status, number of associations, and for the selected profile its associated VPCs and the resources in it (private hosted zones, Resolver rules, DNS Firewall rule groups).
- Resolver rules: name, ID, rule type (forward, system, recursive), domain name, target IPs, status, associated VPCs, owner (self or shared).

## AWS service and read-only calls

- Part A: Route 53 `ListHostedZones` (keep private zones), `GetHostedZone` (VPC associations), `ListResourceRecordSets`.
- Part B: Route 53 Profiles `ListProfiles`, `GetProfile`, `ListProfileAssociations`, `ListProfileResourceAssociations`. Route 53 Resolver `ListResolverRules`, `ListResolverRuleAssociations`.

Route 53 is a global service, so the region in the context applies to Resolver and Profiles and not to hosted zones. The screen states this under its title so the user is not misled by the region shown in the context bar.

## New SDK crates

`aws-sdk-route53`, `aws-sdk-route53resolver`, `aws-sdk-route53profiles`. The profiles crate is the newest of the three, and its availability and API names must be confirmed against crates.io when part B starts.

## UI placement

New rail entry "Route 53" in the Network and DNS area, with tabs Zones, Profiles and Resolver rules. Zone to records is a master and detail layout. Same context bar, themes, table and clear-on-switch rule.

## Demo mode

Two private zones (one with about 60 records of mixed types including an alias), one profile with two VPC associations, three Resolver rules (forward, system, recursive).

## Size

Part A: M. Part B: M. Build A first.

## Open questions

1. Public hosted zones: the legacy app listed private zones only. Keep that, or add a "show public zones" switch?
2. Which record types matter most for filtering and display (A, AAAA, CNAME, alias, TXT)? Default is to show all.
