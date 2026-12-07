# M6 layer a gate (accessibility)

Verdict: APPROVED.

Inputs: `docs/reviews/m6-security-a.md` (APPROVED, no findings) and `docs/reviews/m6-quality-a.md` (APPROVED, no findings). Neither review reports a HIGH or MEDIUM finding, so nothing blocks.

## Blocking findings

None.

## Non-blocking items (for `docs/08-backlog.md`)

1. The dialog key listener is on `document`. If two dialogs are ever mounted at once, both receive Escape and Tab. Scope the handler to the topmost dialog if that changes. (security)
2. The focus trap does not set the rest of the page `inert`. Screen-reader virtual cursors can leave the dialog. Covered by the manual screen-reader pass in `docs/release/m6-checklist.md`. (security)
3. Commits 441ab43 and 0b5c3e7 have the same subject. Squash or keep, the owner's choice. (security, quality)

## Not verified by the reviewers

Neither reviewer re-ran the test suites, ESLint, Prettier or `npm audit`. Evidence comes from the author's commit messages (vitest 42 passed, npm audit 0). Real window behaviour, measured contrast, screen reader behaviour and aria-modal engine support are on the owner's manual checklist.

## Duplicates

The same-subject commit note appears in both reviews and is merged into item 3.
