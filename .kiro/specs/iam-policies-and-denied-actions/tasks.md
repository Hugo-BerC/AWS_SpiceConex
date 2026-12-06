# Tasks: Published IAM policies and denied-action display (F9)

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [x] 1. Split MVP policy into per-capability files
  - Files: policies/
  - Owner: aws-ssm-specialist
  - Done when: script test
  - _Requirements: 1.1, 1.3_
- [x] 2. Policy lint script
  - Files: scripts/
  - Owner: release-devsecops
  - Done when: script fails on seeded violations
  - _Requirements: 1.1, 1.4_
- [x] 3. AccessDenied mapping
  - Files: crates/aws
  - Owner: rust-backend
  - Done when: adapter tests
  - _Requirements: 2.1, 2.2_
- [x] 4. Action-set equality review
  - Files: docs/reviews/
  - Owner: security-reviewer
  - Done when: table with 0 extra, 0 missing
  - _Requirements: 1.2_
- [x] 5. Manual sandbox checklist
  - Files: docs/release/
  - Owner: aws-ssm-specialist
  - Done when: file exists
  - _Requirements: 2.3_
