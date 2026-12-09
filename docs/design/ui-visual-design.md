# UI visual design proposal

Status: APPROVED by the owner with two adjustments (section 10). Implementation follows this document. Scope: visual layer of `ui/` only (CSS, markup structure, small presentational components). No backend or command change, no new runtime dependency, CSP, `freezePrototype`, the IPC allowlist and the B60 xterm plugin stay as they are.

## 1. What is wrong today

Screenshots of the current UI (demo mode, browser e2e harness): `current-fleet.png`, `current-sessions.png`, `current-tunnels.png`, `current-confirm-production.png`.

- `ui/src/styles.css` is 90 lines: banner colours, contrast and focus only. Everything else is browser defaults (Times-like headings, unstyled buttons, grid-less forms).
- The context (4 fields stacked in 4 lines), the context form, the notice and the tabs take about 230 px before any content appears. The fleet table starts below the fold.
- Readiness is plain text (`NotReady: ConnectionLost`). No scanning by colour or shape.
- Tabs look like default buttons, the dialog is a bordered box with a 3 px outline, the terminal sits under a table.
- Finding, not in scope of this PR: the Sessions terminal is remounted when you leave and return to the tab, so earlier output is lost (visible while capturing). Proposed for `docs/08-backlog.md`.

## 2. Direction

Sober, dense, "operations console". Neutral grey surfaces, one blue accent, status colours used only for state. 13 px base text, 28 px rows and controls, 4 px spacing grid. No gradients, no shadows except on dialogs, no decorative icons. It follows the OS light or dark setting (`prefers-color-scheme`), no in-app toggle in this PR.

Prototype screenshots (throwaway CSS injected into the built UI in the e2e harness, plus status chips added by script; shipped code untouched):

| Screen | Light | Dark |
|---|---|---|
| Fleet | `proposal-fleet-light.png` | `proposal-fleet-dark.png` |
| Sessions | `proposal-sessions-light.png` | `proposal-sessions-dark.png` |
| Tunnels | `proposal-tunnels-light.png` | `proposal-tunnels-dark.png` |
| Production confirmation | `proposal-confirm-production-light.png` | `proposal-confirm-production-dark.png` |
| Production context bar | | `proposal-production-dark.png` |
| States board | `proposal-states-light.png` | `proposal-states-dark.png` |

The prototype is rougher than the implementation will be (for example the tunnel form spacing, the empty Favourites list, no empty-state text, running-tunnel table not yet aligned). It shows the structure, density and colours.

## 3. Layout

Window minimum 960x600. Vertical stack, top to bottom, all of it outside the scrolling area except the page content:

1. **Banner strip** (always visible, never scrolls away). One line each, full width, 24 to 32 px: DEMO (blue), READ-ONLY (slate), PRODUCTION (red, 13 px, letter-spaced, shape glyph and text). Several can stack. PRODUCTION is the last one, directly above the context bar. The context bar also gets a 4 px red inset edge in production, so the signal survives a scrolled or narrow window.
2. **Context bar**, two rows, 60 px: row 1 is read-only facts in one line: `PROFILE demo  ACCOUNT 123456789012  REGION us-east-1  PRINCIPAL arn:...` (account in semibold, mono, full, never truncated; principal wraps on narrow widths). Row 2 is the switcher: Profile select, Region input, primary "Select context", "Sign in" / "Cancel sign-in". Labels are small caps above the controls. Same elements and test ids as today.
3. **Notices** (warnings, errors): full-width strip under the context bar, amber for warnings, red for errors, dismiss button right. The one-time marker notice is not a band, see section 10. Existing roles (`status`, `alert`) stay.
4. **Body**: left rail 176 px + content.
   - **Rail** (`<nav aria-label="Screens">`, same buttons, same `aria-current`): Fleet, Sessions, Tunnels at the top; Preflight and Settings pinned at the bottom. Active item: tinted background, 3 px accent edge, accent text. Sessions and Tunnels show a count badge when runs exist (text number, so not colour only).
   - **Fleet**: toolbar in a single row above the table (Load fleet, Search, "Open N sessions", blocked-reason note in amber) then a dense table. Sticky header, 28 px rows, hover tint, selected row tint, mono IDs, tags as small mono pills, readiness as a chip. Footer line "1000 nodes, 20 SSM calls" moves to the toolbar's right edge. The table scrolls inside the content area.
   - **Sessions**: master-detail. Left list (260 px) of sessions with state chip and node ID, each with a Stop button on hover and focus (also reachable by keyboard, always visible when selected). Right: the terminal fills the remaining height (always dark, own border). The current table of sessions is replaced by the list; the same information (node, state, account, region) is in each list item and in a one-line header above the terminal.
   - **Tunnels**: left 300 px card with the start form (labels above fields, full-width controls, primary "Start tunnel", favourites save below a divider). Right: Favourites (compact list with Start and Delete) over Running tunnels (table with state chip, local port in mono, Stop). Empty states have one line of text.
   - **Preflight, Settings**: single column, max 720 px, grouped rows of label, value and status chip.
5. **Dialogs** (confirmation, quit): centred 560 px, backdrop, header band, definition grid (label small caps, value mono), footer with right-aligned Cancel and primary. Production variant: 4 px red top edge, header starts with "PRODUCTION" and the glyph, confirm button red (the large mono last-4 input was removed by ADR-0013). Focus trap, Escape, focus return and `aria-modal` unchanged (`useDialogFocus`). The quit dialog uses the same frame, with a run list.

## 4. Type scale

System fonts only, so nothing is downloaded or bundled and no licence applies: UI `"Segoe UI Variable Text", "Segoe UI", system-ui, -apple-system, "Helvetica Neue", Arial, sans-serif`; mono `ui-monospace, "Cascadia Mono", "SF Mono", Consolas, "Liberation Mono", monospace`. If the owner wants a bundled font (for example Inter and JetBrains Mono, both OFL), it is a later option and must be recorded with its licence. The terminal keeps its own xterm font settings.

| Token | Size / line | Weight | Use |
|---|---|---|---|
| `--fs-xs` | 11 / 16 | 600, caps, +0.05em | labels, table headers, rail section titles |
| `--fs-sm` | 12 / 16 | 500 or 600 | chips, tags, mono IDs, banners |
| `--fs-md` | 13 / 18 | 400 | base text, table cells, controls |
| `--fs-lg` | 15 / 20 | 600 | dialog titles |
| `--fs-xl` | 16 / 22 | 600 | screen titles (h2) |
| `--fs-code` | 12.5 / 18 | 400 | mono values in context bar and dialogs |

Respect the OS text scale: sizes in `rem` (base 13 px = 0.8125rem at a 16 px root), so zoom and large-text settings still work.

## 5. Spacing and shape

4 px grid: `--sp-1` 4, `--sp-2` 8, `--sp-3` 12, `--sp-4` 16, `--sp-5` 24. Control height 28 px, table row 28 px, rail item 32 px, minimum pointer target 24 px (WCAG 2.2 AA). Radius 4 (controls), 6 (cards, tables), 8 (dialogs), 10 (chips). Borders 1 px. Focus ring 2 px accent, 2 px offset, on every control (keeps the M6 rule). Shadow only on dialogs.

## 6. Colour tokens

Chosen for WCAG AA text contrast (4.5:1) on the surface each is used on. Ratios were computed from the values below.

| Token | Light | Dark | Notes |
|---|---|---|---|
| `--bg` | `#f4f5f7` | `#0f1216` | page |
| `--surface` | `#ffffff` | `#171b21` | bars, tables, cards, dialogs |
| `--surface-2` | `#eceef2` | `#202630` | table header, hover, dialog header |
| `--border` | `#d3d8e0` | `#2f3744` | dividers |
| `--border-strong` | `#aab2bf` | `#4a5566` | control borders |
| `--text` | `#1a1e25` | `#e4e8ee` | 16.7 / 14.1 on surface |
| `--muted` | `#4b5463` | `#a2acba` | 7.6 / 7.5 on surface |
| `--accent` | `#1d5fbf` | `#7db0ff` | 6.1 / 7.8 on surface |
| `--accent-fg` | `#ffffff` | `#0b1220` | on accent: 6.1 / 8.5 |
| `--accent-soft` | `#e3edfb` | `#1c2c47` | selected, Starting; accent text on it 5.2 / 6.3 |
| `--ok` / `--ok-soft` | `#16702f` / `#e1f3e6` | `#56c878` / `#14301f` | 5.4 / 6.7 |
| `--warn` / `--warn-soft` | `#7f5200` / `#fbefd3` | `#e6b84a` / `#352a0e` | 5.9 / 7.6 |
| `--bad` / `--bad-soft` | `#b0231a` / `#fde6e3` | `#ff8a80` / `#3d1a18` | 5.7 / 6.8 |
| `--neutral` / `--neutral-soft` | `#4b5463` / `#e6e9ee` | `#a2acba` / `#262d38` | 6.3 / 6.0 |
| `--prod` (bg, text `#fff`) | `#8f1d1d` | `#b42318` | 8.9 / 6.6 |
| `--demo` (bg, text `#fff`) | `#1d4f91` | `#24518f` | 8.1 / 7.9 |
| `--ro` (bg, text `#fff`) | `#3b4452` | `#465163` | 9.8 / 8.0 |
| `--term-bg` / `--term-fg` | `#12151a` / `#d7dce4` | `#0b0d10` / `#d7dce4` | terminal is dark in both themes |

The implementation passes the theme to xterm through its `theme` option (colours only). That is a UI option change in `Terminals.tsx`; `TERMINAL_OPTIONS` security flags (no links, no proposed API, no clipboard) are untouched. A `forced-colors` (Windows high contrast) block keeps borders and focus rings visible with system colours.

## 7. States

Every state has colour, a shape glyph and text, so colour is never the only signal. Glyphs are CSS pseudo-elements or inline SVG authored in the repo (no icon font, no remote file, MIT like the rest).

| State | Where | Look | Text shown |
|---|---|---|---|
| Ready | fleet row, run | green chip, `●` | "Ready" |
| Not ready with cause | fleet row | red chip, `■` | "Not ready: ConnectionLost" (cause text from AWS, rendered as text) |
| Not managed | fleet row | grey chip, `○` | "Not managed" plus the hint |
| Unknown | fleet row, actions stay enabled | amber chip, `▲` | "Unknown", denied action in the fleet warning strip |
| Starting | session or tunnel | blue chip, `◐` | "Starting" |
| Active / Ready | session or tunnel | green chip, `●` | "Active" or "Ready" |
| Failed | session or tunnel | red chip, `✕` | "Failed: <redacted detail>" |
| Ending / Ended | session or tunnel | grey chip, `○` | "Ending", "Ended" |
| PRODUCTION | banner, context bar edge, dialog | red band, `▲`, letter-spaced caps, 4 px edge on context bar | "PRODUCTION (matches <pattern>)" |
| READ-ONLY | banner, disabled controls | slate band, `■` | "READ-ONLY context: sessions and tunnels are disabled"; Connect buttons disabled with the reason beside them |
| DEMO | banner, always | blue band, `◇` | "DEMO MODE: synthetic data, no AWS connection is made" |
| Disabled control | everywhere | 50 percent opacity, not-allowed cursor | reason in the adjacent note (as today) |

Board with all of them in both themes: `proposal-states-light.png`, `proposal-states-dark.png`.

## 8. Behaviour kept, tests kept

- Same DOM roles, names and test ids; existing vitest, a11y tests and the 13 e2e scenarios must pass unchanged. Layout is mostly CSS. Component edits are small: wrap readiness and state text in a chip element (text unchanged), add the Sessions list structure (buttons keep their names), add dialog header markup. New tests: chip text and `data-state` per readiness value, production dialog variant, count badges, theme tokens present in both schemes.
- Dependencies: none. Plain CSS in `styles.css` (split into `tokens.css` and `styles.css`), no UI framework, no font or icon package.
- CSP: no change. The CSS is a bundled file (`style-src 'self'`). The `style-src 'unsafe-inline'` allowance is needed by xterm today (B49), not by the new CSS.
- AWS-supplied strings stay rendered as text. Chips never use `dangerouslySetInnerHTML`.
- User guide (`docs/19-user-guide.md`) updated for the rail and the Sessions list. Owner-only checks (macOS and Linux windows, screen reader, both OS themes) go to `docs/release/ui-design-checklist.md`.

## 9. Decisions put to the owner (all accepted, section 10)

1. **Direction.** Neutral grey with a blue accent and system fonts, as shown. Alternative: a warmer or more branded palette (changes only the token table).
2. **Navigation.** Left rail instead of top tabs (more vertical room for the fleet). Alternative: keep top tabs, restyled.
3. **Theme.** Follow the OS only (proposed). Alternative: add a Light / Dark / System setting (new settings field, so a backend change; not proposed).
4. **Fonts.** System fonts (proposed, nothing to bundle). Alternative: bundle Inter and JetBrains Mono (OFL), about 300 KB.
5. **Sessions screen.** Session table replaced by a list beside the terminal (same data). Alternative: keep the table above the terminal.

If you approve as is, the implementation follows this document with no further checkpoint.

## 10. Owner decision (approved)

Decisions 1 to 5 of section 9 are accepted as proposed: grey and blue palette, left rail, OS theme only, system fonts with nothing bundled, Sessions list beside a full-height terminal. Two adjustments:

- **A. Fleet toolbar in one row.** Load fleet, Search and "Open N sessions" sit in a single row above the table, not three stacked rows (the prototype screenshots show them stacked; the implementation does not). The blocked-reason note and the node count stay on the same row, wrapping only on narrow windows.
- **B. Marker notice is compact.** "No production or read-only pattern is set" is no longer a full-width yellow band. It becomes a compact indicator in the context bar's switcher row: a ▲ glyph with the text "No production or read-only pattern set" (muted, --fs-sm), a "Settings" link and a Dismiss button, with ole="status" as today. It stays until dismissed and never relies on colour alone (glyph and text). The existing MarkerNotice text and dismiss behaviour are kept so current tests still pass.
- **Backlog.** The Sessions terminal losing its output on tab switch is recorded as B64 in docs/08-backlog.md and is not fixed in this PR. The in-app theme toggle is recorded as B65.

## 11. Implementation notes
Screenshots of the implemented UI in demo mode (browser e2e harness, 1280x800, both OS themes): `after-fleet-*.png`, `after-sessions-*.png`, `after-tunnels-*.png`, `after-preflight-*.png`, `after-production-*.png`, `after-confirm-production-*.png`, `after-initial-*.png`.
Where the code differs from the proposal, and why:
- **Sessions.** The existing e2e scenarios and unit tests read a session table (state cells, Stop buttons) and the tab strip, and must pass unchanged. The left list is therefore that table, restyled (node and account and region in the first cell, state chip, Stop under the node). The tab strip sits above the terminal.
- **Terminal colours.** `Terminals.test.tsx` pins the exact options passed to xterm, so the `theme` option is not set. The pane background comes from `--term-bg` through CSS, and xterm keeps its default foreground.
- **Rail counts.** The badge is `aria-hidden`; the screen-reader text "N running" is a description, so button names stay `Sessions` and `Tunnels`.
- **Glyphs.** CSS generated content with an empty alt text (`content: '●' / ''`). Tests check each state has its own glyph.
- **Contrast.** `src/tokens.test.ts` computes WCAG ratios for every text and background pair in both schemes.

## 12. Real Windows window smoke (2026-12-07, WebView2, demo mode, freezePrototype true)
Build: `cd ui; npm ci --ignore-scripts; npm run build`, then `cargo build -p app --features tauri/custom-protocol`. Launch with `SPICECONEX_DEMO=1` and `--remote-debugging-port=9222` (local diagnosis only), attach over CDP, reload, select the demo context, load the fleet, open a session. Screenshots at the default width: `real-window-fleet.png`, `real-window-sessions.png`, `real-window-tunnels-1200.png` (window 1200x800). At the minimum width: `real-window-fleet-900.png`, `real-window-sessions-900.png`, `real-window-tunnels-900.png` (window 900x700, set over CDP `Browser.setWindowBounds`). The first real-window run showed the Fleet table wrapping headers, chips and ids at 1200 px. Tables now never wrap those cells and scroll inside their frame (`.table-wrap`), so every value stays available. The e2e scenario `e2e_tables_do_not_wrap_at_default_and_minimum_width` checks it at 1200 and 900 px. The tunnels shots show a "Local port is in use, port=0" error strip from the demo backend when the local port is left empty; it is unrelated to layout and not investigated here. Before screenshots are `current-*.png` (browser harness, same demo data).
Output: `{"frozen":true,"title":"AWS SpiceConex","demoBanner":1,"terminal":"SpiceConex demo session: no AWS connection is made.\n$","uncaught":[]}`. `app.exe` was stopped, and no app, e2e_host, cargo or rustc process remained.
