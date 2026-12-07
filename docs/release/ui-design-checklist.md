# UI visual design: owner checklist
Not part of CI. The Windows real-window smoke was run by an agent (command and output in the PR). Design: `docs/design/ui-visual-design.md`. Do not paste credentials, account IDs or ARNs.
- [ ] macOS real window (WKWebView), demo mode: rail, context bar, Fleet, Sessions with a terminal, Tunnels, production dialog look as in `docs/design/after-*.png`. Record the macOS version.
- [ ] Linux real window (WebKitGTK), same checks. Record the distribution and WebKitGTK version. Check that the state glyphs (circle, square, triangle, cross) render and the terminal fills the pane.
- [ ] Windows real window in both OS themes (Settings > Personalization > Colors): switch the theme while the app runs and confirm text stays readable on the bar, chips, banners and dialogs.
- [ ] macOS and Linux in both OS themes: same check.
- [ ] Windows high contrast (forced colours): borders, focus rings and the selected rail item stay visible.
- [ ] Screen reader (NVDA or Narrator on Windows, VoiceOver on macOS): chips are read as their text only (no glyph read), the Sessions and Tunnels rail items announce "N running", the marker notice and the production banner are announced, the confirmation dialog is announced with its title and focus lands in it.
- [ ] Text scale 150 percent and a 960x600 window: no control is cut off and the context bar stays on screen.
- [ ] Both: the PRODUCTION banner, the red context bar edge and the red dialog top edge are visible without relying on colour (text and warning mark present).
Known and accepted: the Sessions terminal loses earlier output on a screen switch (B64). There is no in-app theme switch (B65). Fonts are system fonts, nothing is bundled, so no font licence applies.
