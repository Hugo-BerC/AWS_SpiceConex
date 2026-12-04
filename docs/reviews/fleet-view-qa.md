# QA: fleet-view

Status: M2, layers a to c. Author: qa-engineer step of the implementation workflow. This is a traceability report, not a security review. Commands: `cargo test --workspace -- --test-threads=1`, `node scripts/smoke-m2.mjs`. Gates are listed in `docs/reviews/m2-pr-body.md`.

| Criterion | Test (crate, file) | Status |
|---|---|---|
| 1.1 1,000 nodes, pages of 50, 20 SSM calls | `fleet_paginates_1000` (core), `fleet_paginates_1000_in_20_pages` (aws, recorded responses), `smoke_fleet` (app) | Met |
| 1.2 at most 10 EC2 calls for 1,000 nodes, batches of at most 100 | `ec2_batches_of_100` (core: 1 listing call; 1 + 10 batches when the listing misses every ID), `describe_instances_rejects_more_than_100_ids_before_any_call` (aws) | Met |
| 1.3 `mi-` row has no EC2 fields | `hybrid_node_row` (core domain), `unmanaged_and_hybrid_rows` (core services) | Met |
| 1.4 running EC2 absent from SSM is "Not managed" with checklist | `unmanaged_instance_listed` (core domain), `unmanaged_and_hybrid_rows` (core services) | Met |
| 2.1 Online is Ready, ConnectionLost is Not ready with cause, SSM AccessDenied is Unknown | `ping_maps_to_readiness`, `managed_ec2_joined_with_details` (core domain), `ssm_access_denied_degrades_unknown` (core), `access_denied_keeps_action_ssm` (aws) | Met. "Actions enabled" is a UI property: **not verifiable in M2, layer d** |
| 2.2 banner names `ssm:DescribeInstanceInformation` | `ssm_access_denied_degrades_unknown` (`FleetWarning.action` and message) | Met for the data. Banner rendering is layer d |
| 3.1 search over 1,000 rows under 100 ms | `search_1000_rows_under_100ms` (core domain). UI part (virtualised table) | Met for the function. UI part **not met in M2, layer d** |
| 3.2 call counter equals fake invocations | `call_counter_matches_fake` (core). UI display | Met for the data. Display **not met in M2, layer d** |
| 3.3 hostile names render as text | UI test | **Not met in M2, layer d** (backlog B32) |

## Tasks
Tasks 1 to 4 are done (task 4: `docs/aws/fleet-view-contract.md` and `scripts/policy-matches-code.test.mjs`). Task 5 (UI) is **not done in M2, layer d**. Task 6 is this file. Task 7 (security review) is the reviewer's.

## Notes
- The fleet read lists the region once with no instance IDs (same IAM action `ec2:DescribeInstances`). This is how unmanaged instances and the SSM-denied `Unknown` rows are found (backlog B31).
- With SSM denied, rows are the running EC2 instances with `Readiness::Unknown`. With EC2 denied, rows are the SSM nodes without EC2 details, plus a banner naming `ec2:DescribeInstances`.
