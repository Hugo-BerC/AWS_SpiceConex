# Evaluation: Containers, ECS and EKS (B83)

Status: proposed, 2026-12-11. Decision: ADR-0016. Area: Containers. Size: L (ECS: M, EKS: S to M).

## What the user sees

A "Containers" screen with tabs ECS and EKS.

**ECS.** Clusters list: name, status, active services, running and pending tasks, registered container instances, capacity providers. Selecting a cluster lists its services: name, status, launch type or capacity provider, desired, running and pending counts, task definition, deployments (rollout state), last events. Selecting a service lists its tasks: task ID, last status, desired status, health status, container health, stop code and stopped reason, started time, task definition, private IP. Task health is shown with text and an icon, never colour alone. A service whose running count is below desired is marked.

**EKS.** Clusters list: name, status, Kubernetes version, platform version, endpoint, endpoint access (public and private), VPC, logging types enabled, creation time, tags. Detail adds node groups (name, status, instance types, scaling min, desired and max) and Fargate profiles.

## AWS service and read-only calls

- ECS: `ListClusters`, `DescribeClusters`, `ListServices`, `DescribeServices`, `ListTasks`, `DescribeTasks`. The describe calls take at most 10 services and 100 tasks per request, so the adapter batches.
- EKS: `ListClusters`, `DescribeCluster`, `ListNodegroups`, `DescribeNodegroup`, `ListFargateProfiles`, `DescribeFargateProfile`.

## New SDK crates

`aws-sdk-ecs`, `aws-sdk-eks`.

## UI placement

New rail entry "Containers". ECS uses a three-level master and detail (cluster, service, tasks). Same context bar, themes, table and clear-on-switch rule. No exec into containers and no log viewer in this release.

## Demo mode

Two ECS clusters, one with three services (one degraded, one with a failed deployment) and tasks with healthy, unhealthy and unknown health. Two EKS clusters with a node group each.

## Size

L overall. Build ECS first (M), EKS second (S to M).

## Open questions

1. ECS Exec (shell into a container through Session Manager) would fit the product, but it needs `ExecuteCommand` and is an Access operation with its own gate. Out of this scope unless the owner asks for it.
2. Is a read-only Kubernetes object view (pods, deployments) wanted? It needs the Kubernetes API and kubeconfig handling, a different mechanism. Not planned.
