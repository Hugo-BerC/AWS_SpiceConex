# Design: Published IAM policies and denied-action display (F9)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

Policy files from docs/11 section 9, split per capability. Error mapping in `crates/aws`. The policy check script lives in `scripts/`. IAM Access Analyzer validation and a sandbox run are manual because agents use no AWS credentials.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
