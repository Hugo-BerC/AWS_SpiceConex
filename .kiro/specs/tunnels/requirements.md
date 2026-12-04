# Requirements: Tunnels, the Runel interpretation (F5)

Scope: MVP item 5; criteria 8, 9. Source of truth for behaviour: `docs/06-functional-scope.md` and `docs/07-mvp.md`. Status: skeleton, not implemented.

## Requirement 1: Start a tunnel

- WHEN the user opens a tunnel THE SYSTEM SHALL validate the spec, probe the local port, audit, call `StartSession` with the port-forwarding document and spawn the plugin with piped stdio.

Acceptance criteria:

**1.1** Port 0, 65536 and an occupied port are rejected with 0 AWS calls (3 tests; occupied port uses a real listener in the test).

**1.2** Node-port mode sends document `AWS-StartPortForwardingSession` with `portNumber` and `localPortNumber`. Remote-host mode sends `AWS-StartPortForwardingSessionToRemoteHost` with `host` as well (2 FakeAws assertions).

**1.3** `remote_host` of 254 characters, with whitespace or control characters is rejected (validator tests).

**1.4** A second tunnel to the same local port is refused by the registry before the OS probe (test).

## Requirement 2: Readiness and failure

- THE SYSTEM SHALL show Ready only after the plugin reports it is waiting and a connect probe succeeds.

Acceptance criteria:

**2.1** State stays Starting until the stub plugin prints the readiness line, then Ready (test). Exact line is from spike S4.

**2.2** Plugin exits before Ready: state Failed with redacted stderr and an audit record with outcome `failure` (test with canary secret in stderr).

**2.3** No Ready within 30 s: Failed(timeout) and 1 `TerminateSession` call (test with FakeClock).

## Requirement 3: Favourites and stop

- THE SYSTEM SHALL save named tunnel specs per profile and region and stop tunnels on demand.

Acceptance criteria:

**3.1** 201st favourite is rejected. Name of 65 characters is rejected. Saved file contains no credential fields (test).

**3.2** Stop terminates the session and kills the plugin; registry shows Ended (test).

**3.3** Ports below 1024 show a privilege warning without elevation (UI test).

