# Evaluation: Storage, EFS and FSx (B80)

Status: proposed, 2026-12-11. Decision: ADR-0016. Area: Storage. Size: M.

## What the user sees

A "Storage" screen with two lists, EFS file systems and FSx file systems, in the selected context. Search box and a sortable table per list. A detail panel for the selected row.

- EFS: name, file system ID, lifecycle state, size in bytes, performance mode, throughput mode (and provisioned value), encryption and KMS key ID, number of mount targets, availability zone name for One Zone, tags. Detail adds mount targets (subnet, IP address, state) and the lifecycle policies.
- FSx: name (tag), file system ID, type (Windows, Lustre, ONTAP, OpenZFS), lifecycle state, storage capacity, storage type, throughput capacity where the type has one, VPC and subnets, DNS name, creation time, tags. Type-specific fields are shown only when present. ONTAP volumes and OpenZFS volumes are not listed in the first release.

## AWS service and read-only calls

- EFS: `DescribeFileSystems`, `DescribeMountTargets`, `DescribeLifecycleConfiguration`.
- FSx: `DescribeFileSystems` (paginated).

## New SDK crates

`aws-sdk-efs`, `aws-sdk-fsx`.

## UI placement

New rail entry "Storage". The two lists are tabs inside the screen. Same context bar, same themes, same table component as Fleet (search, empty state, error and denied notices). Context change clears both lists.

## Demo mode

Three fake EFS file systems (one One Zone, one provisioned throughput) and four fake FSx file systems (one per type).

## Size

M: two services, one table pattern, type-specific field mapping for FSx.

## Open questions

1. Is the list of properties above the set the owner wants, or does he use other columns (for example throughput utilisation, which needs CloudWatch and is not planned)?
