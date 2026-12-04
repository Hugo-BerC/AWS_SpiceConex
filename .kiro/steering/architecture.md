---
inclusion: fileMatch
fileMatchPattern: ["crates/**", "ui/**", "docs/adr/**", "docs/10-architecture.md", ".kiro/specs/**"]
---
# Architecture rules for code and specs
Authoritative text: #[[file:docs/10-architecture.md]] and ADR-0006 to ADR-0010 in `docs/adr/`.
- Modular monolith, five crates plus `ui/`. No daemon, no network listener, no database.
- `ContextService` is the only writer of the `Context`. Every service takes `&Context`. Results tagged with a stale generation are discarded.
- Three operation classes (ADR-0009): Inspect (always allowed), Access (`StartSession`, `TerminateSession`: user action, confirmation in production or above 3 nodes, audit write first), Execute (post-MVP: plan, confirm, execute).
- Audit-first: the audit intent record must be written before any Access or Execute call. If it fails, nothing starts.
- Registry states are driven by service code reacting to `ProcessHost` events. The UI cannot set a state.
- Run `crates/**` changes against the dependency rule. A violation is a blocking finding.
- A change that alters a boundary, a command in the UI contract, or an operation class needs an ADR (use the `adr-authoring` skill) before code.