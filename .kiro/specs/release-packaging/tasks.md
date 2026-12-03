# Tasks: Signed installers, checksums, SBOM and CI gates

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [ ] 1. CI workflow with matrix and gates
  - Files: .github/workflows/
  - Owner: release-devsecops
  - Done when: workflow lint
  - _Requirements: 1.1, 1.3_
- [ ] 2. AWS endpoint source scan
  - Files: scripts/
  - Owner: release-devsecops
  - Done when: seeded violation fails
  - _Requirements: 1.2_
- [ ] 3. SBOM, checksums and dry-run bundle
  - Files: .github/workflows/, scripts/
  - Owner: release-devsecops
  - Done when: artifacts verify
  - _Requirements: 2.1, 2.2_
- [ ] 4. Secret scan and signing config review
  - Files: docs/reviews/
  - Owner: security-reviewer
  - Done when: verdict APPROVED
  - _Requirements: 2.3_
- [ ] 5. Release checklist
  - Files: docs/release/
  - Owner: release-devsecops
  - Done when: file exists
  - _Requirements: 2.4_
