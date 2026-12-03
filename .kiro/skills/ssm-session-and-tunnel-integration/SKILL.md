---
name: ssm-session-and-tunnel-integration
description: Implement or review SpiceConex use of AWS Systems Manager Session Manager: StartSession, TerminateSession, the session plugin, port-forwarding documents, fleet discovery and readiness. Use when working on crates/aws, crates/exec, SessionService, TunnelService or FleetService.
---
# SSM session and tunnel integration
## Facts to build on (sources in docs/09 section 3 and docs/11 section 7)
- `StartSession` returns `SessionId`, `StreamUrl`, `TokenValue`. The plugin is started with the response in the environment variable `AWS_SSM_START_SESSION_RESPONSE` (never argv).
- No `DocumentName` gives the default shell. Port forwarding uses `AWS-StartPortForwardingSession` (`portNumber`, `localPortNumber`) or `AWS-StartPortForwardingSessionToRemoteHost` (`host`, `portNumber`, `localPortNumber`). `Reason` is 1 to 256 characters, prefixed `SpiceConex <version>; `.
- Agent minimums: 3.0.222.0 port forwarding, 3.1.1374.0 remote host. Plugin 1.2.764.0. CLI 2.9.0.
- Fleet = `DescribeInstanceInformation` (all pages) left-joined with `DescribeInstances` (batches of at most 100 IDs). Readiness is tri-state: Ready (Online), Not ready (with cause), Unknown (AccessDenied).
## Procedure: add or change an AWS call
1. Write the contract first: operation, input, pagination, retry attempts (reads 3, `StartSession` 1), error mapping to `AppError`, IAM action and resource.
2. Add the method to the `AwsApi` port in `core` only if a fake needs it. Implement in `crates/aws`. Implement the fake in the same change.
3. Page every list call. Test a 1,000-node stub across several pages.
4. Map `AccessDenied` to `AccessDenied{action, resource}` from the service message after redaction.
5. Update `policies/*.json` and the table in `docs/11` section 7 in the same commit. Hand the diff to `security-reviewer`.
## Procedure: session or tunnel launch
1. Order: validate, class gate (ADR-0009), audit intent (fail closed), port probe (tunnels), `start_session`, spawn plugin, state change. On spawn failure call `terminate_session` at once.
2. Check the context generation after every await. Stale means terminate and do not spawn.
3. Tunnel is Ready only after the plugin line "waiting for connections" and a connect probe. Timeout 30 s means Failed and terminate.
4. Stop: `TerminateSession` first, kill after 5 s.
## References
https://docs.aws.amazon.com/systems-manager/latest/APIReference/API_StartSession.html , https://docs.aws.amazon.com/systems-manager/latest/userguide/session-manager-working-with-sessions-start.html , `docs/legacy/04-runel-and-connection-analysis.md`
## Validation
- No AWS call outside `crates/aws`. No real endpoint in tests (source scan).
- Contract test: token in env, absent from argv. Tests for stale generation, spawn failure, early plugin exit, busy port, port 0.
- Every IAM action used appears in a policy file and no extra action does.