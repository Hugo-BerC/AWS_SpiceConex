# ADR-0008: One explicit context object, pinned to a verified identity and a generation

- Status: Proposed. Depends on ADR-0004.
- Date: 2026-12-03
- Details: `docs/10-architecture.md` section 4, `docs/11-aws-auth-and-security-model.md` section 4

## Context

The worst operational error for this tool is acting in the wrong account, role or region. The legacy app read profile and region from UI fields at the time of each action and left stale results visible after a switch.

## Options

1. **Ambient selection.** Services read "current profile and region" from shared state when they run.
2. **Context passed by value.** Every service call receives an immutable `Context` snapshot. Identity is verified before the context becomes usable. Late results from an older context are discarded.
3. **Separate window or process per context.** Strong isolation. Heavy, and unnecessary for a single-context MVP.

## Decision

**Option 2.**

- `Context` fields: `profile`, `region`, `partition`, `account_id`, `principal_arn`, `generation` (monotonic counter), `production` (bool, from user patterns), `read_only` (bool, from user patterns). A `Context` exists only after `sts:GetCallerIdentity` succeeded with the resolved credentials.
- Selecting a profile or region creates a new `Context` with `generation + 1`. All in-flight reads for the old generation are cancelled and their late results are dropped by the service that receives them.
- Every service method that calls AWS takes `&Context` and builds its client from it. No service keeps "current context" state of its own.
- On every credential refresh the account ID from `GetCallerIdentity` is compared with the context. A different account invalidates the context and the user must re-select. A changed principal ARN with the same account is shown as a warning and recorded in the audit log.
- Running sessions and tunnels keep the `Context` they were started with and show it as a badge. Switching context never changes them.
- The context bar (profile, account ID, principal, region, production marker) is always visible. Every confirmation dialog renders the `Context` held by the backend, not a value sent by the UI.

## Consequences

- No hidden global state. Tests construct a `Context` and call services directly.
- A switch costs one `GetCallerIdentity` call and a fleet reload.
- Multi-region and multi-profile fleets (F14) need a "context set" type. The single-context type does not block it, because services already take a context argument.
