# Tasks: Audit log, diagnostic log and redaction (F7)

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [x] 1. redact function with per-class tests
  - Files: crates/core/redact
  - Owner: rust-backend
  - Done when: unit tests
  - _Requirements: 2.1_
- [x] 2. Audit record schema and hash chain
  - Files: crates/core, crates/store
  - Owner: rust-backend
  - Done when: tests
  - _Requirements: 1.1, 1.2, 3.3_
- [x] 3. Fail-closed and fsync behaviour
  - Files: crates/store
  - Owner: rust-backend
  - Done when: tests with fault injection
  - _Requirements: 1.3, 1.4_
- [x] 4. Diagnostic log rotation and level policy
  - Files: crates/store
  - Owner: rust-backend
  - Done when: tests
  - _Requirements: 3.1, 3.2_
- [x] 5. Canary test harness on all flows
  - Files: tests/
  - Owner: qa-engineer
  - Done when: test fails on mutation
  - _Requirements: 2.2, 2.3_
- [ ] 6. Security review
  - Files: docs/reviews/
  - Owner: security-reviewer
  - Done when: verdict APPROVED
  - _Requirements: 1.1, 2.1, 3.3_
