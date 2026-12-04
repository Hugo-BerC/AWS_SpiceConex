# M1: stack spikes S1-S4, workspace scaffold, CI

## What
- Spikes S1-S4 with a stub plugin (`tests/contract/stub-plugin`) and temp AWS config. No AWS call, no credential.
- Cargo workspace (core, aws, auth, exec, store, app), `AppError` and `Secret<T>` stubs, `deny.toml`.
- `ui/` skeleton: Vite, React, strict TypeScript, ESLint, Prettier, Vitest.
- Scripts: `check-deps.mjs` (ADR-0006 rule), `scan-aws-endpoints.mjs`, `check-workflows.mjs`, `smoke-m1.mjs`.
- `.github/workflows/ci.yml`: fmt, clippy, tests, cargo deny, cargo audit, npm lint/typecheck/test/build/audit, scripts, S2, on Windows, macOS and Linux. All actions SHA-pinned.

## Smoke test (Windows)
`node scripts/smoke-m1.mjs` exits 0: spikes S1/S3/S4 PASS, S2 PASS (msedge, 8.10 MB/s), workspace tests PASS, dependency rule PASS, endpoint scan PASS, workflow pin check PASS, 32 script tests PASS, ui build PASS.

## Acceptance criteria
1.1 met on Windows (stub), pending CI for macOS/Linux. 1.2 met on Windows, others pending CI. 1.3 and 1.4 partly met (stub or temp profiles, real-account items are manual). 2.1 Windows met, pending CI. 2.2 met. 2.3 met locally, pending CI. Details: `docs/spikes/m1-spike-report.md`.

## Findings that affect later work
- ConPTY needs the host to answer `ESC[6n`; Ctrl+C kills the child under ConPTY.
- `aws` must be resolved explicitly (`aws.exe`) on Windows. Expired SSO: exit 255, stderr contains `SSO Token`.
- Real plugin output line and real profiles are in `docs/release/spikes-checklist.md`.

## Dependencies
`portable-pty`, `zeroize`, `terminal_size` (stub only), React, Vite, TypeScript, ESLint, Prettier, Vitest, Testing Library, jsdom, `@xterm/xterm`, `playwright`. Justification in the report. Tauri and S5 are deferred.

## Review
Task 7 (independent security review) pending; ADR-0001 Status unchanged.
