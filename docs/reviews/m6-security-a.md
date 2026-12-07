# M6 layer a security review (UI accessibility changes)

Reviewer: security reviewer agent. Not the author. Range: `origin/main...HEAD` (commits 441ab43, 0b5c3e7). Verdict: APPROVED, no blockers.

## Scope
`ConfirmDialog.tsx`, `QuitDialog.tsx`, new `useDialogFocus.ts`, `styles.css`, `a11y.test.tsx`, `docs/reviews/m6-accessibility.md`, `docs/release/m6-checklist.md`. No Rust, IAM, `.kiro`, package.json or lockfile change.

## Checklist
| Line | Result | Evidence |
|---|---|---|
| Dependency rule | n/a | No Cargo or crate file touched. |
| IPC | pass | No new command or event. Dialogs still call only `onConfirm(token, typed)` and `onCancel`. |
| Credentials | pass | No credential or token type touched. The dialog handles the confirmation token as before. |
| Redaction | n/a | No new free-text path to logs or audit. The hook reads no text content. |
| Audit | n/a | No backend change. |
| Context and production confirmation | pass | The prompt is still rendered only from the backend `prompt` (account, region, principal, operation, targets, ports, matched pattern). The Confirm button stays `disabled={!ready}` and `typed.trim() === req.last4` is unchanged, so typed confirmation is not weakened. |
| Focus and keyboard safety | pass | Initial focus goes to the first focusable element. In the button-only case that is Cancel. In the type-last-4 case it is the input, and Confirm is disabled until the text matches. Escape maps to `onCancel` (the safe action). Tab and Shift+Tab are trapped inside the dialog. Focus returns to the opener on close. |
| Processes | n/a | No change. |
| IAM | n/a | No policy change. |
| Supply chain | pass | No new dependency (package.json and lockfile unchanged). Author recorded `npm audit` 0 vulnerabilities and `npm ci --ignore-scripts`, which I did not re-run. |
| Hooks and permissions | pass | No `.kiro` change. |
| Docs hygiene | pass | Grep of added doc lines for `AKIA`, `ASIA` and 12-digit runs found nothing. |

## Non-blocking observations (backlog)
1. The key listener is on `document`. Two dialogs mounted at once would both receive Escape and Tab. The app shows one at a time today. If that changes, scope the handler to the topmost dialog.
2. The trap does not set the rest of the page `inert`. Screen-reader virtual cursors can leave the dialog. The manual screen-reader pass in `m6-checklist.md` covers this and it is not a security issue.
3. Commit 441ab43 and 0b5c3e7 have the same subject. 0b5c3e7 only adds the docs. Squash or keep, the owner's choice.

## Not reviewed
I did not re-run the test suites, ESLint, Prettier or `npm audit`. I did not review the context bar, PRODUCTION banner or demo banner markup beyond the diff, because the diff leaves them unchanged. I did not check colour contrast values or real-window behaviour. Both are on the owner's manual checklist.
