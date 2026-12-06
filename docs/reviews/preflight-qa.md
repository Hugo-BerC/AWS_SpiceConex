# QA: preflight

Status: M4, layers a to d. Traceability report, not a security review. Commands: `cargo test --workspace -- --test-threads=1`, `cd ui; npm test`, `node scripts/smoke-m4.mjs`.

| Criterion | Test | Status |
|---|---|---|
| 1.1 CLI 2.8.9 too old with link, 2.9.0 passes | `cli_minimum_boundaries`, `too_old_names_versions_and_link` (core); `preflight_cli_too_old_refuses_connect`, `preflight_findings_carry_install_links_and_no_tool_output` (service); `cli_version_line_is_read` (exec, stub output) | Met |
| 1.2 plugin 1.2.763.0 fails, 1.2.764.0 passes | `plugin_minimum_boundaries` (core); `preflight_plugin_too_old_refuses_connect` (service); `plugin_version_is_read` (exec) | Met |
| 1.3 missing binaries give a finding and disable connect | `preflight_cli_missing_refuses_connect`, `preflight_plugin_missing_refuses_connect` (0 AWS calls, 0 audit, 0 spawns for sessions, tunnels and both `confirm`); UI `App.test.tsx` "preflight > disables connect actions and shows findings with links as text" and "re-enables connect actions after a clean re-check"; `missing_or_relative_path_is_launch_failed` (exec) | Met |
| 1.4 0 downloads, 0 installer launches | `scripts/scan-preflight-no-download.mjs` and its seeded-violation test; links are rendered as text with a copy button, no anchor (UI test asserts no link role) | Met |
| 2.1 agent boundaries (3.0.221.0 / .222.0, 3.1.1373.0 / .1374.0) | `agent_warning_boundaries` (core) covers the four boundaries and an unknown version in one test | Met. The spec says four tests, one table test covers all four |
| 2.2 cached per process, refreshed on request | `preflight_caches_and_refresh_reopens_the_gate` (counts spawns) | Met |

Real plugin output text and the real `aws --version` format are owner items (`docs/release/m4-checklist.md`, section "Real plugin and spike S4"). The exec tests use the stub plugin.
