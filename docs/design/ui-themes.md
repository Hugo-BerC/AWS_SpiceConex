# UI themes and spacing proposal

Status: APPROVED by the owner on revision 3 with the changes in section 6 (2026-12-08). Implementation follows this document. Scope: visual layer of `ui/` (CSS, a few presentational components, one small client-side preference). No backend, command, capability, CSP or `freezePrototype` change is proposed. Builds on `docs/design/ui-visual-design.md` (approved, merged).

Screenshots are in `docs/design/ui-themes/` (regenerated in revision 3). They were taken in demo mode with the real demo host and the real built UI inside the e2e harness conditions (the Tauri CSP read from `tauri.conf.json`, `Object.freeze(Object.prototype)` injected before the page scripts, foreign requests aborted and counted). The prototype is CSS injected into the page at run time (an inline `<style>` element, allowed by the existing `style-src 'unsafe-inline'`). No shipped file was changed and no control was weakened. The run saw 0 foreign requests and 0 console errors. The palette is shown in every shot of this table. Not previewed: motion (stills only), the bundled display font (the app has no font yet, a system font stood in), motion, and the Tunnels, Preflight and Settings screens.

## 1. Space and ergonomics

### 1.1 What is wrong today (`current-fleet-1200.png`, `current-fleet-1920.png`)

1. **Header cost.** Banner, facts row, switcher row and the marker notice take about 105 px before the page title (36 px more) and the toolbar. At 800 px height the Fleet table starts at y=185 and shows 20 rows.
2. **Width is not used, or wasted.** At 1920 px the table stretches to the full width (`current-fleet-1920.png`), so Name and ID sit 200 px from Readiness and Tags. The eye loses the row. The rail stays 176 px and the type stays 13 px, so the screen looks empty and small at once.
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

Vertical effect at 1200x800 (measured in the prototype, `current-fleet-1200.png` against `*-fleet-1200.png`): the approved UI shows 20 full rows, the proposal shows 18 full rows (17 plus a partial one when the toolbar wraps). **Owner decision: rows are 32 px.** The 17-row floor holds in all three themes. At 1920x1080 the rows are still 32 px and the single-row context bar leaves room for 27 rows (`standard-fleet-1920.png`). **Shown in revision 3:** the inspector and the single-row context bar at 1920 px (`*-fleet-1920.png`). **Not shown:** the 900 px layout and its narrower rail. They are checked by the e2e width guard once built.

Row scanning aids kept in every theme: sticky header, hover tint, selected tint with a non-colour cue (checkbox state), mono IDs, status glyph plus text in each chip. Zebra striping is not added: hover plus 1 px rules scan well at 32 px and the stripes would compete with chip colours.

### 1.3 Contrast fixes included

- Control borders raised to 3:1 or more: Standard light `--border-strong` `#aab2bf` to `#767f8d` (4.0:1 on white), Standard dark `#4a5566` to `#6b7a90` (4.0:1 on `#171b21`). Both themes below meet it from the start.
- Every text and background pair in each theme is added to `tokens.test.ts` (AA 4.5:1 for text, 3:1 for control borders and focus ring).

## 2. Themes

Revision 3 (2026-12-08). Owner decisions applied: 32 px rows; Chakra Petch for titles, navigation, section labels and button text in the Grid themes (data, IDs, the terminal and banners stay in system fonts); status chips in mixed case (`NotReady: ConnectionLost`), uppercase only for titles, navigation and table headers; more HUD detail, kept subtle; a cool blue-grey palette with blue as the primary accent and magenta as the secondary one (section 2.1); a soft neon edge glow, faint, blue and static in Grid, stronger and blue-to-magenta in Grid Glow.

User-visible names are neutral and descriptive. Ids are the closed set `standard`, `grid`, `grid-glow`. The look uses only the generic vocabulary of the game-HUD and cyberpunk genres, drawn here from scratch with CSS and generated content. The owner's reference sheet was not copied, traced or reproduced, and no icon or layout from it is used. No name, logo, character, artwork, emblem or typeface imitation from any film, series, game or franchise appears.

| | Standard | Grid (subtle) | Grid Glow (marked) |
|---|---|---|---|
| Intent | Sober ops console, today's look | HUD look from shape, type and colour. Faint static edge glow, no motion | Grid plus stronger neon edge glow and slow, gentle motion |
| Scheme | follows the OS (light or dark) | always dark, blue-grey slate, blue accent, magenta only on the active index number | always dark, deeper blue-black, blue and magenta neon |
| Panels | 4 to 8 px radius | square, 1 px edge plus faint neon edge glow, square-bracket corner markers framing each screen section, dashed inner guide frame on cards and the inspector | as Grid, glow roughly twice as strong, blue on one side and magenta on the other |
| Section titles | system font | `[ Favourites ]` style brackets on section titles and dialog titles (generated, decorative) | as Grid, with a soft text glow |
| Navigation | rail, tint and 3 px edge | rail numbered `01` to `05` (generated, decorative), 4 px accent edge, gradient fade, faint glow on the active item | glow on the active item (slow pulse), magenta index number on the active item |
| Context bar | as today | boxed `SYS // CONTEXT` tag and a tick-mark rule under the bar. No glow behind text | magenta tag with a small glow |
| Tables | 1 px rules | tick-mark ruler on the header (8 px scale), 2 px accent rule, dotted dot grid behind the work area, dashed guide under the toolbar | as Grid, plus a faint scanline texture on the work area |
| Fleet toolbar | as today | tiny mono micro-label `1000 NODES, 20 SSM CALLS` and a 20-segment bar `READY 714/1000` (green segments Ready, red-orange the rest) | as Grid |
| Chips | rounded | angled badge, mixed case, hexagonal glyph holder, glyph and text unchanged | as Grid, soft glow on Ready and Starting, pulse on the glyph |
| Buttons and inputs | rounded | square, cut-corner buttons, primary button with faint glow, focus ring with glow | stronger glow, focus ring pulses slowly |

Production context: the red banner and the 4 px red edge on the context bar stay the dominant cue. When a production context is active, the neon panel glow is removed (`--edge: none`), the nav glow and focus glow are removed, the bracket markers fade to 35 percent, and the production dialog has no neon outer glow, only the existing red top edge. In the prototype this is one `:has()` rule on the app container. The neon is never turned red, and no accent resembles the red banner. (`grid-production.png`, `grid-glow-production.png`, `*-confirm-production.png`.)

Decorative-only rules, applied to every HUD detail: CSS, or generated content with an empty alt text, or `aria-hidden` DOM. No remote image. Not focusable. No pointer events. No layout shift: the prototype measured the toolbar, table header, first row and rail positions with and without the HUD layer (`118,32 | 163,32 | 195,32 | 106,694` in Standard and `118,41 | 163,32 | 195,32 | 106,694` in Grid: the toolbar is 9 px taller because of its dashed guide line, and its margin shrinks by the same 9 px, so everything below stays at the same y). The segmented bar and the inspector are the only added DOM in the prototype. In the build they become two small components with `aria-hidden="true"`, built from numbers the Fleet component already has, rendered as text nodes and spans, and never from AWS strings as markup. The bar is hidden under 1000 px. Under 1500 px the inspector is not rendered.

Implementation risks found while prototyping:
- `clip-path` clips box-shadow, so panels are square and use outer glow plus bracket markers. Only buttons and chips use the cut corner. `clip-path` is dropped on `:focus-visible` buttons, so the focus ring is never clipped.
- Bracket markers are a `::after` overlay on `main > section`, outside the section by 8 px, inside the `main` padding, `pointer-events: none`.
- The Tag `Name=` is hidden by script in the prototype. In the build the Fleet component does not render it when it equals the name (the text and tooltip stay available through the inspector and the table filter still searches it).
- A real inspector needs the selected-node state (the first checked row, or the clicked row). It is one new presentational component, no new command.
### 2.1 Tokens

Owner palette correction (revision 3): cool blue-grey, not green. Standard keeps the tokens of `ui-visual-design.md` section 6, except the two border changes in section 1.3. The Grid themes use slate and graphite surfaces with a slight blue tint, desaturated grey-blue lines and frames, an electric periwinkle blue as the primary accent (focus, active navigation, primary buttons, neon edge glow) and magenta as the secondary accent. `--ng` is the blue neon as an RGB triplet for glow shadows, `--mag` is magenta.

| Token | Grid | Grid Glow |
|---|---|---|
| `--bg` | `#0c1018` | `#070a12` |
| `--surface` | `#121823` | `#0c1220` |
| `--surface-2` | `#19212f` | `#131b2e` |
| `--border` | `#263247` | `#263247` |
| `--border-strong` (controls, frames) | `#6a7fa3` | `#7a8fba` |
| `--text` | `#dce3ef` | `#e6ecf8` |
| `--muted` | `#9fadc4` | `#a9b6cf` |
| `--accent` (blue) / `--accent-fg` / `--accent-soft` | `#7a9cff` / `#0a1020` / `#1b2a52` | `#8fb0ff` / `#07102a` / `#1c2c5c` |
| `--ng` (blue neon, RGB) | `122 156 255` | `143 176 255` |
| `--mag` (magenta, secondary) | `#ff5ac8` | `#ff6fd0` |
| `--ok` (muted green, Ready chip only) / soft | `#7fd0a0` / `#12261d` | `#88dcaa` / `#0f2a1c` |
| `--warn` / soft | `#f0b94d` / `#2e2410` | `#ffc457` / `#2a2008` |
| `--bad` (red-orange, NotReady and Failed) / soft | `#ff7d68` / `#3a1914` | `#ff8570` / `#3d1a14` |
| `--prod`, `--demo`, `--ro` (bg, text white) | `#b3202e`, `#1f5a8c`, `#3d4b5c` | same |
| `--term-bg` / `--term-fg` | `#05080e` / `#d9e2f2` | same |
| Neon edge (`--edge`) | `0 0 0 1px ng/.18, 0 0 8px ng/.12` (blue only) | `0 0 0 1px ng/.4, -3px -3px 14px ng/.30, 3px 3px 14px mag/.24` (blue to magenta) |
| Focus glow (`--focus`) | `0 0 8px ng/.35` | `0 0 14px ng/.6, 0 0 22px mag/.25` |
| Active nav glow (`--navglow`) | `0 0 8px ng/.18` | `0 0 14px ng/.4` plus inset `ng/.18` |
| Context tag (`--tag`) | blue | magenta |

Where each accent is used: **Grid** has blue everywhere and magenta only on the index number of the active nav item. **Grid Glow** uses blue for frames, focus, active nav and primary button, and magenta for the context tag, the active index number and the second half of the edge, focus and dialog glow.

Status colours stay distinct from the accents. Ready is a muted green chip with a filled-circle glyph and the text "Ready" (it is the only green in the theme). Not ready and Failed are red-orange with a square or cross glyph and the cause text. Magenta never carries a state, and no state chip is magenta or blue. PRODUCTION stays `#b3202e` with white text, a warning glyph and the text, so a magenta or blue accent cannot be read as it. In a production context the neon panel glow, nav glow and focus glow are removed, the context tag and the active index number switch from magenta to blue, and the bracket markers fade to 35 percent (prototype: one `:has()` rule on the app container, see `grid-glow-production.png`).

Contrast, computed with the WCAG relative-luminance formula (to be enforced by `tokens.test.ts`). Glow is a shadow outside the box, so the text figures are those of the flat colours:

| Pair | Grid | Grid Glow |
|---|---|---|
| text on surface / surface-2 | 13.8 / 12.5 | 15.8 / 14.5 |
| muted on surface / surface-2 | 7.8 / 7.1 | 9.2 / 8.4 |
| accent on surface / bg | 6.8 / 7.3 | 8.7 / 9.3 |
| accent on accent-soft (active nav) | 5.4 | 6.3 |
| accent-fg on accent (primary button) | 7.2 | 8.8 |
| ok on ok-soft (Ready chip) | 8.7 | 9.4 |
| warn on warn-soft | 8.5 | 10.2 |
| bad on bad-soft (NotReady, Failed chip) | 6.3 | 6.5 |
| magenta on surface / bg (tag, index number) | 6.4 / 6.8 | 7.5 / 8.0 |
| white on prod / demo / ro banners | 6.6 / 7.2 / 8.9 | 6.6 / 7.2 / 8.9 |
| control border on surface (needs 3:1) | 4.4 | 5.8 |
### 2.2 Type and font licence

- Chakra Petch, in the Grid themes only, for titles, navigation, section labels, table headers, context labels and button text. All uses are 11 px or larger at weights 400, 500 and 600. Table data, IDs, tags, chips, banners, form values and the terminal keep the system UI and system monospace stacks.
- **Source and licence.** npm package `@fontsource/chakra-petch` 5.3.1, licence `OFL-1.1` (npm registry metadata), contents: CSS and `woff2`/`woff` files of the unmodified font. The package `LICENSE` file carries "Copyright 2018 The Chakra Petch Project Authors (https://github.com/m4rc1e/Chakra-Petch.git)" and the SIL OFL 1.1 text. The same text, read earlier from the upstream font repository, names no Reserved Font Name, allows bundling with software, requires the copyright and licence to travel with each copy, and forbids selling the font by itself. The package has no `scripts` and no dependencies, so `npm ci --ignore-scripts` loses nothing. Tarball integrity (registry): `sha512-iaiiswPq+z+jp4eNJBheTqhEnU3ykOHTqHBVYqk/g1qOJBfWAFdzTR7d1iFGmL38ZEFdNIPw7PbYkADYdwb7UA==`. This was fetched with `npm pack` into a temp directory for the screenshots only, and nothing from it is committed or added to `package.json` yet.
- **Dependency justification** (for the implementation PR): one new runtime-asset dependency, pinned to an exact version, used at build time only (Vite bundles three `latin` woff2 files, 9.8 KB, 10.0 KB and 10.0 KB, about 30 KB in total, into `dist/assets`, served from the app origin, which `font-src 'self'` already allows). No code, no postinstall, no network at run time. It replaces hand-copying font binaries into the repo and keeps the licence file and version traceable through the lockfile. Alternative: copy the three files and `OFL.txt` into `ui/src/assets/fonts/`, with the same notice. The owner chose the package. `npm audit`, the lockfile and `cargo deny`-style licence check (OFL-1.1 added to the allow list of the npm licence check, if one exists) are part of the gates.
- **Notices.** The repo has no third-party notices file yet. The implementation adds `THIRD_PARTY_NOTICES.md` with the font name, version, copyright line and full OFL 1.1 text, and the release SBOM lists the package. The legacy hygiene rule (`docs/legacy/00-hygiene-scan.md`) is met: nothing is copied from the legacy app or from any franchise.
- Imports: only the `latin` subset CSS files for 400, 500 and 600 (`@fontsource/chakra-petch/latin-400.css` and so on), so no unused weights or scripts ship. Text outside Latin (a non-Latin AWS tag value) falls back to the system font, which is correct for data.

### 2.3 Motion and glow rules

- Grid has no motion. Its glow is static and faint.
- Grid Glow motion list: a 4 s gentle pulse of the active nav item's glow, a 3.2 s pulse of the focus glow on the focused input or button, a 2.4 s opacity pulse on the Ready and Starting glyph, 150 ms hover transitions and 120 ms dialog entry. Each cycle is far under 3 flashes per second, only shadow strength or glyph opacity changes (to at most half), nothing moves. No sweep, no scrolling animation.
- All motion sits in `@media (prefers-reduced-motion: no-preference)`. With reduced motion, animations and transitions are absent and the final glow stays, static. The pulse is also off in a production context.
- Glow is shadow only, outside the box of panels, tables, the active nav item, focused controls and primary buttons. It is never placed on or behind the PRODUCTION, READ-ONLY or DEMO banners, the context bar (the bar has the tick rule and the tag only), or the text of a dialog. Text keeps its flat colour contrast from section 2.1. A glow never carries meaning on its own.
- The scanline texture and dot grid are backgrounds on `main` and `.rail` only, at 2.5 to 12 percent, with `pointer-events` untouched.
- `forced-colors: active` removes backgrounds, glow, textures and generated brackets and uses system colours, as the existing block does.

### 2.4 Safety banners in every theme

PRODUCTION, READ-ONLY and DEMO banners and the context bar are theme-independent in content and position: same markup, solid fills (`#b3202e`, `#3d4b5c`, `#1f5a8c` with white text), shape glyph, caps text and, for production, the 4 px red edge on the context bar. They get no glow, texture, bracket or animation, are never hidden, and sit above the scrolling body. The `SYS // CONTEXT` tag and tick rule sit inside the context bar without covering any of its text. In the production confirmation dialog the 4 px red top edge, the PRODUCTION tag with its glyph, the red Confirm button and the typed-digits field are unchanged, and the focus trap, Escape and focus return (`useDialogFocus`) are untouched. In the prototype the dialog body has no glow, only a dashed guide line, corner brackets on the frame and the `[ title ]` markers. The existing modal backdrop (a 50 to 65 percent shadow) dims the banners while a dialog is open, in every theme. The red PRODUCTION banner stays clearly visible in the shots, and the dialog repeats PRODUCTION. Changing the backdrop is not proposed.

### 2.5 Screenshots (demo mode, Edge, real demo host)

All themes carry the spacing proposal (32 px rows, hidden duplicate page title, `Name=` tag dropped when it equals the Name column, single-row context bar and inspector at 1920 px). The Fleet shots have one node selected and the Search field focused, to show the selected-row bracket and the focus glow. The inspector, the segmented bar and the `Name=` hiding are prototype DOM and script, not shipped code. The prototype is CSS injected at run time (the existing CSP allows inline styles), the font file served from a temp directory on the app origin, with 0 foreign requests and 0 console errors in the run. Rows fully visible at 1200x800: approved UI 20, Standard 18, Grid 18, Grid Glow 18 (the floor of 17 holds).

| Screen | Approved UI | Standard | Grid | Grid Glow |
|---|---|---|---|---|
| Fleet, 1200x800 | `current-fleet-1200.png` | `standard-fleet-1200.png` | `grid-fleet-1200.png` | `grid-glow-fleet-1200.png` |
| Fleet, 1920x1080 (inspector) | `current-fleet-1920.png` | `standard-fleet-1920.png` | `grid-fleet-1920.png` | `grid-glow-fleet-1920.png` |
| Sessions | | | `grid-sessions.png` | `grid-glow-sessions.png` |
| Tunnels | | | `grid-tunnels.png` | `grid-glow-tunnels.png` |
| Production context | | | `grid-production.png` | `grid-glow-production.png` |
| Production confirmation | | | `grid-confirm-production.png` | `grid-glow-confirm-production.png` |

The palette is shown in every shot of this table. Not previewed: motion (stills only), the 900 px width (not re-shot in this revision, the 900 px no-wrap e2e guard decides it once built, and Chakra Petch is wider than the system font, so labels may need the narrower rail from section 1.2), Preflight and Settings, and the high-contrast (`forced-colors`) mode. In the Sessions shot the terminal frame is the pane background only (the xterm theme option stays unset, as in the approved UI).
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
- No flashing: every pulse period is 2.4 s or longer, checked by a test of the CSS values. Glow is absent under `forced-colors`.
- Canary: storage scan with the theme key set.
- Unchanged and re-checked in review: CSP, `freezePrototype`, the B60 xterm plugin, IPC allowlist, capabilities, redaction, text-only rendering of AWS strings, no remote content. The only new bundled assets are the three OFL `woff2` files from `@fontsource/chakra-petch` plus `THIRD_PARTY_NOTICES.md`. Extra checks: the Name tag, segmented bar and inspector render as text nodes only, are `aria-hidden` and hold no AWS string as markup (canary test with the hostile fleet text); no state chip uses the magenta or blue accent; `grid-*` panels lose their glow when the context is production.

## 5. Decisions requested from the owner

1. Approve the spacing proposal (section 1), or adjust. In particular the 1920 px inspector panel, which adds one component, and the dropped duplicate `Name=` tag.
2. Approve the three themes, the names `Standard`, `Grid`, `Grid Glow` and the blue-grey palette with magenta as the secondary accent (revision 3), or push the look further or pull it back (token table and a few CSS rules).
3. Confirm Chakra Petch from `@fontsource/chakra-petch` (OFL 1.1, three weights, about 30 KB, one new build-time dependency, see section 2.2).
4. Approve storage B (`localStorage`) or choose A (settings file, with the larger contract change).

## 6. Owner decision on revision 3 (approved with changes)

Approved as proposed: the spacing proposal (section 1), the three themes, names and blue-grey palette (section 2.1), Chakra Petch from `@fontsource/chakra-petch` 5.3.1 (section 2.2, to be justified in the PR with the OFL notice), and theme storage in `localStorage` under the key `spiceconex.theme` with closed-list validation (section 3). Changes that override the prototype:

1. **Buttons in Grid Glow.** Every button gets a magenta neon border and glow, with a visible hierarchy.
   - Primary buttons (Select context, Open N sessions, tunnel Start, dialog Confirm in a non-production context, Save settings, Stop all and quit) have a filled magenta with dark text and the stronger glow.
   - Secondary buttons (Sign in, Load fleet, Dismiss, Cancel, Stop, Save favourite and the Settings actions) have an outlined magenta border, light text and a fainter glow.
   - The keyboard focus ring stays a separate 2 px blue ring with a 2 px offset that is always visible, so focus is never only a glow.
   - A disabled button has no glow, a reduced fill and a muted border, in addition to the `disabled` attribute.
   - Text on every button keeps AA contrast (new token pairs in `tokens.test.ts`: button text on the magenta fill, and light text on the dark outlined button).
   - Safety exception: the production confirmation Confirm button keeps the red `danger` style with no magenta, and in a production context all neon (including button glow) is removed as in section 2.1. Magenta buttons never sit inside a red NotReady or production cue.
   - In Grid (subtle) buttons keep the blue accent.
2. **Inspector panel at 1920 px.** Human-readable labels, empty and null fields hidden, ordered by usefulness: Readiness (with the not-ready cause), ID, Name, IP address, Platform, EC2 state, Agent version, Managed (Yes or No), Tags. The cause checklist and the kind are not shown. Every value is rendered as text. The panel is a presentational component, `aria-hidden`, rendered only at 1500 px or wider.
3. **Grid Glow must read as clearly different from Grid at 1200 px.** Stronger neon on panel, table and rail edges (rail edge and table header rule glow, double-line edge on panels), within the rules of section 2.3 and 2.4: AA, no glow on banners, context bar text or dialog text, off in a production context, motion off under `prefers-reduced-motion`.

Implementation plan, in order: dependency and OFL notice (allow `OFL-1.1` in `scripts/make-notices.mjs`), `theme.ts` and the Settings selector, `themes.css`, spacing changes in `tokens.css` and `styles.css`, Fleet changes (Name tag, segmented bar, inspector), tests (contrast tokens per theme, banners present, reduced motion, storage validation, hostile-text canary, e2e width guard per theme, inspector at 1920), real-window smoke with screenshots of items 1 to 3, then the review workflow.

## 7. Owner addition: red neon in Grid Glow

In Grid Glow the red elements also get a neon glow: the PRODUCTION banner, the red edge under the context bar in a production context, the PRODUCTION badge in dialogs, the production confirmation Confirm button (red `danger` style, now with a red glow), the NotReady and Failed chips (faint red glow) and red error text frames. This amends the rule in sections 2.3 and 2.4 "no glow on banners" to "edge glow only on red banners, never over their text". Demo and read-only banners keep no glow.

Rules:
- The red glow is an outer or edge glow only (`box-shadow` outside the box). It is never drawn over or behind banner, chip or dialog text, and that text keeps its flat contrast (white on `#b3202e` is 6.6:1).
- The production banner and edge glow are static: no pulse, no animation, no flashing. Only the slow pulse on the active nav item or the focused element may animate, and it stays off under `prefers-reduced-motion`.
- Hue: a true red, `rgb(255 40 40)` for the production banner, edge and Confirm button glow and `rgb(255 90 60)` (orange-red) for the chips and error frames. Never pink. The magenta of the buttons is `#ff6fd0`, so the two glows differ by about 60 degrees of hue and by lightness. They are checked side by side in the production screenshots (`grid-glow-production.png`, `grid-glow-confirm-production.png`).
- In a production context the red glow makes the production cues more prominent than the accents: the blue and magenta glows (panels, nav, buttons) are dimmed there as already agreed, and the red glow is at full strength.

Tests added for this: in Grid Glow the production banner, the production edge and the Confirm button have no `animation` and no `transition` on their shadow (computed style), the red glow colours are in the red hue range, the banner text contrast is unchanged, and the real-window smoke includes production screenshots of the banner, the edge and the dialog.