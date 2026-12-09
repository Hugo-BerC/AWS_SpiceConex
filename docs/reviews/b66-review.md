# Security review: B66 (e2e flake fix)

Verdict: APPROVED

Range: `origin/main...HEAD` in `.worktrees/b66`. Changed: `.github/workflows/ci.yml`, `tests/e2e/run.mjs`, `tests/e2e/README.md`, `docs/08-backlog.md`. The workflow change adds one artifact upload, so the review applies.

## Checklist

| Item | Evidence | Result |
|---|---|---|
| Workflow permissions | No `permissions` change. Top-level `permissions: contents: read` (ci.yml line 8) still applies. `upload-artifact` needs no extra scope. | Pass |
| Pinned action | `actions/upload-artifact@cf430e03...` (v7.0.2). The GitHub API resolves tag v7.0.2 to that exact commit. Same SHA-plus-comment style as the other actions. | Pass |
| Trigger | `if: failure()`, same job. No `pull_request_target`, no new trigger, no new secrets reference. | Pass |
| Uploaded content | `tests/e2e/out/` holds Playwright traces (`sources: false`) and screenshots. Source is the demo backend (fake AWS, no credentials, no network; CI has no AWS credentials). Page text is synthetic. | Pass |
| Secrets in the trace | The job passes no secrets. Diagnostics print command names, timings, console errors and event names, not payloads or environment. Console and alert text is truncated. | Pass |
| Scope and retention | Path limited to `tests/e2e/out/` (gitignored), `if-no-files-found: ignore`, `retention-days: 7`, name per OS. | Pass |
| Test hygiene | `warmFonts` loads built CSS into a blank page with `setContent`, runs no UI script, fetches nothing. Frozen prototype and CSP checks are kept. No control weakened. | Pass |
| Dependencies | None added. | Pass |

## Non-blocking notes

- Artifacts of public repos are downloadable by anyone. Content is synthetic, so this is acceptable. If e2e ever runs against real data, drop the upload.

## Not reviewed

Functional correctness of the flake fix and Windows runner behaviour. `cargo deny`, `cargo audit` and `npm audit` were not run because no dependency changed.
