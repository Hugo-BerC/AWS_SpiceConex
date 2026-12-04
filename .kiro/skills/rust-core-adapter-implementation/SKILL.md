---
name: rust-core-adapter-implementation
description: Implement Rust code in the SpiceConex Cargo workspace following the crate dependency rule, ports and fakes, AppError and Secret conventions. Use when adding or changing code in crates/core, aws, auth, exec, store or app.
---
# Rust implementation in the workspace
## Procedure
1. Read the spec task and the ADRs it cites. Identify the crate: domain and services go in `core`, I/O in an adapter, wiring in `app`.
2. Dependency rule (ADR-0006): `core` has no `aws-sdk-*`, `tauri`, `tokio::process`, `std::fs`. Adapters depend only on `core`. Check `Cargo.toml` after every edit.
3. Write the failing test first in the smallest scope: domain unit test, then service test with fakes, then adapter test.
4. Add a port only when a second implementation (fake) exists. Put the fake in `core` test support so tests and demo mode share it.
5. Errors: map to `AppError { kind, user_message, detail_redacted, recoverable }`. No `unwrap`/`expect` outside tests.
6. Time and ports (`Clock`, `PortProbe`) are injected. No `Instant::now()` in services.
7. Async: cancellation token from `ContextService` on every read. Check generation after each await.
8. Run: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Put the command and result in the commit message.
## References
`docs/10-architecture.md` sections 2 to 5 and 7, `.kiro/steering/tech-standards.md`.
## Validation
- `cargo metadata` dependency check passes (script from the scaffold task).
- No new `unsafe` outside `exec`. No new dependency without a one-line reason in the commit body.
- Each acceptance criterion touched has a named test.
- If `cargo` is missing the task is blocked: report it, do not fake a pass.