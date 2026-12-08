# UI themes and spacing proposal

Status: PROPOSED, 2026-12-08. Owner checkpoint: nothing here is implemented. Scope: visual layer of `ui/` (CSS, a few presentational components, one small client-side preference). No backend, command, capability, CSP or `freezePrototype` change is proposed. Builds on `docs/design/ui-visual-design.md` (approved, merged).

Screenshots are in `docs/design/ui-themes/`. They were taken in demo mode with the real demo host and the real built UI inside the e2e harness conditions (the Tauri CSP read from `tauri.conf.json`, `Object.freeze(Object.prototype)` injected before the page scripts, foreign requests aborted and counted). The prototype is CSS injected into the page at run time (an inline `<style>` element, allowed by the existing `style-src 'unsafe-inline'`). No shipped file was changed and no control was weakened. The run saw 0 foreign requests and 0 console errors. Not previewed: motion (stills only), the bundled display font (the app has no font yet, a system font stood in), motion, and the Tunnels, Preflight and Settings screens.

## 1. Space and ergonomics

### 1.1 What is wrong today (`current-fleet-900.png`, `current-fleet-1920.png`, `current-sessions.png`)

1. **Header cost.** Banner, facts row, switcher row and the marker notice take about 105 px before the page title (36 px more) and the toolbar. At 800 px height the Fleet table starts at y=185 and shows 20 rows.
2. **Width is not used, or wasted.** At 1920 px the table stretches to the full width, so Name and ID sit 200 px from Readiness and Tags. The eye loses the row. The rail stays 176 px and the type stays 13 px, so the screen looks empty and small at once.
3. **Tags overflow at 1200 px.** The `Name=` tag repeats the Name column and is the widest pill in each row. It pushes the Tags column out of view (`real-window-fleet.png` in the earlier design).
4. **Small targets.** Row checkboxes are 16 px with no label area. Controls are 28 px. WCAG 2.2 AA asks for 24 px at least, so this passes, but all-day use on a trackpad benefits from more.
5. **Control borders are below 3:1** (WCAG 1.4.11 non-text contrast): `--border-strong` is 2.1:1 on white (light) and 2.3:1 on the dark surface. This is an existing defect in the Standard theme, fixed by the proposal (section 1.3).
6. The page title duplicates the active rail item and costs one row.

### 1.2 Proposal, by width

Rules common to all widths: no overlay or glow ever sits on banners, the context bar or dialogs' text; account ID and principal are never truncated; tables never wrap headers, chips or ids (the existing e2e guard stays and runs for every theme).

| | 900 px (minimum) | 1200 px (default) | 1920 px |
|---|---|---|---|
| Rail | 132 px, labels kept, padding 8 px | 176 px | 200 px |
| Base text | 13 px | 13 px | 14 px (`--fs-md` .875rem, `--fs-code` .8125rem) |
| Context bar | Facts wrap to two lines (principal on its own line), switcher row stays | Two rows as today, 6 px tighter, the h2 page title becomes visually hidden (kept for screen readers) | One row: facts left, switcher right. Saves a whole row |
| Rows and controls | 32 px, or 28 px when the window is 700 px high or less (`max-height` query) | 32 px | 32 px |
| Checkbox | 18 px, the whole Select cell is the click target (label wraps the cell) | same | same |
| Fleet columns | Select, Name, ID, Readiness, Platform visible. IP and Tags scroll inside the frame, never wrap | all columns. Tag `Name=` is dropped when equal to the Name column (text kept in the title attribute), so Tags fit | all columns, columns capped at a readable width, with a right-hand **inspector** for the selected node: full tag list, agent, platform, IP |
| Sessions | list above the terminal under 1100 px (as today) | list 300 px beside terminal | list 360 px, terminal fills the rest |
| Tunnels | one column | form card 300 px + lists | form card 340 px, favourites and running side by side |
| Settings, Preflight | full width | max 720 px | max 720 px, left aligned |

Vertical effect at 1280x800 (Standard prototype, `standard-fleet.png` against the approved UI): the table header moves up about 20 px (the hidden page title) and rows are 4 px taller, so the first screen shows 17 full rows instead of 20. That is the price of larger targets at 800 px height. The owner can choose 28 px rows at all heights (the 20 rows stay) and keep 32 px only for the Select cell. At 1920x1080 the rows are still 32 px and the single-row context bar leaves room for 27 rows (`standard-fleet-1920.png`). The 900 px prototype shows the facts wrapping (`grid-glow-fleet-900.png`). **Not shown in the prototype:** the narrower rail at 900 px and the inspector at 1920 px. They are specified here and checked by the e2e width guard once built.

Row scanning aids kept in every theme: sticky header, hover tint, selected tint with a non-colour cue (checkbox state), mono IDs, status glyph plus text in each chip. Zebra striping is not added: hover plus 1 px rules scan well at 32 px and the stripes would compete with chip colours.

### 1.3 Contrast fixes included

- Control borders raised to 3:1 or more: Standard light `--border-strong` `#aab2bf` to `#767f8d` (4.0:1 on white), Standard dark `#4a5566` to `#6b7a90` (4.0:1 on `#171b21`). Both themes below meet it from the start.
- Every text and background pair in each theme is added to `tokens.test.ts` (AA 4.5:1 for text, 3:1 for control borders and focus ring).

## 2. Themes

User-visible names are neutral and descriptive. Ids are the closed set `standard`, `grid`, `grid-glow`. No name, logo, character, artwork, typeface or layout is taken from any film, series or franchise. Colours come from a dark blue-black base with cyan and, in Grid Glow, magenta, chosen for contrast. Frames are original and drawn with CSS.

Revision 2 (2026-12-08), after owner feedback that revision 1 was not cyberpunk enough. The two Grid themes now share a HUD vocabulary of original shapes: chamfered panels, numbered navigation, a tagged context bar, a dot grid and a coloured header rule. Grid Glow adds a second neon colour and motion.

| | Standard | Grid (subtle) | Grid Glow (marked) |
|---|---|---|---|
| Intent | Sober ops console, today's look | HUD look from shape, type and colour. No motion, no glow | Grid plus neon glow and motion |
| Scheme | follows the OS (light or dark) | always dark, cyan on blue-black | always dark, cyan and magenta on violet-black |
| Panels | 4 to 8 px radius | 14 px chamfered corners on tables, cards and lists. Square controls, buttons and chips with a cut corner. Corner brackets and a 4 px accent edge on dialogs | as Grid |
| Navigation | rail, tint and 3 px edge | rail numbered `01` to `05` (generated, decorative), 4 px accent edge, gradient fade | as Grid, magenta numbers and edge, inner glow |
| Context bar | as today | boxed `SYS // CONTEXT` tag (generated, decorative), tick-mark rule under the bar | magenta tag with glow, magenta rule with glow |
| Headings and labels | system font | display font, caps, `// ` prefix on page titles | as Grid, with a cyan and magenta split shadow on titles |
| Tables | 1 px rules | 2 px accent rule under the header, dot grid behind the work area | magenta header rule with glow, cyan hairlines on row hover, scanline texture, slow light sweep |
| Chips | rounded | caps, cut corner | as Grid with glow on Ready and Starting, pulse |

Original by construction: every shape is a CSS polygon, gradient or text-shadow written for this app. There is no character, logo, emblem, typeface imitation, screen recreation, falling-glyph effect or Japanese lettering, and no phrase from any franchise. The look comes from the common 1990s cyberpunk vocabulary (HUD tags, index numbers, scanlines, neon on dark), not from one work. The owner can push further in the same direction (more magenta, amber warnings as a second system colour, a wireframe header strip), still without copying a specific design.

Implementation risks found while prototyping, with the mitigation in the build:
- `clip-path` cuts borders and shadows at the cut corners, so panels use inset glow and a 1 px visual loss at the diagonal is accepted. Dialogs do not use `clip-path`, because their backdrop is a shadow of the dialog. Buttons drop `clip-path` on `:focus-visible`, so the focus ring is never clipped.
- Generated content (`SYS // CONTEXT`, `01`, `// `) is marked with an empty alt text, so screen readers do not read it. Button and rail names stay the same.
- The sweep animation moves a 6 percent band over the work area. Under `prefers-reduced-motion: reduce` it, the pulse and every transition are absent.
### 2.1 Tokens

Standard keeps the tokens of `ui-visual-design.md` section 6, except the two border changes above.

| Token | Grid | Grid Glow |
|---|---|---|
| `--bg` | `#0b1118` | `#05060d` |
| `--surface` | `#111a24` | `#0a0d1a` |
| `--surface-2` | `#172331` | `#111627` |
| `--border` | `#243445` | `#243445` |
| `--border-strong` (controls) | `#6a8aa5` | `#7a8fc4` |
| `--text` | `#dbe7f0` | `#e8f0fb` |
| `--muted` | `#93a8ba` | `#a3b2d0` |
| `--accent` / `--accent-fg` / `--accent-soft` | `#4fd1d9` / `#04141a` / `#0f2d37` | `#38f0ff` / `#021318` / `#0a2e38` |
| `--ok` / soft | `#5fdc9a` / `#0f2a20` | `#52f2a0` / `#09261a` |
| `--warn` / soft | `#f0b94d` / `#2e2410` | `#ffc457` / `#2a2008` |
| `--bad` / soft | `#ff7b8a` / `#34161c` | `#ff7a90` / `#30121a` |
| `--prod`, `--demo`, `--ro` (bg, text white) | `#b3202e`, `#1f5a8c`, `#3d4b5c` | same |
| `--term-bg` / `--term-fg` | `#04070b` / `#d7e6ee` | same |
| neon (Glow: tag, index numbers, header rule) | | `#ff3fa4`, 6.0:1 on surface, so usable for the small text it carries |

Contrast, computed with the WCAG relative-luminance formula (to be enforced by `tokens.test.ts`):

| Pair | Grid | Grid Glow |
|---|---|---|
| text on surface | 14.0 | 16.8 |
| text on surface-2 | 12.6 | 15.3 |
| muted on surface / surface-2 | 7.1 / 6.5 | 9.1 / 8.4 |
| accent on surface | 9.6 | 13.9 |
| accent on accent-soft | 7.9 | 10.3 |
| accent-fg on accent (primary button) | 10.2 | 13.6 |
| ok / warn / bad on their soft backgrounds | 8.9 / 8.5 / 6.6 | 11.2 / 10.2 / 6.9 |
| white on prod / demo / ro banners | 6.6 / 7.2 / 8.9 | 6.6 / 7.2 / 8.9 |
| control border on surface (needs 3:1) | 4.8 | 6.0 |

### 2.2 Type and font licence

- Body, table cells and IDs: system UI and system mono stacks, as today. Dense text is never set in the display font.
- Display font for the two Grid themes only, for headings, labels, table headers, rail, buttons, chips and banners (all at 12 px or larger, weights 500 and 600): **Chakra Petch**, SIL Open Font License 1.1, Copyright 2018 The Chakra Petch Project Authors. The licence text was read from the upstream font repository (`ofl/chakrapetch/OFL.txt`) on 2026-12-08. It names no Reserved Font Name, allows bundling with software, requires the copyright notice and licence text to travel with each copy, and forbids selling the font by itself. OFL is compatible with an MIT application as an unmodified bundled asset.
- Plan: bundle two weights as `woff2` files in `ui/src/assets/fonts/` (about 20 to 30 KB each, size to be measured), loaded by `@font-face` from the app origin (`font-src 'self'` already allows it), with `font-display: swap`. Record the font in a new `THIRD_PARTY_NOTICES.md` (the repo has none yet) with the licence text, and in the release SBOM notes. The woff2 conversion must be unmodified (format change only); if the conversion tool counts as a modification, the file keeps its original name and notice, which OFL allows without a Reserved Font Name.
- **Not done in this checkpoint:** the font was not downloaded or committed (the download was blocked in this session). The screenshots use a system font (Bahnschrift) as a stand-in, so letter widths in the final build differ slightly. Fetching and checksumming the font files is the first implementation step, and the owner can instead choose "no bundled font" (system font stand-in only), which removes the notice work.

### 2.3 Motion and glow rules (Grid Glow)

- Motion list: 2.4 s opacity pulse on the Ready and Starting glyph (0.45 to 1 opacity, one cycle per 2.4 s, far under 3 flashes per second), a 9 s light sweep over the work area, 120 ms dialog entry, 150 ms hover transitions. Nothing else moves. No scrolling or full-screen animation.
- All of it sits in `@media (prefers-reduced-motion: no-preference)`. With reduced motion, animations and transitions are absent and the final state is shown. Glow is static and stays.
- Glow is decoration only: box-shadow and text-shadow on h2, primary button, chips, frames. Never on body text, never on banners, the context bar or the dialog text. A glow never carries meaning.
- The scanline texture and dot grid are backgrounds on `main` and `.rail` only, at 3 percent white and 14 percent cyan, with `pointer-events` untouched (they are backgrounds, not overlays). The sweep is one band, 6 percent cyan, one pass per 9 s.
- `forced-colors: active` removes backgrounds, glow and textures and uses system colours, as the existing block does.

### 2.4 Safety banners in every theme

PRODUCTION, READ-ONLY and DEMO banners and the context bar are theme-independent in content and position: same markup, solid fills (`#b3202e`, `#3d4b5c`, `#1f5a8c` with white text), shape glyph, caps text and, for production, the 4 px red edge on the context bar. They get no glow, texture or animation, are never hidden, and sit above the scrolling body. In the production confirmation dialog the 4 px red top edge, the PRODUCTION tag with its glyph, the red Confirm button and the typed-digits field are unchanged, and the focus trap, Escape and focus return (`useDialogFocus`) are untouched. Observation for the owner: the existing modal backdrop (a 50 to 65 percent shadow) dims the banners while a dialog is open, in every theme (`*-confirm-production.png`). The red PRODUCTION banner stays clearly visible in them, and the dialog repeats PRODUCTION. Changing the backdrop is not proposed.

### 2.5 Screenshots (1280x800, demo mode)

| Screen | Standard | Grid | Grid Glow |
|---|---|---|---|
| Fleet | `standard-fleet.png` | `grid-fleet.png` | `grid-glow-fleet.png` |
| Sessions (scripted demo session) | `standard-sessions.png` | `grid-sessions.png` | `grid-glow-sessions.png` |
| Production context (banner and context bar) | `standard-production.png` | `grid-production.png` | `grid-glow-production.png` |
| Production confirmation dialog | `standard-confirm-production.png` | `grid-confirm-production.png` | `grid-glow-confirm-production.png` |

Width checks: Fleet at 900 px `current-fleet-900.png`, `standard-fleet-900.png`, `grid-fleet-900.png`, `grid-glow-fleet-900.png`; at 1920 px `current-fleet-1920.png`, `standard-fleet-1920.png`, `grid-fleet-1920.png`, `grid-glow-fleet-1920.png`. Today's Sessions screen: `current-sessions.png`. The Standard shots use the light scheme (the browser default). In the Standard theme the Sessions list is the same as today apart from spacing.

## 3. Where the theme choice is stored

### 3.1 Options

| | A. `theme` key in `settings.toml` (backend) | B. `localStorage` in the webview (UI only) |
|---|---|---|
| Change to contract | New field in `SettingsDto`, `SettingsInput`, `settings.rs` and its schema version, generated TS types, `set_settings` validation, Rust tests | None |
| Security review surface | Settings schema, IPC input validation, audit (`set_settings` writes a `settings_changed` record, so a theme click would write audit noise), types | One UI key, validated against a closed list on read |
| Survives restart | Yes, in the app config directory, next to the other settings | Yes, in the webview profile of the app origin |
| Demo mode | Separate demo settings file (a theme set in demo would not carry over) | Same as real mode |
| Precedent in the code | all policy-like settings | `spiceconex.markerNoticeDismissed` in `MarkerNotice.tsx`, covered by the canary test that scans storage for secrets |
| Value is a security input? | No | No |

### 3.2 Evidence

- `SettingsInput` and the Rust DTO use `deny_unknown_fields` (`crates/app/src/dto.rs`), and `docs/10-architecture.md` section 6 says `set_settings` accepts known keys only. A new key is therefore a contract change: backend field, schema and generated types, plus a `set_settings` call that rewrites every setting just to change a colour, with a `settings_changed` audit record.
- The settings file holds what the app enforces (production and read-only patterns, paths, refresh). The theme enforces nothing. The audit log is documented as evidence for reviewers, so recording a colour choice there weakens its signal.
- `MarkerNotice.tsx` already stores a UI preference in `localStorage` with a try and catch fallback, and `canary.test.tsx` already scans `localStorage` and `sessionStorage` for seeded secrets.
- Tauri 2 in this app serves the UI from the app origin, and `localStorage` is not network-reachable, so the CSP and capabilities do not change.

### 3.3 Decision (proposed): B, `localStorage`, key `spiceconex.theme`

Reasons: no change to the command contract, settings schema, generated types, capabilities or IPC allowlist, so the security review stays on UI code; it follows the one existing precedent; a theme is display data, which `tech-standards` allows in UI state ("UI state holds display data only"). B65 in `docs/08-backlog.md` assumed a settings field; this decision supersedes it for themes and B65 is updated when implemented.

Controls that make B safe:
1. Read as untrusted data: the value must be exactly one of `standard`, `grid`, `grid-glow`. Anything else, a missing key or a storage exception gives `standard`. The value is mapped to a CSS class on `<html>` from a constant table. It is never inserted as markup or used as a path, URL or selector.
2. Written only from the selector in Settings (a `<select>` or radio group with the three fixed options). No command, event or AWS string can set it.
3. The theme only changes CSS custom properties and presentation. The e2e and unit tests prove the banners are present and visible in each theme.
4. Applied in `main.tsx` before the first render (no inline script, so the CSP is unchanged). A first paint in Standard before the class is set is possible and is acceptable.
5. First-run default is Standard. The OS `prefers-color-scheme` still drives Standard. The Grid themes ignore it.

Costs of B, accepted: the choice does not follow the user to another machine or survive a webview profile reset, and demo and real mode share it. If the owner wants it in the settings file, the work is the A column, and the security review must then cover the new field. The reviewer also confirms the `localStorage` key and its read validation.

## 4. Test plan for the implementation (after approval)

- `tokens.test.ts`: contrast table above, per theme, including control borders at 3:1 and each state glyph.
- Component tests: the theme class is set from a valid value, and invalid values and storage exceptions give Standard; the selector writes only the three ids.
- Per theme: PRODUCTION, READ-ONLY and DEMO banners and the context bar are in the DOM and visible; dialogs keep focus trap, Escape and focus return.
- Reduced motion: with `prefers-reduced-motion: reduce` no element in Grid Glow has a running animation (computed style check in the e2e).
- e2e: the width guard (1200 and 900) runs for every theme, plus an 1920 check. The 13 existing scenarios pass unchanged. B66 is fixed in a separate PR. If it fails here, rerun once and report it.
- No flashing: the pulse period is 2.4 s and is checked by test of the CSS value.
- Canary: storage scan with the theme key set.
- Unchanged and re-checked in review: CSP, `freezePrototype`, the B60 xterm plugin, IPC allowlist, capabilities, redaction, text-only rendering of AWS strings, no remote content. The only new bundled assets are two OFL `woff2` files plus `THIRD_PARTY_NOTICES.md`.

## 5. Decisions requested from the owner

1. Approve the spacing proposal (section 1), or adjust. In particular the 1920 px inspector panel, which adds one component, and the dropped duplicate `Name=` tag.
2. Approve the three themes and names `Standard`, `Grid`, `Grid Glow` (revision 2), or push the look further or pull it back (token table and a few CSS rules).
3. Approve the display font (Chakra Petch, OFL) or choose "system fonts only".
4. Approve storage B (`localStorage`) or choose A (settings file, with the larger contract change).
