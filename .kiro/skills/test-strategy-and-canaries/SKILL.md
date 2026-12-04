---
name: test-strategy-and-canaries
description: Plan and write SpiceConex tests: fakes, contract tests with a stub plugin, canary secret tests, pagination and generation tests, and acceptance-criteria traceability. Use when validating a feature, writing tests or reviewing coverage.
---
# Test strategy and canaries
## Procedure
1. Build a traceability table: acceptance criterion (docs/07 number or spec ID) to test name to level. Write it to `docs/reviews/<spec>-qa.md`. A criterion with no test is a finding.
2. Choose the lowest level that proves it (docs/10 section 9). Prefer fakes over mocks of internals.
3. Fakes: `FakeAws` (pagination, AccessDenied, throttling, stale generation), `FakeProcess` (events, early exit, ignores kill), `FakeCredentials`, `MemoryAudit` (fails on demand), `FakeClock`.
4. Contract test: a stub plugin binary records argv and env to a temp file. Assert the response is in the env variable and absent from argv.
5. Canary test: seed values shaped like an access key ID, secret, session token, `TokenValue`, `StreamUrl`. Drive every flow that logs or errors. Assert absence in log files, audit file, UI state, argv and error dialogs.
6. Negative tests for each validator: empty, oversize, control characters, port 0, port 65536.
7. Run the full suite once in single-run mode. Record command and result.
8. Never skip or deselect a failing test. Fix the code or the test and say which.
## References
`.kiro/steering/testing.md`, `docs/07-mvp.md` criteria 3 to 12 and 14.
## Validation
- Traceability table complete. Removing one redaction rule makes a canary test fail.
- No test reaches the network. The AWS-endpoint source scan passes.
- A flaky test is fixed, or removed with a note in the QA report. No test is skipped to get green.