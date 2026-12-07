# B60 security review

Range: `origin/main...HEAD` (1 commit, 94c45b9). Reviewer did not author it. Suites were not re-run; the commit body and `.agents/tasks/b60/smoke.md` were read.

Verdict: APPROVED. No blocking findings.

## Checklist
| Item | Evidence |
|---|---|
| `freezePrototype` kept | `crates/app/tauri.conf.json` is not in the diff; it still has `"freezePrototype": true`. |
| CSP unchanged | Same file untouched. The e2e harness still reads the CSP from it. |
| IPC allowlist, capabilities | No change under `crates/`, `capabilities/` or `policies/`. No Rust source changed. |
| Redaction, audit-first | No code path touched. The change is build-time only. |
| ADR-0013 | Not created. The first path (keep the freeze, patch the bundle) worked, so no ADR is needed. |
| New dependency | None. `package.json` and the lockfiles are not in the diff. The plugin uses only the `Plugin` type from Vite, which is already installed. |
| DevTools flag | Used only in the local smoke through the env var `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`. It is not in the config, the code or the bundle. The docs describe it for diagnosis only. |
| Patch safety | The Vite plugin runs only on `@xterm/xterm/lib/xterm.mjs`. It requires exactly one `x.toString=f;` match or the build fails. It rewrites to `Object.defineProperty` on the object's own property. That adds no capability and does not weaken the freeze. |
| Regression test | `tests/e2e/run.mjs` injects `Object.freeze(Object.prototype)` whenever the config has `freezePrototype: true`. The coder recorded fail-without-fix and pass-with-fix. The Windows smoke in a real WebView2 window showed `frozen: true`, a rendered UI and no exceptions. |

## Non-blocking notes
- The patch depends on the minified xterm 6.0.0 shape. The exact-one-match guard turns drift into a build failure, which is the safe direction.
- The Windows run is the only real-webview evidence. macOS and Linux webviews were not exercised (the frozen-prototype e2e covers all OSes in CI).

## Not reviewed
Contents of the built bundle beyond the plugin logic, and the doc edits beyond a skim for the debug flag.
