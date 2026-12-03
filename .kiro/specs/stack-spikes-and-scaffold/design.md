# Design: Stack spikes S1 to S4 and workspace scaffold

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

Crates `core`, `aws`, `auth`, `exec`, `store`, `app` and `ui/` per docs/10 section 11. Spikes S1 and S2 are automatable with a stub plugin. S3 and S4 need a real AWS CLI profile and run on the owner machine (manual checklist). Revisit triggers are in ADR-0001.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
