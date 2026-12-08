# Security review: UI visual design (feat/ui-visual-design)

Reviewer: security reviewer agent (did not author the change). Date: 2026-12-07.
Range: `git diff origin/main...HEAD` in `.worktrees/ui-design` (commits 4f4a6ba, 57c5cd1, bcbbbd5). Brief: `.agents/tasks/ui-design-prompt.md`.

## Verdict

APPROVED. No blocking finding. Two non-blocking notes.

## Scope

52 files. Shipped code: `ui/src/App.tsx`, nine components, `StateChip.tsx` (new), `main.tsx` (one CSS import), `styles.css`, `tokens.css` (new), two test files, `node-fs.d.ts` (test-only type shim). The rest is docs and screenshots. No file changed under `crates/`, `ui/vite.config.ts`, `ui/package.json`, `ui/package-lock.json`, `.kiro/`, `.github/` or `deny.toml` (empty `git diff --name-only` for those paths).

## Checklist

| Item | Result | Evidence |
|---|---|---|
| CSP | pass | `crates/app/tauri.conf.json` is not in the diff. The new CSS has no `url(`, `@import`, `@font-face` or `http(s):` (grep of added lines). The test `tokens.test.ts` asserts `/url\(\|@import\|https?:/` is absent from `styles.css` and `tokens.css`, so the CSP needs no relaxation (no inline style, no external origin added). |
| freezePrototype | pass | `tauri.conf.json:21` still `"freezePrototype": true`, file unchanged. Coder's commit records the real window with CDP `frozen true`, no uncaught exceptions, and e2e on a frozen prototype (13 scenarios). Taken from the commit message, not re-run. |
| IPC allowlist and capabilities | pass | No change in `crates/`. Added TypeScript lines contain no new `invoke`, `listen` or `@tauri-apps` import (grep of the `ui/src` diff). Commands used by components are the same as before. No backend or contract change, as the brief requires. |
| Redaction | n/a with reason | No new free-text path to a log, the audit file or an error dialog. No Rust change. The UI only re-lays-out strings the backend already redacted. |
| Text-only rendering of AWS-supplied strings | pass | Node names, tags, cause, platform, IP, principal, targets, run state render as React text children (`Fleet.tsx`, `StateChip.tsx`, `Terminals.tsx`, `ConfirmDialog.tsx`). No `dangerouslySetInnerHTML`, `innerHTML`, `eval` or `<script>` in the added lines. CSS generated content is a fixed set of static glyph strings (`styles.css`, `content: '\25B2'` and similar). There is no `attr()` use, so no AWS-supplied value reaches CSS content. `visual.test.tsx` adds a hostile-string test (`<img src=x onerror=alert(1)>`). |
| Production confirmation rendered by the backend | pass | `ConfirmDialog.tsx` still renders only fields of the backend `prompt` (account, region, principal, matched pattern, targets, ports). The new `production` flag (`needsTyping \|\| matched_pattern !== null`) only selects a CSS class and a "PRODUCTION" label. It gates nothing: the typed-last-4 check is the unchanged `needsTyping` path. Colour is not the only signal (label and text kept). |
| B60 xterm plugin and xterm options | pass | `ui/vite.config.ts` not in the diff. `Terminals.tsx` diff changes layout only (session list, tab strip, header). `TerminalView` and its xterm construction are unchanged. |
| No remote content | pass | Fonts are system stacks (`tokens.css:7-10`, no `@font-face`). Glyphs are CSS pseudo-elements. No `<img>`, `<link>`, icon file or font file added to `ui/`. PNGs are only in `docs/design/`. |
| New dependencies | pass | `package.json` and `package-lock.json` unchanged. Coder recorded `npm ci --ignore-scripts` ok and `npm audit` 0 vulnerabilities. I did not re-run them. |
| Bundled font or icon licences | n/a | Nothing bundled (design doc section on fonts: "nothing is downloaded or bundled and no licence applies"). A later bundled font would need its OFL licence recorded. |
| Accessibility controls from M6 (security-adjacent) | pass | Banner, context bar and dialogs keep `role`, `aria-*`, focus trap code (ConfirmDialog logic lines unchanged apart from markup wrapping). Read-only banner moved within `ContextBar` but still `role="status"`. Coder reports 20 WCAG AA contrast pairs tested in both themes. |
| Hooks and permissions | pass | `.kiro/` unchanged. |
| Credentials and tokens in UI state | pass | No new state fields beyond display strings. `StateChip` takes a state enum and text. |
| Test hygiene | pass | `node-fs.d.ts` declares `node:fs` for two tests only. The app does not import it. It does not widen the app bundle. |

## Findings (non-blocking)

1. `docs/08-backlog.md`, row B65: the text `terminalBus` was written as `<TAB>erminalBus` (a `\t` escape was interpreted). Cosmetic. Fix: replace the tab with `t` in `terminalBus` in the B64 row.
2. The B64 row in the backlog records a user-visible regression risk that already existed (terminal output is lost on tab switch because `TerminalView` unmounts). It is not a security issue. The redesign did not introduce it and it is tracked.

## Not reviewed

- Rust gates, CI status on the three OSes and the e2e, vitest, eslint, prettier and `npm audit` results: taken from the coder's commit message, not re-run, as instructed.
- Visual quality, contrast values and screenshots (not a security matter; the contrast test results are the coder's).
- macOS and Linux real windows, screen reader and OS-theme visual checks: owner-only items in `docs/release/ui-design-checklist.md`.
- `docs/19-user-guide.md` wording beyond a grep for security claims.
