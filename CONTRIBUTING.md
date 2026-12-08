# Contributing

Status: 2026-12-07. The project is pre-release and still owner-driven. Open an issue before starting work so scope can be agreed. Read `docs/05-product-vision.md` and `docs/07-mvp.md` first: changes outside the MVP boundary are rejected unless an ADR changes the boundary.

## Rules that apply to every change

- No real credentials, tokens, account IDs or personal paths in code, tests, fixtures or docs. Use `123456789012`-style values and `example` names.
- No AWS calls in tests or CI, no reading of `~/.aws` or `.env` files, no mutating `aws` CLI verbs.
- Do not weaken a test, a lint or a control (redaction, CSP, the command allowlist, audit-first) to make a change pass.
- A new dependency needs a written reason in the pull request. Lockfiles are committed.
- The author of a change does not approve it. Security-relevant changes get an independent review (see "Specs and review").

## Prerequisites

- Rust toolchain: pinned in `rust-toolchain.toml` (rustup installs it, with rustfmt and clippy).
- Node.js and npm for `ui/` and `scripts/`.
- To run the app window: the Tauri 2 system prerequisites for your OS (https://v2.tauri.app/start/prerequisites/). Not verified in this repository's CI beyond the build steps in `.github/workflows/ci.yml`.
- AWS CLI v2 and the Session Manager plugin only for manual checks against a sandbox account you own. Automated tests do not need them.

## Build and test

From the repository root:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --test-threads=1
cargo build -p app
```

From `ui/`:

```
npm ci --ignore-scripts
npm run lint
npm run typecheck
npm test
npm run format:check
npm run build
```

Scripts (from the root):

```
node --test "scripts/*.test.mjs" tests/smoke/*.test.mjs
node scripts/check-deps.mjs
node scripts/scan-aws-endpoints.mjs
node scripts/check-workflows.mjs
```

Installers: `release/README.md` has the local build steps (unsigned NSIS on Windows, about 13 minutes for a cold release build). To smoke-test one, run `node tests/smoke/run.mjs <installer-file | release-dir>`. It installs to a temp per-user folder, runs `--self-check`, launches the demo window for a few seconds, uninstalls, and checks that nothing is left. Given a staged directory it also verifies `SHA256SUMS`. To check a staged directory by hand, run `node scripts/check-release-assets.mjs dist-release`. Delete `release/out` and `dist-release` after a local run: they hold base64 hashes that trip `scripts/scan-secrets.mjs`.

`SPICECONEX_DEMO=1` starts the app in demo mode (fake AWS, no network). To open a real window, build the UI first (`npm run build` in `ui/`), then build the shell with `cargo build -p app --features tauri/custom-protocol` and run the binary with `SPICECONEX_DEMO=1`. Without the feature the window has no UI. The window renders with `freezePrototype: true` kept (B60 fixed: `ui/vite.config.ts` defines the `toString` that xterm.js assigns on its own object, and `npm run e2e` loads the built bundle under a frozen `Object.prototype`). To inspect the real window on Windows, start it with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` and attach over the DevTools protocol (local diagnosis only, never ship that flag). `app --self-check` boots the demo wiring without a window. Smoke scripts per milestone are `scripts/smoke-m*.mjs` (see `scripts/README.md`).

## Gates (what CI runs)

`.github/workflows/ci.yml` runs on Windows, macOS and Linux:

| Gate | Command |
|---|---|
| Format and lint | `cargo fmt --check`, `cargo clippy -D warnings`, ESLint, `tsc --noEmit` (Prettier is run locally with `npm run format:check`; it is not a CI step today) |
| Tests | `cargo test --workspace`, `npm test`, `node --test scripts/*.test.mjs tests/smoke/*.test.mjs` |
| Generated types | `git diff --exit-code -- ui/src/generated` (regenerate and commit if the Rust types change) |
| Supply chain | `cargo deny check`, `cargo audit`, `npm audit --audit-level=high`, `npm ci --ignore-scripts` |
| Architecture | `scripts/check-deps.mjs` (dependency rule below) |
| AWS isolation | `scripts/scan-aws-endpoints.mjs`, `scripts/check-workflows.mjs`, no-network runs on Linux |
| UI end to end | demo-mode browser test, `npm run e2e` |

Rust rules: `#![forbid(unsafe_code)]` unless an ADR allows it, no `unwrap` or `expect` outside tests, no `println!` for logging, one error type `AppError`, secrets in the `Secret` wrapper. TypeScript: `strict`, no `any` without a comment, UI state holds display data only.

## Dependency rule (ADR-0006)

`ui -> app -> {core, aws, auth, exec, store}`. Adapters (`aws`, `auth`, `exec`, `store`) depend on `core` only and never on each other. `core` has no dependency on `aws-sdk-*`, `tauri`, `tokio::process` or `std::fs`. `scripts/check-deps.mjs` enforces it. The UI reaches the backend only through the fixed command list in `docs/10-architecture.md` section 6 (ADR-0007); do not add a command that runs an arbitrary process, path or AWS operation.

## Specs and review

1. Work belongs to a spec in `.kiro/specs/<name>/` (`requirements.md`, `design.md`, `tasks.md`). Update the spec and `docs/07-mvp.md` together when scope changes.
2. A decision that changes an accepted ADR gets a new ADR (`docs/adr/`). Do not edit an accepted one.
3. Implement test first. Commit with a conventional message (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`) and record what you ran in the body.
4. A reviewer other than the author checks the change against the spec. Security-relevant changes (credentials, IPC, process spawning, IAM policy, audit, dependencies, packaging) get a security review. Reports go in `docs/reviews/`. At most two fix rounds; non-blocking findings go to `docs/08-backlog.md`.
5. Items only a person with a real account or machine can check go to the checklists in `docs/release/`.
6. Documentation: plain prose, a source link or "not verified" for every AWS claim, no internal identifiers. Follow `.kiro/steering/documentation.md`.

Branches and pull requests: `.kiro/steering/git-conventions.md`. A pull request is not merged by its author.

## Reporting a security problem

Not through a public issue. See `SECURITY.md`.
