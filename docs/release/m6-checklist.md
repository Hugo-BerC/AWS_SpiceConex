# M6 manual checklist (owner)
Not part of CI. No agent has run any step here. Nothing below is verified until a result is filled in. Do not paste credentials, account IDs or ARNs.

## Accessibility (layer a)
- [ ] Real window on Windows (WebView2), macOS (WKWebView) and Linux (WebKitGTK): open a session on a production-marked context. Tab stays inside the confirmation dialog, Escape closes it, focus returns to the button that opened it. Record the OS and result.
- [ ] Same dialog with the typed last-4 field: focus starts in the field, the Confirm button stays disabled until the digits match.
- [ ] Quit with a running session: the quit dialog traps focus and Escape cancels the quit.
- [ ] Screen reader pass (NVDA or Narrator on Windows, VoiceOver on macOS, Orca on Linux): the PRODUCTION alert is announced when the context becomes production; dialogs announce their title; the context fields are read as profile, account, region, principal.
- [ ] Confirm that the page behind a dialog is not reachable by the screen reader's browse mode (`aria-modal` support differs by engine).
- [ ] Visual check of PRODUCTION, read-only and demo banners in light and dark OS themes, and in a greyscale or colour-blind simulation: each is identifiable without colour.
- [ ] Measure contrast of the three banners and the focus outline in the rendered window.
