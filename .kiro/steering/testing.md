---
inclusion: auto
name: testing-standards
description: Test levels, fakes, canary secret tests, coverage and CI rules for SpiceConex. Use when writing, running or reviewing tests, fakes, fixtures or CI test jobs.
---
# Testing standards
Levels are defined in `docs/10-architecture.md` section 9. Summary:
| Level | Where | Rule |
|---|---|---|
| Unit | `crates/core` | Pure, no I/O, fake `Clock`. Context rules, validators, state machines, plan expiry, redaction |
| Service with fakes | `crates/core/tests` | `FakeAws`, `FakeProcess`, `FakeCredentials`, `MemoryAudit` |
| Adapter | `crates/aws`, `auth`, `exec`, `store` | Recorded responses, recorded CLI output, stub plugin binary, temp dirs. No network, no credentials |
| Contract | `crates/exec` | Stub plugin records argv and env. The session token must be in the environment, not in argv |
| UI component | `ui/` | Mocked IPC |
| Canary | all | Seeded fake access key, secret, session token and `TokenValue` must appear in no log, audit record, UI state, process argument or error dialog |
Rules:
- Every acceptance criterion in a spec maps to at least one named test. Put the criterion ID in the test name or a comment.
- Tests never reach AWS. A test that needs the network is a bug.
- A flaky test is fixed or removed in the same PR. Never skip or deselect a test to get green.
- Run with `cargo test --workspace` and `npm test --prefix ui`. Report the exact command and result in the commit message.
- Coverage is judged by criteria mapped, not by a percentage. Mutation of redaction rules must fail the canary test.