# Tasks: Stack spikes S1 to S4 and workspace scaffold

Owner agents are defined in `docs/13-agent-and-skill-design.md`. Every task ends with a commit that records the check run. Requirement IDs refer to `requirements.md`.

- [x] 1. Create Cargo workspace and empty crates with the dependency rule script
  - Files: crates/**, scripts/
  - Owner: rust-backend
  - Done when: script test fails on a forbidden edge
  - _Requirements: 2.1, 2.2_
- [x] 2. Create ui/ with Vite, React, strict TypeScript, ESLint, Prettier
  - Files: ui/**
  - Owner: desktop-ui
  - Done when: npm run build exits 0
  - _Requirements: 2.1_
- [x] 3. Spike S1 with a stub plugin in portable-pty
  - Files: crates/exec/**
  - Owner: rust-backend
  - Done when: test records env and resize on 3 OSes in CI
  - _Requirements: 1.1_
- [x] 4. Spike S2 xterm.js stream test
  - Files: ui/**
  - Owner: desktop-ui
  - Done when: result table in ADR-0001
  - _Requirements: 1.2_
- [x] 5. Write manual checklist for S3 and S4
  - Files: docs/release/spikes-checklist.md
  - Owner: release-devsecops
  - Done when: checklist exists, owner runs it
  - _Requirements: 1.3, 1.4_
- [x] 6. Add deny.toml and CI skeleton
  - Files: deny.toml, .github/**
  - Owner: release-devsecops
  - Done when: cargo deny check exits 0
  - _Requirements: 2.3_
- [ ] 7. Security review of scaffold
  - Files: docs/reviews/
  - Owner: security-reviewer
  - Done when: verdict APPROVED
  - _Requirements: 2.2, 2.3_
