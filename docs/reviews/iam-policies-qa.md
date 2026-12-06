# QA: iam-policies-and-denied-actions

Status: M4, layers a to d. Traceability report, not a security review. The review of each action against the Service Authorization Reference is `docs/reviews/iam-policy-action-review.md` (SAR read 2026-12-04). Commands: `node scripts/smoke-m4.mjs`, `cargo test -p aws`, `cd ui; npm test`.

| Criterion | Test or document | Status |
|---|---|---|
| 1.1 files parse, placeholders only | `scripts/check-policies.mjs` (JSON, no 12-digit number) and `check-policies.test.mjs` (13 seeded violations) | Met |
| 1.2 action set equals the adapter's calls, 0 extra, 0 missing | `scripts/policy-matches-code.test.mjs` (MVP actions equal the SDK calls plus plugin-side `ResumeSession` and `OpenDataChannel`; per-capability union equals MVP) and the table in `iam-policy-action-review.md` | Met |
| 1.3 each action has an SAR link in docs/11 section 7 | Section 7 tables cite SAR-SSM, SAR-EC2, SAR-STS and SAR-MSG per action; the review confirms every action against the SAR pages | Met |
| 1.4 no `ssm:*`, `*` action, or `PassRole` without `iam:PassedToService` | `check-policies.mjs` and seeded tests (star action, service star, PassRole without condition, star resource for a session action, Deny, NotAction) | Met |
| 2.1 recorded AccessDenied for `ssm:StartSession` gives action and resource, redacted | `start_session_denied_has_action_and_resource`, `start_session_access_denied_keeps_action`, `denied_message_with_access_key_canary_is_redacted` (aws replay tests); `denied_action_parses_action_and_resource`, `denied_resource_canary_does_not_survive` (core); UI `App.test.tsx` "denied action notice" shows action and resource as given | Met |
| 2.2 unknown format gives a generic denied error, no crash | `denied_unknown_format_is_generic_denied_with_call_action` (aws) | Met |
| 2.3 non-verifiable items in a manual checklist | `docs/release/m4-checklist.md` (section "IAM policies") | Met (file exists). The checks themselves are owner items |
| MVP 13: each policy reviewed against the SAR | `iam-policy-action-review.md` | Met for the review. Access Analyzer `ValidatePolicy` and the sandbox run are owner items, still open |

Open findings of the review (non-blocking, in `docs/08-backlog.md` as B47): `OwnSessionsOnly` in the MVP file uses `session/*` in any region and account while the per-capability files use `REGION` and `ACCOUNT_ID`. Three unverified AWS facts stay unverified until the sandbox run (AWS-owned document ARN account segment, behaviour without `SSM-SessionManagerRunShell`, why the AWS quick-start includes `ssm:SendCommand`).
