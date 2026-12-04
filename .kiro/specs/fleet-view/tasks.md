# Tasks: Fleet view with honest readiness (F3)

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [x] 1. Domain Node, Readiness and join logic
  - Files: crates/core/domain
  - Owner: rust-backend
  - Done when: unit tests
  - _Requirements: 1.3, 1.4, 2.1_
- [x] 2. FleetService with pagination and batching against FakeAws
  - Files: crates/core/services
  - Owner: rust-backend
  - Done when: service tests
  - _Requirements: 1.1, 1.2, 2.2_
- [x] 3. AWS adapter with SDK replay tests
  - Files: crates/aws
  - Owner: rust-backend
  - Done when: adapter tests with recorded responses
  - _Requirements: 1.1, 1.2_
- [x] 4. AWS contract note and policy check
  - Files: docs/aws/, policies/
  - Owner: aws-ssm-specialist
  - Done when: action set equals calls
  - _Requirements: 2.2_
- [ ] 5. Fleet table, search, filter, virtualisation
  - Files: ui/
  - Owner: desktop-ui
  - Done when: component tests
  - _Requirements: 3.1, 3.2, 3.3_
- [x] 6. Traceability
  - Files: docs/reviews/fleet-view-qa.md
  - Owner: qa-engineer
  - Done when: table complete
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 3.1, 3.2, 3.3_
- [ ] 7. Security review
  - Files: docs/reviews/
  - Owner: security-reviewer
  - Done when: verdict APPROVED
  - _Requirements: 1.1_
