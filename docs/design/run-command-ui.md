# Run Command UI: plan, review, monitor, cancel
Status: proposed, 2026-12-09. Spec: `.kiro/specs/run-command/` (requirements 3, 4, 5, 10). Decision: `docs/adr/0014-execute-mode-without-typed-confirmation.md`. Themes: Standard (light and dark), Grid and Grid Glow from `docs/design/ui-themes.md`, tokens in `ui/src/tokens.css` and `ui/src/themes.css`. Visual mock: `docs/design/run-command/mock.html` (static, no network, no script from outside, open it in a browser, switch theme and production with the buttons at the top). Wireframes below are the structure. The mock uses the real token values.

A new rail item "Commands" sits after "Tunnels". The context bar and the PRODUCTION banner stay unchanged above every screen. There is no modal in this flow (owner decision D2): every screen is a page area, and the only action that starts remote work is the Execute button.

## 1. Execute mode bar (top of the Commands area, always visible there)
```
+--------------------------------------------------------------------------------------+
| Execute mode: OFF                                   [ Turn on for this context ]     |
| Commands can run as root or SYSTEM on nodes. Off at every start and context change.   |
+--------------------------------------------------------------------------------------+
| Execute mode: ON, 12:41 left  (production: 4:12 left)               [ Turn off ]     |
+--------------------------------------------------------------------------------------+
```
- State is text (`OFF`, `ON, mm:ss left`), plus a colour chip. The timer is announced at 60 s and at 10 s in the polite live region, not every second.
- Read-only context: the button is disabled and the reason "This context is read-only" is shown in text.

## 2. Plan form (mode on)
```
Document      ( ) Shell script  AWS-RunShellScript      ( ) PowerShell  AWS-RunPowerShellScript
Targets       [x] web-01  i-0abc...  Linux  Online      (from the loaded fleet, 1 to 50)
              [x] web-02  i-0def...  Linux  Online
              [ ] db-01   mi-0123... Linux  ConnectionLost   (not selectable: not Online)
Commands      +----------------------------------------------------------+  1 to 100 lines
              | sudo systemctl status nginx                              |  32 KiB max
              +----------------------------------------------------------+  counter: 1 line, 28 B
Limits        Concurrency [ 5 ] (1 to 10 in production)   Errors [ 0 ]   Delivery timeout [ 600 ] s
              Delivery timeout: the command does not start if not delivered within this time.
                                                           [ Create plan ]
```
- Targets list is the fleet table filtered to Ready nodes. Not-Online nodes are shown disabled with the reason.
- Every field has a visible label. Errors show next to the field and in the live region.
- No document name field, no tag targets, no percentage input, no output location.

## 3. Review screen (the plan, Execute is the action)
```
PLAN 7f3a91c2   expires in 4:41                               PRODUCTION   (text label + red edge)
+-- Context -----------------------------------------------------------------------------------+
| Account 123456789012 (matches pattern "prod-*")   Region eu-west-1                            |
| Principal arn:aws:sts::123456789012:assumed-role/Ops/alice                                    |
+-- Document ----------------------------------------------------------------------------------+
| AWS-RunShellScript  owner Amazon  version 7 (numeric)  hash sha256:9c1d...  platforms Linux   |
| Effect: ARBITRARY CODE. Runs commands as root or SYSTEM and can change or delete anything.    |
+-- Script (full, text only) ------------------------------------------------------------------+
| sudo systemctl restart nginx                                                                  |
+-- Targets: 2 --------------------------------------------------------------------------------+
| web-01  i-0abc...  Linux  Online        web-02  i-0def...  Linux  Online                      |
+-- Excluded: 1 -------------------------------------------------------------------------------+
| db-01  mi-0123...   not Online (ConnectionLost)                                               |
+-- Limits ------------------------------------------------------------------------------------+
| Concurrency 5    Stops sending to more nodes after 0 errors beyond the first failure          |
| Delivery timeout 600 s (the command does not start if not delivered in time)                  |
| Output: read from AWS when you open a node. First 24,000 characters of output, 8,000 of errors.|
| The script is sent to AWS and may be visible in CloudTrail request data.                      |
| Cancel is a request. AWS gives no guarantee that the command or process stops.                |
+----------------------------------------------------------------------------------------------+
[ Discard plan ]                                              [ Execute on 2 nodes ]
```
- One Execute button: its label states the action and the count. It is the action. No dialog, no typed text, no second step (3.1, 10.2).
- Initial focus is on the plan heading. Execute is later in the tab order than Discard. Enter on load does nothing.
- Production: the label `PRODUCTION`, the danger style of Execute and the red edge (colour is never the only signal). Non-production uses the primary style.
- Outdated plan (expired, targets changed, account changed): the page is replaced by a notice with the reason and a button "Create a new plan", with the new target set shown when the reason is `TargetsChanged`.
- Long script and long values scroll inside a bordered box with a visible "N lines" count, never truncated silently. Remote and AWS text is rendered as text (10.3).

## 4. Monitor screen
```
RUN 7f3a91c2   Command 3b1e...   Status InProgress   Calls made: 6   Next refresh in 5 s
Counters: targets 2   completed 1   errors 0   delivery timed out 0
+----------------------------------------------------------------------------------------------+
| Node     ID          Status (as AWS returns it)   Details      Started    Output              |
| web-01   i-0abc...   Success                      Success      12:01:03   [ Open output ]     |
| web-02   i-0def...   InProgress                   In Progress  12:01:03   [ Open output ]     |
+----------------------------------------------------------------------------------------------+
[ Cancel command ]  [ Cancel selected nodes ]                    [ Stop monitoring ] [ Back ]
```
- Rows show AWS strings verbatim next to a normalised chip (ok, running, failed, unknown). Unknown strings show as "unknown (string)" and count as running.
- "Open output" calls `get_invocation_output` once and opens the output panel. It is disabled while the node status is `Pending`, and shows "not visible yet" within 30 s of sending.
- "Stop monitoring" and leaving the screen show "Monitoring stopped. The command may still be running on AWS." never "timed out".
- Terminal state: "Finished: Success" or the terminal string, with the counters.

## 5. Output panel
```
web-01  i-0abc...  Success  exit code 0
stdout (first 24,000 characters, 1,204 shown)         [ Copy ]
+----------------------------------------------------------------------------------------------+
| active (running)                                                                              |
+----------------------------------------------------------------------------------------------+
stderr (first 8,000 characters)   empty
```
- Monospace, text only, `white-space: pre-wrap`, redacted before display. If the returned text is at the limit: "Output may be longer. Full output is not kept by SpiceConex."
- Copy copies the displayed redacted text.

## 6. Cancel states
```
[ Cancel command ] pressed ->
  State: CANCEL REQUESTED  (waiting for AWS to report a final state)
  Cancel is a request. AWS gives no guarantee that the command or process stops.
  The command is still shown as running until AWS reports otherwise.
Error from AWS -> "Cancel not confirmed." state unchanged, monitoring continues.
```
- Cancel needs no second click. It is available after execute mode ended, and disabled in read-only contexts with the reason in text.

## 7. Outcome unknown (network error on send)
```
Send outcome unknown. The command may or may not have started. SpiceConex did not retry.
[ Search for command ]   [ Discard ]
After search: "Found: command 3b1e..." (continues as a run) or
              "Not found in the last 250 commands, which does not prove it was not sent."
There is no Resend button. A new plan is required.
```

## 8. States and messages table
| State or error | Text shown | Where |
|---|---|---|
| `ExecuteModeOff` | "Execute mode is off for this context." | form, review |
| `ReadOnlyContext` | "This context is read-only." | bar, form |
| `PlanExpired` | "The plan expired after 5 minutes. Create a new plan." | review |
| `TargetsChanged` | "The target set changed since the plan. Review the new set." | review |
| `ContextInvalidated` | "The account no longer matches this context." | review |
| `AuditUnavailable` | "The audit log cannot be written. Nothing was sent." | review |
| `AccessDenied` | "Access denied: <action>" (redacted) | form, monitor |
| `Throttled` | "AWS is throttling requests. Refresh slowed to <n> s." | monitor |

## 9. Accessibility (as M6)
- Every control has a visible label and accessible name. The rail item has `aria-current` on the active page.
- State changes (plan ready, sent, node finished, cancel requested, monitoring stopped, mode ending) go to one `aria-live="polite"` region. Errors use `role="alert"` once.
- Tab order follows reading order. Focus after "Create plan" moves to the review heading. After "Execute" it moves to the monitor heading. After Discard it returns to "Create plan".
- No state by colour alone: chip text, icon shape and label are present. Contrast is checked per token pair (requirement 10.5). Reduced motion removes the glow animation. Forced colours keep outlines.
- At 900 px width the review and the monitor table stack, and only the output box scrolls.

## 10. What is not on these screens
No confirmation dialog, no typed field, no tag-target picker, no document picker beyond two options, no percentage inputs, no output-to-S3 field, no resend button.
