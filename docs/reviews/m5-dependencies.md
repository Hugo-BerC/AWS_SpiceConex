# M5 dependencies

New dependencies introduced by milestone 5, with the reason for each. Updated per layer.

## Layer B: `proptest`

| Item | Value |
|---|---|
| Crate | `proptest` 1.12.0, declared as `proptest = "1"` |
| Where | `[dev-dependencies]` of `crates/core`, `crates/store`, `crates/exec` only |
| Licence | MIT OR Apache-2.0 (both on the `deny.toml` allow list) |
| In a release artifact | No. Dev-dependencies are not linked into the app, the installers or the SBOM |
| Why this crate | `docs/15-testing-strategy.md` section 2 names property tests for validators, redaction, state machines and the audit chain. `proptest` generates inputs from strategies and shrinks a failing case to a minimal one, which is what the brief asks for ("add the minimal case as a fixed test"). It found a real defect in layer B (B44) |
| Alternatives | `quickcheck`: no integrated shrinking per strategy, weaker string and regex strategies. Hand-written random loops: no shrinking, no reproducibility. Rejected |
| Transitive crates added to `Cargo.lock` | `borsh`, `borsh-derive`, `cfg_aliases`, `chacha20`, `core_detect`, `quick-error`, `rand` 0.10, `rand_core`, `rand_xorshift`, `rusty-fork`, `tempfile`, `unarray`, `wait-timeout`. All dev-only. `cargo deny check`: advisories, bans, licenses, sources ok. `cargo audit`: no new finding (the existing `chrono` unmaintained warning is B48) |

### How it is used

- The workspace crate is named `core`, so `::core::concat!` inside the `proptest!`, `prop_assert!` and `prop_assume!` macros resolves to the workspace crate and fails to compile. The tests drive `proptest::test_runner::TestRunner` through a small macro, `props!`, and use `check!`, `check_eq!` and `assume!` instead of the `prop_*` assertion macros. The macro file is `crates/core/tests/support/props.rs`, shared by the three crates through `#[path]`. Strategies (`prop_oneof!`, `prop_map`, regex strings, `sample::select`) are unaffected.
- Case count is fixed in code: 256 for pure properties, 24 for properties that write real audit files. Failure persistence to disk is off. A failing case is reported with its shrunk input and is added by hand as a `regression_*` or `fixed_*` test.
- No test touches the network, AWS or `~/.aws`. File properties use a per-case directory under the OS temp directory and remove it on drop.

## Not added

- `trybuild`: the `Secret<T>` no-`Debug`, no-`Serialize`, no-`Clone` guarantees are `compile_fail` doc-tests in `crates/core/src/secret.rs`, with a passing control example so a broken import cannot make them pass by accident.
- No npm package in layer B.

## Layers D and E: no new dependency

| Item | Decision |
|---|---|
| Crates | None added. `crates/app/examples/e2e_host.rs` uses `serde_json`, `tokio` (features `rt`, `time`, already enabled) and workspace crates. `Cargo.lock` is unchanged by these layers |
| npm | None added. Playwright is already a devDependency since spike S2. The driver resolves it from `ui/node_modules`. `ui/package.json` gets one script, `e2e`. `npm audit --audit-level=high`: 0 |
| Release artifacts | An example is not bundled by the Tauri bundler, so the host never ships. It refuses to start without `SPICECONEX_DEMO=1` or `--demo` and can only build the demo composition |
| CI tools | `sudo`, `unshare` and `setpriv` from the Ubuntu runner image (util-linux), Linux leg only, for the B54 harness. Nothing is installed |
