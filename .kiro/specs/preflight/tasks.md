# Tasks: Preflight checks (F6)

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [x] 1. Version parsing and comparison
  - Files: crates/core/domain
  - Owner: rust-backend
  - Done when: unit tests
  - _Requirements: 1.1, 1.2, 2.1_
- [x] 2. PreflightService and caching
  - Files: crates/core/services
  - Owner: rust-backend
  - Done when: service tests
  - _Requirements: 1.3, 2.2_
- [x] 3. Preflight panel
  - Files: ui/
  - Owner: desktop-ui
  - Done when: component test
  - _Requirements: 1.3_
- [x] 4. No-download source scan
  - Files: scripts/
  - Owner: release-devsecops
  - Done when: scan fails on seeded violation
  - _Requirements: 1.4_
- [x] 5. Traceability
  - Files: docs/reviews/preflight-qa.md
  - Owner: qa-engineer
  - Done when: table complete
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 2.2_
