# Design: Preflight checks (F6)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

`PreflightService` in core with a `ProcessHost` port for `--version` calls (argv, 10 s timeout). Version comparison in domain. Command `preflight`. Links are constants. ADR-0004, ADR-0005.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
