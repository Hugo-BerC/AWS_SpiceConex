# Evaluation: Databases, RDS and Aurora (B81)

Status: proposed, 2026-12-11. Decision: ADR-0016. Area: Databases. Size: M.

## What the user sees

A "Databases" screen with two tabs: Instances and Clusters.

- Instances (RDS and the instances of Aurora clusters): identifier, engine and version, class, status, Multi-AZ, allocated storage and storage type, IOPS, endpoint and port, VPC and subnet group, availability zone, public accessibility, encryption, backup retention, parameter group, cluster membership, tags.
- Clusters (Aurora and Multi-AZ DB clusters): identifier, engine and version, status, writer and reader endpoints, members with their role (writer or reader), engine mode (provisioned or serverless v2 with min and max capacity), storage encryption, backup retention, parameter group, tags.
- Detail panel on selection. A "Copy endpoint" action. A "Tunnel to this endpoint" action that opens the existing tunnel dialog prefilled with the remote host and port, so the user still picks the node. That reuses B6 and the tunnel flow and adds no new write.

## AWS service and read-only calls

`DescribeDBInstances`, `DescribeDBClusters` (both paginated). Tags come in the same responses.

## New SDK crates

`aws-sdk-rds`.

## UI placement

New rail entry "Databases". Same table, search, themes, context bar and clear-on-switch rule as Fleet. The tunnel action is the only link to another screen.

## Demo mode

Three fake instances (PostgreSQL Multi-AZ, MySQL single, one Aurora member) and one Aurora cluster with a writer and a reader.

## Size

M: one service, two views, many fields, the prefilled tunnel link.

## Open questions

1. Should the prefilled tunnel be part of the first release or follow later? It saves the most typing for the daily use case, so the default here is to include it.
