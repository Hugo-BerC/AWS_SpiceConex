# M6 layer b quality review

Scope: `origin/main...HEAD` on `feat/m6-docs-usability`, docs files only (user guide, troubleshooting, CONTRIBUTING, SECURITY, README edits, checklist). Suites not re-run. Author's results are in commit 68e3dbd (docs validator exit 1 on 2 pre-existing broken refs in docs/15 and docs/17, tracked as B-M6-1).

Verdict: APPROVED. No blockers.

## Evidence

- Coverage: the user guide has every section requested (install, preflight, sign-in, context, fleet, sessions, tunnels, production confirmation, demo, audit, settings, uninstall). Troubleshooting covers preflight findings, SSO expired, AccessDenied with the denied action, port busy, plugin missing or old, and the ADR-0011 Windows note. CONTRIBUTING covers build, tests, gates, the dependency rule, specs and review. SECURITY covers reporting, threat model summary and what the app never does.
- Truth against code, spot-checked:
  - Preflight messages match `crates/core/src/domain/preflight.rs` lines 161-166 ("was not found", "is older than", "version could not be read"), "Preflight failed: ..." at line 251, and the 3.0.222.0 agent check.
  - `SPICECONEX_DEMO=1` is read in `crates/app/src/startup.rs`. Demo data goes under `base/demo`. 1000 nodes in `demo.rs`.
  - Data directories match `paths.rs` for all three OSes. Audit rotation at 5 MiB matches `DEFAULT_MAX_FILE_BYTES`.
  - UI labels (Check again, Copy link, Select context, Sign in, Cancel sign-in, Load fleet, Stop all and quit) exist in `ui/src/components`.
  - CONTRIBUTING gate table matches `ci.yml` (Prettier correctly stated as not a CI step, generated-types diff, deny, audit, npm audit, check-deps, e2e, no-network).
- Unverified behaviour is labelled: real plugin output line (S4), real SSO or device code, SSM Agent effect, session after plugin kill, diagnostic log not wired, GitHub private reporting availability, screen reader and real window.
- Links: relative links and backticked repo paths in the five new or changed docs all resolve (scripted check). ADR-0011, `policies/README.md` and the release checklists exist. External AWS URLs are the documented install pages. Verifying them against the live pages is layer c, not part of this diff.
- No internal identifiers or real account IDs found; only `123456789012`.

## Non-blocking

- The guide says the Windows warning is shown when the data directory is outside the user profile. I read `paths.rs` only for the directory resolution, not the warning code. Already covered by the security review of this layer.
