# M5 smoke output

Run from the root of the M5 worktree. No AWS, no credentials, no network.

## layer a

Command: `node scripts/smoke-m5.mjs --layer a`

Result: exit 0, `SMOKE M5 layer a passed`. Open gap reported by the checker: `demo-mode/1.1` (layer E).

Output (tail of each step, as printed):

```text
== [a] criteria map matches the repository (open gaps are listed)
$ node scripts/check-criteria-map.mjs
criteria map ok: 133 rows, 104 criteria
open gap: demo-mode/1.1 new test (layer E)
PASS (criteria map matches the repository (open gaps are listed))

== [a] criteria map checker tests
$ node --test scripts/check-criteria-map.test.mjs
PASS: accepts a good map and an open gap without --final (20.3275ms)
PASS: rejects a missing test name (5.3846ms)
PASS: rejects a missing test file (5.4114ms)
PASS: rejects a missing criterion id and a row for an unknown id (5.7032ms)
PASS: rejects a row with no status or an unknown status (9.4422ms)
PASS: rejects an unresolved gap in --final only (7.7622ms)
PASS: rejects a covered row that names no test (4.8493ms)
PASS: blocked rows must name an existing checklist and heading (10.589ms)
PASS: out of M5 rows need no test (4.9627ms)
# tests 9
# suites 0
# pass 9
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 156.0791
PASS (criteria map checker tests)

== [a] CI gate list and SAR link tests
$ node --test scripts/ci-gates.test.mjs scripts/policy-docs.test.mjs
PASS: ci_runs_gate: fmt (0.9614ms)
PASS: ci_runs_gate: clippy (0.1166ms)
PASS: ci_runs_gate: tests including the canary tests (0.097ms)
PASS: ci_runs_gate: cargo deny (0.0977ms)
PASS: ci_runs_gate: cargo audit (0.1159ms)
PASS: ci_runs_gate: npm audit (0.1011ms)
PASS: ci_runs_gate: dependency-rule check (0.1077ms)
PASS: ci_runs_gate: aws endpoint scan (0.1249ms)
PASS: ci_matrix_has_three_operating_systems (0.2549ms)
PASS: ci_default_permissions_are_contents_read (0.2618ms)
PASS: section 7 was found and policies name actions (0.8549ms)
PASS: sar_link_for_ec2:DescribeInstances (0.1538ms)
PASS: sar_link_for_ssm:DescribeInstanceInformation (0.0929ms)
PASS: sar_link_for_ssm:ResumeSession (0.1062ms)
PASS: sar_link_for_ssm:StartSession (0.1128ms)
PASS: sar_link_for_ssm:TerminateSession (0.0859ms)
PASS: sar_link_for_ssmmessages:OpenDataChannel (0.0877ms)
# tests 17
# suites 0
# pass 17
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 94.2993
PASS (CI gate list and SAR link tests)

== [a] UI tests added for the map
$ node node_modules/vitest/vitest.mjs run src/m5-criteria.test.tsx
RUN  v5.1.2 C:/Users/hberm/Desktop/AWS_SpiceConex/.worktrees/m5/ui


 Test Files  1 passed (1)
      Tests  2 passed (2)
   Start at  13:03:36
   Duration  1.48s (environment 49%, tests 29%, setup 13%, import 5%, transform 3%, worker 1%)
PASS (UI tests added for the map)

SMOKE M5 layer a passed
```
