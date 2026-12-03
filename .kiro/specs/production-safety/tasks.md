# Tasks: Production marker and confirmation (F8)

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [ ] 1. Pattern matching and flags
  - Files: crates/core/domain
  - Owner: rust-backend
  - Done when: table test
  - _Requirements: 1.1_
- [ ] 2. ConfirmationRequirement and gates
  - Files: crates/core
  - Owner: rust-backend
  - Done when: unit tests
  - _Requirements: 2.1, 2.3_
- [ ] 3. Settings store with schema_version
  - Files: crates/store
  - Owner: rust-backend
  - Done when: tests
  - _Requirements: 1.1_
- [ ] 4. Banner, notice and dialog
  - Files: ui/
  - Owner: desktop-ui
  - Done when: component tests
  - _Requirements: 1.2, 1.3, 2.1, 2.2_
- [ ] 5. Traceability
  - Files: docs/reviews/production-safety-qa.md
  - Owner: qa-engineer
  - Done when: table complete
  - _Requirements: 1.1, 1.2, 1.3, 2.1, 2.2, 2.3_
