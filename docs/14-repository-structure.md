# Repository structure

Status: proposed, Phase 1. Stack: ADR-0001. Crate rule: ADR-0006. Only placeholders exist today. No application code is written until the owner approves scope and architecture (`OWNER-SUMMARY.md`).

## Layout

```
Cargo.toml                 workspace (created in roadmap M1, not yet present)
rust-toolchain.toml        pinned toolchain (M1)
crates/
  core/                    domain, ports, services, redact. No SDK, Tauri, tokio::process, std::fs
  aws/                     AwsApi over aws-sdk-ssm, ec2, sts
  auth/                    CredentialSource (aws configure export-credentials), sso login runner
  exec/                    ProcessHost: PTY, piped stdio, plugin adapter and parser
  store/                   settings, favourites, audit chain, diagnostic log
  app/                     Tauri shell, command handlers, composition root, demo wiring
ui/                        React, TypeScript strict, Vite, xterm.js
tests/
  contract/                stub plugin and CLI contract tests
  canary/                  seeded-secret regression tests
  e2e/                     demo-mode end-to-end tests
  smoke/                   packaged-installer smoke tests
fixtures/                  synthetic data only
scripts/                   Node scripts: SBOM, checksums, endpoint scan, dependency-rule check
packaging/{windows,macos,linux}/   bundler config, entitlements, signing notes
release/                   notes template, checklist, generated notices
.github/workflows/         CI and release (pinned actions, minimal permissions)
docs/                      design docs, adr/, legacy/, reviews/, next-phase/
policies/                  IAM policy JSON, one file per capability
.kiro/                     agents, skills, steering, hooks, specs, workflows (versioned). .kiro/run/ is ignored
.agents/                   untracked agent task artifacts (ignored)
```

Unit tests of Rust code live next to the code (`#[cfg(test)]`) and in each crate's `tests/`. UI tests live in `ui/` next to components. Top-level `tests/` holds cross-crate and packaged-app tests.

## Rules

1. Dependency rule from ADR-0006, checked by `scripts/check-deps` in CI (M1).
2. `fixtures/` holds synthetic values only. Nothing is copied from the legacy repo (`docs/legacy/00-hygiene-scan.md`).
3. Generated TypeScript types come from the backend, never hand-copied (`docs/09-technology-stack.md`).
4. Lockfiles (`Cargo.lock`, `ui/package-lock.json`) are committed. Installers, SBOMs and checksums are build outputs and are git-ignored.
5. `.kiro/` configuration is committed so every contributor and agent uses the same rules. Only `.kiro/run/` (runtime state) is ignored.
6. `.gitignore` excludes credential-shaped files, local audit and log output, demo data, build output, installers and signatures. Patterns for `/audit/`, `/logs/` and `/demo-data/` are root-anchored so source modules with those names are not hidden.

## Numbering note

`docs/14-hooks-and-verification.md` already holds number 14 from the Kiro harness work. This file is `14-repository-structure.md`. Both stay. Docs 15 to 17 and `OWNER-SUMMARY.md` are Phase 1 additions.
