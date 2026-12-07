# M6 layer a quality review

Verdict: APPROVED. No blockers.

Checked against the task: ConfirmDialog and QuitDialog gain focus-in, Tab/Shift+Tab trap, Escape to cancel (never confirm) and focus return via useDialogFocus. Audit claims match the code: PRODUCTION banner has text, aria-hidden signs, double border and role=alert (ContextBar.tsx:28-34, styles.css:17-21, 33-34); demo banner has text, dashed border, role=status (App.tsx:83); read-only has text and role=status. Dialogs keep role, aria-modal and aria-labelledby. Owner-only items (real window, screen reader, measured contrast, aria-modal engine support) are in docs/release/m6-checklist.md and the audit states they are unverified. No dependency added, with a stated reason for omitting axe. No existing test changed.

Evidence: commit messages record eslint, prettier, tsc, npm audit (0) and vitest (42 passed); not re-run. Commit 441ab43 and 0b5c3e7 carry the same message; harmless duplication, not a blocker.
