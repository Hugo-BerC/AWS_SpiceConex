# Design: Fleet view with honest readiness (F3)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`FleetService::load(&Context)` in core, `AwsApi::{describe_instance_information, describe_instances}` implemented in `crates/aws` with standard retry (3 attempts). Command `load_fleet`. Event `fleet_loaded`. Stale generation dropped. List virtualisation above 1,000 rows. ADRs 0006, 0008. IAM: `ssm:DescribeInstanceInformation`, `ec2:DescribeInstances` (policies/mvp-least-privilege.json).

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
