---
name: tauri-ipc-command-design
description: Design and implement Tauri commands, events, capabilities and CSP for SpiceConex with a fixed allowlist and boundary validation. Use when adding or changing a command, event, terminal channel or tauri.conf.json.
---
# Tauri IPC command design
## Rules (ADR-0007, docs/10 section 6)
- The UI contract is the table in `docs/10-architecture.md` section 6. A new command needs a row there, and an ADR amendment if it adds a class of capability.
- No command runs a process, reads or writes a path, or calls an AWS operation chosen by the UI.
- Validation in `crates/app` first, again in domain constructors. Use membership checks for profiles and run IDs, regexes for region and node IDs, numeric ranges for ports.
- Events carry display structs only. A type that holds `Secret<T>` cannot derive `Serialize`.
- Terminal bytes go over a Tauri channel with a bounded buffer. The PTY reader blocks when full.
## Procedure
1. Add the row to the contract table (inputs, validation, returns, class).
2. Define input and output structs in `app`. Generate TypeScript types (`ts-rs` or `specta`, as chosen in the scaffold). Do not hand-write them.
3. Handler: validate, call one service method, map `AppError` to a UI error. No business rules in the handler.
4. Capabilities: grant only the new command to the main window. No shell, fs or http plugin for the webview.
5. CSP: `default-src 'self'`, no remote content, no `eval`. Review the diff to `tauri.conf.json` line by line.
6. UI side: call through the generated client only.
## References
`docs/adr/0007-trust-boundary-and-ipc-allowlist.md`, https://v2.tauri.app/security/ (capability and CSP syntax not verified here, check before editing).
## Validation
- A test sends invalid input for every field (empty, oversize, wrong shape, control characters) and gets a rejection before any service call.
- The capability file lists exactly the command set in the contract. A script compares them.
- Generated TS types are up to date (CI diff check).