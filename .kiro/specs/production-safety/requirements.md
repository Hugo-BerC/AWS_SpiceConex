# Requirements: Production marker and confirmation (F8)

Scope: MVP item 8; criterion 7. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Markers

- THE SYSTEM SHALL mark a context production or read-only when the profile name or account ID matches a user pattern.

Acceptance criteria:

**1.1** Patterns match profile name and 12-digit account ID. A table of 8 inputs gives the expected flags (test).

**1.2** With no patterns configured, a one-time notice states that nothing is marked production (UI test).

**1.3** The banner contains the text "PRODUCTION" and a non-colour marker (UI test).

## Requirement 2: Confirmation rendering

- THE SYSTEM SHALL render confirmations from backend data.

Acceptance criteria:

**2.1** The dialog shows account ID, matched pattern, principal ARN, region, targets and operation, equal to the `ConfirmationRequired` payload (UI test comparing payload and text).

**2.2** Typing the wrong last 4 digits keeps the action disabled (UI test).

**2.3** A read-only context refuses Access operations (service test, 0 AWS calls).

