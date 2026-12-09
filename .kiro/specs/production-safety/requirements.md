# Requirements: Production marker and confirmation (F8)

Scope: MVP item 8; criterion 7. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: implemented in M4. Each criterion is marked Met or Not met below.

## Requirement 1: Markers

- THE SYSTEM SHALL mark a context production or read-only when the profile name or account ID matches a user pattern.

Acceptance criteria:

**1.1** Patterns match profile name and 12-digit account ID. A table of 8 inputs gives the expected flags (test). **[Met]** Evidence: docs/reviews/production-safety-qa.md.

**1.2** With no patterns configured, a one-time notice states that nothing is marked production (UI test). **[Met]** Evidence: docs/reviews/production-safety-qa.md.

**1.3** The banner contains the text "PRODUCTION" and a non-colour marker (UI test). **[Met]** Evidence: docs/reviews/production-safety-qa.md.

## Requirement 2: Confirmation rendering

- THE SYSTEM SHALL render confirmations from backend data.

Acceptance criteria:

**2.1** The dialog shows account ID, matched pattern, principal ARN, region, targets and operation, equal to the `ConfirmationRequired` payload (UI test comparing payload and text). **[Met]** Evidence: docs/reviews/production-safety-qa.md.

**2.2** The production dialog has no typed field. It opens nothing until Confirm is pressed, and Escape and Cancel never confirm (UI test, e2e). A confirmation token works once and not after 5 minutes (service test). Changed by ADR-0013 on 2026-12-09; before that, 2.2 required the typed last 4 digits. **[Met]** Evidence: `ui/src/components/ConfirmDialog.test.tsx`, `crates/core/src/services/run_tests.rs`, `tests/e2e/scenarios.mjs`.

**2.3** A read-only context refuses Access operations (service test, 0 AWS calls). **[Met]** Evidence: docs/reviews/production-safety-qa.md.

