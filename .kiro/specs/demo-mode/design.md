# Design: Demo mode with fake AWS (F10)

Status: skeleton. Authoritative architecture: `docs/10-architecture.md`. Security model: `docs/11-aws-auth-and-security-model.md`.

Second composition in `crates/app` (no feature flags inside services). Fakes shared with tests (ADR-0006). Used for screenshots and UI tests.

## Open items

- Fill in function signatures and data structures when the first task starts. Keep this file in step with the code.
- Blocked spikes are named in the text above. Do not guess their results.
