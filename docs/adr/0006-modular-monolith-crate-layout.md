# ADR-0006: Modular monolith with five crates and a fixed dependency rule

- Status: Proposed. Depends on ADR-0001.
- Date: 2026-12-03
- Details: `docs/10-architecture.md`

## Context

The brief asks for boundaries between presentation, application services, AWS integrations, authentication and session management, domain logic, execution management, persistence, and logging and auditing, with no microservices and no needless abstraction. The application is a single local desktop process with one user.

## Options

1. **One crate, folders only.** Simplest. Nothing stops the Tauri layer from importing the AWS SDK or the credential type.
2. **One crate per boundary (about nine crates).** Strong isolation. Many `Cargo.toml` files and re-exports for a small codebase.
3. **Five crates plus the UI.** `core` (domain, ports, application services, redaction), `aws`, `auth`, `exec`, `store` (settings, audit, diagnostic log), and `app` (Tauri shell and composition root). Boundaries that need compiler enforcement get a crate. Boundaries that only organise code are modules inside `core`.
4. **Separate local daemon and UI process.** Rejected: adds an IPC listener to a tool that holds credentials (see `docs/09-technology-stack.md`, local-server candidate).

## Decision

**Option 3.**

- `core` has no dependency on the AWS SDK, Tauri, `tokio::process`, or the filesystem. It defines ports as traits and contains the services that use them. This makes the domain rules, the confirmation logic and the redaction function testable without I/O.
- `aws`, `auth`, `exec` and `store` depend on `core` and implement its ports. They never depend on each other. Only `app` sees all of them and wires them together.
- `app` contains no business rules. It validates and forwards UI commands to services and forwards service events to the UI.
- Ports are traits only where a second implementation exists (real and fake, for tests and demo mode). No trait is added "for flexibility".
- A CI check (`cargo deny` plus a small `cargo metadata` script) fails the build if the dependency rule is violated.

## Consequences

- Five crates to maintain. Adding a service touches `core` and `app`, not the adapters.
- Demo mode is a second composition in `app` that wires fakes. It needs no feature flags inside the services.
- `exec` and `aws` can be reused by a future CLI front end (backlog B14) because `core` and the adapters do not know about Tauri.
