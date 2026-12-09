# ADR-0009: Three operation classes. Impactful operations use plan, then confirm, then execute

- Status: Proposed. Depends on ADR-0007, ADR-0008. Extends ADR-0003. Superseded in part by ADR-0013 (form of the production confirmation for the Access class only) and by ADR-0014 (the typed confirmation of the Execute class).
- Date: 2026-12-03
- Details: `docs/11-aws-auth-and-security-model.md` sections 5 to 7

## Context

The brief requires read-only operation by default and a clear separation of inspection and execution. Run Command and Automation (after the MVP) can change or destroy state on many nodes at once. A shell session started with Session Manager can also run any command, so "connect" is not harmless. Confirmation dialogs that the UI builds from its own state can show something different from what is sent.

## Options

1. **Single confirmation dialog built by the UI.** Simple. The UI can display a different request from the one executed.
2. **Plan, then confirm, then execute, owned by the backend.** The backend resolves targets and the document, stores an immutable plan, and returns a display model. Execution accepts only a plan identifier and a confirmation. The backend sends exactly the stored plan.
3. **Dry run on AWS.** Not available for `SendCommand`. Not relied on.

## Decision

**Option 2**, with three operation classes enforced in the backend:

| Class | Examples | Gate |
|---|---|---|
| Inspect | `GetCallerIdentity`, `DescribeInstanceInformation`, `DescribeInstances`, document reads, status polling | None. Always allowed. Read counts are shown. |
| Access | `StartSession`, `TerminateSession` (MVP) | The user's explicit action. Confirmation when the context is production or more than 3 nodes are selected. Refused in a read-only context. Audit write must succeed first. |
| Execute | `SendCommand`, `StartAutomationExecution`, `CancelCommand`, `StopAutomationExecution` (after MVP) | Execution mode on for this context (time-boxed), a stored plan, a typed confirmation, then execution. Refused in a read-only context. Audit write must succeed first. |

Rules:
- The default for every context is read-only for the Execute class: execution mode is off at start and never persisted.
- Plans expire after 5 minutes, are bound to the context generation, and are discarded if re-resolved targets differ.
- Send operations are never retried after an ambiguous outcome. Automation uses its `ClientToken` for safe retry.
- Cancellation is a request. The UI states "cancel requested" until the service reports a terminal state.
- A configurable per-context `read_only` pattern turns the Access and Execute classes off entirely for that context.

## Consequences

- Run Command (F11) must be built on this flow. It is not a button that calls `SendCommand`.
- The MVP ships the Access class gates and the audit-first rule. The Execute class machinery ships with F11, but its interfaces (`Plan`, `ConfirmationRequirement`) are defined in `core` now so the audit schema and UI contract do not change later.
- More dialogs for the user in production contexts. This is the intended cost.

## Exception: `stop` (M4, review finding N1 of M3)
The audit-first rule has one exception. `stop` (and `stop_all`, which calls it) writes its audit intent **best effort**: if the audit file cannot be written, the session is still terminated. A user must always be able to end a session or tunnel, including when the audit file is full, locked or gone. Compensating controls:
- The outcome record is still attempted after the `TerminateSession` call.
- A failed intent write is not silent: it becomes a warning returned by `take_warnings` and shown in the UI. Outcome write failures raise a warning as ADR-0010 states.
- Starting a session or tunnel keeps the full fail-closed rule. Only ending one is exempt.
- The exception is tested: `stop` with a failing audit sink terminates the session and returns a warning.
