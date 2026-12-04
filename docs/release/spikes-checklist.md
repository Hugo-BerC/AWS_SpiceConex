# Spikes manual checklist

Run by the owner in a sandbox account. Not part of CI. Complements `docs/spikes/m1-spike-report.md`.

- [ ] S1: start a real shell session with the installed plugin from the PTY host. Confirm the plugin runs with the response only in `AWS_SSM_START_SESSION_RESPONSE`, resize works, and Ctrl+C reaches the remote shell and does not end the plugin. Do this on Windows, macOS and Linux.
- [ ] S1: confirm whether the plugin needs the profile credentials to reconnect after a dropped connection.
- [ ] S2: open a fast log stream (for example `yes | head -c 10M`) in the embedded terminal under real WebView2, WKWebView and WebKitGTK. The CI check uses msedge and Playwright webkit only.
- [ ] S3: role-chain profile (`role_arn` with `source_profile`) with `aws configure export-credentials --format process`. Expect exit 0 and the four JSON keys.
- [ ] S3: a real expired IAM Identity Center token. Record exit code and stderr, and confirm the `SignInRequired` mapping (exit 255 and `SSO Token` in stderr was seen only for an absent token).
- [ ] S4: real plugin port forward for both documents. Record the exact "waiting" line and the behaviour on a busy local port.
- [ ] After the plugin is killed without `TerminateSession`, record how long the session stays open on AWS.

See also: `docs/release/m2-checklist.md` (context, credentials, fleet and audit checks for Milestone 2).
