# Requirements: Published IAM policies and denied-action display (F9)

Scope: MVP item 9; criterion 13. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: implemented in M4. Each criterion is marked Met or Not met below.

## Requirement 1: Policies

- THE SYSTEM SHALL publish one least-privilege policy file per capability.

Acceptance criteria:

**1.1** Each file in `policies/` parses as JSON and has placeholders only (no 12-digit account ID other than `ACCOUNT_ID`) (script test). **[Met]** Evidence: docs/reviews/iam-policies-qa.md.

**1.2** For every capability the set of IAM actions equals the set of AWS calls in the adapter (review table in `docs/reviews/`, 0 extra and 0 missing). **[Met]** Evidence: docs/reviews/iam-policies-qa.md.

**1.3** Every action has a Service Authorization Reference link in docs/11 section 7. **[Met]** Evidence: docs/reviews/iam-policies-qa.md.

**1.4** No statement contains `ssm:*`, `*` actions or `iam:PassRole` without `iam:PassedToService` (script test). **[Met]** Evidence: docs/reviews/iam-policies-qa.md.

## Requirement 2: Denied-action display

- WHEN AWS returns AccessDenied THE SYSTEM SHALL show the denied action and resource.

Acceptance criteria:

**2.1** Recorded AccessDenied message for `ssm:StartSession` yields `AccessDenied{action:"ssm:StartSession", resource}` after redaction (adapter test). **[Met]** Evidence: docs/reviews/iam-policies-qa.md.

**2.2** A message in an unknown format yields a generic denied error with the redacted text and no crash (test). **[Met]** Evidence: docs/reviews/iam-policies-qa.md.

**2.3** Items not verifiable without AWS are in a manual checklist file with 1 line per item (file exists). **[Met (file exists; the checks are owner items)]** Evidence: docs/reviews/iam-policies-qa.md.

