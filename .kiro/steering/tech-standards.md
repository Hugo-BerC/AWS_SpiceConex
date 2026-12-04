---
inclusion: always
---
# Technology standards
Stack is fixed by ADR-0001: Tauri 2, Rust Cargo workspace, React + TypeScript (strict) + Vite, xterm.js, portable-pty, AWS SDK for Rust (SSM, EC2, STS). Credentials come from the AWS CLI (ADR-0004). Sessions use the Session Manager plugin (ADR-0005). Do not propose another stack without a revisit trigger from ADR-0001.
## Layout and dependency rule (ADR-0006)
`crates/{core,aws,auth,exec,store,app}`, `ui/`, `docs/`, `policies/`. Adapters depend on `core`. `core` depends on no adapter and not on `aws-sdk-*`, `tokio::process`, `tauri` or `std::fs`. Adapters never depend on each other. Only `app` sees all. The UI talks to the backend only through the commands in `docs/10-architecture.md` section 6.
## Rust
- Edition 2021 or later, `rustfmt` default, `clippy -D warnings`, `#![forbid(unsafe_code)]` in every crate unless an ADR allows an exception (PTY and Windows APIs only in `exec`).
- One error type, `AppError { kind, user_message, detail_redacted, recoverable }`. No `unwrap`/`expect` outside tests. No `println!` for logging.
- Secrets use the `Secret<T>` wrapper: no `Debug`, no `Serialize`, zeroize on drop.
- Traits only where a second implementation exists (real and fake). No trait "for flexibility".
- Lockfile committed. `cargo deny` and `cargo audit` clean.
## TypeScript and UI
- `strict: true`, no `any` without a comment, ESLint and Prettier. Types for backend commands are generated, never hand-copied.
- No Node runtime ships in the app. Build with `npm ci --ignore-scripts`.
- UI state holds display data only, never credentials or tokens.
## Processes
Spawn with an argument vector and a cleaned environment. Never build a command string for `cmd.exe`, PowerShell or `sh`. The `StartSession` response goes to the plugin by environment variable, never by argument.
## Every change
Small, reviewed against the matching spec in `.kiro/specs/`, with tests, and with no new dependency unless the PR names why.
Details: #[[file:docs/09-technology-stack.md]] #[[file:docs/10-architecture.md]]