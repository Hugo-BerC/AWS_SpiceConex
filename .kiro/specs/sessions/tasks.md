# Tasks: Interactive sessions in embedded terminals (F4)

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [ ] 1. Operation class gates and ConfirmationRequirement
  - Files: crates/core/domain
  - Owner: rust-backend
  - Done when: unit tests
  - _Requirements: 2.1, 2.2, 2.3_
- [ ] 2. SessionService with FakeAws, FakeProcess, MemoryAudit
  - Files: crates/core/services
  - Owner: rust-backend
  - Done when: service tests
  - _Requirements: 1.2, 1.3, 1.4, 3.2_
- [ ] 3. Plugin adapter and PTY host with stub plugin contract test
  - Files: crates/exec
  - Owner: rust-backend
  - Done when: contract test on 3 OSes
  - _Requirements: 1.1, 3.1_
- [ ] 4. Commands and bounded terminal channel
  - Files: crates/app
  - Owner: rust-backend
  - Done when: flood test
  - _Requirements: 3.1, 3.4_
- [ ] 5. Terminal tabs, registry list, stop, quit dialog, copy CLI
  - Files: ui/
  - Owner: desktop-ui
  - Done when: component tests
  - _Requirements: 3.3, 3.4, 3.5, 2.1_
- [ ] 6. Canary and traceability
  - Files: docs/reviews/sessions-qa.md
  - Owner: qa-engineer
  - Done when: table complete
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 2.3, 3.1, 3.2, 3.3, 3.4, 3.5_
- [ ] 7. Security review
  - Files: docs/reviews/
  - Owner: security-reviewer
  - Done when: verdict APPROVED
  - _Requirements: 1.1, 1.2_
