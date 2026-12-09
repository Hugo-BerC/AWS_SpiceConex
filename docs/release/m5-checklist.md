# M5 real-account checklist (owner)
Not part of CI. The owner runs this. No agent has run any step here, and no automated M5 test touched AWS: all of them used fakes, the stub plugin (`tests/contract/stub-plugin`), demo mode and a real browser against the demo backend. Nothing below is claimed as verified until a row in the results table is filled in.

Rules for the run:
- Use a sandbox account you own. Never a production account. Do not paste credentials, tokens, account IDs or ARNs into this file or the PR. In the results table use an alias you invent (for example `sandbox-a`).
- Record exit codes, line text and message formats only.
- Complements `spikes-checklist.md`, `m2-checklist.md`, `m3-checklist.md` and `m4-checklist.md`. Items already listed there are referenced, not repeated, unless M5 changes what to record.

Criteria that these steps unblock (from `docs/reviews/m5-criteria-map.md`): `mvp/13` (owner part), `mvp/16`, `demo-mode/1.1` (owner part), `iam-policies-and-denied-actions/2.3`, `stack-spikes-and-scaffold/1.1` to `1.4`. Criteria `mvp/15` and `release-packaging/2.1` to `2.4` are release work (M7) and are not part of this run.

## 0. Preparation
- [ ] AWS CLI v2.9.0 or later and Session Manager plugin 1.2.764.0 or later are installed. Run `aws --version` and `session-manager-plugin --version`. Record both outputs (version text only).
- [ ] Two or three EC2 instances in the sandbox account with the SSM Agent online, and one node that is not managed (no instance profile). One instance listens on a TCP port (for example 22 or 8080). If you want a remote-host tunnel, a second private host reachable from that instance.
- [ ] Tag the nodes you may enter with a key and value of your choice (the policy below is tag-scoped).
- [ ] An AWS CLI profile for IAM Identity Center that uses a permission set carrying the policy in section 1. Test also with a role profile if you use them.
- [ ] Build or install the app for each OS you test. Keep the data directory default.

## 1. Published IAM policy under test
Attach only these policies to the permission set or role, one test pass per row of the table in section 7:

| Pass | Policy file | Scope |
|---|---|---|
| A | `policies/mvp-least-privilege.json` | Baseline: fleet read, shell, both tunnel documents, own sessions |
| B | `policies/sessions-least-privilege.json` plus the fleet read statement from pass A | Shell sessions only |
| C | `policies/tunnels-least-privilege.json` plus the fleet read statement from pass A | Tunnels only |

Replace `REGION`, `ACCOUNT_ID`, `TAG_KEY` and `TAG_VALUE` in your own copy. Do not commit the edited copy.

- [ ] IAM Access Analyzer `ValidatePolicy` on each of the three files. Record the findings by id and severity (criterion `mvp/13`, `iam-policies-and-denied-actions/2.3`).
- [ ] For each pass, perform the steps in section 3 that the policy allows and confirm those it does not allow fail with a denied-action notice. Record every extra action AWS demands. Known open questions: `ssm:SendCommand` for the CLI path, the `SSM-SessionManagerRunShell` document ARN, `kms:GenerateDataKey` with KMS encrypted sessions, the account segment of AWS-owned document ARNs (`docs/reviews/iam-policy-action-review.md` findings 2 to 4, `docs/11-aws-auth-and-security-model.md` section 10 items 1 to 3).
- [ ] CloudTrail shows only the actions listed in `docs/aws/m3-start-terminate-session.md`, plus `GetCallerIdentity`, `DescribeInstanceInformation` and `DescribeInstances`. Each `StartSession` carries the `SpiceConex <version>;` reason prefix.

## 2. Real plugin and spikes (criteria `mvp/16`, `stack-spikes-and-scaffold/1.1` to `1.4`)
- [ ] S1: start a shell through the real plugin in the app. Resize the window, run `top` or `htop`, press Ctrl+C inside the remote shell, type a long line. Drop the network for 20 seconds and restore it. Record whether the session resumes and whether the profile credentials were needed (`docs/09-technology-stack.md` section 7, S1).
- [ ] S3: from an Identity Center profile with an expired token, run Select context and record the error shape. Press Sign in, finish `aws sso login`, and confirm the fleet loads without restart. Repeat with a role profile and a `credential_process` profile.
- [ ] S4: the steps in the "Spike S4" section of `m3-checklist.md` (both port-forward documents, busy port, probe fallback). Record the exact "waiting for connections" line.
- [ ] `session-manager-plugin --version` text matches what preflight shows.
- [ ] `cargo test -p exec --test plugin_contract` runs against the stub plugin only. Record the real plugin argv and environment behaviour (token in the environment, not in argv) by the steps of spike S1, because the stub result is not evidence for the real plugin.

## 3. Product run in a real window
For each OS (Windows, macOS, Linux) and each policy pass that applies:
- [ ] Select profile and region. The context bar shows the real account ID, principal ARN and region. Switch region: fleet clears.
- [ ] Fleet loads managed nodes, shows the unmanaged instance as "Not managed", and shows readiness reasons. With `ssm:DescribeInstanceInformation` removed, rows show "Unknown" with the denied-action banner.
- [ ] Open a shell on one Ready node. The terminal is interactive. `TerminateSession` appears in CloudTrail when you stop it, and closing the tab does the same.
- [ ] Open a tunnel to a node port and, if available, to a remote host. State goes Starting then Ready. Connect to the local port from another program and confirm traffic passes. Stop it.
- [ ] Busy local port: start a listener on the chosen port first. The app refuses before any `StartSession` appears in CloudTrail. Port 0 is refused.
- [ ] More than 3 nodes: the dialog names the count.
- [ ] Production: add a pattern that matches the sandbox profile. The PRODUCTION banner shows on every screen. The dialog names account, region and targets with no typed field (ADR-0013). Cancel and Escape start nothing; Confirm opens the session.
- [ ] Read-only pattern: Open and Start are disabled, no `StartSession` in CloudTrail.
- [ ] Denied action: remove `ssm:StartSession` and try again. The notice shows the denied action. Record the real message and whether the parser used its specific or generic text.
- [ ] Quit with one session and one tunnel running: the dialog lists both. Cancel keeps the app. Stop all and quit ends both.
- [ ] Audit: `verify_audit` reports a valid chain. The audit file holds one record per action above, including the failed ones. Open the audit and diagnostic files and confirm no credential, token or `StartSession` response text appears.

## 4. Real WebViews (B49, B50, stack 1.2)
Check on WebView2 (Windows), WKWebView (macOS) and WebKitGTK (Linux):
- [ ] Open the devtools console. There are no CSP violations at start-up, in a terminal tab or on any screen. B49: the demo e2e recorded 12 `style-src-elem` violations under `style-src 'self'` from xterm.js in Chromium, so `unsafe-inline` stays. Record whether the real WebViews behave the same and if a nonce works.
- [ ] B50: run `yes | head -100000` and a continuous log stream in a session. Record smoothness, memory growth of the webview process and the renderer used on WebKitGTK.
- [ ] Hostile text: a node with Name tag `<img src=x onerror=alert(1)>`, and a remote shell printing `ESC[2J` and `ESC]52;c;...BEL`, show literal text with no dialog, no clipboard change and no page change.
- [ ] A URL printed in the terminal is not clickable.

## 5. Demo mode and network (criterion `demo-mode/1.1`, B54)
- [ ] Disconnect the network. Start with `SPICECONEX_DEMO=1`. The DEMO banner shows on every screen, the context `demo` selects, 1,000 nodes load, a session shows the scripted terminal, a tunnel reaches Ready, stop works.
- [ ] While the demo runs, a connection monitor (Resource Monitor, `netstat -ano`, `lsof -i`) shows no outbound connection from the app process. This is the OS-level check that B54 leaves open on Windows and macOS.
- [ ] Demo audit files are under `<data dir>/demo/audit`. `<data dir>/audit` was not created or touched.

## 6. Windows owner-only ACL (B41)
- [ ] `icacls "%LOCALAPPDATA%\SpiceConex"` lists only your account, SYSTEM and Administrators. Same for `settings.toml`, `favourites.toml`, `audit\` and `logs\`.

## 7. Results template
One row per pass and OS. Result is `pass`, `fail` or `blocked`. Put finding ids or section numbers in Notes. Use an alias, not the account ID.

| Date | OS | Account alias | Policy pass (A, B, C) | Section | Result | Notes |
|---|---|---|---|---|---|---|
|  |  |  |  | 1 policy validation |  |  |
|  |  |  |  | 2 real plugin and spikes |  |  |
|  |  |  |  | 3 product run |  |  |
|  |  |  |  | 4 real WebViews |  |  |
|  |  |  |  | 5 demo and network |  |  |
|  |  |  |  | 6 Windows ACL |  |  |

Extra actions AWS demanded (policy pass, action, resource pattern):

| Pass | Action | Resource pattern | Needed for |
|---|---|---|---|
|  |  |  |  |

After the run, copy any failure into `docs/08-backlog.md` and update the matching row in `docs/reviews/m5-criteria-map.md` only through a reviewed change.
