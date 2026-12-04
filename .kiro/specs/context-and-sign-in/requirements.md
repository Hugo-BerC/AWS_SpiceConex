# Requirements: Context and IAM Identity Center sign-in (F1, F2)

Scope: MVP items 1, 2; criteria 1, 2. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Context selection

- WHEN the user selects a profile and region THE SYSTEM SHALL resolve credentials through the AWS CLI, call `sts:GetCallerIdentity` and show account ID, principal ARN and region.
- WHEN the context changes THE SYSTEM SHALL cancel in-flight reads and clear fleet data and selection.

Acceptance criteria:

**1.1** With `FakeAws` and `FakeCredentials`, `select_context` returns account ID, principal ARN and region, and the UI renders all three (test names `context_shows_identity`, `ui_context_bar_renders`).

**1.2** After a second `select_context`, 0 fleet rows remain and a late response tagged with the old generation is dropped (test `stale_generation_dropped`).

**1.3** Region `us-east-1` is accepted, and `us-east`, `US-EAST-1`, empty and 64-char strings are rejected before any service call (validator test with 5 cases).

**1.4** A profile name not in the discovered list is rejected by membership check (test `unknown_profile_rejected`).

## Requirement 2: Credential handling

- THE SYSTEM SHALL keep credentials in memory only, refresh them under 5 minutes of remaining life, and never persist or print them.

Acceptance criteria:

**2.1** Canary test: access key, secret and session token seeded in `FakeCredentials` appear in none of: diagnostic log, audit file, UI state, process argv, error text (criterion 12 subset).

**2.2** `Clock` fake advanced to 4 minutes before expiry triggers exactly 1 refresh (test `refresh_before_expiry`).

**2.3** An account change after refresh yields `ContextInvalidated` and clears the context (test `account_change_invalidates`).

## Requirement 3: Sign-in

- WHEN credential resolution reports an expired SSO session THE SYSTEM SHALL offer Sign in that runs `aws sso login --profile <p>` as a child process.

Acceptance criteria:

**3.1** The child is spawned with an argument vector, its output is not parsed, exit code 0 triggers re-resolution without app restart (test `sign_in_then_resolve`).

**3.2** Cancel kills the child within 2 s and reports `Cancelled` (test `sign_in_cancel_kills_child`).

**3.3** A profile with `mfa_serial` is listed as unsupported with an explanation string (test `mfa_profile_unsupported`).

