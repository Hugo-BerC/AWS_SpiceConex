# Requirements: Interactive sessions in embedded terminals (F4)

Scope: MVP item 4; criteria 5, 6, 7, 10. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Open a session

- WHEN the user opens a session on a Ready or Unknown node THE SYSTEM SHALL write the audit intent, call `StartSession`, start the plugin in a PTY with the response in the environment, and register the run.

Acceptance criteria:

**1.1** Stub plugin records argv and env: the response is in `AWS_SSM_START_SESSION_RESPONSE` and absent from argv (test `token_in_env_not_argv`).

**1.2** If the audit write fails, `StartSession` is called 0 times and the error kind is `AuditUnavailable` (test `audit_fail_closed`).

**1.3** If the plugin spawn fails, `TerminateSession` is called once and the run is Failed (test `spawn_failure_terminates`).

**1.4** A context change during `StartSession` leads to 1 `TerminateSession` call and 0 spawns (test `stale_start_session_terminated`).

## Requirement 2: Confirmation

- WHEN the context is production or more than 3 nodes are selected THE SYSTEM SHALL require a backend-rendered confirmation.

Acceptance criteria:

**2.1** With 4 nodes, `open_session` returns `ConfirmationRequired` naming account, region and 4 targets, and starts 0 sessions until `confirm` (test).

**2.2** In a production context with 1 node a confirmation naming account, region, principal and target is required, answered by a button press with no typed text (ADR-0013; test that nothing starts before confirm and the token works once).

**2.3** A read-only context refuses `open_session` with 0 audit and 0 AWS calls (test).

## Requirement 3: Terminal and lifecycle

- THE SYSTEM SHALL stream terminal bytes with bounded memory and end sessions cleanly.

Acceptance criteria:

**3.1** A 100 MB output flood keeps process memory growth under 50 MB (bounded channel test).

**3.2** `stop` calls `TerminateSession`, kills the plugin after 5 s if still alive, and sets Ended (test with FakeProcess ignoring SIGTERM).

**3.3** Closing the tab equals `stop` (UI test).

**3.4** Quit with 2 running sessions lists both and offers stop-all or cancel (UI and service test).

**3.5** "Copy equivalent CLI command" produces a command with no token (test).

