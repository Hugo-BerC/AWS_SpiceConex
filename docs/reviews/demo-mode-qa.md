# QA: demo-mode

Status: M4, layers c and d. Traceability report, not a security review. Commands: `cargo test -p app --test demo_mode --test commands`, `cd ui; npm test`, `node scripts/smoke-m4.mjs` (includes `cargo run -p app -- --self-check`).

| Criterion | Test | Status |
|---|---|---|
| 1.1 full flow with 0 outbound connections | `demo_flow_uses_fakes_only_and_writes_audit_under_the_demo_dir` runs context, 1,000-node fleet in 20 pages, session, tunnel Ready and stop. `demo_source_names_no_network_adapter` scans `demo.rs` for `aws::`, `auth::`, `exec::`, `TcpStream`, `SdkAws` and `ExecHost`. The `DemoRuntime` type names only fakes and the file audit sink, so no network `AwsApi` can be reached. `--self-check` in the smoke repeats the flow headless | Met structurally (types, source scan, run over fakes). No OS-level connection capture or deny harness exists: the owner disconnects the network and checks (`docs/release/m4-checklist.md`, section "Demo mode") |
| 1.2 banner "DEMO" on every screen | UI `App.test.tsx` "demo banner > is visible on every screen" (Fleet, Sessions, Tunnels, Preflight, Settings) and "is absent outside demo mode"; `SettingsDto.demo_enabled` and `ContextDto.demo` asserted in `commands.rs` | Met |
| 1.3 demo audit in a separate directory, never the real one | `demo_audit_dir_must_be_separate_from_the_real_one`, `demo_flow_...` (real directory never created), `demo_state_reports_demo_and_never_the_real_audit_directory` (app) | Met |
| 1.4 1,000 synthetic nodes, `i-` IDs, documentation IP ranges only | `demo_data_conforms` (app) | Met |

The demo is started with `SPICECONEX_DEMO=1`, read once in `main` (`startup::demo_requested`). It is not a command, so the closed command list is unchanged. Demo settings, favourites and audit live under `<data dir>/demo`.
