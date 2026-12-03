# Requirements: Preflight checks (F6)

Scope: MVP item 6; criterion 11. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Tool detection

- WHEN the app starts or the user requests it THE SYSTEM SHALL report AWS CLI and plugin presence and version.

Acceptance criteria:

**1.1** With `aws --version` reporting 2.8.9, the finding is "too old" with the install link. 2.9.0 passes (test with stub output).

**1.2** Plugin 1.2.763.0 fails, 1.2.764.0 passes (test).

**1.3** Missing binaries produce a finding and disable connect actions (service and UI test).

**1.4** The preflight code path performs 0 downloads and 0 installer launches (source scan test for network and spawn of installers).

## Requirement 2: Agent versions

- THE SYSTEM SHALL warn when a node agent is below the minimum for a mode.

Acceptance criteria:

**2.1** Agent 3.0.221.0 warns for port forwarding, 3.0.222.0 does not. 3.1.1373.0 warns for remote host, 3.1.1374.0 does not (4 tests).

**2.2** Result is cached per process and refreshed on request (test counts spawns).

