# M7 checklist

Status: in progress. Items are added by each M7 feature.

## CI layer (FEAT-001)

- [x] `audit.yml`: `cargo deny check`, `cargo audit`, `npm audit --audit-level=high` on pull requests, pushes to main and a daily schedule.
- [x] `contract-nightly.yml`: plugin contract tests against the stub plugin on Windows, macOS and Linux, nightly and on demand. It runs `scripts/scan-aws-endpoints.mjs` first and uses no AWS credentials.
- [x] `release.yml`: build-only skeleton, `workflow_dispatch` only, no tag trigger, no publish step. Real build steps come with FEAT-002.
- [x] `scripts/check-workflows.mjs` enforces SHA pins, `contents: read` at top level, justified job-level write permissions, no publish commands, no `pull_request_target`, and the four required workflow files.
- [x] `scripts/scan-secrets.mjs` runs in `ci.yml`: no PEM headers, access-key shapes or long base64 runs outside documented synthetic seeds.

## Known gap: real plugin contract

The nightly contract run uses the stub plugin only. It does not download the newest released Session Manager plugin, because that needs a download host on the network allowlist and a checksum policy that the owner has not set. Until then, the real plugin stays covered by spike S1/S4 and the owner's manual checklist. Revisit when a download host and checksum source are approved.
