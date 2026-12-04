# Design: Fleet view with honest readiness (F3)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`FleetService::load(&Context)` in core, `AwsApi::{describe_instance_information, describe_instances}` implemented in `crates/aws` with standard retry (3 attempts). Command `load_fleet`. Event `fleet_loaded`. Stale generation dropped. List virtualisation above 1,000 rows. ADRs 0006, 0008. IAM: `ssm:DescribeInstanceInformation`, `ec2:DescribeInstances` (policies/mvp-least-privilege.json).

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.

## Implemented in M2 (backend, layers a to c)
- `core::services::fleet::FleetService<A>`: `load(&ContextService) -> Option<FleetSnapshot>` (retries once after a refresh on `CredentialError`), `load_session(&Session)`, `current(&GenerationGate)` (`None` after a context change). `None` from `load` means the result was stale and dropped.
- Flow: page `DescribeInstanceInformation` to the end, list EC2 once with no IDs, fetch IDs missing from that listing in batches of `EC2_BATCH` (100), `domain::fleet::join`. SSM AccessDenied: `domain::fleet::unknown_rows` (running instances, `Readiness::Unknown`) and a `FleetWarning` with action `ssm:DescribeInstanceInformation`. EC2 AccessDenied: SSM rows without details and a warning naming `ec2:DescribeInstances`.
- `FleetSnapshot { generation, rows, ssm_calls, ec2_calls, warnings }` is the display data (serialisable, no secrets).
- `AwsApi::describe_instances(scope, &[])` lists the region in the real adapter (same IAM action, backlog B31).
- Not done (layer d, backlog B32): command `load_fleet`, event `fleet_loaded`, table, search and filter UI, virtualisation.
