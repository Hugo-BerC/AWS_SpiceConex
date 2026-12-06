# QA: production-safety

Status: M4, layers a to d. Author: qa-engineer step of the implementation workflow. Traceability report, not a security review. Commands: `cargo test --workspace -- --test-threads=1`, `cd ui; npm test`, `node scripts/smoke-m4.mjs`. Gates: `docs/reviews/m4-dependencies.md` and the PR body (`.agents/tasks/m4/pr-body.md`).

| Criterion | Test (crate or UI file, test) | Status |
|---|---|---|
| 1.1 patterns match profile and account, 8-row table | `matched_production_table`, `matches_profile_or_account`, `no_builtin_patterns` (core, `domain/patterns.rs`); `read_only_*` and `production_*` service tests (`services/run_tests.rs`) | Met |
| 1.2 one-time notice with no patterns | UI `App.test.tsx`: "shows the one-time notice when no pattern is set, and keeps it dismissed". Backend flag: `SettingsDto.patterns_empty`, asserted in `commands.rs` `preflight_settings_favourites_and_audit_verify` | Met. "One-time" is kept in `localStorage`, so a cleared WebView profile shows it again |
| 1.3 banner text "PRODUCTION" and a non-colour marker | UI `App.test.tsx`: "shows PRODUCTION as text with a non-colour frame and the full account ID" (role alert, `production-frame` double border, warning glyphs) | Met |
| 2.1 dialog equals the `ConfirmationRequired` payload | UI `ConfirmDialog.test.tsx`: "shows exactly the payload fields"; backend `prompt_names_account_region_targets` (core), `production_wins_over_count_and_prompt_names_the_match` (service), `production_needs_the_last_four_digits_and_a_token_works_once` (app, `tests/commands.rs`) | Met |
| 2.2 wrong last 4 keeps the action disabled | UI `ConfirmDialog.test.tsx`: "wrong last 4 keeps the button disabled, the right ones enable it"; UI `App.test.tsx` "confirmation round trip" (token and typed text only); backend `wrong_digits_start_nothing_for_tunnels_and_sessions`, commands test (0 `StartSession`, a token works once) | Met |
| 2.3 read-only refuses Access, 0 AWS calls | `read_only_context_refused_without_audit_or_aws`, `read_only_wins_over_production_and_prompts_nothing` (service); `read_only_context_is_refused_with_no_audit_record_and_no_aws_call` (app: 0 AWS calls, 0 audit lines); UI "read-only context shows the marker and blocks connect actions" | Met |
| MVP 7: more than 3 nodes, or production, needs confirmation naming account, region, targets | `four_nodes_need_confirmation` (service), `more_than_three_nodes_needs_a_button_naming_the_count` (app), UI `ConfirmDialog.test.tsx` "more than 3 nodes: a button naming the count" | Met with fakes |

Canary mutation check (rerun in M4): `cargo test -p app --test canary_mutation` passes 3 of 3 (removing any one redaction rule makes the canary scan fail). `tests/commands.rs` `canary_secrets_appear_in_no_ui_payload` serialises the context, fleet, runs, open result, settings, preflight, errors and terminal events after a production session with seeded canaries: none appears.

Not covered by automation: real-window rendering of the banner and dialog (owner checklist, `docs/release/m4-checklist.md`).
