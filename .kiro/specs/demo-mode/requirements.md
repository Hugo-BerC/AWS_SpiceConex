# Requirements: Demo mode with fake AWS (F10)

Scope: MVP item 10; criterion 14. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Demo composition

- WHEN demo mode is on THE SYSTEM SHALL wire FakeAws and FakeProcess and make no network calls.

Acceptance criteria:

**1.1** With a network-deny test harness, demo mode runs a full flow (context, fleet, session, tunnel) with 0 outbound connections.

**1.2** A banner "DEMO" is visible on every screen (UI test).

**1.3** Demo audit goes to a separate directory and never to the real audit path (test).

**1.4** The demo fleet contains 1,000 synthetic nodes using `i-` IDs of the form `i-0123456789abcdef0` and documentation IP ranges only (data test).

