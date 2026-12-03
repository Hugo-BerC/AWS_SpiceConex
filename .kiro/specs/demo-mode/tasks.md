# Tasks: Demo mode with fake AWS (F10)

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [ ] 1. Fakes with scripted scenarios
  - Files: crates/core test support
  - Owner: rust-backend
  - Done when: tests
  - _Requirements: 1.1, 1.4_
- [ ] 2. Demo composition and separate audit dir
  - Files: crates/app
  - Owner: rust-backend
  - Done when: network-deny test
  - _Requirements: 1.1, 1.3_
- [ ] 3. Demo banner and toggle
  - Files: ui/
  - Owner: desktop-ui
  - Done when: component test
  - _Requirements: 1.2_
- [ ] 4. Traceability
  - Files: docs/reviews/demo-mode-qa.md
  - Owner: qa-engineer
  - Done when: table complete
  - _Requirements: 1.1, 1.2, 1.3, 1.4_
