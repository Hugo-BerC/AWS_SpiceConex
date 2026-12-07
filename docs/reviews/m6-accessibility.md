# M6 layer a: accessibility audit

Date: 2026-12-04. Scope: context bar, PRODUCTION banner, read-only banner, demo banner, confirmation dialog, quit dialog (`ui/src/components`, `ui/src/App.tsx`, `ui/src/styles.css`). Method: code reading plus component tests in `ui/src/components/a11y.test.tsx` (jsdom). Author: implementation agent. Not a security or independent review.

**Not verified:** anything in a real window (WebView2, WKWebView, WebKitGTK), any screen reader, and computed contrast on rendered pages. Those are listed in `docs/release/m6-checklist.md`.

## Findings and state

| # | Area | Finding before | State |
|---|---|---|---|
| 1 | Confirmation and quit dialogs | Focus did not move into the dialog on open. Keyboard users stayed on the page behind it. | Fixed: `useDialogFocus` focuses the first control (the typed input if present, otherwise Cancel). |
| 2 | Same | No focus trap. Tab left the dialog. | Fixed: Tab and Shift+Tab cycle inside the dialog. |
| 3 | Same | No Escape handling. | Fixed: Escape calls the cancel handler. It never confirms. |
| 4 | Same | Focus was not returned to the opener on close. | Fixed. |
| 5 | Same | The dialog container was not focusable, so an empty dialog could lose focus. | Fixed: `tabIndex=-1` on the container. |
| 6 | Global | No explicit focus indicator rule. | Added a `:focus-visible` outline for buttons, inputs and selects. |
| 7 | PRODUCTION banner | Text "PRODUCTION", decorative warning signs with `aria-hidden`, double border frame, `role=alert`. | No defect. Colour is not the only signal. Asserted in tests. |
| 8 | Read-only banner | Text "READ-ONLY context", `role=status`. | No defect. |
| 9 | Demo banner | Text "DEMO MODE", dashed border, `role=status`. | No defect. Already covered by M5 tests. |
| 10 | Context bar | `header` with `aria-label`, `dl` for fields, every control inside a `label`. | No defect. Account ID is shown in full as text. |
| 11 | Confirmation dialog | `role=dialog`, `aria-modal`, `aria-labelledby`; typed field has a visible label naming the digits. | No defect. |

Known limits, left as they are:

- `aria-modal` is the only mechanism that hides the page behind a dialog from assistive technology. The page is not set `inert`. Support is by the browser engine and is part of the owner checklist.
- The Region field has a placeholder and a label. No format hint is announced beyond the placeholder.
- Contrast, computed by hand from the CSS values (WCAG relative luminance, white text): PRODUCTION background `#7a0000` about 11:1, demo `#004a7a` about 9:1, read-only `#444` about 9.7:1. All are above 4.5:1. Dialogs and body text use the system `Canvas` and `CanvasText` colours, so contrast follows the OS theme (not measured). No tool measured these numbers.

## Tests added (`ui/src/components/a11y.test.tsx`)

Dialog is modal and labelled; focus moves inside on open; typed input receives focus and has a name; Tab and Shift+Tab trap; Escape cancels and restores focus to the opener; typed confirmation works from the keyboard; quit dialog traps and cancels on Escape; context bar landmark and control names; PRODUCTION text in an alert; read-only status text; tab order of the context form. No existing test was changed or weakened.

## Dependencies

None added. An axe-style dependency was not justified: it runs on jsdom, which has no layout or colour computation, so its contrast rule is disabled there and the remaining rules are covered by the explicit assertions above.

## Commands run (Windows, PowerShell, `ui/`)

```
npm ci --ignore-scripts      -> ok
npx eslint .                 -> exit 0, no output
npx prettier --check --end-of-line auto .  -> All matched files use Prettier code style!
npx tsc --noEmit             -> exit 0
npm audit                    -> found 0 vulnerabilities
npx vitest run               -> Test Files 7 passed (7), Tests 42 passed (42)
```

`--end-of-line auto` is used because this checkout has CRLF working copies (`i/lf w/crlf`). Without it Prettier reports every file, including files this change did not touch. CI on Linux checks LF.
