# M6 manual checklist (owner)
Not part of CI. No agent has run any step here. Nothing below is verified until a result is filled in. Do not paste credentials, account IDs or ARNs.

## Blocker for every real-window item
- [x] Backlog B60: fixed for Windows (WebView2, demo mode, `freezePrototype` kept). The real-window items below can run on Windows now. For macOS and Linux complete `docs/release/b60-checklist.md` first. Build steps for a real window are in `CONTRIBUTING.md` (backlog B61, resolved).
## Accessibility (layer a)
- [ ] Real window on Windows (WebView2), macOS (WKWebView) and Linux (WebKitGTK): open a session on a production-marked context. Tab stays inside the confirmation dialog, Escape closes it, focus returns to the button that opened it. Record the OS and result.
- [ ] Same dialog: there is no typed field (ADR-0013), focus starts on Cancel, Enter on Cancel does not confirm, and Confirm opens the session only when pressed.
- [ ] Quit with a running session: the quit dialog traps focus and Escape cancels the quit.
- [ ] Screen reader pass (NVDA or Narrator on Windows, VoiceOver on macOS, Orca on Linux): the PRODUCTION alert is announced when the context becomes production, dialogs announce their title, and the context fields are read as profile, account, region, principal.
- [ ] The page behind a dialog is not reachable in the screen reader's browse mode (`aria-modal` support differs by engine).
- [ ] Visual check of the PRODUCTION, read-only and demo banners in light and dark OS themes and in a greyscale or colour-blind simulation: each is identifiable without colour.
- [ ] Measure contrast of the three banners and the focus outline in the rendered window.

## Documentation (layer b)
Not run by any agent. The user guide and troubleshooting page were written from the code and the official AWS install pages. Nothing below is verified until a result is recorded.
- [ ] Per platform (Windows, macOS, Linux): follow `docs/19-user-guide.md` section 1 and 2 on a clean machine. Install the AWS CLI and the plugin from the linked official pages, confirm preflight turns OK. Record OS, versions (version text only) and any step in the guide that was wrong.
- [ ] Preflight with the plugin missing, and with an old plugin: the message and link match `docs/20-troubleshooting.md`.
- [ ] Sign-in, context, fleet, session, tunnel in a sandbox account you own, following the guide. Note statements that do not match (the tunnel "waiting for connections" text is spike S4).
- [ ] Demo mode on each OS with `SPICECONEX_DEMO=1`: banner, 1000 nodes, scripted terminal, files under the `demo` folder.
- [ ] Windows: `icacls` on the data directory matches `docs/20-troubleshooting.md` (ADR-0011).
- [ ] Uninstall steps in section 13 of the guide: deleting the data directory leaves the AWS CLI files untouched.
- [ ] Confirm private vulnerability reporting is enabled on the GitHub repository, or replace the contact text in `SECURITY.md`.
- [ ] Confirm `LICENSE` and the contributing flow are acceptable for outside contributors.

## Preflight install guide (layer c)
Not run by any agent. The guide was written from the official AWS pages fetched on 2026-12-07 and no command in it was executed.
- [ ] Per platform (Windows, macOS, Linux): follow `docs/21-preflight-install-guide.md` sections 2 and 3 on a clean machine. Record OS, `aws --version` and `session-manager-plugin --version` output, and any step or URL that failed.
- [ ] Confirm the two links shown by the Preflight screen in a real window open the same pages as section 1 of the guide.
- [ ] Windows and macOS: confirm whether the plugin is found when the app is started from the GUI (PATH), or only after setting `plugin_path`.
## Docs hygiene (layer d)
- [ ] Add the corporate names from the legacy hygiene scan to the scan: for each single-word name run `node scripts/scan-docs-hygiene.mjs --hash <name>` and put the output in `scripts/docs-hygiene-names.json` (`sha256` list). Until then only the local plain-text list (`scripts/.docs-hygiene-names.local`, git-ignored, or env `DOCS_HYGIENE_NAMES`) can enable that check. Multi-word names must be listed word by word.
