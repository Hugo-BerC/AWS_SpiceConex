# M4 manual checklist (owner)

Not part of CI. Nothing here has been run by an agent. Every automated M4 test ran with fakes, the stub plugin (`tests/contract/stub-plugin`) and demo mode, so no behaviour below is claimed as verified against the real Session Manager plugin, a real AWS account, a real window or a real network. Use a sandbox account. Record exit codes, line text and messages, never credentials or tokens. Complements `spikes-checklist.md`, `m2-checklist.md` and `m3-checklist.md`.

## Real plugin and spike S4 (blocks the tasks marked "blocked by S4" in the PR)
- [ ] Items of the "Spike S4" section of `m3-checklist.md` (real "waiting for connections" line for both port-forward documents, busy port, probe fallback).
- [ ] `session-manager-plugin --version` output matches what `ToolVersion::parse` reads. Record the exact text. Preflight shows the same version number.
- [ ] Preflight with the plugin renamed or removed from `PATH`: connect actions are disabled and no `StartSession` call appears in CloudTrail.
- [ ] Preflight with an AWS CLI below 2.9.0 (or a stub on `PATH`): finding "too old" with the install link, connect disabled. Nothing is downloaded or installed.

## Windows owner-only ACL (ADR-0011, B41)
- [ ] `icacls "%LOCALAPPDATA%\SpiceConex"` lists only your account, SYSTEM and Administrators. Same for `settings.toml`, `favourites.toml`, `audit\` and `logs\`.
- [ ] Set `LOCALAPPDATA` to a path outside the user profile and start the app: the warning about the data directory appears in the Warnings area.

## IAM policies (criterion 13, owner part)
- [ ] IAM Access Analyzer `ValidatePolicy` on `policies/mvp-least-privilege.json`, `sessions-least-privilege.json` and `tunnels-least-privilege.json`. Record findings.
- [ ] Sandbox run with each policy alone: shell session, both tunnel documents, terminate and reconnect work. Record every extra action AWS demands (`ssm:SendCommand`, the `SSM-SessionManagerRunShell` document, `kms:GenerateDataKey`). These are findings 2 to 4 of `docs/reviews/iam-policy-action-review.md` and items 1 to 3 of doc 11 section 10.
- [ ] A denied `ssm:StartSession` (remove the policy) shows the denied-action notice with the real action and resource text. Compare with the recorded formats in `crates/aws/tests/`. Record the real message if the parser fell back to the generic text.
- [ ] CloudTrail shows only the actions listed in `docs/aws/m3-start-terminate-session.md`.

## Demo mode
- [ ] Disconnect the network (airplane mode or unplug), start with `SPICECONEX_DEMO=1`: the DEMO banner shows on every screen, the context `demo` selects, 1,000 nodes load, a session shows the scripted terminal, a tunnel reaches Ready, stop works.
- [ ] While the demo runs, a connection monitor (Resource Monitor, `netstat -ano`, `lsof -i`) shows no outbound connection from the app process (demo-mode 1.1 is proven structurally and by tests, not by an OS-level capture).
- [ ] The demo audit files are under `<data dir>\demo\audit`. `<data dir>\audit` was not created or touched.

## Real window, Windows, macOS, Linux (WebView2, WKWebView, WebKitGTK)
- [ ] The window opens on each OS. The context bar, tabs, fleet table and dialogs render. Keyboard focus reaches every control and the dialog.
- [ ] xterm.js rendering (spike S2): colours, cursor, resize, fast output (`yes | head -100000`) stay smooth. Record the renderer used on WebKitGTK.
- [ ] CSP console check: open the devtools console (build with devtools or use the WebView's inspector). There are no CSP violations at start-up, in a terminal tab and in every screen. If xterm styles are blocked, the `style-src` decision in `docs/reviews/m4-dependencies.md` needs revisiting.
- [ ] Hostile text: a node whose Name tag is `<img src=x onerror=alert(1)>` and a remote shell that prints `ESC[2J` and `ESC]52;c;...BEL` show literal text, no dialog, no clipboard change, no page change.
- [ ] Terminal links: a URL printed in the terminal is not clickable. Selecting text and copying works through the OS shortcut only.
- [ ] Production: with a pattern that matches your sandbox profile, the PRODUCTION banner and framed context bar show on every screen. The dialog names account, region and targets with no typed field (ADR-0013). Cancel and Escape start nothing; Confirm opens the session.
- [ ] More than 3 nodes in a non-production context: the dialog is a button that names the count.
- [ ] Read-only pattern: Open and Start are disabled and the command refuses (no `StartSession` in CloudTrail, no audit record).
- [ ] Close the window with a session and a tunnel running: the quit dialog lists both. Cancel keeps the app. "Stop all and quit" ends both (`TerminateSession` in CloudTrail) and exits.
- [ ] Sign-in: from an expired profile, Sign in runs `aws sso login` and Cancel sign-in kills it. After sign-in, Select context loads the fleet without restarting.
- [ ] Settings: save production patterns, restart, the banner follows the patterns. The notice about patterns shows once on a clean install and not again after Dismiss.
