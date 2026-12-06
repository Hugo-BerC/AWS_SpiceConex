# M4 new dependencies: justification

Status: 2026-12-04, M4 layer d (B40). Stack is fixed by ADR-0001. Every dependency below is used by `crates/app` or `ui/` only. `core`, `aws`, `auth`, `exec` and `store` gained none. Checks run: `cargo deny check` (advisories, bans, licenses and sources ok, duplicate-crate warnings only), `cargo audit` (exit 0, one allowed warning, see below), `npm audit` (0 vulnerabilities), `npm ci --ignore-scripts`.

## Rust (`crates/app`)

| Crate | Why | Alternative rejected | Notes |
|---|---|---|---|
| `tauri` 2.13 (`wry`, `compression`; default features off) and `tauri-build` 2.8 (build) | The shell fixed by ADR-0001: window, IPC, capability system, CSP injection. The app manifest in `build.rs` makes each of the 18 commands a named permission. | Electron (fallback only, ADR-0001) | No Tauri plugin is used (`shell`, `fs`, `http`, `opener`, `process` are absent). `tests/ipc_allowlist.rs` fails if one is added. Linux needs the WebKitGTK packages, installed in `ci.yml`. |
| `ts-rs` 12 | Generates the TypeScript types of the UI contract from the Rust display structs (`cargo test -p app dto` writes `ui/src/generated/`), so the command contract cannot drift. The CI step `git diff --exit-code -- ui/src/generated` catches drift. | `specta`/`tauri-specta` (couples the command registry to a pre-release line) | Pure derive crate, no runtime I/O. |
| `serde`, `serde_json` | Already in the workspace (`core`, `store`, `auth`). `app` serialises DTOs and the tests parse the capability and CSP files. | | Same versions as the rest of the lockfile. |
| `tokio` (`rt`, `time`) and `tokio-util` | Already in the workspace. The poll loop and `spawn_blocking` for the version probes. | | Were dev-dependencies of `app`. |
| `time` | Already in the workspace (FEAT-002). `SystemClock`. | | |

## npm (`ui/`)

| Package | Why | Notes |
|---|---|---|
| `@tauri-apps/api` | The only way the UI reaches the backend (`invoke`, `listen`). Used in `src/api.ts` and `src/events.ts` only. | Official package of the shell. |
| `@xterm/xterm` (moved from devDependencies to dependencies, it is bundled) and `@xterm/addon-fit` | Terminal tabs (ADR-0001, spike S2). The fit addon sizes the terminal to its tab. | No `addon-web-links`, no `addon-clipboard`: links and remote clipboard writes stay off. `allowProposedApi` false, `linkHandler` null (test asserts the options). |
| `@testing-library/user-event` (dev) | Realistic typing and clicks in the confirmation dialog tests. | Dev only, not shipped. |

## Findings of the audit tools

- `cargo audit`: RUSTSEC-2026-0543, `chrono` is unmaintained. It enters the lockfile through `serde_with`, an optional dependency of the Tauri line, and is not compiled on Windows (`cargo tree -i chrono` is empty on the host target). No fixed version exists. Reported, not ignored: `cargo audit` exits 0 with "1 allowed warning". Revisit when Tauri drops it.
- `cargo deny`: licences are all in the existing allow list (no `deny.toml` change). Duplicate-crate warnings are the usual Tauri and AWS SDK version splits.
- `npm audit`: 0 vulnerabilities.

## CSP decision

`style-src` is `'self' 'unsafe-inline'`. xterm.js creates `<style>` elements at run time (three places in `xterm.mjs`), which `style-src 'self'` would block, and the strict setting would leave the terminal unstyled. Scripts stay `'self'` only (no `unsafe-inline`, no `unsafe-eval`), `connect-src` allows only `ipc:` and `http://ipc.localhost`, `object-src`, `frame-ancestors`, `base-uri` and `form-action` are `'none'`. Whether the real WebViews accept this and render xterm correctly is an owner check in `docs/release/m4-checklist.md` (CSP console check, S2).
