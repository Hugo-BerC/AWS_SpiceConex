# Security review: UI themes (feat/ui-themes)

Reviewer: security reviewer agent (did not author the change). Range: `origin/main...HEAD`, 7 commits, 36 files. Round 1. Method: diff reading, grep, build output inspection (`ui/dist`). Suites were not re-run; results were taken from the commit messages.

**Verdict: APPROVED. No blocking findings.**

## Checklist

| Line | Result | Evidence |
|---|---|---|
| Dependency rule (Rust) | n/a | `git diff --stat -- crates .kiro` is empty. No Rust, Cargo, `tauri.conf.json`, capability or `.kiro` change. |
| IPC allowlist, capabilities, command contract | pass | No command, event, DTO or generated type added or changed. Theme choice is not sent to the backend. |
| Settings or storage of the theme choice | pass | `ui/src/theme.ts`: localStorage key `spiceconex.theme`, display data only. Read value must pass `isThemeId` (closed list of 3) else falls back to `standard`. Mapped to a class from a constant table, never used as markup, selector or path. Storage exceptions caught. Settings radios call `isThemeId` before saving. A hostile or corrupt value cannot affect anything beyond the three classes. Choosing the UI-only store avoids a settings schema, command contract and generated-type change, which is the smaller attack surface. |
| CSP | pass | `tauri.conf.json` unchanged: `default-src 'self'`, `font-src 'self'`, `img-src 'self' data:`, `connect-src ipc:`. Built CSS has no external `url(`. Fonts are emitted to `dist/assets` and served from `self`. `style-src 'unsafe-inline'` was already present and is not widened. |
| freezePrototype | pass | Config untouched. No new `eval`, `Function`, `innerHTML` or `dangerouslySetInnerHTML` in the diff. |
| B60 xterm plugin | pass | No change to terminal files or xterm options. |
| No remote content | pass | No `@import`, `http` or CDN reference in `themes.css`, `styles.css`, `tokens.css`. Font via `@fontsource` package, bundled locally. |
| Text-only rendering of AWS strings | pass | `Fleet.tsx` new inspector, tag and row cells render AWS-supplied values (`k`, `v`, `r.id`, `not_ready_cause`) as React text nodes and `title`/`aria-label` strings. No HTML sink. CSS `content:` uses only constant strings and counters, with empty-alt forms so assistive tech does not read them. No `attr()` use, so AWS text cannot reach generated content. |
| Redaction, audit, credentials | n/a | No new free-text path to logs, audit or error dialogs. No credential type touched. UI state holds the theme id only. |
| Banners, context bar, dialogs | pass | `themes.css` header: banners and context bar get no texture, bracket or animation. `App.tsx` adds an `is-production` class derived from backend `context.production === true`, a class only. Commit records e2e scenarios for banners independent of contrast, production cues. Dialog behaviour untouched (only `dialog-in` 120 ms entry animation). |
| Motion | pass | All animations at `themes.css` 443 onward sit in `prefers-reduced-motion: no-preference`, with `animation: none` fallbacks. Periods 2.4 s to 4 s, so nothing flashes (WCAG 2.3.1). |
| Bundled assets and licences | pass | One new package: `@fontsource/chakra-petch` 5.3.1, pinned exact, SIL OFL-1.1, copyright "The Chakra Petch Project Authors". Package has no install scripts. `npm audit --omit=dev`: 0 vulnerabilities (commit message). OFL font file is not sold alone and is not renamed. Licence text reaches `THIRD_PARTY_NOTICES` (test `make-notices.test.mjs` asserts the OFL text). No images added except docs screenshots. |
| Licence gate not weakened | pass | `make-notices.mjs`: `PACKAGE_EXCEPTIONS` is keyed on exact package name and exact licence string. OFL-1.1 stays disallowed in `licenceAllowed`. Tests cover another OFL package failing and the same package under a different licence failing. Exception is owner-approved (commit 10028de, d869d83). |
| Originality | pass | No franchise name, character, logo or typeface found in code, theme names (`Standard`, `Grid`, `Grid Glow`), docs, backlog or commit messages. `docs/design/ui-themes.md` section on originality states nothing from the reference sheet was copied. Chakra Petch is an independent open typeface. |
| Supply chain | pass | Lockfile updated (+10 lines, single package). No scripts. `npm ci --ignore-scripts` unaffected. |
| Hooks and permissions | pass | No `.kiro` change. |

## Non-blocking observations (backlog candidates)

1. `style-src 'unsafe-inline'` remains (pre-existing, needed by React inline styles). Not introduced here.
2. The woff fallbacks ship beside woff2 (about 40 KB extra). Already recorded as B68. Not a security matter.
3. The commit records a real-window smoke as "not run". The brief requires it for done criteria. This is a delivery item for the orchestrator, not a security blocker. Reviewer's note: confirm the font actually loads under the packaged CSP (`font-src 'self'`) in that smoke.

## Not reviewed

- Visual quality, measured contrast ratios and the layout at each width (quality-validation role).
- Real Windows window behaviour and CI results on three OSes.
- Suites and `npm audit` were not re-run. Their results are quoted from commit d869d83 and 10028de.
- PNG screenshots were not inspected for content.
